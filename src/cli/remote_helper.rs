//! The git remote helper: `git clone gitseed://…` and `git push gitseed://… main`.
use super::*;
use crate::prelude::*;
use crate::{git, trust, ops};

pub(crate) fn read_line_raw() -> Option<String> {
    use std::io::Read;
    let mut out = vec![];
    let mut b = [0u8; 1];
    let mut stdin = std::io::stdin().lock();
    loop {
        match stdin.read(&mut b) {
            Ok(0) => return if out.is_empty() { None } else { Some(String::from_utf8_lossy(&out).into()) },
            Ok(_) if b[0] == b'\n' => return Some(String::from_utf8_lossy(&out).into()),
            Ok(_) => out.push(b[0]),
            Err(_) => return None,
        }
    }
}

pub(crate) async fn remote_helper(git_dir: Option<PathBuf>) -> Result<()> {
    use std::io::Write;
    let args: Vec<String> = std::env::args().collect();
    let url = args.get(2).cloned().ok_or_else(|| anyhow!("usage: git-remote-gitseed <remote> <url>"))?;
    let addr = Address::parse(&url)?;
    let out = || std::io::stdout().lock();
    while let Some(line) = read_line_raw() {
        match line.trim() {
            "capabilities" => {
                write!(out(), "connect\n\n")?;
                out().flush()?;
            }
            "connect git-upload-pack" => {
                let net = net()?;
                let mut r = trust::resolve(&net, &addr).await?;
                if !r.failures.is_empty() {
                    eprint!("{}", ops::view(&r, &[]));
                    bail!("verification failed");
                }
                let accepted = match r.identity {
                    trust::Identity::Unknown if std::env::var("GITSEED_TRUST_NEW_KEY").is_err() => {
                        eprintln!("gitseed: {} is an UNKNOWN key (fingerprint {}).\nRun `gitseed clone {addr}` to review it, or set GITSEED_TRUST_NEW_KEY=1.", addr, fpr(&r.policy.root));
                        bail!("untrusted key");
                    }
                    trust::Identity::Unknown => true,
                    _ => false,
                };
                let m = r.manifest.clone().ok_or_else(|| anyhow!("no snapshot yet"))?;
                let refs = ops::expand_refs(&m, &[])?;
                let (cache, old) = ops::sync_cache(&net, &r, &refs).await?;
                let reports = trust::ref_reports(&cache, &r, &old);
                // everything goes to stderr: stdout is the git protocol
                if let Some(f) = reports.iter().find(|x| matches!(x.verdict, trust::Verdict::Fail(_))) {
                    eprint!("{}", ops::view(&r, &reports));
                    bail!("ref {} failed verification", f.name);
                }
                let rewritten = reports.iter().any(|x| x.note.is_rewrite());
                if (!r.warnings.is_empty() || rewritten) && std::env::var("GITSEED_ACCEPT_WARNINGS").is_err() {
                    eprint!("{}", ops::view(&r, &reports));
                    eprintln!("gitseed: this update needs your review. Run `gitseed pull` to see it and accept, or set GITSEED_ACCEPT_WARNINGS=1.");
                    bail!("update not accepted");
                }
                if let Some(o) = r.pin.manifest.as_ref().and_then(|s| get_doc::<Manifest>(s).ok()) {
                    eprint!("{}", ops::changes(&cache, &o, &m));
                }
                eprintln!("gitseed: {} — {}", addr.name, ops::identity_line(&r));
                r.accept(accepted)?;
                write!(out(), "\n")?;
                out().flush()?;
                let st = std::process::Command::new("git").args(["upload-pack", cache.to_str().unwrap()]).status()?;
                std::process::exit(st.code().unwrap_or(1));
            }
            "connect git-receive-pack" => {
                let gd = git_dir.clone().map(|g| if g.is_absolute() { g } else { std::env::current_dir().unwrap_or_default().join(g) });
                let repo = match &gd {
                    Some(g) => PathBuf::from(git::git(Path::new("."), &["--git-dir", g.to_str().unwrap(), "rev-parse", "--show-toplevel"])?.trim()),
                    None => ops::repo_root(&std::env::current_dir()?)?,
                };
                let cfg = ops::load_repo_config(&repo)?;
                let net = net()?;
                // staging repo = the published state, sharing objects with the cache
                let staging = home().join("staging").join(format!("{}.git", addr.file_id()));
                let _ = std::fs::remove_dir_all(&staging);
                std::fs::create_dir_all(&staging)?;
                git::git(&staging, &["init", "-q", "--bare"])?;
                git::git(&staging, &["config", "receive.denyNonFastForwards", "false"])?;
                let mut before = std::collections::BTreeMap::new();
                if let Ok(r) = trust::resolve(&net, &addr).await {
                    if let Some(m) = &r.manifest {
                        let (cache, _) = ops::sync_cache(&net, &r, &ops::expand_refs(m, &[])?).await?;
                        std::fs::write(staging.join("objects/info/alternates"), format!("{}\n", cache.join("objects").display()))?;
                        for (n, e) in &m.refs {
                            git::git(&staging, &["update-ref", n, &e.sha])?;
                            before.insert(n.clone(), e.sha.clone());
                        }
                    }
                }
                write!(out(), "\n")?;
                out().flush()?;
                let st = std::process::Command::new("git").args(["receive-pack", staging.to_str().unwrap()]).status()?;
                ensure!(st.success(), "receive-pack failed");
                let after: std::collections::BTreeMap<String, String> = git::git(&staging, &["for-each-ref", "--format=%(refname) %(objectname)", "refs/heads", "refs/tags"])?
                    .lines()
                    .filter_map(|l| l.split_once(' '))
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .collect();
                let mut push = vec![];
                for (n, s) in &after {
                    if before.get(n) != Some(s) {
                        if !cfg.include.iter().any(|p| git::glob(p, n)) {
                            eprintln!("gitseed: NOT publishing {n}: it is not in `include` in .gitseed (add it there to publish it)");
                            continue;
                        }
                        push.push((n.clone(), Some(s.clone())));
                    }
                }
                for n in before.keys().filter(|n| !after.contains_key(*n)) {
                    eprintln!("gitseed: removing {n} from the newest snapshot (its commits stay in published history)");
                    push.push((n.clone(), None));
                }
                if push.is_empty() {
                    return Ok(());
                }
                let o = ops::PublishOpts { push: Some(push), yes_forever: std::env::var("GITSEED_YES_FOREVER").is_ok(), allow_rewrite: true, ..Default::default() };
                match ops::publish(&net, &staging, &cfg, &o).await {
                    Ok(Some(p)) => eprintln!("gitseed: published {} (snapshot {})", p.addr, &p.manifest_sha[..12]),
                    Ok(None) => {}
                    Err(e) => {
                        eprintln!("gitseed: PUBLISH FAILED: {e:#}");
                        std::process::exit(1);
                    }
                }
                return Ok(());
            }
            "" => return Ok(()),
            other => bail!("unsupported remote-helper command: {other}"),
        }
    }
    Ok(())
}
