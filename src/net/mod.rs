//! Transports. Every blob is identified by sha256 and verified after fetching, whatever the source:
//! local store, mirrors (folders, HTTP(S), onion via proxy), then the BitTorrent swarm. Records come
//! from the DHT, mirrors, gossip and the local store.
pub mod bencode;
pub mod config;
pub mod gossip;
pub mod torrent;
pub use config::*;
pub use gossip::*;
pub use torrent::*;
use crate::prelude::*;
use std::net::SocketAddr;
use std::sync::Arc;
use std::str::FromStr;
use std::time::Duration;

pub struct Net {
    pub cfg: NetConfig,
    dht: Option<mainline::async_dht::AsyncDht>,
    swarm: tokio::sync::OnceCell<Arc<librqbit::Session>>,
    http: ureq::Agent,
    /// No network at all (static export): proofs and HTTP mirrors are not contacted.
    pub offline: bool,
}

impl Net {
    pub fn new(cfg: NetConfig) -> Result<Self> {
        let dht = if cfg.dht_on() {
            let mut b = mainline::Dht::builder();
            let mut boot = cfg.bootstrap.clone();
            if boot.is_empty() {
                // the public routers, plus nodes remembered from earlier runs and from index dumps
                boot = mainline::DEFAULT_BOOTSTRAP_NODES.iter().map(|s| s.to_string()).chain(saved_nodes()).collect();
            }
            b.bootstrap(&boot);
            if cfg.dht_server {
                b.server_mode();
            }
            let mut fixed = b.clone();
            // the fixed port belongs to the daemon; a CLI command running next to it takes any port
            let dht = match cfg.dht_port.map(|p| fixed.port(p).build()) {
                Some(Ok(d)) => d,
                _ => b.build().context("starting DHT")?,
            };
            Some(dht.as_async())
        } else {
            None
        };
        if let Some(p) = &cfg.proxy {
            ureq::Proxy::new(p).with_context(|| format!("bad proxy {p}"))?;
        }
        let http = cfg.http(60).build().into();
        Ok(Net { cfg, dht, swarm: tokio::sync::OnceCell::new(), http, offline: false })
    }

    pub fn offline() -> Self {
        let mut cfg = NetConfig::load().unwrap_or_default();
        cfg.dht = Some(false);
        cfg.mirrors.retain(|m| !m.starts_with("http"));
        let mut n = Net::new(cfg).unwrap();
        n.offline = true;
        n
    }

    /// An HTTP agent with a short timeout that honours the proxy.
    pub fn agent(&self, secs: u64) -> ureq::Agent {
        self.cfg.http(secs).build().into()
    }

    pub async fn dht_nodes(&self) -> Vec<String> {
        match &self.dht {
            Some(d) => d.to_bootstrap().await,
            None => vec![],
        }
    }

    /// Announce our HTTP mirror port on a project's gossip rendezvous.
    pub async fn announce_gossip(&self, a: &Address, port: u16) {
        if let (Some(d), Ok(id)) = (&self.dht, mainline::Id::from_bytes(gossip_id(a))) {
            let _ = tokio::time::timeout(Duration::from_secs(30), d.announce_peer(id, Some(port))).await;
        }
    }

    /// Swap signed records with other hosts of this project: pull theirs (kept if valid and newer),
    /// push ours where theirs are older. Records are self-authenticating, so peers need no trust.
    pub async fn gossip(&self, a: &Address, keys: &[String]) {
        let Some(dht) = &self.dht else { return };
        let Ok(id) = mainline::Id::from_bytes(gossip_id(a)) else { return };
        let mut peers = std::collections::BTreeSet::new();
        let mut s = dht.get_peers(id);
        use futures::StreamExt;
        let _ = tokio::time::timeout(Duration::from_secs(8), async {
            while let Some(p) = s.next().await {
                peers.extend(p);
                if peers.len() >= 8 {
                    break;
                }
            }
        })
        .await;
        for p in peers.into_iter().take(8) {
            let (agent, base, keys, a) = (self.agent(5), format!("http://{p}"), keys.to_vec(), a.clone());
            let _ = tokio::task::spawn_blocking(move || gossip_with(&agent, &base, &a, &keys)).await;
        }
    }

