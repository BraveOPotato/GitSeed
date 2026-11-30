//! Publishing commands' follow-ups: announcing, waiting for seeders, rotating the root key.
use super::*;
use crate::prelude::*;
use crate::{git, index, net, ops, release, trust};
use net::Net;

pub(crate) async fn after_publish(net: &Net, p: &ops::Published, wait: usize) -> Result<()> {
    if !net.cfg.announce.is_empty() {
        for (u, r) in index::announce(net, &p.addr, &net.cfg.announce) {
            match r {
                Ok(_) => eprintln!("announced to {u}"),
                Err(e) => eprintln!("warning: announce to {u} failed: {e:#}"),
            }
        }
    }
    println!("\n  {}\n", p.addr);
    println!("Share that address. Anyone can now run:  gitseed clone {}", p.addr);
    if wait == 0 {
        println!("Keep `gitseed seed` running (or ask a friend/seedbox to `gitseed seed add` it) so others can download it.");
        return Ok(());
    }
    let s = net.swarm().await?;
    for b in &p.blobs {
        net.seed(b).await?;
    }
    eprintln!("seeding; waiting until {wait} peer(s) downloaded the new data (Ctrl-C to stop)…");
    let total: u64 = p.blobs.iter().filter_map(|b| std::fs::metadata(blob_path(b)).ok()).map(|m| m.len()).sum();
    loop {
        let up: u64 = s.with_torrents(|it| it.map(|(_, h)| h.stats().uploaded_bytes).sum());
        if up >= total * wait as u64 {
            println!("✔ at least {wait} other cop{} exist", if wait == 1 { "y" } else { "ies" });
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
}

pub(crate) async fn rotate(key: &str, recovery: Option<PathBuf>, address: Option<String>) -> Result<()> {
    let repo = ops::repo_root(&std::env::current_dir()?)?;
    let mut cfg = ops::load_repo_config(&repo)?;
    let next_p = recovery.clone().unwrap_or_else(|| home().join("keys").join(format!("{key}.next.key")));
    let next = load_key_file(&next_p).map_err(|e| anyhow!("{e:#}\nPass your offline recovery key with --recovery-key <file>."))?;
    let addr = match address {
        Some(a) => Address::parse(&a)?,
        None => ops::addr_or_cwd(None).map_err(|e| anyhow!("{e:#}\nPass the project's address with --address gitseed://…"))?,
    };
    let net = net()?;
    let r = trust::resolve(&net, &addr).await?;
    ensure!(r.policy.next_root == pk_hex(&next), "this recovery key is not the one this project pre-committed to");
    let old_root = r.policy.root.clone();
    let newer_next = new_key();
    let mut p = r.policy.clone();
    p.root = pk_hex(&next);
    p.next_root = pk_hex(&newer_next);
    p.prev_root = Some(old_root.clone());
    p.seq = now_us();
    p.maintainers.retain(|m| m.key != old_root);
    p.maintainers.insert(0, Maintainer { key: pk_hex(&next), label: "root".into(), scope: None, expires: None });
    p.revoked.retain(|x| x.key != old_root);
    p.revoked.push(Revoked { key: old_root.clone(), after: now_us() });
    p.sign(&next);
    r.policy.allows_successor(&p)?;
    let sha = put_blob(&p.to_blob())?;
    let (ih, _) = net::torrent_for(&blob_path(&sha), &sha)?;
    let rec = Record::new(&next, &policy_salt(&addr.name), &Pointer { d: sha, ih });
    store_record(&rec)?;
    if let Err(e) = net.dht_put(&rec).await {
        eprintln!("warning: {e:#} (mirrors / `gitseed seed` will republish)");
    }
    // delete the old key, promote the recovery key, create a fresh recovery key
    let kp = key_path(key);
    if kp.exists() {
        std::fs::remove_file(&kp)?;
    }
    write_key(&kp, &next)?;
    if recovery.is_none() {
        std::fs::remove_file(&next_p)?;
    }
    let new_rec = match &recovery {
        Some(r) => r.with_file_name(format!("{}.new", r.file_name().unwrap().to_string_lossy())),
        None => home().join("keys").join(format!("{key}.next.key")),
    };
    write_key(&new_rec, &newer_next)?;
    std::fs::write(home().join("keys").join(format!("{key}.next.pub")), pk_hex(&newer_next))?;
    cfg.address = Some(addr.to_string());
    cfg.maintainers.retain(|m| m.key != old_root);
    std::fs::write(repo.join(".gitseed"), toml::to_string_pretty(&cfg)?)?;
    // re-sign the newest snapshot with the new key: snapshots by the revoked key are only accepted by clients that saw them before
    let mut r2 = trust::resolve(&net, &addr).await?;
    if let Some(m) = r2.manifest.clone() {
        let mut nm = m.clone();
        nm.root = p.root.clone();
        nm.signer = pk_hex(&next);
        nm.seq = now_us();
        nm.prev = r2.manifest_sha.clone();
        nm.policy = r2.policy_sha.clone();
        nm.sign(&next);
        let bytes = nm.to_blob();
        let msha = put_blob(&bytes)?;
        let (mih, _) = net::torrent_for(&blob_path(&msha), &msha)?;
        let rec = Record::new(&next, &pointer_salt(&addr.name), &Pointer { d: msha.clone(), ih: mih });
        store_record(&rec)?;
        if net.cfg.dht_on() {
            let _ = net.dht_put(&rec).await;
        }
        r2.manifest = Some(nm);
        r2.manifest_sha = Some(msha);
        r2.accept(true)?;
    }
    println!("rotated {}: root {} -> {} (old key revoked; newest snapshot re-signed).", addr, fpr(&old_root), fpr(&pk_hex(&next)));
    println!("Update https://<your-domain>/.well-known/gitseed to:  gitseed key: {}", pk_hex(&next));
    println!("Your address is unchanged; clients follow the rotation automatically.");
    println!("A NEW recovery key is at {} — move it offline and destroy the old recovery key file.", new_rec.display());
    Ok(())
}

pub(crate) fn remember_self_update(addr: &str) -> Result<()> {
    let p = home().join("config.toml");
    with_lock(&p, || {
        let mut t: toml::Table = std::fs::read_to_string(&p).ok().and_then(|s| s.parse().ok()).unwrap_or_default();
        t.insert("self_update".into(), toml::Value::String(addr.into()));
        write_atomic(&p, toml::to_string_pretty(&t)?.as_bytes())
    })
}

/// Developer commands: keys, publishing, releases, maintainers, the binary's own releases.
pub(crate) async fn run_publish(cmd: Cmd) -> Result<()> {
    match cmd {
        Cmd::Keygen { name, recovery_out } => {
            let k = new_key();
            let n = new_key();
            write_key(&key_path(&name), &k)?;
            std::fs::write(home().join("keys").join(format!("{name}.next.pub")), pk_hex(&n))?;
            let rec = recovery_out.unwrap_or_else(|| home().join("keys").join(format!("{name}.next.key")));
            write_key(&rec, &n)?;
            println!("publishing key  {}  (fingerprint {})", pk_hex(&k), fpr(&pk_hex(&k)));
            println!("recovery key    {}", rec.display());
            if rec.starts_with(home()) {
                println!("\nIMPORTANT: move the recovery key to offline storage (USB stick, paper) and delete it from this machine.");
                println!("A thief who gets both keys can take your projects; with only the publishing key they cannot.");
            }
            println!("If this machine is lost or stolen, run `gitseed rotate --recovery-key <file>` from a new machine.");
        }
        Cmd::Whoami { name } => {
            let k = load_key(&name)?;
            println!("key          {}\nfingerprint  {}\nhome         {}", pk_hex(&k), fpr(&pk_hex(&k)), home().display());
            let next = home().join("keys").join(format!("{name}.next.key"));
            println!("recovery key {}", if next.exists() { "ON THIS MACHINE — move it offline" } else { "not on this machine (good)" });
            println!("\nTo prove this key is yours, serve this line at https://<your-domain>/.well-known/gitseed :\n  gitseed key: {}", pk_hex(&k));
        }
        Cmd::Init { name, address, include, proof, require_signed, git_signer, description, license } => {
            let repo = ops::repo_root(&std::env::current_dir()?)?;
            let p = repo.join(".gitseed");
            let joined = address.as_deref().map(Address::parse).transpose()?;
            if p.exists() {
                // the project's shared .gitseed is already here: joining just means "publish to that address"
                let a = joined.ok_or_else(|| anyhow!(".gitseed already exists — edit it directly (or `gitseed init --address <addr>` to join that project)"))?;
                git::git(&repo, &["config", "gitseed.address", &a.to_string()])?;
                let me = load_key("default").map(|k| pk_hex(&k)).unwrap_or_default();
                println!("this checkout now publishes to {a}\nask the root key holder to run: gitseed maintainer add {me} --label <you>");
                return Ok(());
            }
            let name = name.or_else(|| joined.as_ref().map(|a| a.name.clone())).unwrap_or_else(|| repo.file_name().unwrap().to_string_lossy().to_string());
            valid_name(&name)?;
            let mut c = ops::RepoConfig { name, address: joined.map(|a| a.to_string()), description, license, require_signed, proofs: proof, ..Default::default() };
            if !include.is_empty() {
                c.include = include;
            }
            for g in git_signer {
                let (who, path) = g.split_once('=').ok_or_else(|| anyhow!("--git-signer must be principal=path/to/key.pub"))?;
                let path = path.replacen('~', &std::env::var("HOME").unwrap_or_default(), 1);
                let pk = std::fs::read_to_string(&path).with_context(|| format!("reading {path}"))?;
                let mut parts = pk.split_whitespace();
                c.git_signers.push(format!("{who} {} {}", parts.next().unwrap_or(""), parts.next().unwrap_or("")));
            }
            if c.require_signed != "none" {
                for (r, sha) in git::list_refs(&repo, &c.include)? {
                    if (c.require_signed == "all" || r.starts_with("refs/tags/")) && !matches!(git::verify_sig(&repo, &sha, r.starts_with("refs/tags/"), &c.git_signers), git::SigStatus::Good(_)) {
                        c.unsigned_ok.push(r);
                    }
                }
                if !c.unsigned_ok.is_empty() {
                    println!("{} existing unsigned refs were added to unsigned_ok (shown to users as legacy): {}", c.unsigned_ok.len(), c.unsigned_ok.iter().map(|r| short_ref(r)).collect::<Vec<_>>().join(", "));
                }
            }
            std::fs::write(&p, toml::to_string_pretty(&c)?)?;
            let me = load_key(&c.key).map(|k| pk_hex(&k)).unwrap_or_else(|_| "<run gitseed keygen>".into());
            match &c.address {
                Some(a) => println!("wrote {}\njoining {a} — ask the root key holder to run: gitseed maintainer add {me} --label <you>", p.display()),
                None => println!("wrote {}\naddress will be gitseed://{me}/{}", p.display(), c.name),
            }
            println!("commit .gitseed so it stays with the repository (it holds no secrets).");
            if c.proofs.is_empty() {
                println!("tip: prove it's you — serve `gitseed key: {me}` at https://<your-domain>/.well-known/gitseed and add that URL to `proofs`.");
            } else {
                println!("make sure each proof URL serves the line:  gitseed key: {me}");
            }
        }
        Cmd::Publish { dry_run, yes_forever, allow_secrets, force, wait_seeders, fork } => {
            let repo = ops::repo_root(&std::env::current_dir()?)?;
            let cfg = ops::load_repo_config(&repo)?;
            let net = net()?;
            let o = ops::PublishOpts { dry_run, yes_forever, allow_secrets, allow_rewrite: force, fork, ..Default::default() };
            if let Some(p) = ops::publish(&net, &repo, &cfg, &o).await? {
                after_publish(&net, &p, wait_seeders).await?;
            }
        }
        Cmd::Release { tag, files, yes_forever } => {
            let repo = ops::repo_root(&std::env::current_dir()?)?;
            let cfg = ops::load_repo_config(&repo)?;
            let t = format!("refs/tags/{tag}");
            if !git::ok(&repo, &["rev-parse", "--verify", "-q", &t]) {
                // create the signed tag ourselves, listing every release file's hash, so the tag signer vouches for them
                let mut msg = format!("{tag}\n\nRelease files (checked by `gitseed verify-file`):\n");
                for f in &files {
                    msg.push_str(&format!("sha256 {}  {}\n", sha256_file(f)?, f.file_name().unwrap_or_default().to_string_lossy()));
                }
                if !git::ok(&repo, &["tag", "-s", &tag, "-m", &msg]) {
                    ensure!(cfg.require_signed == "none", "could not create a signed tag (configure git: gpg.format=ssh and user.signingkey)");
                    git::git(&repo, &["tag", "-a", &tag, "-m", &msg])?;
                    eprintln!("warning: created an UNSIGNED tag {tag} (git signing is not configured)");
                }
                eprintln!("created tag {tag} listing {} release file(s)", files.len());
            } else {
                let body = git::git(&repo, &["cat-file", "tag", &t]).unwrap_or_default();
                let listed = trust::listed_files(&body);
                for f in &files {
                    if !listed.contains(&sha256_file(f)?) {
                        eprintln!("warning: tag {tag} already exists and does not list {} — users will see it as \"not in the tag signature\".\n  Tip: let `gitseed release {tag} FILES` create the tag (delete your unpublished local tag first).", f.display());
                    }
                }
            }
            let sig = git::verify_sig(&repo, &t, true, &cfg.git_signers);
            match &sig {
                git::SigStatus::Good(w) => eprintln!("tag {tag} signed by {w}"),
                git::SigStatus::Unsigned if cfg.require_signed != "none" => bail!("tag {tag} is unsigned but the project requires signatures (git tag -s)"),
                git::SigStatus::Unsigned => eprintln!("warning: tag {tag} is unsigned — users will see UNSIGNED. Use `git tag -s`."),
                git::SigStatus::Bad(e) => bail!("tag signature does not verify against git_signers: {e}"),
            }
            let net = net()?;
            let mut push = vec![];
            for (r, s) in git::list_refs(&repo, &cfg.include)? {
                push.push((r, Some(s)));
            }
            let o = ops::PublishOpts { yes_forever, assets: files, release_tag: tag.clone(), push: Some(push), ..Default::default() };
            if let Some(p) = ops::publish(&net, &repo, &cfg, &o).await? {
                after_publish(&net, &p, 0).await?;
            }
        }
        Cmd::Retract { snapshot } => {
            let repo = ops::repo_root(&std::env::current_dir()?)?;
            let cfg = ops::load_repo_config(&repo)?;
            let net = net()?;
            let o = ops::PublishOpts { retract: vec![snapshot], push: Some(vec![]), ..Default::default() };
            ops::publish(&net, &repo, &cfg, &o).await?;
            println!("retraction published. Well-behaved mirrors stop listing that snapshot.");
            println!("BUT: if the secret is still reachable from a published branch, every new clone still gets it. To stop that:");
            println!("  1. rotate the secret (assume it is already copied — published data cannot be recalled)");
            println!("  2. remove it from history (e.g. git filter-repo / git rebase) and run `gitseed publish --force`");
        }
        Cmd::Maintainer { op } => {
            let repo = ops::repo_root(&std::env::current_dir()?)?;
            let mut cfg = ops::load_repo_config(&repo)?;
            match op {
                MaintOp::Add { key, label, scope, expires_days } => {
                    parse_pk(&key)?;
                    cfg.maintainers.retain(|m| m.key != key);
                    cfg.maintainers.push(Maintainer { key, label, scope, expires: expires_days.map(|d| now_us() + d * 86_400_000_000) });
                }
                MaintOp::Remove { key } => {
                    let n = cfg.maintainers.len();
                    cfg.maintainers.retain(|m| m.key != key && !m.key.starts_with(&key));
                    ensure!(cfg.maintainers.len() < n, "no such maintainer");
                }
            }
            std::fs::write(repo.join(".gitseed"), toml::to_string_pretty(&cfg)?)?;
            let net = net()?;
            ops::publish(&net, &repo, &cfg, &ops::PublishOpts { push: Some(vec![]), ..Default::default() }).await?;
            println!("updated .gitseed — commit it so the team shares the same maintainer list.");
        }
        Cmd::Rotate { key, recovery_key, address } => rotate(&key, recovery_key, address).await?,
        Cmd::Attest { tag, files, address, key } => {
            let a = ops::addr_or_cwd(address.as_deref())?;
            for p in release::attest(&a, &tag, &files, &key)? {
                println!("wrote {}", p.display());
            }
            println!("publish them with the release: gitseed release {tag} <the release files> <the .attest files>");
        }
        Cmd::SelfUpdate { from, yes } => {
            let net = net()?;
            if let Some(f) = &from {
                Address::parse(f)?;
                remember_self_update(f)?;
            }
            release::self_update(&net, from, yes).await?;
        }
        Cmd::Announce { address, to } => {
            let a = ops::addr_or_cwd(address.as_deref())?;
            let net = net()?;
            let urls = if to.is_empty() { net.cfg.announce.clone() } else { to };
            ensure!(!urls.is_empty(), "no indexer given: pass --to <url> or set `announce = [\"https://…\"]` in {}", home().join("config.toml").display());
            let mut failed = false;
            for (u, r) in index::announce(&net, &a, &urls) {
                match r {
                    Ok(m) => println!("{u}: {}", m.trim()),
                    Err(e) => {
                        failed = true;
                        println!("{u}: ✖ {e:#}")
                    }
                }
            }
            ensure!(!failed, "some indexers refused the announce");
        }
        _ => unreachable!("routed by cli::run"),
    }
    Ok(())
}
