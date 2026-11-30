//! `gitseed indexer`: collect, verify, publish; and announcing projects to indexers.
use super::*;
use crate::prelude::*;
use crate::{ops, seed};
use crate::net::{Net};
use axum::{
    Router,
    extract::State,
    http::StatusCode,
    routing::post,
};
use ed25519_dalek::SigningKey;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub fn announce(net: &Net, a: &Address, urls: &[String]) -> Vec<(String, Result<String>)> {
    let agent: ureq::Agent = net.cfg.http(20).http_status_as_error(false).build().into();
    urls.iter()
        .map(|u| {
            let url = format!("{}/api/announce", u.trim_end_matches('/'));
            let r = agent.post(&url).header("content-type", "text/plain").send(a.to_string()).map_err(anyhow::Error::from).and_then(|mut r| {
                let body = r.body_mut().with_config().limit(4096).read_to_string()?;
                ensure!(r.status().is_success(), "{} {}", r.status(), body.trim());
                Ok(body)
            });
            (u.clone(), r)
        })
        .collect()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct IndexerConfig {
    /// Where the dump (the public site) is written. Default: <GITSEED_HOME>/indexer/site
    pub dir: Option<String>,
    /// Serves the dump and accepts announces. Use 0.0.0.0:7880 to be public.
    pub listen: String,
    /// Name of the indexer's signing key (its own key, not your publishing key).
    pub key: String,
    pub interval_minutes: u64,
    /// Other indexes to merge: index keys (hex), mirror URLs or folders.
    pub sources: Vec<String>,
    /// Discover projects with a BEP51 DHT crawl, no announce needed.
    pub crawl: bool,
    pub crawl_seconds: u64,
    /// Above 0: an archive dump that embeds the latest default-branch data of every project up to this size.
    pub archive_max_repo: String,
    pub announces_per_hour: usize,
    pub max_projects_per_key: usize,
    /// gitseed:// address of the gitseed project itself: its newest signed release ships in the dump.
    pub self_project: Option<String>,
}

impl StoreFile for IndexerConfig {
    const NAME: &'static str = "indexer.toml";
}

impl IndexerConfig {
    pub fn dir(&self) -> PathBuf {
        self.dir.as_ref().map(PathBuf::from).unwrap_or_else(|| home().join("indexer").join("site"))
    }
}

impl Default for IndexerConfig {
    fn default() -> Self {
        IndexerConfig { dir: None, listen: "127.0.0.1:7880".into(), key: "indexer".into(), interval_minutes: 30, sources: vec![], crawl: false, crawl_seconds: 120, archive_max_repo: "0".into(), announces_per_hour: 30, max_projects_per_key: 50, self_project: None }
    }
}

/// The indexer's own key (created on first use; followers know the index by it).
pub fn indexer_key(name: &str) -> Result<SigningKey> {
    let p = key_path(name);
    if !p.exists() {
        write_key(&p, &new_key())?;
    }
    load_key_file(&p)
}

#[derive(Default)]
pub(crate) struct Limiter {
    per_key: HashMap<String, VecDeque<Instant>>,
    per_project: HashMap<String, Instant>,
}

impl Limiter {
    /// At most `per_hour` announces per key, and one per project per minute.
    fn allow(&mut self, a: &Address, per_hour: usize) -> bool {
        let now = Instant::now();
        if self.per_project.get(&a.to_string()).is_some_and(|t| now.duration_since(*t) < Duration::from_secs(60)) {
            return false;
        }
        let q = self.per_key.entry(a.root.clone()).or_default();
        while q.front().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(3600)) {
            q.pop_front();
        }
        if q.len() >= per_hour {
            return false;
        }
        q.push_back(now);
        self.per_project.insert(a.to_string(), now);
        true
    }
}

pub(crate) struct Indexer {
    net: Arc<Net>,
    queue: Mutex<BTreeSet<String>>,
    limits: Mutex<Limiter>,
    wake: tokio::sync::Notify,
}

/// Claimed root commits checked against segment data we hold: Some(false) means a claim is false.
pub fn roots_verified(a: &Address, m: &Manifest) -> Option<bool> {
    let c = cache_dir(a);
    if !c.exists() || m.root_commits.is_empty() {
        return None;
    }
    let mut all = true;
    for s in &m.root_commits {
        if !is_hex(s, 40) {
            return Some(false);
        }
        if !crate::git::has_object(&c, s) {
            all = false;
            continue;
        }
        if crate::git::git(&c, &["rev-list", "--max-parents=0", "-n1", s]).map(|o| o.trim() != s).unwrap_or(true) {
            return Some(false);
        }
    }
    all.then_some(true)
}

