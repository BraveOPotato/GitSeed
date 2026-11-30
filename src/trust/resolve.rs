//! Following policy updates and rotations, and choosing the newest valid snapshot.
use super::*;
use crate::prelude::*;
use crate::git;
use crate::net::{Net};

pub(crate) async fn load_doc<T: serde::de::DeserializeOwned>(net: &Net, p: &Pointer, webseeds: &[String]) -> Result<(T, String)> {
    let b = net.fetch_doc(p, webseeds).await?;
    Ok((serde_json::from_slice(&b)?, p.d.clone()))
}

pub(crate) async fn policy_from_record(net: &Net, root: &str, name: &str) -> Option<(Policy, String)> {
    let r = net.record(root, &policy_salt(name)).await?;
    let p = r.verify().ok()?;
    let (pol, sha): (Policy, String) = load_doc(net, &p, &[]).await.ok()?;
    (pol.root == root && pol.name == name && pol.check().is_ok()).then_some((pol, sha))
}

pub(crate) fn describe_policy_change(old: &Policy, new: &Policy, w: &mut Vec<String>) {
    if old.root != new.root {
        w.push(format!("root key ROTATED {} -> {} (authorised by the pre-committed recovery key)", fpr(&old.root), fpr(&new.root)));
    }
    for m in &new.maintainers {
        if !old.maintainers.iter().any(|o| o.key == m.key) {
            w.push(format!("maintainer ADDED: {} {}{}", fpr(&m.key), m.label, m.scope.as_ref().map(|s| format!(" (may only change {s})")).unwrap_or_default()));
        }
    }
    for m in &old.maintainers {
        if !new.maintainers.iter().any(|o| o.key == m.key) {
            w.push(format!("maintainer removed: {} {}", fpr(&m.key), m.label));
        }
    }
    for u in new.unsigned_ok.iter().filter(|u| !old.unsigned_ok.contains(u)) {
        w.push(format!("{u} was newly EXEMPTED from signature checks"));
    }
    if old.git_signers != new.git_signers {
        w.push("the list of git signing keys CHANGED".into());
    }
    if old.proofs != new.proofs {
        w.push(format!("identity proof URLs CHANGED: {:?} -> {:?}", old.proofs, new.proofs));
    }
    let rank = |s: &str| match s {
        "all" => 2,
        "tags" => 1,
        _ => 0,
    };
    if rank(&new.require_signed) < rank(&old.require_signed) {
        w.push(format!("signature requirement WEAKENED: {} -> {}", old.require_signed, new.require_signed));
    }
}

/// Is `m` acceptable under `policy`? A scoped key's snapshot must chain (via `prev`) to an
/// *authenticated* predecessor: one already accepted on this machine (`trusted`) or one that
/// itself passes this check. The signer never gets to pick an unverified baseline.
pub fn manifest_ok(m: &Manifest, policy: &Policy, roots: &[String], trusted: &[String], lookup: &dyn Fn(&str) -> Option<Manifest>, depth: usize) -> Result<()> {
    m.check()?;
    ensure!(roots.contains(&m.root) && m.name == policy.name, "manifest belongs to another project");
    let who = policy.maintainer(&m.signer, m.seq)?;
    // a revoked key's old snapshots stay valid, but it can't introduce new (backdated) ones
    if policy.revoked.iter().any(|r| r.key == m.signer) {
        ensure!(trusted.contains(&sha256_hex(&m.to_blob())), "key {} was revoked; only snapshots seen before the revocation are accepted", fpr(&m.signer));
    }
    if let Some(scope) = &who.scope {
        ensure!(depth > 0, "snapshot chain too long to authenticate");
        let psha = m.prev.as_ref().ok_or_else(|| anyhow!("scoped key {} published without a predecessor", fpr(&m.signer)))?;
        let prev = lookup(psha).ok_or_else(|| anyhow!("predecessor of a scoped-key snapshot is unavailable"))?;
        ensure!(prev.seq < m.seq, "predecessor is not older");
        if !trusted.contains(psha) {
            manifest_ok(&prev, policy, roots, trusted, lookup, depth - 1).map_err(|e| anyhow!("predecessor not authentic: {e}"))?;
        }
        let mut names: Vec<&String> = m.refs.keys().chain(prev.refs.keys()).collect();
        names.sort();
        names.dedup();
        for r in names {
            if m.refs.get(r).map(|e| &e.sha) != prev.refs.get(r).map(|e| &e.sha) && !git::glob(scope, r) {
                bail!("key {} may only change {scope}, but changed {r}", fpr(&m.signer));
            }
        }
        let pa: BTreeMap<_, _> = prev.assets.iter().map(|a| ((&a.tag, &a.path), &a.blob.sha256)).collect();
        for a in &m.assets {
            if pa.get(&(&a.tag, &a.path)) != Some(&&a.blob.sha256) && !git::glob(scope, &format!("refs/tags/{}", a.tag)) {
                bail!("key {} may only change {scope}, but changed release file {}", fpr(&m.signer), a.path);
            }
        }
    }
    Ok(())
}

