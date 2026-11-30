//! Publishing: policy, refs, segments, manifest, records.
use super::*;
use crate::prelude::*;
use crate::{git, net, trust};
use crate::git::{SigStatus};
use crate::net::{Net};
use crate::trust::{Identity, Resolved};

pub const MAX_SEGS: usize = 20;

#[derive(Default)]
pub struct PublishOpts {
    pub dry_run: bool,
    pub yes_forever: bool,
    pub allow_secrets: bool,
    pub allow_rewrite: bool,
    pub assets: Vec<PathBuf>,
    /// Tag the assets belong to.
    pub release_tag: String,
    /// For `git push`: (dst ref, new sha or None to delete). None = publish all included refs.
    pub push: Option<Vec<(String, Option<String>)>>,
    pub retract: Vec<String>,
    pub quiet: bool,
    /// Publish as a new project under my own key even though this repo is a clone of another project.
    pub fork: bool,
}

pub(crate) fn seg_of(repo: &Path, segs: &[Seg], x: &str) -> Option<usize> {
    segs.iter().position(|s| s.tips.iter().any(|t| t == x)).or_else(|| segs.iter().position(|s| s.tips.iter().any(|t| git::is_ancestor(repo, x, t))))
}

/// Segments needed to rebuild `sha`, in apply order.
// ponytail: O(prereqs × segs) `git merge-base` calls; bounded by MAX_SEGS compaction.
pub(crate) fn closure(repo: &Path, segs: &[Seg], sha: &str) -> Result<Vec<String>> {
    let mut need = BTreeSet::new();
    let mut stack = vec![sha.to_string()];
    while let Some(x) = stack.pop() {
        let i = seg_of(repo, segs, &x).ok_or_else(|| anyhow!("no segment contains {x} (missing history?)"))?;
        if need.insert(i) {
            stack.extend(segs[i].prereqs.iter().cloned());
        }
    }
    Ok(need.into_iter().map(|i| segs[i].blob.sha256.clone()).collect())
}

pub(crate) fn store_file(src: &Path) -> Result<Blob> {
    let b = net::blob_meta(src)?;
    if !has_blob(&b.sha256) {
        std::fs::copy(src, blob_path(&b.sha256))?;
    }
    Ok(b)
}

pub(crate) fn store_doc<T: Signed>(d: &T) -> Result<Pointer> {
    let bytes = d.to_blob();
    let sha = put_blob(&bytes)?;
    let (ih, _) = net::torrent_for(&blob_path(&sha), &sha)?;
    Ok(Pointer { d: sha, ih })
}

pub(crate) fn next_key_path(key: &str) -> PathBuf {
    home().join("keys").join(format!("{key}.next.key"))
}

pub struct Published {
    pub addr: Address,
    pub manifest_sha: String,
    pub blobs: Vec<String>,
}

/// Progress lines for the publisher (silenced by `quiet`).
type Say<'a> = &'a dyn Fn(String);

