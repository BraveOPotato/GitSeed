//! Record gossip between hosts found on a per-project DHT rendezvous.
use crate::prelude::*;

/// BEP5 rendezvous id where gitseed hosts of a project announce their HTTP port, so clients can
/// swap signed records with them outside the BEP44 lookup (a DHT eclipse of the record's target
/// does not hide this, a different region of the keyspace).
pub fn gossip_id(a: &Address) -> [u8; 20] {
    sha1_smol::Sha1::from(format!("gitseed-gossip-v1:{a}")).digest().bytes()
}

pub(crate) fn gossip_with(agent: &ureq::Agent, base: &str, a: &Address, keys: &[String]) -> Result<()> {
    let mut r = agent.get(&format!("{base}/records/{}", a.file_id())).call()?;
    let theirs: Vec<Record> = serde_json::from_slice(&r.body_mut().with_config().limit(1 << 20).read_to_vec()?)?;
    let mut seen = std::collections::BTreeMap::new();
    for r in theirs.into_iter().take(256) {
        if keys.contains(&r.k) && r.verify().is_ok() {
            seen.insert(r.target(), r.seq);
            let _ = store_record(&r);
        }
    }
    let push: Vec<Record> = records_for(keys).into_iter().filter(|r| seen.get(&r.target()).is_none_or(|s| *s < r.seq)).collect();
    if !push.is_empty() {
        agent.post(&format!("{base}/api/records")).header("content-type", "application/json").send(&serde_json::to_vec(&push)?[..])?;
    }
    Ok(())
}
