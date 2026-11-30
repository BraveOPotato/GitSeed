//! The listing (`index.json`) of everything this machine holds, for mirrors and the local server.
use crate::prelude::*;

/// The mirror `index.json` for the given projects (all pinned, non-blocked ones when empty).
/// With `all`, projects only known from the catalog (imported or announced) are listed too.
pub fn build_index(which: &[Address], all: bool) -> MirrorIndex {
    let mut idx = MirrorIndex { v: 1, generated: now_us(), ..Default::default() };
    let blocked = blocked();
    for (a, p) in all_pins() {
        if (!which.is_empty() && !which.contains(&a)) || blocked.contains(&a.to_string()) {
            continue;
        }
        let Some(ms) = p.manifest.clone() else { continue };
        idx.projects.push(MirrorEntry { address: a.to_string(), policy: p.policy.clone(), manifest: ms, history: p.history.clone(), roots_verified: None });
    }
    if all {
        for (k, e) in Catalog::current().entries {
            if !blocked.contains(&k) && !idx.projects.iter().any(|x| x.address == k) && Address::parse(&k).is_ok_and(|a| which.is_empty() || which.contains(&a)) {
                idx.projects.push(MirrorEntry { address: k, policy: e.policy, manifest: e.manifest, history: vec![], roots_verified: None });
            }
        }
    }
    let roots: BTreeSet<String> = idx.projects.iter().filter_map(|e| Address::parse(&e.address).ok()).map(|a| a.root).collect();
    let maint: BTreeSet<String> = idx.projects.iter().filter_map(|e| get_doc::<Policy>(&e.policy).ok()).flat_map(|p| p.maintainers.into_iter().map(|m| m.key)).collect();
    idx.records = all_records().into_iter().filter(|r| (roots.contains(&r.k) || maint.contains(&r.k)) && r.verify().is_ok()).collect();
    idx.blocked = blocked.into_iter().collect();
    idx.bootstrap = saved_nodes().into_iter().take(50).collect();
    idx
}