pub async fn publish(net: &Net, repo: &Path, cfg: &RepoConfig, o: &PublishOpts) -> Result<Option<Published>> {
    let key = load_key(&cfg.key)?;
    let me = pk_hex(&key);
    let addr = target_address(repo, cfg, &me, o.fork)?;
    let say_fn = |s: String| {
        if !o.quiet {
            eprintln!("{s}")
        }
    };
    let say: Say = &say_fn;

    let existing = current_state(net, &addr, &me).await?;
    let first = existing.is_none();
    let (policy, policy_changed) = plan_policy(existing.as_ref(), cfg, &key, say)?;
    let policy_ptr = if policy_changed && !o.dry_run { Some(store_doc(&policy)?) } else { None };
    let my_entry = policy.maintainer(&me, now_us()).map_err(|e| anyhow!("you cannot publish to {addr}: {e}"))?;
    let prev: Option<Manifest> = existing.as_ref().and_then(|r| r.manifest.clone());
    let (refs, changed) = plan_refs(repo, cfg, o, prev.as_ref(), &my_entry, say)?;
    refuse_unsigned(repo, &policy, &refs, &changed)?;
    let prev_tips: Vec<String> = prev.as_ref().map(|p| p.segs.iter().flat_map(|s| s.tips.clone()).collect()).unwrap_or_default();
    scan_secrets(repo, &refs, &changed, &prev_tips, o.allow_secrets, say)?;
    let (segs, mut new_blobs) = build_segments(repo, &refs, &changed, prev.as_ref(), &prev_tips, o.dry_run, say)?;
    if o.dry_run {
        say("dry run: nothing published".into());
        return Ok(None);
    }
    if first && !o.yes_forever {
        say(format!("\nThis publishes {addr} PUBLICLY AND PERMANENTLY.\nAnyone may mirror it; nothing can be unpublished."));
        ensure!(confirm("Type 'yes' to publish forever:"), "aborted (pass --yes-forever to confirm non-interactively)");
    }
    let policy_sha = policy_ptr.as_ref().map(|p| p.d.clone()).or_else(|| existing.as_ref().map(|r| r.policy_sha.clone())).ok_or_else(|| anyhow!("no policy"))?;
    let prev_sha = existing.as_ref().and_then(|r| r.manifest_sha.clone());
    let (m, asset_blobs) = build_manifest(repo, cfg, o, &key, &policy, policy_sha, prev_sha, prev.as_ref(), &refs, segs)?;
    new_blobs.extend(asset_blobs);
    let mp = store_doc(&m)?;
    publish_records(net, &key, &cfg.name, policy_ptr.as_ref(), &mp, say).await?;
    pin_own(&addr, &policy, &m, &mp)?;
    let mut blobs = vec![m.policy.clone(), mp.d.clone()];
    blobs.extend(new_blobs);
    say(format!("published {addr}\n  snapshot {}  seq {}  segments {}  refs {}", &mp.d[..16], m.seq, m.segs.len(), m.refs.len()));
    record_address(repo, cfg, &addr, o.fork, say)?;
    Ok(Some(Published { addr, manifest_sha: mp.d, blobs }))
}

/// Where this checkout publishes. A clone of someone else's project publishes to THAT project (as a
/// maintainer), never silently to a new one; `--fork` publishes a copy under your own key.
fn target_address(repo: &Path, cfg: &RepoConfig, me: &str, fork: bool) -> Result<Address> {
    let cloned_from = git::git(repo, &["config", "gitseed.address"]).ok().and_then(|s| Address::parse(s.trim()).ok());
    Ok(match (&cfg.address, cloned_from) {
        _ if fork => Address { root: me.into(), name: cfg.name.clone() },
        (Some(a), _) => Address::parse(a)?,
        (None, Some(c)) if c.root != me => c,
        _ => Address { root: me.into(), name: cfg.name.clone() },
    })
}

/// The project as published so far (ours, or as a co-maintainer). None on a first publish.
async fn current_state(net: &Net, addr: &Address, me: &str) -> Result<Option<Resolved>> {
    let existing = match load_pin(addr)? {
        Some(_) => Some(trust::resolve(net, addr).await?),
        None if addr.root != me => Some(trust::resolve(net, addr).await?),
        None => trust::resolve(net, addr).await.ok(),
    };
    if let Some(r) = &existing {
        ensure!(r.failures.is_empty(), "project state has problems, refusing to publish:\n  {}", r.failure_text("\n  "));
    }
    Ok(existing)
}