    // ----- DHT -----

    pub async fn dht_get(&self, pk: &str, salt: &[u8]) -> Option<Record> {
        let dht = self.dht.as_ref()?;
        let k: [u8; 32] = hex::decode(pk).ok()?.try_into().ok()?;
        let item = tokio::time::timeout(Duration::from_secs(20), dht.get_mutable_most_recent(&k, Some(salt))).await.ok()??;
        let r = Record::from_item(&item);
        r.verify().ok()?;
        Some(r)
    }

    pub async fn dht_put(&self, r: &Record) -> Result<()> {
        let dht = self.dht.as_ref().ok_or_else(|| anyhow!("DHT disabled"))?;
        tokio::time::timeout(Duration::from_secs(60), dht.put_mutable(r.item()?, None)).await.map_err(|_| anyhow!("DHT put timed out"))?.map_err(|e| anyhow!("DHT put: {e}"))?;
        Ok(())
    }

    /// Best record for (pk, salt) from every source we know: DHT, local store, mirrors.
    pub async fn record(&self, pk: &str, salt: &[u8]) -> Option<Record> {
        let mut best = local_record(pk, salt);
        let mut consider = |r: Record| {
            if r.verify().is_ok() && r.k == pk && hex::decode(&r.salt).ok().as_deref() == Some(salt) && best.as_ref().is_none_or(|b| r.seq > b.seq) {
                best = Some(r);
            }
        };
        if let Some(r) = self.dht_get(pk, salt).await {
            consider(r);
        }
        for m in self.cfg.mirrors.clone() {
            if let Ok(idx) = self.mirror_index(&m) {
                for r in idx.records {
                    consider(r);
                }
            }
        }
        if let Some(b) = &best {
            let _ = store_record(b);
        }
        best
    }

    pub async fn dht_peer_count(&self, ih: &str) -> usize {
        let Some(dht) = &self.dht else { return 0 };
        let Ok(id) = mainline::Id::from_bytes(<[u8; 20]>::try_from(hex::decode(ih).unwrap_or_default().as_slice()).unwrap_or([0; 20])) else { return 0 };
        let mut s = dht.get_peers(id);
        let mut set = std::collections::HashSet::new();
        use futures::StreamExt;
        let _ = tokio::time::timeout(Duration::from_secs(15), async {
            while let Some(peers) = s.next().await {
                set.extend(peers);
            }
        })
        .await;
        set.len()
    }

    // ----- mirrors -----

    pub fn mirror_get(&self, base: &str, rel: &str, max: u64) -> Result<Vec<u8>> {
        if base.starts_with("http://") || base.starts_with("https://") {
            ensure!(!self.offline, "offline");
            let url = format!("{}/{rel}", base.trim_end_matches('/'));
            let mut r = self.http.get(&url).call().with_context(|| format!("GET {url}"))?;
            Ok(r.body_mut().with_config().limit(max).read_to_vec()?)
        } else {
            let p = Path::new(base).join(rel);
            ensure!(std::fs::metadata(&p)?.len() <= max, "mirror file too large");
            Ok(std::fs::read(p)?)
        }
    }

    pub fn mirror_index(&self, base: &str) -> Result<MirrorIndex> {
        Ok(serde_json::from_slice(&self.mirror_get(base, "index.json", 64 << 20)?)?)
    }

    // ----- swarm -----

