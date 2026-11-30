//! Checking identity proofs: a web page or a DNS TXT record that lists the key.
use crate::prelude::*;
use crate::net::{Net};

/// TXT strings of `name`, asked of the system resolver over UDP. Answers are parsed defensively.
pub fn dns_txt(name: &str) -> Result<Vec<String>, String> {
    let ns = std::fs::read_to_string("/etc/resolv.conf")
        .ok()
        .and_then(|s| s.lines().find_map(|l| l.trim().strip_prefix("nameserver").map(|x| x.trim().to_string())))
        .unwrap_or_else(|| "127.0.0.53".into());
    let ip: std::net::IpAddr = ns.parse().map_err(|_| format!("bad nameserver {ns}"))?;
    let sock = std::net::UdpSocket::bind(if ip.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" }).map_err(|e| e.to_string())?;
    sock.set_read_timeout(Some(std::time::Duration::from_secs(5))).map_err(|e| e.to_string())?;
    let id: u16 = rand::random();
    let mut q = id.to_be_bytes().to_vec();
    q.extend_from_slice(&[1, 0, 0, 1, 0, 0, 0, 0, 0, 0]); // RD, 1 question
    for l in name.trim_end_matches('.').split('.') {
        q.push(l.len() as u8);
        q.extend_from_slice(l.as_bytes());
    }
    q.extend_from_slice(&[0, 0, 16, 0, 1]); // TXT, IN
    sock.send_to(&q, (ip, 53)).map_err(|e| e.to_string())?;
    let mut buf = [0u8; 4096];
    let n = sock.recv(&mut buf).map_err(|e| format!("DNS: {e}"))?;
    parse_txt_answer(&buf[..n], id)
}

pub fn parse_txt_answer(b: &[u8], id: u16) -> Result<Vec<String>, String> {
    let bad = || "malformed DNS answer".to_string();
    let u16at = |i: usize| b.get(i..i + 2).map(|x| u16::from_be_bytes([x[0], x[1]])).ok_or_else(bad);
    if u16at(0)? != id {
        return Err("DNS answer id mismatch".into());
    }
    let flags = u16at(2)?;
    if flags & 0x0200 != 0 {
        return Err("DNS answer truncated".into());
    }
    match flags & 0xf {
        0 => {}
        3 => return Err("no such DNS name".into()),
        r => return Err(format!("DNS error {r}")),
    }
    let (qd, an) = (u16at(4)?, u16at(6)?);
    let skip_name = |mut i: usize| -> Result<usize, String> {
        for _ in 0..128 {
            let l = *b.get(i).ok_or_else(bad)?;
            if l == 0 {
                return Ok(i + 1);
            }
            if l & 0xc0 == 0xc0 {
                return Ok(i + 2);
            }
            i += 1 + l as usize;
        }
        Err(bad())
    };
    let mut i = 12;
    for _ in 0..qd {
        i = skip_name(i)? + 4;
    }
    let mut out = vec![];
    for _ in 0..an {
        i = skip_name(i)?;
        let (typ, len) = (u16at(i)?, u16at(i + 8)? as usize);
        let data = b.get(i + 10..i + 10 + len).ok_or_else(bad)?;
        i += 10 + len;
        if typ == 16 {
            let (mut j, mut s) = (0, vec![]);
            while j < data.len() {
                let l = data[j] as usize;
                s.extend_from_slice(data.get(j + 1..j + 1 + l).ok_or_else(bad)?);
                j += 1 + l;
            }
            out.push(String::from_utf8_lossy(&s).into_owned());
        }
    }
    Ok(out)
}

pub async fn check_proof(net: &Net, url: &str, roots: &[String]) -> Result<(), String> {
    proof_url_ok(url)?;
    if net.offline {
        return Err("not checked (offline export)".into());
    }
    if let Some(d) = url.strip_prefix("dns:") {
        if net.cfg.proxy.is_some() {
            return Err("DNS proofs are not checked through a proxy (the lookup would bypass it)".into());
        }
        let name = format!("_gitseed.{d}");
        let txt = tokio::task::spawn_blocking(move || dns_txt(&name)).await.map_err(|e| e.to_string())??;
        return key_listed(&txt.join("\n"), roots);
    }
    let u = url.to_string();
    let agent: ureq::Agent = net.cfg.http(15).max_redirects(0).build().into();
    let body = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let mut r = agent.get(&u).call().map_err(|e| e.to_string())?;
        r.body_mut().with_config().limit(1 << 16).read_to_string().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    key_listed(&body, roots)
}

pub(crate) fn key_listed(body: &str, roots: &[String]) -> Result<(), String> {
    // the key must stand on its own line: `gitseed key: <hex>` (or just `<hex>`)
    let lines: Vec<String> = body.lines().map(|l| l.trim().to_lowercase()).collect();
    if lines.iter().any(|l| roots.iter().any(|r| *l == *r || *l == format!("gitseed key: {r}"))) {
        return Ok(());
    }
    let others: Vec<String> = lines.iter().filter_map(|l| l.strip_prefix("gitseed key: ")).map(|k| fpr(k.trim())).collect();
    if others.is_empty() {
        Err("the page does not list this project's key (expected a line `gitseed key: <key>`)".into())
    } else {
        Err(format!("the page lists a DIFFERENT key ({}) — this publisher is not the owner of that domain", others.join(", ")))
    }
}
