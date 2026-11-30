//! Which data a rule keeps, and the survival floor no gc removes.
use super::*;
use crate::prelude::*;

/// What an archive follower keeps of each project: the default branch and the newest tag.
pub fn archive_rule() -> Rule {
    Rule { refs: vec!["main".into(), "master".into()], tags: "latest:1".into(), assets: false }
}

/// The refs a rule selects from a manifest.
pub fn select(m: &Manifest, r: &Rule) -> Vec<String> {
    let mut out: Vec<String> = m.refs.keys().filter(|n| n.starts_with("refs/heads/") && r.refs.iter().any(|p| crate::git::glob(&format!("refs/heads/{}", p.trim_start_matches("refs/heads/")), n))).cloned().collect();
    let mut tags: Vec<&String> = m.refs.keys().filter(|n| n.starts_with("refs/tags/")).collect();
    tags.sort_by(|a, b| version_cmp(a, b));
    let chosen: Vec<&String> = match r.tags.as_str() {
        "all" => tags,
        "none" => vec![],
        t if t.starts_with("latest:") => {
            let n: usize = t[7..].parse().unwrap_or(1);
            tags.into_iter().rev().take(n).collect()
        }
        glob => tags.into_iter().filter(|t| crate::git::glob(&format!("refs/tags/{glob}"), t)).collect(),
    };
    out.extend(chosen.into_iter().cloned());
    out
}

/// Minimum a follower keeps so the project survives: the default branch now, the first-ever
/// snapshot (so an "empty update" can't erase history), and every signed document.
pub fn survival_floor(p: &Pin) -> BTreeSet<String> {
    let mut keep = BTreeSet::new();
    keep.insert(p.policy.clone());
    for (i, h) in p.history.iter().enumerate() {
        keep.insert(h.clone());
        if let Ok(m) = get_doc::<Manifest>(h) {
            keep.insert(m.policy.clone());
            let latest = Some(h) == p.manifest.as_ref();
            if i == 0 || latest {
                let def: Vec<String> = m.default_branch().into_iter().map(String::from).collect();
                let refs = if i == 0 { m.refs.keys().cloned().collect() } else { def };
                keep.extend(m.segs_for(&refs).iter().map(|s| s.blob.sha256.clone()));
            }
        }
    }
    keep
}

/// Blobs a follow rule wants for the latest snapshot (on top of the floor).
pub fn wanted(m: &Manifest, r: &Rule) -> Vec<Blob> {
    let refs = select(m, r);
    let mut v: Vec<Blob> = m.segs_for(&refs).into_iter().map(|s| s.blob.clone()).collect();
    if r.assets {
        // release files follow the tag selection
        v.extend(m.assets.iter().filter(|a| a.tag.is_empty() || refs.contains(&format!("refs/tags/{}", a.tag))).map(|a| a.blob.clone()));
    }
    v
}
