//! Resolving an address to the newest valid policy and manifest, and judging authorship.
//! Everything here is computed locally; indexes and mirrors are never trusted for verdicts.
pub mod attest;
pub mod findings;
pub mod proofs;
pub mod resolve;
pub mod verdicts;
pub use attest::*;
pub use findings::*;
pub use proofs::*;
pub use resolve::*;
pub use verdicts::*;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub enum Identity {
    /// A domain the author controls publishes this key at /.well-known/gitseed (checked just now).
    Verified(Vec<String>),
    /// Seen and accepted before on this machine (trust on first use); no proof.
    Pinned,
    /// Never seen and no proof. Could be anyone.
    Unknown,
}

impl Identity {
    pub fn word(&self) -> &'static str {
        match self {
            Identity::Verified(_) => "verified",
            Identity::Pinned => "pinned",
            Identity::Unknown => "unknown",
        }
    }
}

pub struct Resolved {
    pub addr: Address,
    pub policy: Policy,
    pub policy_sha: String,
    pub manifest: Option<Manifest>,
    pub manifest_sha: Option<String>,
    pub identity: Identity,
    pub proof_results: Vec<(String, Result<(), String>)>,
    /// Problems that must stop a checkout (moved tags, changed release files, rollbacks...).
    pub failures: Vec<Failure>,
    /// Things a careful user should look at before updating.
    pub warnings: Vec<String>,
    pub pin: Pin,
    /// Root keys in the rotation chain (oldest first).
    pub roots: Vec<String>,
}

/// Combine what is on disk with what this process accepted. What was seen first wins (tags and
/// release files are immutable), history only grows, trust is never lost, and the newest snapshot
/// is kept (never rolled back).
pub fn merge_pin(p: &mut Pin, disk: Pin) {
    let mut tags = disk.tags;
    for (k, v) in std::mem::take(&mut p.tags) {
        tags.entry(k).or_insert(v);
    }
    p.tags = tags;
    let mut assets = disk.assets;
    for (k, v) in std::mem::take(&mut p.assets) {
        assets.entry(k).or_insert(v);
    }
    p.assets = assets;
    let mut history = disk.history;
    for h in std::mem::take(&mut p.history) {
        if !history.contains(&h) {
            history.push(h);
        }
    }
    p.history = history;
    p.trusted |= disk.trusted;
    p.pinned_at = p.pinned_at.min(disk.pinned_at);
    if disk.manifest_seq > p.manifest_seq {
        (p.manifest, p.manifest_seq) = (disk.manifest, disk.manifest_seq);
    }
    if disk.policy_seq > p.policy_seq {
        (p.policy, p.policy_seq) = (disk.policy, disk.policy_seq);
    }
}

impl Resolved {
    /// The failures, one per line or joined by `sep`.
    pub fn failure_text(&self, sep: &str) -> String {
        failure_text(&self.failures, sep)
    }

    /// Record what we accepted (never forgets tags, release files or history).
    pub fn accept(&mut self, trusted: bool) -> Result<()> {
        let p = &mut self.pin;
        p.policy = self.policy_sha.clone();
        p.policy_seq = self.policy.seq;
        if let (Some(m), Some(s)) = (&self.manifest, &self.manifest_sha) {
            p.manifest = Some(s.clone());
            p.manifest_seq = m.seq;
            for (r, e) in &m.refs {
                if r.starts_with("refs/tags/") {
                    p.tags.entry(r.clone()).or_insert(e.sha.clone());
                }
            }
            for a in &m.assets {
                p.assets.entry(format!("{}/{}", a.tag, a.path)).or_insert(a.blob.sha256.clone());
            }
            if !p.history.contains(s) {
                p.history.push(s.clone());
            }
        }
        p.trusted |= trusted || matches!(self.identity, Identity::Verified(_));
        // another gitseed process may have accepted something since this one started resolving
        let addr = self.addr.clone();
        with_lock(&pin_path(&addr), || {
            if let Some(disk) = load_pin(&addr)? {
                merge_pin(p, disk);
            }
            save_pin(&addr, p)
        })
    }

    pub fn signer_label(&self, key: &str) -> String {
        label(&self.policy, key)
    }
}