/// The policy to publish under: the current one, or (when we hold the root key) one updated from
/// `.gitseed`, signed. Returns it and whether it changed.
fn plan_policy(existing: Option<&Resolved>, cfg: &RepoConfig, key: &ed25519_dalek::SigningKey, say: Say) -> Result<(Policy, bool)> {
    let me = pk_hex(key);
    let first = existing.is_none();
    let policy = match existing {
        Some(r) => r.policy.clone(),
        None => {
            let next_pk = std::fs::read_to_string(home().join("keys").join(format!("{}.next.pub", cfg.key)))
                .map(|s| s.trim().to_string())
                .or_else(|_| load_key_file(&next_key_path(&cfg.key)).map(|k| pk_hex(&k)))
                .map_err(|e| anyhow!("{e:#}\nhint: `gitseed keygen` creates a recovery key"))?;
            parse_pk(&next_pk)?;
            Policy {
                v: 1,
                name: cfg.name.clone(),
                root: me.clone(),
                seq: 0,
                next_root: next_pk,
                prev_root: None,
                maintainers: vec![],
                revoked: vec![],
                require_signed: String::new(),
                git_signers: vec![],
                unsigned_ok: vec![],
                proofs: vec![],
                release_threshold: 0,
                sig: String::new(),
            }
        }
    };
    if policy.root != me {
        return Ok((policy, false)); // a co-maintainer publishes under the root holder's policy
    }
    let mut want = policy.clone();
    let mut ms = vec![Maintainer { key: me.clone(), label: "root".into(), scope: None, expires: None }];
    ms.extend(cfg.maintainers.iter().filter(|m| m.key != me).cloned());
    for m in &ms {
        ensure!(!policy.revoked.iter().any(|r| r.key == m.key), "key {} was revoked earlier and can never be re-added — the maintainer must create a new key (`gitseed keygen`)", fpr(&m.key));
    }
    for old in &policy.maintainers {
        if !ms.iter().any(|m| m.key == old.key) && !want.revoked.iter().any(|r| r.key == old.key) {
            want.revoked.push(Revoked { key: old.key.clone(), after: now_us() });
        }
    }
    want.maintainers = ms;
    want.require_signed = cfg.require_signed.clone();
    want.git_signers = cfg.git_signers.clone();
    want.unsigned_ok = cfg.unsigned_ok.clone();
    want.proofs = cfg.proofs.clone();
    want.release_threshold = cfg.release_threshold;
    let unsigned = |p: &Policy| Policy { seq: 0, sig: String::new(), ..p.clone() };
    if unsigned(&want) == unsigned(&policy) {
        return Ok((policy, false));
    }
    want.seq = now_us();
    want.sign(key);
    want.check()?;
    if !first {
        policy.allows_successor(&want)?;
    }
    say(format!("policy {} (maintainers: {}, require_signed: {})", if first { "created" } else { "updated" }, want.maintainers.len(), want.require_signed));
    Ok((want, true))
}

/// The refs of the new snapshot, and which of them changed. Refuses moved tags, unforced rewrites,
/// silently dropped refs, and changes outside a scoped key's scope.
fn plan_refs(repo: &Path, cfg: &RepoConfig, o: &PublishOpts, prev: Option<&Manifest>, my_entry: &Maintainer, say: Say) -> Result<(BTreeMap<String, String>, Vec<String>)> {
    let prev_refs: BTreeMap<String, String> = prev.map(|p| p.refs.iter().map(|(k, v)| (k.clone(), v.sha.clone())).collect()).unwrap_or_default();
    let mut refs: BTreeMap<String, String> = match &o.push {
        None => git::list_refs(repo, &cfg.include)?,
        Some(updates) => {
            let mut m = prev_refs.clone();
            for (dst, sha) in updates {
                ensure!(ref_ok(dst), "cannot publish {dst} (only refs/heads/* and refs/tags/*)");
                match sha {
                    Some(s) => m.insert(dst.clone(), s.clone()),
                    None => m.remove(dst),
                };
            }
            m
        }
    };
    ensure!(!refs.is_empty(), "nothing to publish (no refs match include = {:?})", cfg.include);
    refs.retain(|r, _| ref_ok(r));
    for (r, old) in &prev_refs {
        if r.starts_with("refs/tags/") && refs.get(r).is_some_and(|n| n != old) {
            bail!("tag {r} already published at {} — tags are immutable; create a new tag instead", &old[..10]);
        }
        if r.starts_with("refs/heads/") && refs.get(r).is_some_and(|n| git::has_object(repo, old) && !git::is_ancestor(repo, old, n)) {
            ensure!(o.allow_rewrite, "{r} rewrites published history. The old version stays public forever anyway; pass --force to publish the rewrite");
        }
    }
    let changed: Vec<String> = refs.iter().filter(|(r, s)| prev_refs.get(*r) != Some(s)).map(|(r, _)| r.clone()).collect();
    let dropped: Vec<&String> = prev_refs.keys().filter(|r| !refs.contains_key(*r)).collect();
    if o.push.is_none() && !dropped.is_empty() && !o.allow_rewrite {
        bail!(
            "this would REMOVE published refs from the newest snapshot: {}\n(this checkout is missing them, or `include` changed). Fetch them first, or pass --force to remove them (their history stays public).",
            dropped.iter().map(|r| short_ref(r)).collect::<Vec<_>>().join(", ")
        );
    }
    if let Some(scope) = &my_entry.scope {
        if let Some(bad) = changed.iter().chain(dropped.iter().copied()).find(|r| !git::glob(scope, r)) {
            bail!("your key may only change {scope}, but this would change {bad}. Publish only matching refs (e.g. `gitseed release <tag>`).");
        }
    }
    if o.push.is_none() && !o.quiet {
        let all = git::git(repo, &["for-each-ref", "--format=%(refname)"])?;
        let excluded: Vec<&str> = all.lines().filter(|r| !refs.contains_key(*r)).collect();
        say(format!("publishing {} refs: {}", refs.len(), refs.keys().map(|r| short_ref(r)).collect::<Vec<_>>().join(", ")));
        if !excluded.is_empty() {
            say(format!("NOT publishing {} refs: {}", excluded.len(), excluded.iter().take(12).cloned().collect::<Vec<_>>().join(", ")));
        }
    }
    Ok((refs, changed))
}