/// Resolve the newest valid state of a project from every source, relative to what we pinned.
pub async fn resolve(net: &Net, addr: &Address) -> Result<Resolved> {
    let pin = load_pin(addr)?;
    let (mut failures, mut warnings) = (vec![], vec![]);
    let (start, start_sha) = starting_policy(net, addr, pin.as_ref()).await?;
    // records also travel host-to-host (gossip), so an eclipsed DHT lookup alone can't hide updates
    let mut keys = vec![addr.root.clone(), start.root.clone(), start.next_root.clone()];
    keys.extend(start.maintainers.iter().map(|m| m.key.clone()));
    net.gossip(addr, &keys).await;
    let mut roots = vec![start.root.clone()];
    if let Some(p) = &start.prev_root {
        roots.insert(0, p.clone());
    }
    if !roots.contains(&addr.root) {
        roots.insert(0, addr.root.clone());
    }
    let (policy, policy_sha) = follow_policy(net, addr, start.clone(), start_sha, &mut roots, &mut failures, &mut warnings).await;
    if pin.is_some() {
        describe_policy_change(&start, &policy, &mut warnings);
    }
    let pinned_manifest: Option<Manifest> = pin.as_ref().and_then(|p| p.manifest.as_ref()).and_then(|s| get_doc(s).ok());
    let cands = snapshot_candidates(net, addr, &policy, &roots, pin.as_ref(), &mut warnings).await;
    let trusted: Vec<String> = pin.as_ref().map(|p| p.history.clone()).unwrap_or_default();
    let chosen = choose_snapshot(cands, &policy, &roots, &trusted, &mut warnings);
    if let (Some(p), Some((m, _))) = (&pin, &chosen) {
        check_continuity(p, m, pinned_manifest.as_ref(), &policy, &mut failures, &mut warnings);
    }
    let (identity, proof_results) = identify(net, &policy, &roots, pin.as_ref()).await;
    let mut pin = pin.unwrap_or_else(|| Pin { address: addr.to_string(), pinned_at: now_us(), ..Default::default() });
    pin.root = policy.root.clone();
    let (manifest, manifest_sha) = chosen.map(|(m, s)| (Some(m), Some(s))).unwrap_or((None, None));
    Ok(Resolved { addr: addr.clone(), policy, policy_sha, manifest, manifest_sha, identity, proof_results, failures, warnings, pin, roots })
}

/// The policy we start from: the pinned one, or on first use the one signed by the address' own key.
async fn starting_policy(net: &Net, addr: &Address, pin: Option<&Pin>) -> Result<(Policy, String)> {
    if let Some(p) = pin {
        return Ok((get_doc::<Policy>(&p.policy)?, p.policy.clone()));
    }
    let mut found = policy_from_record(net, &addr.root, &addr.name).await;
    if found.is_none() {
        found = mirror_policy(net, addr).await;
    }
    found.ok_or_else(|| anyhow!("could not find project {addr} (no DHT record and no mirror has it)"))
}

