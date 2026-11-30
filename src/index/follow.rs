//! Following other indexes: verified local copies, kept current and seeded.
use super::*;
use crate::prelude::*;
use crate::{net, seed};
use crate::net::{Net};
use std::sync::Arc;
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct IndexFollow {
    pub key: String,
    /// URLs or folders that serve the dump (optional: the DHT record + swarm work without them).
    pub sources: Vec<String>,
    /// Also seed every project whose latest data the dump carries (an "archive" dump).
    pub archive: bool,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Follows {
    pub index: Vec<IndexFollow>,
}

impl StoreFile for Follows {
    const NAME: &'static str = "indexes.toml";
}

pub fn local_dir(key: &str) -> PathBuf {
    home().join("indexes").join(key)
}

/// Find the key of an index from a source that serves its dump.
pub fn key_from_source(net: &Net, src: &str) -> Result<String> {
    let d: Dump = serde_json::from_slice(&net.mirror_get(src, "dump.json", 64 << 20)?)?;
    d.check()?;
    Ok(d.key)
}

pub fn follow(key: &str, sources: Vec<String>, archive: bool) -> Result<()> {
    parse_pk(key)?;
    Follows::update(|f| {
        f.index.retain(|x| x.key != key);
        f.index.push(IndexFollow { key: key.into(), sources, archive });
        Ok(())
    })
}

pub fn unfollow(key: &str) -> Result<()> {
    Follows::update(|f| {
        let n = f.index.len();
        f.index.retain(|x| x.key != key && !x.key.starts_with(key));
        ensure!(f.index.len() < n, "not following index {key}");
        Ok(())
    })?;
    let _ = std::fs::remove_dir_all(local_dir(key));
    Ok(())
}

/// Bring the local copy of a followed index up to date from its sources, the DHT record or the swarm.
/// Every file is checked against the signed dump.json before the copy is replaced.
pub async fn update(net: &Net, f: &IndexFollow) -> Result<String> {
    match update_once(net, f).await {
        Err(_) => update_once(net, f).await, // the source may have swapped in a newer dump meanwhile
        ok => ok,
    }
}

pub(crate) async fn update_once(net: &Net, f: &IndexFollow) -> Result<String> {
    let dir = local_dir(&f.key);
    let cur: Option<Dump> = read_json(&dir.join("dump.json")).ok().flatten();
    let cur_seq = cur.as_ref().map(|d| d.seq).unwrap_or(0);
    let mut best: Option<(Dump, Vec<u8>, Option<String>)> = None;
    let mut consider = |b: Vec<u8>, src: Option<String>| {
        if let Ok(d) = serde_json::from_slice::<Dump>(&b) {
            if d.key == f.key && d.check().is_ok() && d.seq > best.as_ref().map(|x| x.0.seq).unwrap_or(cur_seq) {
                best = Some((d, b, src));
            }
        }
    };
    for s in &f.sources {
        if let Ok(b) = net.mirror_get(s, "dump.json", 64 << 20) {
            consider(b, Some(s.clone()));
        }
    }
    if let Some(p) = net.record(&f.key, INDEX_SALT).await.and_then(|r| r.verify().ok()) {
        let have = std::fs::read(dir.join("dump.json")).map(|b| sha256_hex(&b)).unwrap_or_default();
        if p.d != have && net.fetch(&Blob { sha256: p.d.clone(), size: 64 << 20, ih: p.ih.clone() }, &f.sources).await.is_ok() {
            if let Ok(b) = get_blob(&p.d) {
                consider(b, None);
            }
        }
    }
    let Some((d, bytes, src)) = best else {
        ensure!(cur.is_some(), "no dump found for index {} (give a source with --from <url or folder>)", fpr(&f.key));
        return Ok(format!("up to date ({})", fmt_time(cur_seq)));
    };
    let new = home().join("indexes").join(format!("{}.incoming", f.key));
    let _ = std::fs::remove_dir_all(&new);
    std::fs::create_dir_all(&new)?;
    let res = materialize(net, &d, &dir, &new, cur.as_ref(), src.as_deref()).await;
    if let Err(e) = res {
        let _ = std::fs::remove_dir_all(&new);
        return Err(e);
    }
    std::fs::write(new.join("dump.json"), &bytes)?;
    let old = home().join("indexes").join(format!("{}.old", f.key));
    let _ = std::fs::remove_dir_all(&old);
    if dir.exists() {
        std::fs::rename(&dir, &old)?;
    }
    std::fs::rename(&new, &dir)?;
    let _ = std::fs::remove_dir_all(&old);
    let n = crate::index::import(net, &dir.to_string_lossy()).await?;
    if let Ok(Some(idx)) = read_json::<MirrorIndex>(&dir.join("index.json")) {
        remember_nodes(&idx.bootstrap);
        if f.archive {
            let k = adopt_archive(&dir, &idx)?;
            return Ok(format!("{n} projects, dump of {} · seeding {k} archived project(s)", fmt_time(d.seq)));
        }
    }
    Ok(format!("{n} projects, dump of {}", fmt_time(d.seq)))
}

pub(crate) async fn materialize(net: &Net, d: &Dump, dir: &Path, new: &Path, cur: Option<&Dump>, src: Option<&str>) -> Result<()> {
    let mut missing = vec![];
    for (p, fe) in &d.files {
        let dst = new.join(p);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let link = |from: &Path| std::fs::hard_link(from, &dst).or_else(|_| std::fs::copy(from, &dst).map(|_| ())).is_ok();
        let same = cur.and_then(|c| c.files.get(p)).is_some_and(|o| o.sha256 == fe.sha256);
        let stored = p.strip_prefix("blobs/").is_some_and(|s| s == fe.sha256 && has_blob(s));
        if !((same && link(&dir.join(p))) || (stored && link(&blob_path(&fe.sha256)))) {
            missing.push((p, fe));
        }
    }
    let mut err = None;
    if let Some(s) = src {
        missing.retain(|(p, fe)| {
            let r = net.mirror_get(s, p, fe.size).and_then(|b| {
                ensure!(sha256_hex(&b) == fe.sha256, "{s} served a corrupt {p}");
                Ok(std::fs::write(new.join(p), b)?)
            });
            r.map_err(|e| err = Some(e)).is_err()
        });
    }
    if !missing.is_empty() {
        // whatever the source could not give us comes from the dump's torrent
        let t = std::env::var("GITSEED_SWARM_TIMEOUT").ok().and_then(|s| s.parse().ok()).unwrap_or(600);
        net.swarm_get(&d.torrent, new, Duration::from_secs(t)).await.map_err(|e| anyhow!("{e:#}{}", err.map(|x| format!(" (source: {x:#})")).unwrap_or_default()))?;
    }
    for (p, fe) in &d.files {
        ensure!(sha256_file(&new.join(p)).ok().as_deref() == Some(fe.sha256.as_str()), "{p} does not match the signed dump");
    }
    let (ih, t) = net::torrent_for_files(new, &d.files.keys().cloned().collect::<Vec<_>>(), "gitseed-index")?;
    ensure!(ih == d.torrent, "dump.torrent does not match the signed file list");
    std::fs::write(new.join("dump.torrent"), t)?;
    Ok(())
}

/// Archive dumps carry the latest default-branch segments of small projects: seed all of them.
pub(crate) fn adopt_archive(dir: &Path, idx: &MirrorIndex) -> Result<usize> {
    let (blocked, cfg) = (blocked(), seed::SeedConfig::load()?);
    let mut n = 0;
    for e in &idx.projects {
        let (Ok(a), Ok(m)) = (Address::parse(&e.address), get_doc::<Manifest>(&e.manifest)) else { continue };
        if blocked.contains(&e.address) {
            continue;
        }
        let want = seed::wanted(&m, &seed::archive_rule());
        if want.is_empty() || !want.iter().all(|b| dir.join("blobs").join(&b.sha256).exists()) {
            continue;
        }
        for b in &want {
            if !has_blob(&b.sha256) {
                let tmp = home().join("tmp").join(&b.sha256);
                std::fs::copy(dir.join("blobs").join(&b.sha256), &tmp)?;
                adopt_file(&tmp, &b.sha256)?;
            }
        }
        if cfg.rule_for(&a).is_none() {
            seed::add_follow(&a, Some(seed::archive_rule()))?;
        }
        n += 1;
    }
    Ok(n)
}

/// One pass over followed indexes (used by `gitseed seed` and `index mirror`): update, then seed.
pub async fn sync_follows(net: &Net, seeded: &mut BTreeMap<String, Option<String>>) -> Vec<String> {
    let mut log = vec![];
    for f in Follows::current().index {
        match update(net, &f).await {
            Ok(s) => log.push(format!("index {}: {s}", fpr(&f.key))),
            Err(e) => log.push(format!("index {}: ✖ {e:#}", fpr(&f.key))),
        }
        let dir = local_dir(&f.key);
        if dir.join("dump.json").exists() {
            if let Err(e) = seed_dump(net, &dir, seeded.entry(f.key.clone()).or_default()).await {
                log.push(format!("index {}: seeding failed: {e:#}", fpr(&f.key)));
            }
        }
    }
    log
}

/// `gitseed index mirror`: follow an index, keep it current, seed it and serve it as a public mirror.
pub async fn mirror(net: Arc<Net>, f: IndexFollow, listen: &str) -> Result<()> {
    follow(&f.key, f.sources.clone(), f.archive)?;
    let l = tokio::net::TcpListener::bind(listen).await?;
    println!("mirroring index {} on http://{listen} (Ctrl-C to stop)", fpr(&f.key));
    let app = static_router(local_dir(&f.key));
    tokio::spawn(async move { axum::serve(l, app).await });
    let mut seeded = BTreeMap::new();
    loop {
        for l in sync_follows(&net, &mut seeded).await {
            log(&l);
        }
        tokio::time::sleep(Duration::from_secs(30 * 60)).await;
    }
}
