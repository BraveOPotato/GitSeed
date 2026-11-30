//! Counting maintainer attestations of a release file (m-of-n release signing).
use super::*;
use crate::prelude::*;
use crate::net::{Net};

/// Distinct maintainers (labels) that attest `sha` as `file` of `tag`. Attestation blobs must be local.
pub fn attesters(r: &Resolved, m: &Manifest, tag: &str, file: &str, sha: &str) -> Vec<String> {
    let mut who: Vec<String> = m
        .assets
        .iter()
        .filter(|a| a.tag == tag && a.path.ends_with(".attest"))
        .filter_map(|a| get_doc::<Attestation>(&a.blob.sha256).ok())
        .filter(|x| x.v == 1 && x.verify_sig().is_ok() && r.roots.iter().any(|root| x.project == format!("gitseed://{root}/{}", r.addr.name)) && x.tag == tag && x.file == file && x.sha256 == sha)
        .filter(|x| r.policy.maintainer(&x.builder, x.seq).is_ok())
        .map(|x| x.builder)
        .collect();
    who.sort();
    who.dedup();
    who.iter().map(|k| r.signer_label(k)).collect()
}

/// Fetch the attestations of a release (small signed docs) so `attesters` can read them.
pub async fn fetch_attestations(net: &Net, m: &Manifest, tag: &str) {
    for a in m.assets.iter().filter(|a| a.tag == tag && a.path.ends_with(".attest") && a.blob.size < 1 << 16) {
        let _ = net.fetch(&a.blob, &m.webseeds).await;
    }
}
