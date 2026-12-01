//! One sync pass over everything followed, plus health, adoption and the RSS feed.
use super::*;
use crate::prelude::*;
use crate::trust;
use crate::net::{Net};

pub struct SyncReport {
    /// project name -> one-line status
    pub status: BTreeMap<String, String>,
    pub seeding: Vec<String>,
    pub ok: bool,
}

pub async fn sync_once(net: &Net, dry_run: bool) -> Result<SyncReport> {
    let cfg = SeedConfig::load()?;
    let quota = parse_size(&cfg.disk_quota)?;
    let max_repo = parse_size(&cfg.max_repo)?;
    let blocked = blocked();
    let mut status = BTreeMap::new();
    let mut ok = true;
    let mut seeding = BTreeSet::new();
    let mut used = store_usage();
    let reserve = parse_size(&cfg.disk_reserve).unwrap_or(0);
    for f in cfg.followed() {
        let a = f.addr.clone();
        if blocked.contains(&a.to_string()) {
            continue;
        }
        let max_repo = f.max_repo.as_deref().and_then(|m| parse_size(m).ok()).unwrap_or(max_repo);
        let mut say = |s: String, good: bool| {
            ok &= good;
            status.insert(a.name.clone(), s);
        };
        let rule = f.rule.clone();
        if cfg.quarantined(&f) {
            // new publisher: keep its signed documents (so it can be judged), host no data yet
            match trust::resolve(net, &a).await {
                Ok(mut r) if r.failures.is_empty() => {
                    r.accept(false)?;
                    say(format!("◌ quarantined (signed documents only) — host it with `gitseed seed approve {}`", &a.root[..16]), true);
                }
                Ok(r) => say(format!("✖ {}", r.failure_text("; ")), false),
                Err(e) => say(format!("✖ {e:#}"), false),
            }
            continue;
        }
        match trust::resolve(net, &a).await {
            Err(e) => say(format!("✖ {e:#}"), false),
            Ok(r) if !r.failures.is_empty() => say(format!("✖ NOT updating (keeping what we have): {}", r.failure_text("; ")), false),
            Ok(mut r) => {
                if let Some(m) = r.manifest.clone() {
                    let want = wanted(&m, &rule);
                    let total: u64 = want.iter().map(|b| b.size).sum();
                    let missing: Vec<&Blob> = want.iter().filter(|b| !has_blob(&b.sha256)).collect();
                    let need: u64 = missing.iter().map(|b| b.size).sum();
                    if total > max_repo {
                        say(format!("✖ skipped: selected data is {} but max_repo = {}", human(total), cfg.max_repo), false);
                    } else if dry_run {
                        say(format!("• would keep {} refs ({}), fetch {}", select(&m, &rule).len(), human(total), human(need)), true);
                    } else {
                        if used + need > quota && need > 0 {
                            used -= gc(false).unwrap_or(0).min(used); // free unreferenced data first
                        }
                        if used + need > quota && need > 0 {
                            say(format!("✖ needs {} to download but only {} of disk_quota {} is free (short {})", human(need), human(quota.saturating_sub(used)), cfg.disk_quota, human(used + need - quota)), false);
                        } else if need > 0 && free_space().saturating_sub(need) < reserve {
                            say(format!("✖ needs {} but that would leave less than disk_reserve {} free on the disk", human(need), cfg.disk_reserve), false);
                        } else {
                            let mut err = None;
                            // hosts we follow serve the data they list too
                            let sources: Vec<String> = m.webseeds.iter().cloned().chain(cfg.hosts()).collect();
                            for b in &missing {
                                if let Err(e) = net.fetch(b, &sources).await {
                                    err = Some(format!("{e:#}"));
                                    break;
                                }
                                used += b.size;
                            }
                            match err {
                                Some(e) => say(format!("✖ {e}"), false),
                                None => {
                                    r.accept(false)?;
                                    say(format!("✔ {} refs, {} ({}){}", select(&m, &rule).len(), human(total), fmt_age(m.seq), if need > 0 { format!(", fetched {}", human(need)) } else { String::new() }), true);
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Ok(Some(p)) = load_pin(&a) {
            let mut keep = survival_floor(&p);
            if let Some(m) = p.manifest.as_ref().and_then(|s| get_doc::<Manifest>(s).ok()) {
                keep.extend(wanted(&m, &rule).into_iter().map(|b| b.sha256));
            }
            seeding.extend(keep.into_iter().filter(|s| has_blob(s)));
        }
    }
    Ok(SyncReport { status, seeding: seeding.into_iter().collect(), ok })
}

pub async fn republish(net: &Net) -> (usize, usize) {
    let (mut ok, mut fail) = (0, 0);
    let blocked = blocked();
    for r in all_records() {
        let skip = blocked.iter().any(|b| Address::parse(b).is_ok_and(|a| r.k == a.root));
        if skip || r.verify().is_err() {
            continue;
        }
        match net.dht_put(&r).await {
            Ok(()) => ok += 1,
            Err(_) => fail += 1,
        }
    }
    (ok, fail)
}

pub fn last_status() -> BTreeMap<String, String> {
    read_json::<serde_json::Value>(&home().join("health.json"))
        .ok()
        .flatten()
        .and_then(|v| v.get("projects").cloned())
        .and_then(|p| serde_json::from_value(p).ok())
        .unwrap_or_default()
}

/// Copies of each followed project's critical pieces, fewest first.
pub async fn health(net: &Net) -> Result<Vec<(Address, usize, String)>> {
    let mut v = vec![];
    for (a, p) in all_pins() {
        let Some(m) = p.manifest.as_ref().and_then(|s| get_doc::<Manifest>(s).ok()) else { continue };
        let floor = survival_floor(&p);
        let mut min = usize::MAX;
        let mut worst = String::new();
        for s in m.segs.iter().filter(|s| floor.contains(&s.blob.sha256)) {
            let n = net.dht_peer_count(&s.blob.ih).await;
            if n < min {
                min = n;
                worst = s.blob.sha256[..12].to_string();
            }
        }
        if min == usize::MAX {
            min = 0;
        }
        v.push((a, min, worst));
    }
    v.sort_by_key(|x| x.1);
    Ok(v)
}

/// Follow the least-seeded known projects that fit in `budget`.
pub async fn adopt(net: &Net, budget: u64) -> Result<Vec<String>> {
    let cfg = SeedConfig::load()?;
    let mut cands = vec![];
    for (a, m) in known_projects() {
        if cfg.rule_for(&a).is_some() {
            continue;
        }
        let size: u64 = wanted(&m, &Rule { refs: vec!["main".into(), "master".into()], tags: "latest:1".into(), assets: false }).iter().map(|b| b.size).sum();
        let copies = match m.segs.first() {
            Some(s) => net.dht_peer_count(&s.blob.ih).await,
            None => continue,
        };
        cands.push((copies, size, a));
    }
    cands.sort_by_key(|c| (c.0, c.1));
    let mut used = 0;
    let mut out = vec![];
    let mut add = vec![];
    for (copies, size, a) in cands {
        if used + size > budget {
            continue;
        }
        used += size;
        add.push(Follow { address: a.to_string(), auto: true, rule: Some(Rule { refs: vec!["main".into(), "master".into()], tags: "latest:1".into(), assets: false }) });
        out.push(format!("{} ({} copies, {})", a.name, copies, human(size)));
    }
    SeedConfig::update(|c| {
        for f in add {
            if !c.follow.iter().any(|x| x.address == f.address) {
                c.follow.push(f);
            }
        }
        Ok(())
    })?;
    Ok(out)
}

/// RSS feed of magnet links so plain BitTorrent clients (qBittorrent auto-downloader) can follow updates.
pub fn rss() -> Result<String> {
    let cfg = SeedConfig::load()?;
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let base = format!("http://{}", cfg.listen.replace("0.0.0.0", "127.0.0.1"));
    let mut items = String::new();
    let followed: BTreeMap<String, Rule> = cfg.followed().into_iter().filter(|f| !cfg.quarantined(f)).map(|f| (f.addr.to_string(), f.rule)).collect();
    for (a, p) in all_pins() {
        let Some(rule) = followed.get(&a.to_string()).cloned() else { continue };
        let Some(m) = p.manifest.as_ref().and_then(|s| get_doc::<Manifest>(s).ok()) else { continue };
        let mut named: Vec<(String, Blob)> = vec![];
        for (i, sg) in m.segs.iter().enumerate() {
            named.push((format!("{} history part {}", a.name, i + 1), sg.blob.clone()));
        }
        for x in &m.assets {
            named.push((format!("{} release {} {}", a.name, x.tag, x.path), x.blob.clone()));
        }
        let want: BTreeSet<String> = wanted(&m, &rule).into_iter().map(|b| b.sha256).collect();
        for (title, b) in named.into_iter().filter(|(_, b)| want.contains(&b.sha256)) {
            let magnet = format!("magnet:?xt=urn:btih:{}&dn={}&ws={}/blobs/{}", b.ih, b.sha256, base, b.sha256);
            items.push_str(&format!("<item><title>{}</title><link>{}</link><guid>{}</guid><enclosure url=\"{}\" type=\"application/x-bittorrent\" length=\"{}\"/></item>\n", esc(&title), esc(&magnet), b.sha256, esc(&magnet), b.size));
        }
    }
    Ok(format!("<?xml version=\"1.0\"?>\n<rss version=\"2.0\"><channel><title>gitseed follows</title><link>{base}/</link><description>Files this gitseed host seeds. Downloaded files are named by sha256; adopt them with `gitseed seed import-blobs DIR`.</description>\n{items}</channel></rss>\n"))
}