/// Verify a project and put it in the catalog the dump is built from.
pub(crate) async fn admit(net: &Net, cfg: &IndexerConfig, addr: &str) -> Result<()> {
    let a = Address::parse(addr)?;
    ensure!(!blocked().contains(&a.to_string()), "blocked by this indexer");
    let cat = Catalog::current();
    let n = cat.entries.keys().filter(|k| Address::parse(k).is_ok_and(|x| x.root == a.root)).count();
    ensure!(cat.entries.contains_key(addr) || load_pin(&a)?.is_some() || n < cfg.max_projects_per_key, "key {} already has {n} projects here (max_projects_per_key)", fpr(&a.root));
    let r = crate::trust::resolve(net, &a).await?;
    ensure!(r.failures.is_empty(), "verification failed: {}", r.failure_text("; "));
    let ms = r.manifest_sha.clone().ok_or_else(|| anyhow!("no valid snapshot"))?;
    // verified first (slow, networked); the catalog is locked only to record the result
    Catalog::update(|c| {
        c.add(&a, &r.policy_sha, &ms, "indexer");
        Ok(())
    })
}

pub(crate) async fn cycle(st: &Indexer, key: &SigningKey, seeded: &mut Option<String>) -> Result<String> {
    let net = &st.net;
    let cfg = IndexerConfig::load()?;
    let dir = cfg.dir();
    std::fs::create_dir_all(&dir)?;
    // 1. union with other indexes (their entries are re-verified on import)
    for s in &cfg.sources {
        let r = if is_hex(s, 64) { update(net, &IndexFollow { key: s.clone(), ..Default::default() }).await.map(|_| ()) } else { crate::index::import(net, s).await.map(|_| ()) };
        if let Err(e) = r {
            log(&format!("source {s}: {e:#}"));
        }
    }
    // 2. discovery without submission
    if cfg.crawl {
        let found = crate::index::crawl::run(net, Duration::from_secs(cfg.crawl_seconds)).await;
        log(&format!("crawl: {} candidate project(s)", found.len()));
        st.queue.lock().unwrap().extend(found.into_iter().map(|a| a.to_string()));
    }
    // 3. announced and crawled projects, then a refresh of everything already listed
    let queued: Vec<String> = std::mem::take(&mut *st.queue.lock().unwrap()).into_iter().collect();
    let (mut added, mut refused) = (0, 0);
    for a in &queued {
        match admit(net, &cfg, a).await {
            Ok(()) => added += 1,
            Err(e) => {
                refused += 1;
                log(&format!("refused {a}: {e:#}"));
            }
        }
    }
    for k in Catalog::current().entries.keys().cloned().collect::<Vec<_>>() {
        if !queued.contains(&k) {
            let _ = admit(net, &cfg, &k).await;
        }
    }
    // 4. archive: fetch the latest default-branch data of small projects; check claimed root commits
    let max = parse_size(&cfg.archive_max_repo)?;
    let mut roots = BTreeMap::new();
    for (a, m) in known_projects() {
        if max > 0 && seed::wanted(&m, &seed::archive_rule()).iter().map(|b| b.size).sum::<u64>() <= max {
            if let Ok(r) = crate::trust::resolve(net, &a).await {
                if r.failures.is_empty() {
                    if let Err(e) = ops::sync_cache(net, &r, &seed::select(&m, &seed::archive_rule())).await {
                        log(&format!("archive {a}: {e:#}"));
                    }
                }
            }
        }
        if let Some(v) = roots_verified(&a, &m) {
            roots.insert(a.to_string(), v);
        }
    }
    // 5. write the dump next to the live one, sign it, swap it in, point the record at it, seed it
    let stage = dir.with_extension("new");
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(stage.join("blobs"))?;
    for e in std::fs::read_dir(dir.join("blobs")).into_iter().flatten().flatten() {
        let _ = std::fs::hard_link(e.path(), stage.join("blobs").join(e.file_name())); // immutable, so sharing is safe
    }
    if dir.join("index.json").exists() {
        std::fs::copy(dir.join("index.json"), stage.join("index.json"))?;
    }
    let bin = cfg.self_project.as_deref().map(Address::parse).transpose()?;
    let o = crate::index::ExportOpts { site: true, all: true, archive: (max > 0).then_some(max), bin, roots, key: Some(pk_hex(key)) };
    crate::index::export(&stage, &[], &o)?;
    let (d, p) = sign_dump(&stage, key)?;
    if let Some(old) = seeded.take() {
        net.unseed(&old).await;
    }
    let old = dir.with_extension("old");
    let _ = std::fs::remove_dir_all(&old);
    std::fs::rename(&dir, &old)?;
    std::fs::rename(&stage, &dir)?;
    let _ = std::fs::remove_dir_all(&old);
    let rec = publish_pointer(net, key, &p).await;
    if let Err(e) = seed_dump(net, &dir, seeded).await {
        log(&format!("seeding the dump failed: {e:#}"));
    }
    Ok(format!("dump {} · {} files · {added} added, {refused} refused · {rec}", &p.d[..12], d.files.len()))
}

