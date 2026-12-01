//! `gitseed seed`: the long-running host. Syncs, seeds, republishes, gossips, follows indexes.
use crate::prelude::*;
use crate::seed::*;
use crate::net;
use crate::net::{Net};
use std::time::Duration;

pub async fn daemon(net: std::sync::Arc<Net>) -> Result<()> {
    let cfg = SeedConfig::load()?;
    let listen = cfg.listen.clone();
    let n2 = net.clone();
    tokio::spawn(async move {
        if let Err(e) = crate::web::serve(n2, &listen).await {
            log(&format!("web: {e:#}"));
        }
    });
    let swarm = net.swarm().await?;
    log(&format!("gitseed seeding · BitTorrent port {:?} · web/mirror http://{} · DHT {}", swarm.announce_port(), cfg.listen, if net.cfg.dht_on() { "on" } else { "off" }));
    let mut seeded: BTreeSet<String> = BTreeSet::new();
    let mut idx_seeded = BTreeMap::new();
    let mut last: BTreeMap<String, String> = BTreeMap::new();
    // public web listener: announce it on each project's gossip rendezvous, so other hosts and
    // clients can swap signed records with us without relying on the BEP44 lookup alone
    let public_port = cfg.listen.parse::<std::net::SocketAddr>().ok().filter(|s| !s.ip().is_loopback()).map(|s| s.port());
    let mut last_ok = 0i64;
    let mtime = || std::fs::metadata(SeedConfig::path()).and_then(|m| m.modified()).ok();
    loop {
        let seen_mtime = mtime();
        for l in crate::index::sync_hosts(&net, true).await {
            if l.contains('✖') || last.is_empty() {
                log(&l);
            }
        }
        match sync_once(&net, false).await {
            Err(e) => {
                let msg = format!("{e:#}").replace('\n', " ");
                log(&format!("✖ config/sync error (will retry): {msg}"));
                let _ = write_json(&home().join("health.json"), &serde_json::json!({"ok": false, "error": msg, "last_ok": last_ok, "at": now_us(), "seeding": seeded.len(), "bytes": store_usage(), "projects": last}));
            }
            Ok(rep) => {
                for (name, l) in &rep.status {
                    if last.get(name) != Some(l) {
                        log(&format!("{name}: {l}"));
                    }
                }
                last = rep.status.clone();
                let want: BTreeSet<String> = rep.seeding.iter().cloned().collect();
                for s in &want {
                    if !seeded.contains(s) {
                        match net.seed(s).await {
                            Ok(()) => {
                                seeded.insert(s.clone());
                            }
                            Err(e) => log(&format!("seed {}: {e:#}", &s[..12])),
                        }
                    }
                }
                // stop seeding what is no longer wanted (unfollowed, blocked, evicted)
                for s in seeded.clone().difference(&want) {
                    if let Ok(path) = std::fs::metadata(blob_path(s)).map(|_| blob_path(s)) {
                        if let Ok((ih, _)) = net::torrent_for(&path, s) {
                            net.unseed(&ih).await;
                        }
                    }
                    seeded.remove(s);
                }
                let freed = gc(false).unwrap_or(0);
                if let Ok(c) = SeedConfig::load() {
                    if parse_size(&c.disk_quota).is_ok_and(|q| store_usage() > q) {
                        log(&format!("⚠ store {} is over disk_quota {}: only data protected by the survival floor remains; unfollow something or raise the quota", human(store_usage()), c.disk_quota));
                    }
                }
                let (ok, fail) = if net.cfg.dht_on() { republish(&net).await } else { (0, 0) };
                if net.cfg.dht_on() {
                    remember_nodes(&net.dht_nodes().await);
                    if let Some(port) = public_port {
                        for f in SeedConfig::load().map(|c| c.followed()).unwrap_or_default() {
                            net.announce_gossip(&f.addr, port).await;
                        }
                    }
                }
                for l in crate::index::sync_follows(&net, &mut idx_seeded).await {
                    if !l.contains("up to date") {
                        log(&l);
                    }
                }
                if rep.ok {
                    last_ok = now_us();
                }
                log(&format!("seeding {} files · {}{}{}", seeded.len(), human(store_usage()), if freed > 0 { format!(" · gc freed {}", human(freed)) } else { String::new() }, if net.cfg.dht_on() { format!(" · DHT records republished {ok} (failed {fail})") } else { String::new() }));
                let _ = write_json(&home().join("health.json"), &serde_json::json!({"ok": rep.ok, "last_ok": last_ok, "at": now_us(), "seeding": seeded.len(), "bytes": store_usage(), "projects": rep.status}));
            }
        }
        // sleep until the interval passes or seed.toml changes (e.g. `gitseed seed add`)
        let mins = SeedConfig::load().map(|c| c.interval_minutes).unwrap_or(30).max(1);
        let mut last_up = 0;
        for _ in 0..(mins * 6) {
            apply_limits(&net, &swarm, &mut last_up);
            tokio::time::sleep(Duration::from_secs(10)).await;
            if mtime() != seen_mtime {
                log("seed.toml changed — syncing now");
                break;
            }
        }
    }
}

pub(crate) fn log(s: &str) {
    eprintln!("{} {s}", fmt_time(now_us()).trim_end_matches(" UTC"));
}