pub(crate) fn label(p: &Policy, key: &str) -> String {
    match p.maintainers.iter().find(|m| m.key == key) {
        Some(m) if !m.label.is_empty() => format!("{} ({})", m.label, &fpr(key)[..9]),
        _ => fpr(key),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::policy::tests::policy;

    #[test]
    fn pins_merge_without_losing_or_rolling_back() {
        let disk = Pin { tags: [("refs/tags/v1".into(), "a".into())].into(), history: vec!["h1".into()], manifest: Some("h1".into()), manifest_seq: 5, trusted: true, pinned_at: 1, ..Default::default() };
        let mut mine = Pin { tags: [("refs/tags/v1".into(), "EVIL".into()), ("refs/tags/v2".into(), "b".into())].into(), history: vec!["h0".into()], manifest: Some("h0".into()), manifest_seq: 3, pinned_at: 9, ..Default::default() };
        merge_pin(&mut mine, disk);
        assert_eq!(mine.tags["refs/tags/v1"], "a", "first-seen tag wins");
        assert_eq!(mine.tags["refs/tags/v2"], "b");
        assert_eq!(mine.history, vec!["h1".to_string(), "h0".into()]);
        assert_eq!((mine.manifest.as_deref(), mine.manifest_seq), (Some("h1"), 5), "no rollback");
        assert!(mine.trusted && mine.pinned_at == 1);
    }

    #[test]
    fn scoped_and_revoked_maintainers() {
        let (r, n, ci) = (new_key(), new_key(), new_key());
        let mut p = policy(&r, &n, &r, 1);
        p.maintainers.push(Maintainer { key: pk_hex(&ci), label: "ci".into(), scope: Some("refs/tags/v*".into()), expires: None });
        p.sign(&r);
        let roots = vec![pk_hex(&r)];
        let mk = |k: &ed25519_dalek::SigningKey, refs: &[(&str, char)], seq, prev: Option<&Manifest>| {
            let mut m = Manifest { v: 1, root: pk_hex(&r), name: "demo".into(), signer: pk_hex(k), seq, prev: prev.map(|p| sha256_hex(&p.to_blob())), ..Default::default() };
            for (n, c) in refs {
                m.refs.insert(n.to_string(), RefEntry { sha: c.to_string().repeat(40), segs: vec![] });
            }
            m.sign(k);
            m
        };
        let base = mk(&r, &[("refs/heads/main", 'a')], 1, None);
        let store: std::cell::RefCell<Vec<Manifest>> = std::cell::RefCell::new(vec![base.clone()]);
        let lookup = |s: &str| store.borrow().iter().find(|m| sha256_hex(&m.to_blob()) == s).cloned();
        manifest_ok(&base, &p, &roots, &[], &lookup, 8).unwrap();
        // CI key may add a tag...
        let tag = mk(&ci, &[("refs/heads/main", 'a'), ("refs/tags/v1", 'b')], 2, Some(&base));
        manifest_ok(&tag, &p, &roots, &[], &lookup, 8).unwrap();
        // ...but not move main
        let evil = mk(&ci, &[("refs/heads/main", 'c')], 3, Some(&base));
        assert!(manifest_ok(&evil, &p, &roots, &[], &lookup, 8).is_err());
        // ...not even by forging its own baseline (a CI-signed "prev" that already has the evil main)
        let fake_prev = mk(&ci, &[("refs/heads/main", 'c')], 2, None);
        store.borrow_mut().push(fake_prev.clone());
        let sneaky = mk(&ci, &[("refs/heads/main", 'c'), ("refs/tags/v2", 'd')], 3, Some(&fake_prev));
        assert!(manifest_ok(&sneaky, &p, &roots, &[], &lookup, 8).is_err(), "scoped key escaped via forged prev");
        // a revoked key can't mint new (backdated) snapshots, but its old ones stay valid
        let mut p2 = p.clone();
        p2.revoked.push(Revoked { key: pk_hex(&ci), after: 100 });
        p2.maintainers.retain(|m| m.key != pk_hex(&ci));
        let old = mk(&ci, &[("refs/heads/main", 'a'), ("refs/tags/v1", 'b')], 2, Some(&base));
        let old_sha = sha256_hex(&old.to_blob());
        assert!(manifest_ok(&old, &p2, &roots, &[old_sha.clone()], &lookup, 8).is_ok());
        let minted = mk(&ci, &[("refs/heads/main", 'z')], 99, Some(&base));
        assert!(manifest_ok(&minted, &p2, &roots, &[old_sha], &lookup, 8).is_err(), "revoked key minted a snapshot");
        // a stranger can't publish at all
        let s = new_key();
        assert!(manifest_ok(&mk(&s, &[("refs/heads/main", 'c')], 3, None), &p, &roots, &[], &lookup, 8).is_err());
    }

    #[test]
    fn proof_rules() {
        assert!(proof_url_ok("https://example.org/.well-known/gitseed").is_ok());
        assert!(proof_url_ok("http://127.0.0.1:8000/.well-known/gitseed").is_ok());
        assert!(proof_url_ok("http://example.org/.well-known/gitseed").is_err());
        assert!(proof_url_ok("https://github.com/someone/issues/1").is_err());
        assert!(proof_url_ok("https://evil.org/x/.well-known/gitseed").is_err());
        assert!(proof_url_ok("http://localhost.evil.com/.well-known/gitseed").is_err());
        assert!(proof_url_ok("http://127.0.0.1.evil.com/.well-known/gitseed").is_err());
        assert!(proof_url_ok("dns:example.org").is_ok());
        assert!(proof_url_ok("dns:Example.org").is_err());
        assert!(proof_url_ok("dns:localhost").is_err());
        assert_eq!(proof_domain("dns:example.org"), "example.org");
    }

    #[test]
    fn dns_txt_parsing() {
        // id 7, answer to _gitseed.x.org TXT with a compressed name and two strings
        let mut a = vec![0, 7, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0];
        a.extend_from_slice(b"\x08_gitseed\x01x\x03org\x00\x00\x10\x00\x01");
        a.extend_from_slice(&[0xc0, 12, 0, 16, 0, 1, 0, 0, 0, 60, 0, 11, 5]);
        a.extend_from_slice(b"hello\x04 key");
        assert_eq!(parse_txt_answer(&a, 7).unwrap(), vec!["hello key".to_string()]);
        assert!(parse_txt_answer(&a, 8).is_err());
        assert!(parse_txt_answer(&a[..a.len() - 3], 7).is_err());
    }
}
