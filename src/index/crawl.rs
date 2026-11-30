//! BEP51 crawl: find gitseed projects on the Mainline DHT with no submission at all.
//! 1. Ask DHT nodes for samples of the infohashes they store (`sample_infohashes`), walking the
//!    nodes each answer names.
//! 2. Fetch each sample's torrent metadata from its peers. gitseed documents are single-file
//!    torrents named by their own sha256, so most foreign torrents are dropped on metadata alone.
//! 3. Download small candidates (checked against that sha256) and keep the ones that are signed
//!    manifests or policies. The indexer then resolves and verifies the project like any announce.
use crate::net::bencode::{self, Value};
use crate::prelude::*;
use crate::net::{Net};
use std::collections::{VecDeque};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

pub fn sample_query(tid: &[u8], id: &[u8; 20], target: &[u8; 20]) -> Vec<u8> {
    bencode::encode(&Value::dict(&[
        ("a", Value::dict(&[("id", Value::Bytes(id.to_vec())), ("target", Value::Bytes(target.to_vec()))])),
        ("q", Value::str("sample_infohashes")),
        ("t", Value::Bytes(tid.to_vec())),
        ("y", Value::str("q")),
    ]))
}

#[derive(Debug, Default, PartialEq)]
pub struct Reply {
    pub tid: Vec<u8>,
    pub nodes: Vec<SocketAddrV4>,
    pub samples: Vec<[u8; 20]>,
}

/// Parse a KRPC response. Nodes that don't speak BEP51 still return `nodes`, which we walk.
pub fn parse_reply(b: &[u8]) -> Result<Reply> {
    let v = bencode::decode(b)?;
    ensure!(v.get("y").and_then(Value::bytes) == Some(b"r"), "not a response");
    let r = v.get("r").ok_or_else(|| anyhow!("no r"))?;
    let mut out = Reply { tid: v.get("t").and_then(Value::bytes).unwrap_or_default().to_vec(), ..Default::default() };
    if let Some(n) = r.get("nodes").and_then(Value::bytes) {
        for c in n.chunks_exact(26) {
            let ip = Ipv4Addr::new(c[20], c[21], c[22], c[23]);
            let port = u16::from_be_bytes([c[24], c[25]]);
            if port != 0 && !ip.is_unspecified() {
                out.nodes.push(SocketAddrV4::new(ip, port));
            }
        }
    }
    if let Some(s) = r.get("samples").and_then(Value::bytes) {
        out.samples = s.chunks_exact(20).map(|c| c.try_into().unwrap()).collect();
    }
    Ok(out)
}

/// Walk the DHT collecting infohash samples until `budget` runs out.
pub async fn sample(seeds: Vec<SocketAddr>, budget: Duration) -> BTreeSet<[u8; 20]> {
    let mut got = BTreeSet::new();
    let Ok(sock) = tokio::net::UdpSocket::bind("0.0.0.0:0").await else { return got };
    let id: [u8; 20] = rand::random();
    let mut queue: VecDeque<SocketAddr> = seeds.into_iter().collect();
    let mut asked = BTreeSet::new();
    let deadline = tokio::time::Instant::now() + budget;
    let mut buf = vec![0u8; 2048];
    while tokio::time::Instant::now() < deadline && asked.len() < 5000 {
        let mut sent = 0;
        while let Some(n) = queue.pop_front() {
            if asked.insert(n) {
                let tid: [u8; 2] = rand::random();
                let _ = sock.send_to(&sample_query(&tid, &id, &rand::random()), n).await;
                sent += 1;
                if sent == 32 {
                    break;
                }
            }
        }
        if sent == 0 {
            break;
        }
        let window = tokio::time::Instant::now() + Duration::from_millis(1500);
        while let Ok(Ok((n, _))) = tokio::time::timeout_at(window.min(deadline), sock.recv_from(&mut buf)).await {
            if let Ok(r) = parse_reply(&buf[..n]) {
                got.extend(r.samples);
                queue.extend(r.nodes.into_iter().map(SocketAddr::V4).filter(|a| !asked.contains(a)));
            }
        }
    }
    got
}

