//! `gitseed seed …`
use super::*;
use crate::prelude::*;
use crate::{index, seed, web};
use std::sync::Arc;

pub(crate) async fn seed_cmd(op: Option<SeedOp>) -> Result<()> {
    match op {
        None => crate::daemon::daemon(Arc::new(net()?)).await?,
        Some(SeedOp::Add { address, refs, tags, no_assets }) => {
            let a = Address::parse(&address)?;
            let rule = if refs.is_empty() && tags.is_none() && !no_assets {
                None
            } else {
                let d = seed::SeedConfig::load()?.defaults;
                Some(seed::Rule { refs: if refs.is_empty() { d.refs } else { refs }, tags: tags.unwrap_or(d.tags), assets: !no_assets })
            };
            seed::add_follow(&a, rule)?;
            println!("following {a}. Run `gitseed seed` (or `gitseed seed once`) to fetch and seed it.");
        }
        Some(SeedOp::FollowHost { url }) => {
            let url = url.trim_end_matches('/').to_string();
            anyhow::ensure!(url.starts_with("http://") || url.starts_with("https://") || Path::new(&url).is_dir(), "give a host's web address (http:// or https://) or a mirror folder");
            let pattern = format!("host:{url}");
            seed::SeedConfig::update(|c| {
                if !c.rules.iter().any(|r| r.pattern == pattern) {
                    c.rules.push(seed::MatchRule { pattern: pattern.clone(), refs: None, tags: None, assets: None, forks: None, max_repo: None, pin: false });
                }
                Ok(())
            })?;
            println!("following host {url}: every project it lists is seeded here from the next sync (publishers you have not approved stay quarantined — `gitseed seed approve <key>`, or new_publishers = \"accept\")");
        }
        Some(SeedOp::UnfollowHost { url }) => {
            let pattern = format!("host:{}", url.trim_end_matches('/'));
            seed::SeedConfig::update(|c| {
                let before = c.rules.len();
                c.rules.retain(|r| r.pattern.trim_end_matches('/') != pattern);
                anyhow::ensure!(c.rules.len() < before, "not following host {url}");
                Ok(())
            })?;
            println!("stopped following {url}. `gitseed gc` frees the space.");
        }
        Some(SeedOp::Approve { key }) => {
            let k = Address::parse(&key).map(|a| a.root).unwrap_or(key.to_lowercase());
            anyhow::ensure!(k.len() >= 8 && k.chars().all(|c| c.is_ascii_hexdigit()), "give a publisher key (at least 8 hex characters) or an address");
            seed::SeedConfig::update(|c| {
                if !c.approved.contains(&k) {
                    c.approved.push(k.clone());
                }
                Ok(())
            })?;
            println!("approved publisher {k}: its rule-followed projects are hosted from the next sync");
        }
        Some(SeedOp::Rm { address }) => {
            seed::remove_follow(&Address::parse(&address)?)?;
            println!("removed. `gitseed gc` frees the space.");
        }
        Some(SeedOp::List) => {
            let c = seed::SeedConfig::load()?;
            println!("config {}  ·  quota {}  ·  max per project {}  ·  store {}", seed::SeedConfig::path().display(), c.disk_quota, c.max_repo, human(seed::store_usage()));
            seed::warn_over_quota();
            let listings = seed::HostListings::current().hosts;
            for h in c.hosts() {
                println!("  following host {h}  ({} projects listed at last sync)", listings.get(&h).map_or(0, Vec::len));
            }
            let status = seed::last_status();
            for f in &c.followed() {
                let r = f.rule.clone();
                let a = f.addr.clone();
                let size: u64 = load_pin(&a)?.map(|p| project_blobs(&p).iter().filter_map(|b| std::fs::metadata(blob_path(b)).ok()).map(|m| m.len()).sum()).unwrap_or(0);
                println!("  {:<16} branches {:?}  tags {}  assets {}  · stored {}", a.name, r.refs, r.tags, r.assets, human(size));
                println!("    {}{}{}", a, if f.auto { "  (by rule/adopt" } else { "" }, if f.auto { if c.quarantined(f) { ", quarantined)" } else { ")" } } else { "" });
                if let Some(s) = status.get(&a.name) {
                    println!("    last sync: {s}");
                }
            }
            let b = blocked();
            if !b.is_empty() {
                println!("blocked (not hosted, served or listed here):");
                for x in b {
                    println!("  {x}");
                }
            }
        }
        Some(SeedOp::DryRun) | Some(SeedOp::Once) => {
            let dry = matches!(op, Some(SeedOp::DryRun));
            let net = net()?;
            for l in index::sync_hosts(&net, !dry).await {
                println!("{l}");
            }
            let rep = seed::sync_once(&net, dry).await?;
            for (name, l) in &rep.status {
                println!("{name}: {l}");
            }
            if rep.status.is_empty() {
                println!("not following anything yet — `gitseed seed add <address>`");
            }
            if !dry {
                let freed = seed::gc(false)?;
                if freed > 0 {
                    println!("gc freed {}", human(freed));
                }
            }
            seed::warn_over_quota();
            if !dry && net.cfg.dht_on() {
                let (ok, fail) = seed::republish(&net).await;
                println!("DHT records republished: {ok} (failed {fail})");
            }
        }
        Some(SeedOp::Adopt { budget }) => {
            let net = net()?;
            let v = seed::adopt(&net, parse_size(&budget)?).await?;
            if v.is_empty() {
                println!("nothing to adopt: every project this machine knows is already followed or too big for {budget} (learn more with `gitseed import <mirror>`)");
            }
            for l in v {
                println!("adopted {l}");
            }
        }
        Some(SeedOp::Rss) => print!("{}", seed::rss()?),
        Some(SeedOp::ImportBlobs { dir }) => {
            let (mut ok, mut bad, mut ignored) = (0, 0, 0);
            for e in std::fs::read_dir(&dir)?.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if !is_hex(&n, 64) {
                    ignored += 1;
                    continue;
                }
                if has_blob(&n) {
                    continue;
                }
                let tmp = home().join("tmp").join(&n);
                match std::fs::copy(e.path(), &tmp).map_err(anyhow::Error::from).and_then(|_| adopt_file(&tmp, &n)) {
                    Ok(()) => ok += 1,
                    Err(_) => {
                        let _ = std::fs::remove_file(&tmp);
                        bad += 1
                    }
                }
            }
            println!("imported {ok} files, {bad} rejected (content does not match the sha256 name), {ignored} ignored (not named by a sha256). Run `gitseed seed` to seed them.");
        }
        Some(SeedOp::Systemd) => {
            let exe = std::env::current_exe()?;
            println!(
                "# save as ~/.config/systemd/user/gitseed.service, then:\n#   systemctl --user enable --now gitseed\n#   loginctl enable-linger $USER     # keep it running when you are logged out\n#   journalctl --user -u gitseed -f  # logs\n# Use a release build (cargo build --release) for ExecStart.\n[Unit]\nDescription=gitseed seeder\nWants=network-online.target\n\n[Service]\nExecStart={} seed\nRestart=always\nRestartSec=30\nTimeoutStopSec=20\nNice=10\nIOSchedulingClass=idle\nIOWeight=20\nCPUQuota=50%\nMemoryMax=1G\nEnvironment=GITSEED_HOME={}\n\n[Install]\nWantedBy=default.target",
                exe.display(),
                home().display()
            );
        }
    }
    Ok(())
}