/// Refuse what every client would reject anyway: refs the policy requires to be signed, unsigned.
fn refuse_unsigned(repo: &Path, policy: &Policy, refs: &BTreeMap<String, String>, changed: &[String]) -> Result<()> {
    for r in changed.iter().filter(|r| policy.requires_sig(r)) {
        match git::verify_sig(repo, &refs[r], r.starts_with("refs/tags/"), &policy.git_signers) {
            SigStatus::Good(_) => {}
            SigStatus::Unsigned => bail!("{} is unsigned but the project requires signatures — sign it (git tag -s / git commit -S) or list it in unsigned_ok", short_ref(r)),
            SigStatus::Bad(e) => bail!("{}: signature does not match git_signers in .gitseed: {e}", short_ref(r)),
        }
    }
    Ok(())
}

/// Look for keys and tokens in the history about to become public forever.
fn scan_secrets(repo: &Path, refs: &BTreeMap<String, String>, changed: &[String], prev_tips: &[String], allow: bool, say: Say) -> Result<()> {
    if changed.is_empty() {
        return Ok(());
    }
    let hits = secret_scan(repo, &changed.iter().map(|r| refs[r].clone()).collect::<Vec<_>>(), prev_tips)?;
    if hits.is_empty() {
        say("secret scan: clean".into());
        return Ok(());
    }
    let msg = format!("possible secrets in what you are about to publish FOREVER:\n  {}", hits.join("\n  "));
    ensure!(allow, "{msg}\nRemove them from history (and rotate them!), or pass --allow-secrets if these are false positives.");
    say(format!("warning: {msg}"));
    Ok(())
}

