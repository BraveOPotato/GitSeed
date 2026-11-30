//! The manifest: one signed snapshot of a project's refs, segments and release files.
use super::*;
use crate::prelude::*;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RefEntry {
    pub sha: String,
    /// Segment hashes (in apply order) needed to reconstruct this ref.
    pub segs: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Blob {
    pub sha256: String,
    pub size: u64,
    /// BitTorrent v1 infohash of the deterministic single-file torrent of this blob.
    pub ih: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Seg {
    #[serde(flatten)]
    pub blob: Blob,
    pub prereqs: Vec<String>,
    pub tips: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Asset {
    pub path: String,
    /// The release (tag) this file belongs to.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tag: String,
    #[serde(flatten)]
    pub blob: Blob,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Manifest {
    pub v: u32,
    pub root: String,
    pub name: String,
    /// sha256 of the policy.json this snapshot was made under.
    pub policy: String,
    pub signer: String,
    pub seq: i64,
    /// sha256 of the previous manifest in the chain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev: Option<String>,
    pub refs: BTreeMap<String, RefEntry>,
    /// Segments in creation order (each excludes everything before it).
    pub segs: Vec<Seg>,
    #[serde(default)]
    pub assets: Vec<Asset>,
    pub root_commits: Vec<String>,
    /// Earlier manifest hashes the maintainers ask mirrors to stop listing (advisory).
    #[serde(default)]
    pub retract: Vec<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default)]
    pub readme: String,
    /// HTTP(S) or onion base URLs of mirrors serving `blobs/<sha256>`.
    #[serde(default)]
    pub webseeds: Vec<String>,
    pub sig: String,
}

/// The branch treated as a project's default: `main`, else `master`.
pub fn default_branch(has: impl Fn(&str) -> bool) -> Option<&'static str> {
    ["refs/heads/main", "refs/heads/master"].into_iter().find(|r| has(r))
}

impl Manifest {
    pub fn default_branch(&self) -> Option<&'static str> {
        default_branch(|r| self.refs.contains_key(r))
    }

    /// Structural checks + signature. Does not check the policy (see trust).
    pub fn check(&self) -> Result<()> {
        ensure!(self.v == 1, "unsupported manifest version");
        valid_name(&self.name)?;
        ensure!(self.seq <= now_us() + MAX_FUTURE_US, "manifest is dated in the future (seq attack?)");
        let hex40 = |s: &str| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit());
        let hex64 = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
        for (r, e) in &self.refs {
            ensure!(ref_ok(r), "manifest lists a forbidden ref {r}");
            ensure!(hex40(&e.sha), "bad sha for {r}");
            for s in &e.segs {
                ensure!(self.segs.iter().any(|x| &x.blob.sha256 == s), "ref {r} needs unknown segment");
            }
        }
        for s in &self.segs {
            ensure!(hex64(&s.blob.sha256) && hex40(&s.blob.ih), "bad segment hash");
        }
        for a in &self.assets {
            ensure!(hex64(&a.blob.sha256) && hex40(&a.blob.ih), "bad asset hash");
            ensure!(!a.path.contains('/') && !a.path.starts_with('.') && !a.path.is_empty(), "bad asset name");
        }
        self.verify_sig()
    }

    pub fn project_id(&self) -> String {
        let mut r = self.root_commits.clone();
        r.sort();
        sha256_hex(r.join("\n").as_bytes())
    }

    /// Segments needed for the given refs, in apply order.
    pub fn segs_for(&self, refs: &[String]) -> Vec<&Seg> {
        let need: std::collections::BTreeSet<&String> = refs.iter().filter_map(|r| self.refs.get(r)).flat_map(|e| &e.segs).collect();
        self.segs.iter().filter(|s| need.contains(&s.blob.sha256)).collect()
    }
}

impl Signed for Manifest {
    const DOMAIN: &'static str = "manifest";
    fn sig_mut(&mut self) -> &mut String {
        &mut self.sig
    }
    fn signer(&self) -> &str {
        &self.signer
    }
}

pub fn ref_ok(r: &str) -> bool {
    (r.starts_with("refs/heads/") || r.starts_with("refs/tags/"))
        && !r.contains("..")
        && r.split('/').all(|p| !p.is_empty() && !p.starts_with('.') && !p.ends_with(".lock"))
        && r.chars().all(|c| c.is_ascii_graphic() && !"~^:?*[\\".contains(c))
}
