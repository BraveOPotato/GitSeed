//! Fetching verified data into the local cache repository; clone and pull.
use super::*;
use crate::prelude::*;
use crate::{git, trust};
use crate::net::{Net};
use crate::trust::{Identity, Resolved, Verdict};


/// Fetch the segments for `refs` and set exactly those refs (as signed) in the bare cache repo.
/// Returns the cache path and the previous tips (for rewrite detection).
pub async fn sync_cache(net: &Net, r: &Resolved, refs: &[String]) -> Result<(PathBuf, BTreeMap<String, String>)> {
    let m = r.manifest.as_ref().ok_or_else(|| anyhow!("project has no published snapshot yet"))?;
    let dir = cache_dir(&r.addr);
    if !dir.exists() {
        std::fs::create_dir_all(&dir)?;
        git::git(&dir, &["init", "-q", "--bare"])?;
        git::git(&dir, &["config", "gc.auto", "0"])?;
    }
    let old: BTreeMap<String, String> = git::git(&dir, &["for-each-ref", "--format=%(refname) %(objectname)", "refs/heads", "refs/tags"])?
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    let imported_f = dir.join("gitseed-imported");
    let mut imported: BTreeSet<String> = std::fs::read_to_string(&imported_f).unwrap_or_default().lines().map(String::from).collect();
    for s in m.segs_for(refs) {
        if imported.contains(&s.blob.sha256) {
            continue;
        }
        net.fetch(&s.blob, &m.webseeds).await?;
        git::import_bundle(&dir, &blob_path(&s.blob.sha256)).with_context(|| format!("importing segment {}", &s.blob.sha256[..12]))?;
        imported.insert(s.blob.sha256.clone());
        std::fs::write(&imported_f, imported.iter().cloned().collect::<Vec<_>>().join("\n"))?;
    }
    let mut upd = String::new();
    for (name, e) in &m.refs {
        if refs.contains(name) {
            ensure!(git::has_object(&dir, &e.sha), "segment data does not contain {name} at {} (forged manifest?)", &e.sha[..10]);
            upd.push_str(&format!("update {name} {}\n", e.sha));
        } else if old.contains_key(name) {
            upd.push_str(&format!("update {name} {}\n", e.sha)); // keep refs we already had in sync
        }
    }
    for name in old.keys() {
        if !m.refs.contains_key(name) {
            if name.starts_with("refs/heads/") {
                upd.push_str(&format!("delete {name}\n"));
            }
            // tags never deleted locally: a tag once seen is kept
        }
    }
    if !upd.is_empty() {
        let upd: String = upd.lines().filter(|l| !l.starts_with("update ") || git::has_object(&dir, l.rsplit(' ').next().unwrap())).map(|l| format!("{l}\n")).collect();
        run_update_ref(&dir, &upd)?;
    }
    if let Some(h) = m.default_branch() {
        let _ = git::git(&dir, &["symbolic-ref", "HEAD", h]);
    }
    Ok((dir, old))
}