/// New git bundle segments for the changed refs (or a compacted base every MAX_SEGS snapshots).
/// One segment for the default branch + tags, then one per other branch: a hoster who seeds only
/// `main` never stores feature-branch history. Returns all segments and the new blobs.
fn build_segments(repo: &Path, refs: &BTreeMap<String, String>, changed: &[String], prev: Option<&Manifest>, prev_tips: &[String], dry_run: bool, say: Say) -> Result<(Vec<Seg>, Vec<String>)> {
    let mut segs: Vec<Seg> = prev.map(|p| p.segs.clone()).unwrap_or_default();
    let compact = segs.len() >= MAX_SEGS;
    let mut new_blobs = vec![];
    if changed.is_empty() && !compact {
        return Ok((segs, new_blobs));
    }
    if compact {
        segs.clear();
    }
    let names: Vec<String> = if compact { refs.keys().cloned().collect() } else { changed.to_vec() };
    let default = default_branch(|r| refs.contains_key(r)).unwrap_or("");
    let mut groups: Vec<Vec<String>> = vec![names.iter().filter(|r| *r == default || r.starts_with("refs/tags/")).cloned().collect()];
    groups.extend(names.iter().filter(|r| *r != default && r.starts_with("refs/heads/")).map(|r| vec![r.clone()]));
    let mut exclude = if compact { vec![] } else { prev_tips.to_vec() };
    let tmpns = format!("refs/gitseed-tmp/{}", std::process::id());
    for (gi, group) in groups.into_iter().filter(|g| !g.is_empty()).enumerate() {
        let tmp = home().join("tmp").join(format!("seg-{}-{gi}.bundle", std::process::id()));
        // bundle by sha via temporary refs so `git push` (where refs aren't local names) works too
        let mut upd = String::new();
        let mut tmprefs = vec![];
        for (i, r) in group.iter().enumerate() {
            let t = format!("{tmpns}/{gi}-{i}");
            upd.push_str(&format!("update {t} {}\n", refs[r]));
            tmprefs.push(t);
        }
        run_update_ref(repo, &upd)?;
        // only exclude tips that are ancestors of this group: then everything omitted is behind a declared
        // prerequisite, and `closure` finds the segments it lives in (unrelated tips would hide shared objects)
        let excl: Vec<String> = exclude.iter().filter(|t| git::has_object(repo, t) && group.iter().any(|r| git::is_ancestor(repo, t, &refs[r]))).cloned().collect();
        let res = git::create_bundle(repo, &tmp, &tmprefs, &excl);
        let _ = run_update_ref(repo, &tmprefs.iter().map(|t| format!("delete {t}\n")).collect::<String>());
        if let Some(info) = res? {
            let size = std::fs::metadata(&tmp)?.len();
            let what = if group.len() == 1 && group[0].starts_with("refs/heads/") { short_ref(&group[0]).to_string() } else { "default branch + tags".into() };
            say(format!("new segment: {} for {what} ({}){}", human(size), if compact { "compacted base" } else { "incremental" }, if dry_run { " [dry run]" } else { "" }));
            exclude.extend(info.tips.iter().cloned());
            if !dry_run {
                let b = store_file(&tmp)?;
                new_blobs.push(b.sha256.clone());
                segs.push(Seg { blob: b, prereqs: info.prereqs, tips: info.tips });
            }
        }
        let _ = std::fs::remove_file(&tmp);
    }
    Ok((segs, new_blobs))
}

/// The signed manifest: every ref with the segments it needs, release files, and project metadata.
/// Returns it and the blobs of newly added release files.
#[allow(clippy::too_many_arguments)]
fn build_manifest(repo: &Path, cfg: &RepoConfig, o: &PublishOpts, key: &ed25519_dalek::SigningKey, policy: &Policy, policy_sha: String, prev_sha: Option<String>, prev: Option<&Manifest>, refs: &BTreeMap<String, String>, segs: Vec<Seg>) -> Result<(Manifest, Vec<String>)> {
    let mut entries = BTreeMap::new();
    for (r, sha) in refs {
        let reuse = prev.and_then(|p| p.refs.get(r)).filter(|e| &e.sha == sha && e.segs.iter().all(|s| segs.iter().any(|x| &x.blob.sha256 == s)));
        let segs_needed = match reuse {
            Some(e) => e.segs.clone(),
            None => closure(repo, &segs, sha)?,
        };
        entries.insert(r.clone(), RefEntry { sha: sha.clone(), segs: segs_needed });
    }
    let mut new_blobs = vec![];
    let mut assets: Vec<Asset> = prev.map(|p| p.assets.clone()).unwrap_or_default();
    for a in &o.assets {
        let name = a.file_name().and_then(|n| n.to_str()).ok_or_else(|| anyhow!("bad asset path"))?.to_string();
        let b = store_file(a)?;
        new_blobs.push(b.sha256.clone());
        ensure!(!assets.iter().any(|x| x.path == name && x.tag == o.release_tag && x.blob.sha256 != b.sha256), "{name} was already published for {} with different contents — release files are immutable; use a new tag", o.release_tag);
        assets.retain(|x| !(x.path == name && x.tag == o.release_tag));
        assets.push(Asset { path: name, tag: o.release_tag.clone(), blob: b });
    }
    let default = default_branch(|r| refs.contains_key(r)).map(String::from).or_else(|| refs.keys().find(|r| r.starts_with("refs/heads/")).cloned());
    // the collaboration branch (issues, patches) is an orphan: its root must not change the project id
    let all_shas: Vec<String> = refs.iter().filter(|(r, _)| !r.starts_with("refs/heads/gitseed/")).map(|(_, s)| s.clone()).collect();
    let mut m = Manifest {
        v: 1,
        root: policy.root.clone(),
        name: cfg.name.clone(),
        policy: policy_sha,
        signer: pk_hex(key),
        seq: now_us(),
        prev: prev_sha,
        refs: entries,
        segs,
        assets,
        root_commits: git::root_commits(repo, &all_shas).unwrap_or_default(),
        retract: o.retract.clone(),
        description: cfg.description.clone(),
        license: cfg.license.clone(),
        topics: cfg.topics.clone(),
        readme: default.map(|d| git::readme_excerpt(repo, &refs[&d])).unwrap_or_default(),
        webseeds: cfg.webseeds.clone(),
        sig: String::new(),
    };
    m.sign(key);
    m.check()?;
    Ok((m, new_blobs))
}