    pub async fn swarm(&self) -> Result<Arc<librqbit::Session>> {
        self.swarm
            .get_or_try_init(|| async {
                let c = &self.cfg;
                let mut opts = librqbit::SessionOptions {
                    persistence: None,
                    fastresume: false,
                    disable_trackers: true,
                    bind_device_name: c.bind_interface.clone(),
                    listen: Some(librqbit::ListenerOptions {
                        listen_addr: (std::net::Ipv4Addr::UNSPECIFIED, c.port).into(),
                        ipv4_only: true,
                        ..Default::default()
                    }),
                    connect: Some(librqbit::ConnectionOptions { proxy_url: c.proxy.clone(), ..Default::default() }),
                    ipv4_only: true,
                    disable_local_service_discovery: !c.dht_on(),
                    ..Default::default()
                };
                if !c.dht_on() || c.swarm_dht == Some(false) {
                    opts.dht = None;
                } else if !c.bootstrap.is_empty() {
                    opts.dht = Some(librqbit::DhtSessionConfig { bootstrap_addrs: Some(c.bootstrap.clone()), port: None, persistence: None });
                }
                opts.ratelimits.upload_bps = c.up_kbps.and_then(|k| std::num::NonZeroU32::new(k.saturating_mul(1024)));
                opts.ratelimits.download_bps = c.down_kbps.and_then(|k| std::num::NonZeroU32::new(k.saturating_mul(1024)));
                librqbit::Session::new_with_opts(home().join("blobs"), opts).await
            })
            .await
            .cloned()
    }

    fn peers(&self) -> Option<Vec<SocketAddr>> {
        let v: Vec<SocketAddr> = self.cfg.peers.iter().filter_map(|p| p.parse().ok()).collect();
        (!v.is_empty()).then_some(v)
    }

    /// Start seeding a blob that is in the local store.
    pub async fn seed(&self, sha: &str) -> Result<()> {
        let path = blob_path(sha);
        let (_, bytes) = torrent_for(&path, sha)?;
        let s = self.swarm().await?;
        s.add_torrent(
            librqbit::AddTorrent::TorrentFileBytes(bytes.into()),
            Some(librqbit::AddTorrentOptions { overwrite: true, output_folder: Some(home().join("blobs").to_string_lossy().into()), initial_peers: self.peers(), ..Default::default() }),
        )
        .await?;
        Ok(())
    }

    pub async fn unseed(&self, ih: &str) {
        if let (Some(s), Ok(id)) = (self.swarm.get(), librqbit::dht::Id20::from_str(ih)) {
            let _ = s.delete(librqbit::api::TorrentIdOrHash::Hash(id), false).await;
        }
    }

    /// Seed a (multi-file) torrent whose files already sit under `dir`.
    pub async fn seed_torrent(&self, bytes: Vec<u8>, dir: &Path) -> Result<()> {
        let s = self.swarm().await?;
        s.add_torrent(
            librqbit::AddTorrent::TorrentFileBytes(bytes.into()),
            Some(librqbit::AddTorrentOptions { overwrite: true, output_folder: Some(dir.to_string_lossy().into()), initial_peers: self.peers(), ..Default::default() }),
        )
        .await?;
        Ok(())
    }

    /// Download a whole torrent into `dir` (files already there are re-checked and reused).
    pub async fn swarm_get(&self, ih: &str, dir: &Path, t: Duration) -> Result<()> {
        ensure!(self.cfg.dht_on() || self.peers().is_some(), "no swarm sources (DHT off and no peers configured)");
        self.swarm_try(ih, dir, t).await
    }

    /// Torrent metadata (the bencoded info dict) of an infohash, from peers; nothing is downloaded.
    pub async fn torrent_info(&self, ih: &str, t: Duration) -> Option<crate::net::bencode::Value> {
        let s = self.swarm().await.ok()?;
        let opts = librqbit::AddTorrentOptions { list_only: true, initial_peers: self.peers(), ..Default::default() };
        let r = tokio::time::timeout(t, s.add_torrent(librqbit::AddTorrent::Url(format!("magnet:?xt=urn:btih:{ih}").into()), Some(opts))).await.ok()?.ok()?;
        let librqbit::AddTorrentResponse::ListOnly(l) = r else { return None };
        crate::net::bencode::decode(&l.torrent_bytes).ok()?.get("info").cloned()
    }

