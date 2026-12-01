//! Learning every project a mirror lists. Nothing becomes trusted.
use crate::prelude::*;
use crate::net::{Net};

/// Pull everything a mirror (directory or URL) lists into the local catalog. Nothing becomes trusted.
pub async fn import(net: &Net, src: &str) -> Result<usize> {
    Ok(import_listed(net, &net.mirror_index(src)?, src).await?.len())
}

/// Hosts this one follows (`[[rule]] match = "host:<url>"`): learn every project each one lists, so
/// the rule can follow them, and hand it our newer signed records for those projects. Hosts that
/// follow each other converge on the same projects at the same versions.
pub async fn sync_hosts(net: &Net, push: bool) -> Vec<String> {
    let mut log = vec![];
    for url in crate::seed::SeedConfig::current().hosts() {
        let r: Result<String> = async {
            let idx = net.mirror_index(&url)?;
            let listed = import_listed(net, &idx, &url).await?;
            crate::seed::HostListings::update(|h| {
                h.hosts.insert(url.clone(), listed.iter().map(|a| a.to_string()).collect());
                Ok(())
            })?;
            let theirs: BTreeMap<String, i64> = idx.records.iter().map(|r| (r.target(), r.seq)).collect();
            let newer: Vec<Record> = all_records().into_iter().filter(|r| theirs.get(&r.target()).is_some_and(|s| *s < r.seq)).collect();
            if push && url.starts_with("http") {
                let agent = net.agent(30);
                for c in newer.chunks(64) {
                    agent.post(&format!("{url}/api/records")).header("content-type", "application/json").send(&serde_json::to_vec(c)?[..])?;
                }
            }
            Ok(format!("{} projects listed{}", listed.len(), if push && !newer.is_empty() { format!(", sent it {} newer records", newer.len()) } else { String::new() }))
        }
        .await;
        log.push(match r {
            Ok(s) => format!("host {url}: {s}"),
            Err(e) => format!("host {url}: ✖ {e:#} (keeping its last listing)"),
        });
    }
    log
}

async fn import_listed(net: &Net, idx: &MirrorIndex, src: &str) -> Result<Vec<Address>> {
    for r in &idx.records {
        let _ = store_record(r);
    }
    remember_nodes(&idx.bootstrap);
    let mut accepted = vec![];
    for e in &idx.projects {
        let Ok(a) = Address::parse(&e.address) else { continue };
        let fetched: Result<()> = async {
            for d in std::iter::once(&e.policy).chain(std::iter::once(&e.manifest)) {
                if !has_blob(d) {
                    let bytes = mirror_blob(net, src, d)?;
                    put_blob(&bytes)?;
                }
            }
            let p: Policy = get_doc(&e.policy)?;
            p.check()?;
            let m: Manifest = get_doc(&e.manifest)?;
            m.check()?;
            // the entry's address must be the key that signed it (or the key it rotated from)
            ensure!((p.root == a.root || p.prev_root.as_deref() == Some(a.root.as_str())) && m.root == p.root && m.name == a.name && p.name == a.name, "mirror entry claims an address its keys do not own");
            Ok(())
        }
        .await;
        match fetched {
            Ok(()) => {
                accepted.push((a, e.policy.clone(), e.manifest.clone()));
            }
            Err(err) => eprintln!("skipping {}: {err:#}", e.address),
        }
    }
    Catalog::update(|c| {
        for (a, p, m) in &accepted {
            c.add(a, p, m, src);
        }
        Ok(())
    })?;
    Ok(accepted.into_iter().map(|x| x.0).collect())
}

pub(crate) fn mirror_blob(net: &Net, src: &str, sha: &str) -> Result<Vec<u8>> {
    ensure!(is_hex(sha, 64), "mirror index contains a malformed hash");
    let p = if src.starts_with("http") {
        let agent = net.agent(60);
        let mut r = agent.get(&format!("{}/blobs/{sha}", src.trim_end_matches('/'))).call()?;
        r.body_mut().with_config().limit(8 << 20).read_to_vec()?
    } else {
        std::fs::read(Path::new(src).join("blobs").join(sha))?
    };
    ensure!(sha256_hex(&p) == sha, "mirror served corrupt data");
    Ok(p)
}