/// Hosting and mirrors: seeding, health, gc, blocking, export/import, indexes, the web UI.
pub(crate) async fn run_host(cmd: Cmd) -> Result<()> {
    match cmd {
        Cmd::Seed { op } => seed_cmd(op).await?,
        Cmd::Health { needs_me } => {
            let net = net()?;
            for (a, n, worst) in seed::health(&net).await? {
                if needs_me && n > 3 {
                    continue;
                }
                let tag = match n {
                    0 => "✖ NO OTHER COPIES FOUND",
                    1..=2 => "⚠ at risk",
                    _ => "ok",
                };
                println!("{:<24} {:>3} peers  {tag}  (scarcest segment {worst})", a.name, n);
            }
        }
        Cmd::Gc { dry_run, to_quota } => {
            let freed = if to_quota { seed::gc_to_quota(dry_run)? } else { seed::gc(dry_run)? };
            println!("{} {} · store now {}", if dry_run { "would free" } else { "freed" }, human(freed), human(seed::store_usage()));
        }
        Cmd::Block { address } => {
            let a = Address::parse(&address)?;
            seed::block(&a, true)?;
            let freed = seed::gc(false)?;
            println!("blocked {a}: no longer seeded, served or listed here; freed {}", human(freed));
        }
        Cmd::Unblock { address } => seed::block(&Address::parse(&address)?, false)?,
        Cmd::Export { dir, addresses, site, all, archive } => {
            let a: Vec<Address> = addresses.iter().map(|s| Address::parse(s)).collect::<Result<_>>()?;
            let o = crate::index::ExportOpts { site, all, archive: archive.as_deref().map(parse_size).transpose()?, ..Default::default() };
            let n = crate::index::export(&dir, &a, &o)?;
            println!("wrote mirror to {} ({n} new file{}). Serve it from any static host, onion service, or copy it to a USB stick.", dir.display(), if n == 1 { "" } else { "s" });
        }
        Cmd::Import { source } => {
            let net = net()?;
            let n = crate::index::import(&net, &source).await?;
            println!("learned {n} projects from {source}. They are NOT trusted until you verify them.");
        }
        Cmd::Index { op } => index_cmd(op).await?,
        Cmd::Indexer { once } => index::indexer(Arc::new(net()?), once).await?,
        Cmd::Serve { listen } => {
            let net = Arc::new(net()?);
            println!("gitseed web UI on http://{listen}");
            web::serve(net, &listen).await?;
        }
        _ => unreachable!("routed by cli::run"),
    }
    Ok(())
}