/// Follow policy updates and root rotations, accepting only legitimate successors. Older policies
/// are rollback attempts (warned); invalid updates by the current root are failures.
async fn follow_policy(net: &Net, addr: &Address, mut policy: Policy, mut sha: String, roots: &mut Vec<String>, failures: &mut Vec<Failure>, warnings: &mut Vec<String>) -> (Policy, String) {
    for _ in 0..8 {
        let mut advanced = false;
        for root in [policy.root.clone(), policy.next_root.clone()] {
            let Some((cand, csha)) = policy_from_record(net, &root, &addr.name).await else { continue };
            if csha == sha {
                continue;
            }
            match policy.allows_successor(&cand) {
                Ok(()) => {
                    if cand.root != policy.root {
                        roots.push(cand.root.clone());
                    }
                    (policy, sha, advanced) = (cand, csha, true);
                    break;
                }
                Err(e) if cand.root == policy.root && cand.seq < policy.seq => warnings.push(format!("a mirror/DHT offered an OLDER policy (rollback attempt?) — ignored: {e}")),
                Err(e) if cand.root == policy.root => failures.push(Failure::InvalidPolicyUpdate(e.to_string())),
                Err(_) => {}
            }
        }
        if !advanced {
            break;
        }
    }
    (policy, sha)
}

/// Every snapshot on offer: the pinned one, each maintainer's pointer, and what mirrors list (with
/// their claimed chains, so scoped-key snapshots can be authenticated). Newest first.
async fn snapshot_candidates(net: &Net, addr: &Address, policy: &Policy, roots: &[String], pin: Option<&Pin>, warnings: &mut Vec<String>) -> Vec<(Manifest, String)> {
    let mut cands: Vec<(Manifest, String)> = vec![];
    if let Some(s) = pin.and_then(|p| p.manifest.clone()) {
        if let Ok(m) = get_doc::<Manifest>(&s) {
            cands.push((m, s));
        }
    }
    for m in &policy.maintainers {
        if let Some(p) = net.record(&m.key, &pointer_salt(&addr.name)).await.and_then(|r| r.verify().ok()) {
            match load_doc::<Manifest>(net, &p, &[]).await {
                Ok(x) => cands.push(x),
                Err(e) => warnings.push(format!("snapshot from {} unavailable: {e:#}", fpr(&m.key))),
            }
        }
    }
    for base in net.cfg.mirrors.clone() {
        let Ok(idx) = net.mirror_index(&base) else { continue };
        for e in idx.projects.iter().filter(|e| roots.iter().any(|r| e.address == format!("gitseed://{r}/{}", addr.name))) {
            for d in std::iter::once(&e.manifest).chain(e.history.iter().rev().take(256)) {
                match load_doc::<Manifest>(net, &Pointer { d: d.clone(), ih: "0".repeat(40) }, &[]).await {
                    Ok(x) if d == &e.manifest => cands.push(x),
                    Ok(_) => {}
                    Err(err) if d == &e.manifest => warnings.push(format!("mirror {base} offered a snapshot that failed: {err:#}")),
                    Err(_) => {}
                }
            }
        }
    }
    cands.sort_by_key(|(m, _)| -m.seq);
    cands.dedup_by(|a, b| a.1 == b.1);
    cands
}

/// The newest candidate that is valid under the policy.
fn choose_snapshot(cands: Vec<(Manifest, String)>, policy: &Policy, roots: &[String], trusted: &[String], warnings: &mut Vec<String>) -> Option<(Manifest, String)> {
    let lookup = |s: &str| get_doc::<Manifest>(s).ok();
    for (m, sha) in cands {
        if !roots.contains(&m.root) || m.name != policy.name {
            continue; // e.g. a maintainer's own unrelated project with the same name: not ours, not suspicious
        }
        match manifest_ok(&m, policy, roots, trusted, &lookup, 32) {
            Ok(()) => return Some((m, sha)),
            Err(e) => warnings.push(format!("ignored snapshot {} signed by {}: {e}", &sha[..12], label(policy, &m.signer))),
        }
    }
    None
}