pub fn expand_refs(m: &Manifest, wanted: &[String]) -> Result<Vec<String>> {
    if wanted.is_empty() {
        return Ok(m.refs.keys().cloned().collect());
    }
    let mut out = vec![];
    for w in wanted {
        let hits: Vec<String> = m.refs.keys().filter(|r| *r == w || git::glob(w, r)).cloned().collect();
        ensure!(!hits.is_empty(), "no ref matches {w}. Available: {}", m.refs.keys().map(|r| short_ref(r)).collect::<Vec<_>>().join(", "));
        out.extend(hits);
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// Decide whether a first-use key is acceptable.
pub(crate) fn gate_identity(r: &Resolved, trust_new_key: bool) -> Result<bool> {
    match r.identity {
        Identity::Verified(_) | Identity::Pinned => Ok(false),
        Identity::Unknown if trust_new_key => Ok(true),
        Identity::Unknown => {
            eprintln!("\nThis key has never been seen on this machine and publishes no identity proof.");
            eprintln!("Compare the fingerprint {} with one the author published somewhere you trust.", fpr(&r.policy.root));
            if confirm("Trust this key? [y/N]") { Ok(true) } else { bail!("not trusted (pass --trust-new-key to accept non-interactively)") }
        }
    }
}

pub async fn clone(net: &Net, addr: &Address, dir: Option<PathBuf>, want: &[String], trust_new_key: bool) -> Result<()> {
    let mut r = trust::resolve(net, addr).await?;
    if !r.failures.is_empty() {
        print_view(&r, &[]);
        bail!("refusing to clone: verification failed");
    }
    let accepted = gate_identity(&r, trust_new_key)?;
    let m = r.manifest.clone().ok_or_else(|| anyhow!("{addr} has no valid snapshot available{}", if r.warnings.is_empty() { String::new() } else { format!(":\n  {}", r.warnings.join("\n  ")) }))?;
    let refs = expand_refs(&m, want)?;
    let (cache, _) = sync_cache(net, &r, &refs).await?;
    let reports = trust::ref_reports(&cache, &r, &BTreeMap::new());
    let dir = dir.unwrap_or_else(|| PathBuf::from(&addr.name));
    ensure!(!dir.exists(), "{} already exists", dir.display());
    let fails: Vec<&trust::RefReport> = reports.iter().filter(|x| refs.contains(&x.name) && matches!(x.verdict, Verdict::Fail(_))).collect();
    if !fails.is_empty() {
        print_view(&r, &reports);
        bail!("refusing to check out: {} ref(s) failed verification", fails.len());
    }
    git::git(Path::new("."), &["clone", "-q", "--no-hardlinks", cache.to_str().unwrap(), dir.to_str().unwrap()])?;
    git::git(&dir, &["remote", "set-url", "origin", &addr.to_string()])?;
    git::git(&dir, &["config", "gitseed.address", &addr.to_string()])?;
    git::git(&dir, &["config", "gitseed.refs", &want.join(" ")])?;
    if let [one] = want {
        if let Some(t) = refs.iter().find(|r| r.starts_with("refs/tags/") && short_ref(r) == one) {
            git::git(&dir, &["-c", "advice.detachedHead=false", "checkout", "-q", t])?;
        }
    }
    print_view(&r, &reports);
    r.accept(accepted)?;
    println!("\ncloned into {}", dir.display());
    Ok(())
}

/// What changed between two snapshots, with the new commits on each branch.
pub fn changes(cache: &Path, old: &Manifest, m: &Manifest) -> String {
    use std::fmt::Write;
    let mut o = String::new();
    for (name, e) in &m.refs {
        match old.refs.get(name) {
            None => {
                let _ = writeln!(o, "  + {}  {}", short_ref(name), &e.sha[..10]);
            }
            Some(p) if p.sha != e.sha => {
                let stat = git::git(cache, &["diff", "--shortstat", &p.sha, &e.sha]).unwrap_or_default();
                let _ = writeln!(o, "  ~ {}  {}..{} {}", short_ref(name), &p.sha[..10], &e.sha[..10], stat.trim());
                let log = git::git(cache, &["log", "--format=      %h %G? %an: %s", "-n", "20", &format!("{}..{}", p.sha, e.sha)]).unwrap_or_default();
                o.push_str(&log);
            }
            _ => {}
        }
    }
    for name in old.refs.keys().filter(|n| !m.refs.contains_key(*n)) {
        let _ = writeln!(o, "  - {}", short_ref(name));
    }
    let seen: BTreeSet<(&String, &String)> = old.assets.iter().map(|a| (&a.tag, &a.path)).collect();
    for a in m.assets.iter().filter(|a| !seen.contains(&(&a.tag, &a.path))) {
        let _ = writeln!(o, "  + release file {}/{}  sha256 {}", a.tag, a.path, &a.blob.sha256[..16]);
    }
    o
}

pub async fn pull(net: &Net, repo: &Path, yes: bool, now: bool) -> Result<()> {
    let addr = Address::parse(git::git(repo, &["config", "gitseed.address"]).context("not a gitseed clone")?.trim())?;
    let pin = load_pin(&addr)?.ok_or_else(|| anyhow!("no pin for {addr}"))?;
    let old: Option<Manifest> = pin.manifest.as_ref().and_then(|s| get_doc(s).ok());
    let mut r = trust::resolve(net, &addr).await?;
    let m = r.manifest.clone().ok_or_else(|| anyhow!("no snapshot"))?;
    if r.manifest_sha == pin.manifest && r.failures.is_empty() && r.warnings.is_empty() {
        println!("up to date ({})", fmt_time(m.seq));
        return Ok(());
    }
    let delay_h: i64 = git::git(repo, &["config", "gitseed.delay"]).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    let age_h = (now_us() - m.seq) / 3_600_000_000;
    if !now && age_h < delay_h {
        println!("a new snapshot exists but is only {age_h}h old; your waiting period is {delay_h}h (gitseed.delay). Use --now to take it anyway.");
        return Ok(());
    }
    let want: Vec<String> = git::git(repo, &["config", "gitseed.refs"]).unwrap_or_default().split_whitespace().map(String::from).collect();
    let refs = expand_refs(&m, &want).or_else(|_| expand_refs(&m, &[]))?;
    let (cache, old_tips) = sync_cache(net, &r, &refs).await?;
    let reports = trust::ref_reports(&cache, &r, &old_tips);
    println!("update for {}  (snapshot signed by {} on {})", addr.name, r.signer_label(&m.signer), fmt_time(m.seq));
    if let Some(o) = &old {
        print!("{}", changes(&cache, o, &m));
    }
    let fails: Vec<_> = reports.iter().filter(|x| matches!(x.verdict, Verdict::Fail(_))).collect();
    let rewritten: Vec<_> = reports.iter().filter(|x| x.note.is_rewrite()).collect();
    if !r.failures.is_empty() || !fails.is_empty() {
        print_view(&r, &reports);
        bail!("update REJECTED: verification failed. Your checkout is unchanged.");
    }
    if !r.warnings.is_empty() || !rewritten.is_empty() {
        print_view(&r, &reports);
        if !yes && !confirm("Accept this update? [y/N]") {
            bail!("update not accepted (use --yes to accept non-interactively). Your checkout is unchanged.");
        }
    }
    git::git(repo, &["fetch", "-q", "--no-tags", cache.to_str().unwrap(), "+refs/heads/*:refs/remotes/origin/*"])?;
    let _ = git::git(repo, &["fetch", "-q", cache.to_str().unwrap(), "refs/tags/*:refs/tags/*"]);
    if let Ok(b) = git::git(repo, &["symbolic-ref", "--short", "HEAD"]) {
        let b = b.trim();
        if git::ok(repo, &["rev-parse", "--verify", "-q", &format!("refs/remotes/origin/{b}")]) {
            if let Err(e) = git::git(repo, &["merge", "--ff-only", "-q", &format!("origin/{b}")]) {
                r.accept(false)?;
                bail!("fetched, but could not fast-forward {b} ({e:#}).\nIf upstream rewrote history: `git reset --hard origin/{b}` (your old commits stay in the reflog).");
            }
        }
    }
    r.accept(false)?;
    println!("updated.");
    Ok(())
}
