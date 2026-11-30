//! Signed records kept locally (to republish and mirror) and remembered DHT nodes.
use super::*;
use crate::prelude::*;
use mainline::MutableItem;
use std::net::SocketAddr;

pub fn record_path(target: &str) -> PathBuf {
    home().join("records").join(format!("{target}.json"))
}

/// Keep the newest valid record per target locally (for republishing and for mirrors).
pub fn store_record(r: &Record) -> Result<()> {
    r.verify()?;
    let p = record_path(&r.target());
    if let Some(old) = read_json::<Record>(&p)? {
        if old.seq >= r.seq {
            return Ok(());
        }
    }
    write_json(&p, r)
}

pub fn local_record(pk: &str, salt: &[u8]) -> Option<Record> {
    let k: [u8; 32] = hex::decode(pk).ok()?.try_into().ok()?;
    let t = hex::encode(MutableItem::target_from_key(&k, Some(salt)).as_bytes());
    read_json(&record_path(&t)).ok().flatten()
}

pub fn all_records() -> Vec<Record> {
    let mut v = vec![];
    if let Ok(rd) = std::fs::read_dir(home().join("records")) {
        for e in rd.flatten() {
            if let Ok(Some(r)) = read_json::<Record>(&e.path()) {
                v.push(r);
            }
        }
    }
    v
}

pub fn records_for(keys: &[String]) -> Vec<Record> {
    all_records().into_iter().filter(|r| keys.contains(&r.k)).collect()
}

pub(crate) fn nodes_path() -> PathBuf {
    home().join("dht-nodes.txt")
}

pub fn saved_nodes() -> Vec<String> {
    std::fs::read_to_string(nodes_path()).unwrap_or_default().lines().map(str::trim).filter(|l| l.parse::<SocketAddr>().is_ok()).map(String::from).collect()
}

/// Remember long-lived DHT nodes (from our routing table or from index dumps), newest first, capped.
pub fn remember_nodes(new: &[String]) {
    let mut v: Vec<String> = new.iter().filter(|l| l.parse::<SocketAddr>().is_ok()).cloned().collect();
    for o in saved_nodes() {
        if !v.contains(&o) {
            v.push(o);
        }
    }
    v.truncate(200);
    let _ = std::fs::write(nodes_path(), v.join("\n") + "\n");
}
