//! Pins: what this machine has seen and trusts, per project.
use super::*;
use crate::prelude::*;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Pin {
    /// Address the user first asked for (stable even after root rotation).
    pub address: String,
    /// Current trusted root (follows rotations).
    pub root: String,
    pub policy: String,
    pub policy_seq: i64,
    pub manifest: Option<String>,
    pub manifest_seq: i64,
    /// Every tag -> sha ever seen for this project. Tags are immutable.
    pub tags: BTreeMap<String, String>,
    /// Every release file ("tag/name" -> sha256) ever seen. Release files are immutable.
    #[serde(default)]
    pub assets: BTreeMap<String, String>,
    /// Every manifest hash ever accepted (never deleted).
    pub history: Vec<String>,
    pub pinned_at: i64,
    /// True once the user explicitly accepted this key or a proof verified it.
    pub trusted: bool,
}

pub fn pin_path(a: &Address) -> PathBuf {
    home().join("projects").join(format!("{}.json", a.file_id()))
}

pub fn load_pin(a: &Address) -> Result<Option<Pin>> {
    read_json(&pin_path(a))
}

pub fn save_pin(a: &Address, p: &Pin) -> Result<()> {
    write_json(&pin_path(a), p)
}

pub fn all_pins() -> Vec<(Address, Pin)> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(home().join("projects")) {
        for e in rd.flatten() {
            if let Ok(Some(p)) = read_json::<Pin>(&e.path()) {
                if let Ok(a) = Address::parse(&p.address) {
                    out.push((a, p));
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    out
}

/// Every blob a project's history needs (policy, manifests, segments, assets).
pub fn project_blobs(p: &Pin) -> Vec<String> {
    let mut v: BTreeSet<String> = BTreeSet::new();
    v.insert(p.policy.clone());
    for h in &p.history {
        v.insert(h.clone());
        if let Ok(m) = get_doc::<Manifest>(h) {
            v.insert(m.policy.clone());
            v.extend(m.segs.iter().map(|s| s.blob.sha256.clone()));
            v.extend(m.assets.iter().map(|a| a.blob.sha256.clone()));
        }
    }
    v.into_iter().filter(|s| has_blob(s)).collect()
}
