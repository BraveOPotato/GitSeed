//! Signed index dumps: the root that lists every file of an index folder.
use super::*;
use crate::prelude::*;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DumpFile {
    pub sha256: String,
    pub size: u64,
}

/// The signed root of an index dump. Every other file of the folder is listed by sha256.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Dump {
    pub v: u32,
    pub key: String,
    pub seq: i64,
    /// Infohash of `dump.torrent`: every listed file, so any BitTorrent client can fetch and seed it.
    pub torrent: String,
    pub files: BTreeMap<String, DumpFile>,
    pub sig: String,
}

impl Dump {
    pub fn check(&self) -> Result<()> {
        ensure!(self.v == 1, "unsupported dump version");
        ensure!(self.seq <= now_us() + MAX_FUTURE_US, "dump is dated in the future");
        ensure!(is_hex(&self.torrent, 40), "bad torrent hash");
        for (p, f) in &self.files {
            ensure!(safe_path(p) && !["dump.json", "dump.torrent"].contains(&p.as_str()), "dump lists a forbidden path {p:?}");
            ensure!(is_hex(&f.sha256, 64), "bad file hash for {p}");
        }
        self.verify_sig()
    }
}

impl Signed for Dump {
    const DOMAIN: &'static str = "dump";
    fn sig_mut(&mut self) -> &mut String {
        &mut self.sig
    }
    fn signer(&self) -> &str {
        &self.key
    }
}

/// A path a dump may contain: relative, plain components only (a hostile dump must not write outside).
pub fn safe_path(p: &str) -> bool {
    !p.is_empty() && p.len() <= 200 && p.split('/').all(|c| !c.is_empty() && !c.starts_with('.') && c.chars().all(|x| x.is_ascii_alphanumeric() || "-_.".contains(x)))
}
