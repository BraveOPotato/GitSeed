//! Writing a mirror folder (`gitseed export`, and every indexer pass).
use crate::prelude::*;

#[derive(Default)]
pub struct ExportOpts {
    /// Also write the static website (search page + project pages).
    pub site: bool,
    /// Include catalog projects (an indexer), not only the ones pinned here.
    pub all: bool,
    /// Archive dump: embed the latest default-branch data of every project up to this many bytes.
    pub archive: Option<u64>,
    /// Ship this project's newest signed release (the gitseed binaries) in `bin/`.
    pub bin: Option<Address>,
    /// Root-commit checks done by an indexer (address -> claims hold).
    pub roots: BTreeMap<String, bool>,
    /// The index key, shown on the site so visitors can follow it.
    pub key: Option<String>,
}

/// Every blob the mirror should carry for one entry.
pub(crate) fn entry_blobs(e: &MirrorEntry, o: &ExportOpts) -> BTreeSet<String> {
    let mut v = BTreeSet::from([e.policy.clone(), e.manifest.clone()]);
    if let Ok(a) = Address::parse(&e.address) {
        if let Ok(Some(p)) = load_pin(&a) {
            v.extend(project_blobs(&p));
        }
    }
    v.extend(e.history.iter().cloned());
    if let Ok(m) = get_doc::<Manifest>(&e.manifest) {
        if let Some(max) = o.archive {
            let want = crate::seed::wanted(&m, &crate::seed::archive_rule());
            if want.iter().map(|b| b.size).sum::<u64>() <= max && want.iter().all(|b| has_blob(&b.sha256)) {
                v.extend(want.into_iter().map(|b| b.sha256));
            }
        }
        if o.bin.as_ref().is_some_and(|b| b.to_string() == e.address) {
            v.extend(release_files(&m).into_iter().map(|a| a.blob.sha256.clone()));
        }
    }
    v.into_iter().filter(|s| has_blob(s)).collect()
}

/// Release files of the newest tag that has any.
pub fn release_files(m: &Manifest) -> Vec<&Asset> {
    let mut tags: Vec<&String> = m.assets.iter().map(|a| &a.tag).filter(|t| !t.is_empty()).collect();
    tags.sort_by(|a, b| version_cmp(b, a));
    match tags.first() {
        Some(t) => m.assets.iter().filter(|a| &&a.tag == t).collect(),
        None => vec![],
    }
}

pub fn export(dir: &Path, which: &[Address], o: &ExportOpts) -> Result<usize> {
    std::fs::create_dir_all(dir.join("blobs"))?;
    let mut idx = build_index(which, o.all);
    // merge with what the directory already mirrors (several hosts can export into one mirror)
    if let Ok(Some(old)) = read_json::<MirrorIndex>(&dir.join("index.json")) {
        for e in old.projects {
            let seq = |m: &str| get_doc::<Manifest>(m).map(|m| m.seq).or_else(|_| std::fs::read(dir.join("blobs").join(m)).ok().and_then(|b| serde_json::from_slice::<Manifest>(&b).ok()).map(|m| m.seq).ok_or(())).unwrap_or(0);
            match idx.projects.iter().position(|x| x.address == e.address) {
                Some(i) if seq(&idx.projects[i].manifest) >= seq(&e.manifest) => {}
                Some(i) => idx.projects[i] = e,
                None if !idx.blocked.contains(&e.address) => idx.projects.push(e),
                None => {}
            }
        }
        for r in old.records {
            if !idx.records.iter().any(|x| x.target() == r.target() && x.seq >= r.seq) {
                idx.records.retain(|x| x.target() != r.target());
                idx.records.push(r);
            }
        }
        for b in old.bootstrap {
            if !idx.bootstrap.contains(&b) && idx.bootstrap.len() < 50 {
                idx.bootstrap.push(b);
            }
        }
    }
    for e in idx.projects.iter_mut() {
        if let Some(v) = o.roots.get(&e.address) {
            e.roots_verified = Some(*v);
        }
    }
    let mut n = 0;
    for e in &idx.projects {
        for b in entry_blobs(e, o) {
            let dst = dir.join("blobs").join(&b);
            if !dst.exists() {
                std::fs::hard_link(blob_path(&b), &dst).or_else(|_| std::fs::copy(blob_path(&b), &dst).map(|_| ()))?;
                n += 1;
            }
        }
    }
    // human-downloadable copies of the gitseed release (checked with `gitseed self-update`, not trusted)
    if let Some(m) = o.bin.as_ref().and_then(|b| idx.projects.iter().find(|e| e.address == b.to_string())).and_then(|e| get_doc::<Manifest>(&e.manifest).ok()) {
        let bin = dir.join("bin");
        let _ = std::fs::remove_dir_all(&bin);
        std::fs::create_dir_all(&bin)?;
        for a in release_files(&m) {
            if has_blob(&a.blob.sha256) {
                std::fs::hard_link(blob_path(&a.blob.sha256), bin.join(&a.path)).or_else(|_| std::fs::copy(blob_path(&a.blob.sha256), bin.join(&a.path)).map(|_| ()))?;
            }
        }
    }
    write_json(&dir.join("index.json"), &idx)?;
    let rows = crate::index::rows(&idx);
    crate::index::write_sqlite(&dir.join("index.sqlite"), &rows, idx.generated)?;
    if o.site {
        let addrs: Vec<Address> = idx.projects.iter().filter_map(|e| Address::parse(&e.address).ok()).collect();
        crate::web::write_static_site(dir, &addrs)?;
        crate::index::write_site(dir, &rows, idx.generated, o.key.as_deref())?;
    }
    Ok(n)
}