/// `gitseed indexer`: collect, verify, publish. With `once`, one pass and no server.
pub async fn indexer(net: Arc<Net>, once: bool) -> Result<()> {
    let cfg = IndexerConfig::load()?;
    let key = indexer_key(&cfg.key)?;
    let st = Arc::new(Indexer { net: net.clone(), queue: Mutex::new(BTreeSet::new()), limits: Mutex::new(Limiter::default()), wake: tokio::sync::Notify::new() });
    println!("indexer key {}  (followers: gitseed index follow {} --from http://<this host>)", fpr(&pk_hex(&key)), pk_hex(&key));
    if !once {
        let l = tokio::net::TcpListener::bind(&cfg.listen).await?;
        println!("serving the index on http://{} · announces: POST /api/announce", cfg.listen);
        let s2 = st.clone();
        let app = Router::new().route(
            "/api/announce",
            post(move |State(s): State<Arc<Indexer>>, body: String| async move {
                let a = match Address::parse(body.trim()) {
                    Ok(a) => a,
                    Err(e) => return (StatusCode::BAD_REQUEST, format!("{e:#}")),
                };
                if blocked().contains(&a.to_string()) {
                    return (StatusCode::FORBIDDEN, "blocked by this indexer".into());
                }
                let per_hour = IndexerConfig::load().map(|c| c.announces_per_hour).unwrap_or(30);
                if !s.limits.lock().unwrap().allow(&a, per_hour) {
                    return (StatusCode::TOO_MANY_REQUESTS, "rate limited: try again later".into());
                }
                s.queue.lock().unwrap().insert(a.to_string());
                s.wake.notify_one();
                (StatusCode::ACCEPTED, "queued: it is listed in the next dump if it verifies\n".into())
            }),
        );
        let app = app.with_state(s2).merge(static_router(cfg.dir()));
        tokio::spawn(async move { axum::serve(l, app).await });
    }
    let mut seeded = None;
    loop {
        match cycle(&st, &key, &mut seeded).await {
            Ok(s) => log(&s),
            Err(e) => log(&format!("✖ {e:#}")),
        }
        if once {
            return Ok(());
        }
        let mins = IndexerConfig::load().map(|c| c.interval_minutes).unwrap_or(30).max(1);
        let _ = tokio::time::timeout(Duration::from_secs(mins * 60), st.wake.notified()).await;
        tokio::time::sleep(Duration::from_secs(5)).await; // batch announces that arrive together
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dump_paths_and_signature() {
        for bad in ["../x", "/etc/passwd", "a//b", ".hidden", "a/../b", "dump.json", "x\\y", ""] {
            let k = new_key();
            let mut d = Dump { v: 1, key: pk_hex(&k), seq: 1, torrent: "a".repeat(40), files: BTreeMap::new(), sig: String::new() };
            d.files.insert(bad.into(), DumpFile { sha256: "b".repeat(64), size: 1 });
            d.sign(&k);
            assert!(d.check().is_err(), "{bad:?}");
        }
        let k = new_key();
        let mut d = Dump { v: 1, key: pk_hex(&k), seq: 1, torrent: "a".repeat(40), files: BTreeMap::new(), sig: String::new() };
        d.files.insert("blobs/x".into(), DumpFile { sha256: "b".repeat(64), size: 1 });
        d.sign(&k);
        d.check().unwrap();
        d.seq = 2;
        assert!(d.check().is_err(), "tampered dump accepted");
    }
    #[test]
    fn limiter() {
        let a = Address { root: "a".repeat(64), name: "x".into() };
        let b = Address { root: "a".repeat(64), name: "y".into() };
        let mut l = Limiter::default();
        assert!(l.allow(&a, 2));
        assert!(!l.allow(&a, 2), "same project twice within a minute");
        assert!(l.allow(&b, 2));
        assert!(!l.allow(&Address { root: "a".repeat(64), name: "z".into() }, 2), "per-key limit");
    }
}
