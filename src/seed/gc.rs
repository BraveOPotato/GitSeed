//! Freeing disk space without breaking the survival floor.
use super::*;
use crate::prelude::*;

/// Signed docs belonging to blocked projects (so gc removes those too).
pub(crate) fn blocked_docs(blocked: &BTreeSet<String>) -> BTreeSet<String> {
    let mut v = BTreeSet::new();
    if blocked.is_empty() {
        return v;
    }
    for e in std::fs::read_dir(home().join("blobs")).into_iter().flatten().flatten() {
        if let Ok(b) = std::fs::read(e.path()) {
            if b.first() == Some(&b'{') {
                if let Ok(x) = serde_json::from_slice::<serde_json::Value>(&b) {
                    let (root, name) = (x["root"].as_str().unwrap_or(""), x["name"].as_str().unwrap_or(""));
                    if blocked.contains(&format!("gitseed://{root}/{name}")) || blocked.iter().any(|a| a.ends_with(&format!("/{name}")) && Address::parse(a).is_ok_and(|a| a.root == root)) {
                        v.insert(e.file_name().to_string_lossy().to_string());
                    }
                }
            }
        }
    }
    v
}

pub fn warn_over_quota() {
    if let Ok(c) = SeedConfig::load() {
        if parse_size(&c.disk_quota).is_ok_and(|q| store_usage() > q) {
            println!("⚠ store {} is over disk_quota {}: only data protected by the survival floor remains; unfollow something or raise the quota", human(store_usage()), c.disk_quota);
        }
    }
}

pub fn store_usage() -> u64 {
    std::fs::read_dir(home().join("blobs")).map(|rd| rd.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()).unwrap_or(0)
}

/// Delete blobs no followed project (or own project) needs. Returns bytes freed.
pub fn gc(dry_run: bool) -> Result<u64> {
    gc_level(dry_run, 0)
}

/// `gc --to-quota`: while over the quota, evict in order — data no rule needs (old compacted
/// segments, tags past the rule), then the rule data of unpinned automatic follows, then their
/// survival floor too. The floor of a pinned project is never evicted.
pub fn gc_to_quota(dry_run: bool) -> Result<u64> {
    let quota = parse_size(&SeedConfig::load()?.disk_quota)?;
    let mut freed = 0;
    for level in 0..3 {
        if !dry_run && store_usage() <= quota {
            break;
        }
        freed += gc_level(dry_run, level)?;
    }
    Ok(freed)
}

pub(crate) fn gc_level(dry_run: bool, level: u8) -> Result<u64> {
    let cfg = SeedConfig::load()?;
    let mut keep = BTreeSet::new();
    let blocked = blocked();
    let followed: BTreeMap<String, Followed> = cfg.followed().into_iter().map(|f| (f.addr.to_string(), f)).collect();
    for (a, p) in all_pins() {
        if blocked.contains(&a.to_string()) {
            continue;
        }
        let f = followed.get(&a.to_string());
        let evictable = f.is_some_and(|f| f.auto && !f.pin);
        if !(evictable && level >= 2) {
            keep.extend(survival_floor(&p));
        }
        if let (Some(f), Some(m)) = (f, p.manifest.as_ref().and_then(|s| get_doc::<Manifest>(s).ok())) {
            if !cfg.quarantined(f) && !(evictable && level >= 1) {
                keep.extend(wanted(&m, &f.rule).into_iter().map(|b| b.sha256));
            }
        }
    }
    for (k, e) in Catalog::load()?.entries {
        if !blocked.contains(&k) {
            keep.insert(e.policy.clone());
            keep.insert(e.manifest.clone());
        }
    }
    let mut freed = 0;
    for e in std::fs::read_dir(home().join("blobs"))?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        // ponytail: small signed JSON docs (policies/manifests) are always kept; they're tiny and re-fetched otherwise
        let small_doc = e.metadata().is_ok_and(|m| m.len() < 1 << 20) && std::fs::read(e.path()).is_ok_and(|b| b.first() == Some(&b'{'));
        if !keep.contains(&name) && !(small_doc && !blocked_docs(&blocked).contains(&name)) {
            freed += e.metadata().map(|m| m.len()).unwrap_or(0);
            if !dry_run {
                std::fs::remove_file(e.path())?;
            }
        }
    }
    Ok(freed)
}