/// Compare the chosen snapshot with what this machine accepted before: rollbacks, moved tags and
/// changed release files fail; disappearing tags, added files and unusual signers are warnings.
fn check_continuity(p: &Pin, m: &Manifest, pinned: Option<&Manifest>, policy: &Policy, failures: &mut Vec<Failure>, warnings: &mut Vec<String>) {
    if m.seq < p.manifest_seq {
        failures.push(Failure::Rollback);
    }
    for (t, sha) in &p.tags {
        match m.refs.get(t) {
            Some(e) if &e.sha != sha => failures.push(Failure::TagMoved { tag: t.clone(), was: sha.clone(), now: e.sha.clone() }),
            None => warnings.push(format!("tag {t} disappeared from the newest snapshot (kept locally)")),
            _ => {}
        }
    }
    for a in &m.assets {
        let key = format!("{}/{}", a.tag, a.path);
        match p.assets.get(&key) {
            Some(old) if old != &a.blob.sha256 => failures.push(Failure::ReleaseFileChanged { file: key.clone(), was: old.clone(), now: a.blob.sha256.clone() }),
            // attestations arrive one builder at a time and are signed on their own: not suspicious
            None if !a.path.ends_with(".attest") && p.assets.keys().any(|k| k.starts_with(&format!("{}/", a.tag))) => {
                warnings.push(format!("release file {} was ADDED to {} after you first saw that release (by {})", a.path, a.tag, label(policy, &m.signer)))
            }
            _ => {}
        }
    }
    if let Some(pm) = pinned {
        if m.signer != pm.signer && !p.history.iter().filter_map(|h| get_doc::<Manifest>(h).ok()).any(|o| o.signer == m.signer) {
            warnings.push(format!("first snapshot ever signed by key {} on this machine", label(policy, &m.signer)));
        }
        if m.seq - pm.seq > 180 * 24 * 3600 * 1_000_000 {
            warnings.push("project was silent for over 6 months before this update".into());
        }
    }
}

/// Who publishes this: proven by a checked proof, pinned on this machine, or unknown.
async fn identify(net: &Net, policy: &Policy, roots: &[String], pin: Option<&Pin>) -> (Identity, Vec<(String, Result<(), String>)>) {
    let mut proof_results = vec![];
    for u in &policy.proofs {
        let mut res = check_proof(net, u, std::slice::from_ref(&policy.root)).await;
        if res.is_err() && roots.len() > 1 && check_proof(net, u, roots).await.is_ok() {
            res = Err("the page still lists the OLD (rotated) key — the author must update it".into());
        }
        proof_results.push((u.clone(), res));
    }
    let ok: Vec<String> = proof_results.iter().filter(|(_, r)| r.is_ok()).map(|(u, _)| proof_domain(u)).collect();
    let identity = if !ok.is_empty() {
        Identity::Verified(ok)
    } else if pin.is_some_and(|p| p.trusted) {
        Identity::Pinned
    } else {
        Identity::Unknown
    };
    (identity, proof_results)
}

pub(crate) async fn mirror_policy(net: &Net, addr: &Address) -> Option<(Policy, String)> {
    for base in net.cfg.mirrors.clone() {
        let Ok(idx) = net.mirror_index(&base) else { continue };
        for r in idx.records {
            let _ = store_record(&r);
        }
        if let Some(e) = idx.projects.iter().find(|e| e.address == addr.to_string()) {
            if let Ok((p, s)) = load_doc::<Policy>(net, &Pointer { d: e.policy.clone(), ih: "0".repeat(40) }, &[]).await {
                // first contact: only a policy signed by the address' own key (later rotations are followed via records)
                if p.root == addr.root && p.check().is_ok() {
                    return Some((p, s));
                }
            }
        }
    }
    None
}
