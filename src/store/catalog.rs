//! Projects known from indexes and mirrors (not trusted, just known), and local search.
use crate::prelude::*;

#[derive(Serialize, Deserialize, Default)]
pub struct Catalog {
    pub entries: BTreeMap<String, CatEntry>,
}

impl StoreFile for Catalog {
    const NAME: &'static str = "catalog.json";
}

impl Catalog {
    pub fn add(&mut self, a: &Address, policy: &str, manifest: &str, source: &str) {
        let newer = self.entries.get(&a.to_string()).and_then(|e| get_doc::<Manifest>(&e.manifest).ok()).map(|m| m.seq);
        let this = get_doc::<Manifest>(manifest).ok().map(|m| m.seq);
        if newer.is_none() || this > newer {
            self.entries.insert(a.to_string(), CatEntry { policy: policy.into(), manifest: manifest.into(), source: source.into(), seen: now_us() });
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct CatEntry {
    pub policy: String,
    pub manifest: String,
    pub source: String,
    pub seen: i64,
}

/// Everything searchable locally: pinned projects + catalog.
pub fn known_projects() -> Vec<(Address, Manifest)> {
    let mut out: BTreeMap<String, (Address, Manifest)> = BTreeMap::new();
    for (k, e) in Catalog::current().entries {
        if let (Ok(a), Ok(m)) = (Address::parse(&k), get_doc::<Manifest>(&e.manifest)) {
            out.insert(k, (a, m));
        }
    }
    for (a, p) in all_pins() {
        if let Some(m) = p.manifest.as_ref().and_then(|s| get_doc::<Manifest>(s).ok()) {
            out.insert(a.to_string(), (a, m));
        }
    }
    let b = blocked();
    out.into_values().filter(|(a, _)| !b.contains(&a.to_string())).collect()
}

/// (trusted on this machine, first time this machine saw the key). Impostors are usually seen later.
pub fn standing(a: &Address) -> (bool, i64) {
    match load_pin(a).ok().flatten() {
        Some(p) => (p.trusted, p.pinned_at),
        None => (false, Catalog::current().entries.get(&a.to_string()).map(|e| e.seen).unwrap_or(i64::MAX)),
    }
}

/// Ranked by trust, then by who this machine saw first — never by recency or claims (both are free to fake).
pub fn search(q: &str) -> Vec<(Address, Manifest)> {
    let q = q.to_lowercase();
    let mut v: Vec<(Address, Manifest)> = known_projects()
        .into_iter()
        .filter(|(a, m)| q.split_whitespace().all(|w| format!("{} {} {} {}", a.name, m.description, m.topics.join(" "), m.readme).to_lowercase().contains(w)))
        .collect();
    v.sort_by_key(|(a, _)| {
        let (t, seen) = standing(a);
        (!t, seen)
    });
    v
}