    /// One download attempt; the whole thing (magnet metadata resolution included) is time-boxed.
    async fn swarm_try(&self, ih: &str, dir: &Path, t: Duration) -> Result<()> {
        let s = self.swarm().await?;
        let magnet = format!("magnet:?xt=urn:btih:{ih}");
        let opts = librqbit::AddTorrentOptions { overwrite: true, output_folder: Some(dir.to_string_lossy().into()), initial_peers: self.peers(), ..Default::default() };
        let res = tokio::time::timeout(t, async {
            let h = s.add_torrent(librqbit::AddTorrent::Url(magnet.into()), Some(opts)).await?.into_handle().ok_or_else(|| anyhow!("torrent not added"))?;
            let r = h.wait_until_completed().await;
            Ok::<_, anyhow::Error>((h.id(), r))
        })
        .await;
        match res {
            Ok(Ok((id, r))) => {
                let _ = s.delete(librqbit::api::TorrentIdOrHash::Id(id), false).await;
                r
            }
            Ok(Err(e)) => Err(e),
            Err(_) => {
                if let Ok(id) = librqbit::dht::Id20::from_str(ih) {
                    let _ = s.delete(librqbit::api::TorrentIdOrHash::Hash(id), false).await;
                }
                bail!("timed out")
            }
        }
    }

    /// Retry until `timeout`: peers (and the seeder itself) may appear later.
    async fn swarm_fetch(&self, b: &Blob, timeout: Duration) -> Result<()> {
        ensure!(self.cfg.dht_on() || self.peers().is_some(), "no swarm sources (DHT off and no peers configured)");
        let dir = home().join("tmp").join(format!("dl-{}", b.sha256));
        let deadline = tokio::time::Instant::now() + timeout;
        let mut last = anyhow!("no attempt");
        while tokio::time::Instant::now() < deadline {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir)?;
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            match self.swarm_try(&b.ih, &dir, left.min(Duration::from_secs(20))).await {
                Ok(()) => {
                    adopt_file(&dir.join(&b.sha256), &b.sha256)?;
                    let _ = std::fs::remove_dir_all(&dir);
                    return Ok(());
                }
                Err(e) => last = e,
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        bail!("no peers delivered {} within {timeout:?} ({last:#})", &b.sha256[..12])
    }

    /// Get a blob into the local store from any source; always verified by sha256.
    pub async fn fetch(&self, b: &Blob, webseeds: &[String]) -> Result<()> {
        ensure!(is_hex(&b.sha256, 64) && is_hex(&b.ih, 40), "malformed hash");
        if has_blob(&b.sha256) {
            return Ok(());
        }
        let mut errs = vec![];
        let mut sources: Vec<String> = self.cfg.mirrors.clone();
        sources.extend(webseeds.iter().cloned());
        for m in sources {
            let r = self.mirror_get(&m, &format!("blobs/{}", b.sha256), b.size.max(1)).and_then(|bytes| {
                ensure!(sha256_hex(&bytes) == b.sha256, "mirror {m} served corrupt data");
                put_blob(&bytes).map(|_| ())
            });
            match r {
                Ok(()) => return Ok(()),
                Err(e) => errs.push(format!("{m}: {e:#}")),
            }
        }
        let t = Duration::from_secs(std::env::var("GITSEED_SWARM_TIMEOUT").ok().and_then(|s| s.parse().ok()).unwrap_or(120));
        match self.swarm_fetch(b, t).await {
            Ok(()) => Ok(()),
            Err(e) => {
                errs.push(format!("swarm: {e:#}"));
                bail!("could not fetch {}:\n  {}\nhint: a host may seed only some branches/tags — try `--ref <tag or branch>`, another mirror (GITSEED_MIRRORS), or the DHT", &b.sha256[..12], errs.join("\n  "))
            }
        }
    }

    /// Fetch a small signed document (policy/manifest) by hash, size-capped.
    pub async fn fetch_doc(&self, p: &Pointer, webseeds: &[String]) -> Result<Vec<u8>> {
        if !has_blob(&p.d) {
            self.fetch(&Blob { sha256: p.d.clone(), size: 8 << 20, ih: p.ih.clone() }, webseeds).await?;
        }
        get_blob(&p.d)
    }
}