/// Is this infohash a gitseed manifest or policy? Returns the project it belongs to.
pub async fn check(net: &Net, ih: &str) -> Option<Address> {
    let info = net.torrent_info(ih, Duration::from_secs(10)).await?;
    let name = String::from_utf8(info.get("name")?.bytes()?.to_vec()).ok()?;
    let len = info.get("length")?.int()?;
    if !is_hex(&name, 64) || info.get("files").is_some() || !(2..=1 << 20).contains(&len) {
        return None;
    }
    net.fetch(&Blob { sha256: name.clone(), size: len as u64, ih: ih.into() }, &[]).await.ok()?;
    let b = get_blob(&name).ok()?;
    if let Ok(m) = serde_json::from_slice::<Manifest>(&b) {
        m.check().ok()?;
        return Some(Address { root: m.root, name: m.name });
    }
    let p: Policy = serde_json::from_slice(&b).ok()?;
    p.check().ok()?;
    Some(Address { root: p.root, name: p.name })
}

fn seen_path() -> std::path::PathBuf {
    home().join("crawl-seen.txt")
}

/// One crawl pass: sample, then check candidates not seen before (bounded per pass).
pub async fn run(net: &Net, budget: Duration) -> Vec<Address> {
    if net.cfg.proxy.is_some() || !net.cfg.dht_on() {
        // UDP cannot go through the SOCKS proxy; crawling would reveal this host
        if std::env::var("GITSEED_CRAWL_EXTRA").is_err() {
            return vec![];
        }
    }
    let mut seeds: Vec<SocketAddr> = net.dht_nodes().await.iter().chain(saved_nodes().iter()).filter_map(|s| s.parse().ok()).collect();
    seeds.dedup();
    let mut ihs: Vec<String> = if net.cfg.dht_on() && net.cfg.proxy.is_none() { sample(seeds, budget / 2).await.iter().map(hex::encode).collect() } else { vec![] };
    // test hook: infohashes to check as if a DHT node had sampled them
    ihs.extend(std::env::var("GITSEED_CRAWL_EXTRA").unwrap_or_default().split(',').filter(|s| is_hex(s, 40)).map(String::from));
    let mut seen: BTreeSet<String> = std::fs::read_to_string(seen_path()).unwrap_or_default().lines().map(String::from).collect();
    let todo: Vec<String> = ihs.into_iter().filter(|i| !seen.contains(i)).take(200).collect();
    use futures::StreamExt;
    let found: Vec<Option<Address>> = futures::stream::iter(todo.iter().map(|ih| check(net, ih))).buffer_unordered(8).collect().await;
    seen.extend(todo);
    let keep: Vec<String> = seen.into_iter().rev().take(100_000).collect();
    let _ = std::fs::write(seen_path(), keep.join("\n"));
    let mut out: Vec<Address> = found.into_iter().flatten().collect();
    out.sort_by_key(|a| a.to_string());
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn krpc_roundtrip() {
        let q = sample_query(b"aa", &[1; 20], &[2; 20]);
        assert!(bencode::decode(&q).is_ok());
        let mut nodes = vec![9u8; 20];
        nodes.extend_from_slice(&[10, 0, 0, 1, 0x1a, 0xe1]);
        let r = Value::dict(&[
            ("r", Value::dict(&[("id", Value::Bytes(vec![0; 20])), ("nodes", Value::Bytes(nodes)), ("samples", Value::Bytes(vec![7; 40])), ("num", Value::Int(2))])),
            ("t", Value::str("aa")),
            ("y", Value::str("r")),
        ]);
        let p = parse_reply(&bencode::encode(&r)).unwrap();
        assert_eq!(p.nodes, vec![SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 1), 6881)]);
        assert_eq!(p.samples, vec![[7; 20], [7; 20]]);
        assert!(parse_reply(b"d1:y1:qe").is_err());
    }
}
