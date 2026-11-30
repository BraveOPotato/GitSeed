//! Identity proof addresses: which URLs and DNS names count as proof.
use crate::prelude::*;

/// The host part of a proof URL (what the user is told they can trust).
pub fn proof_domain(url: &str) -> String {
    if let Some(d) = url.strip_prefix("dns:") {
        return d.to_string();
    }
    url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or("").to_string()
}

pub fn proof_url_ok(url: &str) -> Result<(), String> {
    if let Some(d) = url.strip_prefix("dns:") {
        // a TXT record at _gitseed.<domain>: only the domain's owner can set it
        let ok = d.contains('.') && d.len() <= 253 && d == d.to_lowercase() && d.split('.').all(|l| !l.is_empty() && l.len() <= 63 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
        return if ok { Ok(()) } else { Err("dns proof must be dns:<lowercase domain>".into()) };
    }
    let dom = proof_domain(url);
    let host = if dom.starts_with('[') { dom.split(']').next().unwrap_or("").to_string() + "]" } else { dom.split(':').next().unwrap_or("").to_string() };
    let loopback = ["127.0.0.1", "localhost", "[::1]"].contains(&host.as_str()); // testing only
    let ok_host = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-[]:".contains(c)) && dom == dom.to_lowercase();
    if !ok_host {
        return Err("proof host must be a plain lowercase domain".into());
    }
    if url == format!("https://{dom}/.well-known/gitseed") || (loopback && url == format!("http://{dom}/.well-known/gitseed")) {
        Ok(())
    } else {
        Err("proofs must be exactly https://<your-domain>/.well-known/gitseed (a page anyone can comment on proves nothing)".into())
    }
}
