//! Learning every project a mirror lists. Nothing becomes trusted.
use crate::prelude::*;
use crate::net::{Net};

/// Pull everything a mirror (directory or URL) lists into the local catalog. Nothing becomes trusted.
pub async fn import(net: &Net, src: &str) -> Result<usize> {
    let idx = net.mirror_index(src)?;
    for r in &idx.records {
        let _ = store_record(r);
    }
    let mut n = 0;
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
                n += 1;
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
    Ok(n)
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