/// Records: stored locally first (mirrors and republishers read these), then put on the DHT.
async fn publish_records(net: &Net, key: &ed25519_dalek::SigningKey, name: &str, policy: Option<&Pointer>, manifest: &Pointer, say: Say<'_>) -> Result<()> {
    let mut recs = vec![];
    if let Some(p) = policy {
        recs.push(Record::new(key, &policy_salt(name), p));
    }
    recs.push(Record::new(key, &pointer_salt(name), manifest));
    for r in &recs {
        store_record(r)?;
    }
    if net.cfg.dht_on() {
        for r in &recs {
            if let Err(e) = net.dht_put(r).await {
                say(format!("warning: {e:#} — mirrors and `gitseed seed` will republish it"));
            }
        }
    }
    Ok(())
}

/// Pin our own project as trusted, and seed it.
fn pin_own(addr: &Address, policy: &Policy, m: &Manifest, mp: &Pointer) -> Result<()> {
    let mut res = Resolved {
        addr: addr.clone(),
        policy: policy.clone(),
        policy_sha: m.policy.clone(),
        manifest: Some(m.clone()),
        manifest_sha: Some(mp.d.clone()),
        identity: Identity::Pinned,
        proof_results: vec![],
        failures: vec![],
        warnings: vec![],
        pin: load_pin(addr)?.unwrap_or_else(|| Pin { address: addr.to_string(), root: policy.root.clone(), pinned_at: now_us(), ..Default::default() }),
        roots: vec![policy.root.clone()],
    };
    res.accept(true)?;
    crate::seed::ensure_followed(addr)
}

/// Remember where this checkout publishes: git config for a fork, `.gitseed` after a first publish.
fn record_address(repo: &Path, cfg: &RepoConfig, addr: &Address, fork: bool, say: Say) -> Result<()> {
    if fork {
        let _ = git::git(repo, &["config", "gitseed.address", &addr.to_string()]);
        say(format!("this checkout now publishes to your fork {addr}"));
    }
    let cfg_file = repo.join(".gitseed");
    if cfg.address.is_none() && cfg_file.exists() && !fork {
        let mut c = cfg.clone();
        c.address = Some(addr.to_string());
        std::fs::write(&cfg_file, toml::to_string_pretty(&c)?)?;
        say("wrote `address` into .gitseed — commit it, so co-maintainers and a future you (e.g. `gitseed rotate` on a new machine) find the project".into());
    }
    Ok(())
}

pub(crate) fn run_update_ref(repo: &Path, cmds: &str) -> Result<()> {
    use std::io::Write;
    let mut c = std::process::Command::new("git").arg("-C").arg(repo).args(["update-ref", "--stdin"]).stdin(std::process::Stdio::piped()).spawn()?;
    c.stdin.take().unwrap().write_all(cmds.as_bytes())?;
    ensure!(c.wait()?.success(), "git update-ref failed");
    Ok(())
}
