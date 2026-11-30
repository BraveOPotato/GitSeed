//! Network settings shared by the client and the seeder (`config.toml`).
use crate::prelude::*;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct NetConfig {
    /// Mirrors to try: local directories or http(s):// base URLs (static mirror layout).
    pub mirrors: Vec<String>,
    /// Extra BitTorrent peers to always try (ip:port).
    pub peers: Vec<String>,
    /// socks5://host:port for ALL outgoing traffic (HTTP and BitTorrent). Note: DHT (UDP) cannot use SOCKS;
    /// set `dht = false` to keep all traffic on the proxy.
    pub proxy: Option<String>,
    /// Bind BitTorrent to this interface (e.g. a VPN's wg0).
    pub bind_interface: Option<String>,
    /// Use the Mainline DHT (default true).
    pub dht: Option<bool>,
    /// DHT bootstrap nodes (host:port). Defaults to the public ones.
    pub bootstrap: Vec<String>,
    /// TCP port for BitTorrent (0 = random).
    pub port: u16,
    /// UDP port for the Mainline DHT (default random).
    pub dht_port: Option<u16>,
    /// Answer DHT queries from the start (always-on seeders and indexers) instead of waiting to
    /// learn that this host is reachable.
    pub dht_server: bool,
    /// Let the BitTorrent engine run its own DHT node for peer discovery (default true). Turn off
    /// only on small private networks, where its nodes (which store no BEP44 records) crowd out ours.
    pub swarm_dht: Option<bool>,
    pub up_kbps: Option<u32>,
    pub down_kbps: Option<u32>,
    /// Indexer URLs that `publish` (and `gitseed announce`) tell about your projects.
    pub announce: Vec<String>,
    /// Where `gitseed self-update` looks for signed gitseed releases (a gitseed:// address).
    pub self_update: Option<String>,
}

impl NetConfig {
    /// HTTP client settings every request shares: the proxy (all traffic goes through it) and a
    /// timeout. Callers add what is special to them (no redirects for proofs, readable 4xx bodies).
    pub fn http(&self, secs: u64) -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
        ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(secs))).http_status_as_error(true).proxy(self.proxy.as_deref().and_then(|p| ureq::Proxy::new(p).ok()))
    }

    pub fn load() -> Result<Self> {
        let p = home().join("config.toml");
        let mut c: NetConfig = match std::fs::read_to_string(&p) {
            Ok(s) => toml::from_str(&s).with_context(|| format!("parsing {}", p.display()))?,
            Err(_) => NetConfig::default(),
        };
        if let Ok(b) = std::env::var("GITSEED_BOOTSTRAP") {
            c.bootstrap = b.split(',').filter(|s| !s.is_empty()).map(String::from).collect();
        }
        if let Ok(m) = std::env::var("GITSEED_MIRRORS") {
            c.mirrors.extend(m.split(',').filter(|s| !s.is_empty()).map(String::from));
        }
        if let Ok(p) = std::env::var("GITSEED_PEERS") {
            c.peers.extend(p.split(',').filter(|s| !s.is_empty()).map(String::from));
        }
        if std::env::var("GITSEED_NO_DHT").is_ok() {
            c.dht = Some(false);
        }
        // followed index dumps have the mirror layout: they are offline sources for everything they carry
        if let Ok(rd) = std::fs::read_dir(home().join("indexes")) {
            let mut dirs: Vec<String> = rd.flatten().map(|e| e.path()).filter(|p| p.join("index.json").exists()).map(|p| p.to_string_lossy().into_owned()).collect();
            dirs.sort();
            c.mirrors.extend(dirs);
        }
        Ok(c)
    }
    pub fn dht_on(&self) -> bool {
        self.dht.unwrap_or(true)
    }
}
