//! `index.json`, the listing of the mirror layout.
use super::*;
use crate::prelude::*;

/// `index.json` of the mirror layout: <dir>/index.json + <dir>/blobs/<sha256>.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct MirrorIndex {
    pub v: u32,
    pub projects: Vec<MirrorEntry>,
    pub records: Vec<Record>,
    /// DHT bootstrap hints (ip:port of long-lived nodes), so a seized router.* name doesn't matter.
    #[serde(default)]
    pub bootstrap: Vec<String>,
    /// Indexer-published blocklist (manifest or project hashes), transparent by design.
    #[serde(default)]
    pub blocked: Vec<String>,
    pub generated: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MirrorEntry {
    pub address: String,
    pub policy: String,
    pub manifest: String,
    #[serde(default)]
    pub history: Vec<String>,
    /// Set by an indexer that checked the claimed root commits against the segment data (advisory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roots_verified: Option<bool>,
}
