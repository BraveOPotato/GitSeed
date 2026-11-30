//! The policy: who may publish a project, and the rules every client enforces.
use super::*;
use crate::prelude::*;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Maintainer {
    pub key: String,
    #[serde(default)]
    pub label: String,
    /// If set, this key may only change refs matching this glob (e.g. CI key: "refs/tags/v*").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// Unix microseconds after which snapshots signed by this key are invalid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Revoked {
    pub key: String,
    /// Snapshots by this key with seq >= after are invalid.
    pub after: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Policy {
    pub v: u32,
    pub name: String,
    pub root: String,
    pub seq: i64,
    /// Pre-committed successor root key. Only it can rotate the root; the current root cannot change it.
    pub next_root: String,
    /// Set on the first policy after a rotation: the root this one replaces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_root: Option<String>,
    pub maintainers: Vec<Maintainer>,
    #[serde(default)]
    pub revoked: Vec<Revoked>,
    /// "none" | "tags" | "all": which refs must carry a git signature from `git_signers`.
    pub require_signed: String,
    /// ssh allowed_signers lines, e.g. `alice@x.org ssh-ed25519 AAAA...`.
    #[serde(default)]
    pub git_signers: Vec<String>,
    /// Refs exempt from `require_signed` (e.g. old tags from before the project signed releases).
    #[serde(default)]
    pub unsigned_ok: Vec<String>,
    /// URLs whose content must contain the root key (checked by every client itself).
    #[serde(default)]
    pub proofs: Vec<String>,
    /// m-of-n release signing: a release file counts as attested only with this many distinct
    /// maintainer attestations (0 means 1). Omitted when 0, so older policies keep their signatures.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub release_threshold: u32,
    pub sig: String,
}

impl Policy {
    /// Must this ref carry a valid git signature?
    pub fn requires_sig(&self, r: &str) -> bool {
        !self.unsigned_ok.iter().any(|u| u == r) && (self.require_signed == "all" || (self.require_signed == "tags" && r.starts_with("refs/tags/")))
    }

    pub fn check(&self) -> Result<()> {
        ensure!(self.v == 1, "unsupported policy version");
        valid_name(&self.name)?;
        ensure!(["none", "tags", "all"].contains(&self.require_signed.as_str()), "bad require_signed");
        for u in &self.proofs {
            proof_url_ok(u).map_err(|e| anyhow!("proof {u:?}: {e}"))?;
        }
        for m in &self.maintainers {
            parse_pk(&m.key)?;
        }
        ensure!(!self.maintainers.is_empty(), "policy has no maintainers");
        ensure!(self.seq <= now_us() + MAX_FUTURE_US, "policy is dated in the future (seq attack?)");
        parse_pk(&self.next_root)?;
        ensure!(self.next_root != self.root, "next_root must differ from root");
        self.verify_sig()
    }

    /// Is `new` a legitimate successor of `self` (the policy we trust)?
    pub fn allows_successor(&self, new: &Policy) -> Result<()> {
        new.check()?;
        ensure!(new.name == self.name, "policy name changed");
        if new.root == self.root {
            ensure!(new.seq > self.seq, "policy is not newer");
            ensure!(new.next_root == self.next_root, "current root tried to change the pre-committed next root (only a rotation can)");
            ensure!(new.prev_root == self.prev_root, "prev_root changed");
        } else {
            ensure!(new.root == self.next_root, "policy signed by an unknown root key");
            ensure!(new.prev_root.as_deref() == Some(self.root.as_str()), "rotation must name the previous root");
        }
        Ok(())
    }

    /// The maintainer entry that authorises a snapshot by `key` at time `seq`.
    /// A revoked key's snapshots from before its revocation stay valid (history doesn't change).
    pub fn maintainer(&self, key: &str, seq: i64) -> Result<Maintainer> {
        if let Some(r) = self.revoked.iter().find(|r| r.key == key) {
            ensure!(seq < r.after, "signer key {} was revoked", fpr(key));
            if !self.maintainers.iter().any(|m| m.key == key) {
                return Ok(Maintainer { key: key.into(), label: "former maintainer".into(), scope: None, expires: None });
            }
        }
        let m = self.maintainers.iter().find(|m| m.key == key).ok_or_else(|| anyhow!("signer {} is not a maintainer", fpr(key)))?;
        if let Some(exp) = m.expires {
            ensure!(seq < exp, "signer key expired");
        }
        Ok(m.clone())
    }
}

pub(crate) fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Signed for Policy {
    const DOMAIN: &'static str = "policy";
    fn sig_mut(&mut self) -> &mut String {
        &mut self.sig
    }
    fn signer(&self) -> &str {
        &self.root
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use ed25519_dalek::SigningKey;

    pub fn policy(root: &SigningKey, next: &SigningKey, maint: &SigningKey, seq: i64) -> Policy {
        let mut p = Policy {
            v: 1,
            name: "demo".into(),
            root: pk_hex(root),
            seq,
            next_root: pk_hex(next),
            prev_root: None,
            maintainers: vec![Maintainer { key: pk_hex(maint), label: "m".into(), scope: None, expires: None }],
            revoked: vec![],
            require_signed: "none".into(),
            git_signers: vec![],
            unsigned_ok: vec![],
            proofs: vec![],
            release_threshold: 0,
            sig: String::new(),
        };
        p.sign(root);
        p
    }

    #[test]
    fn policy_rules() {
        let (r, n, m, thief) = (new_key(), new_key(), new_key(), new_key());
        let p1 = policy(&r, &n, &m, 1);
        p1.check().unwrap();

        // tampering breaks the signature
        let mut bad = p1.clone();
        bad.maintainers[0].key = pk_hex(&thief);
        assert!(bad.check().is_err());

        // root may update maintainers but not the next_root commitment
        let mut p2 = policy(&r, &n, &thief, 2);
        p1.allows_successor(&p2).unwrap();
        p2.next_root = pk_hex(&thief);
        p2.sign(&r);
        assert!(p1.allows_successor(&p2).is_err(), "stolen root must not hijack rotation");

        // only the pre-committed next key can rotate
        let mut rot = policy(&n, &new_key(), &m, 3);
        rot.prev_root = Some(pk_hex(&r));
        rot.sign(&n);
        p1.allows_successor(&rot).unwrap();
        let mut forged = policy(&thief, &new_key(), &thief, 3);
        forged.prev_root = Some(pk_hex(&r));
        forged.sign(&thief);
        assert!(p1.allows_successor(&forged).is_err());

        // seq far in the future is rejected
        let fut = policy(&r, &n, &m, now_us() + 3600 * 1_000_000);
        assert!(fut.check().is_err());

        // revocation
        let mut p3 = policy(&r, &n, &m, 4);
        p3.maintainers.push(Maintainer { key: pk_hex(&thief), label: String::new(), scope: None, expires: None });
        p3.revoked.push(Revoked { key: pk_hex(&thief), after: 100 });
        assert!(p3.maintainer(&pk_hex(&thief), 50).is_ok());
        assert!(p3.maintainer(&pk_hex(&thief), 150).is_err());
        assert!(p3.maintainer(&pk_hex(&new_key()), 1).is_err());
    }

    #[test]
    fn manifest_sig_and_refs() {
        let m = new_key();
        let mut man = Manifest { v: 1, root: pk_hex(&m), name: "demo".into(), signer: pk_hex(&m), seq: 1, ..Default::default() };
        man.refs.insert("refs/heads/main".into(), RefEntry { sha: "a".repeat(40), segs: vec![] });
        man.sign(&m);
        man.check().unwrap();
        let mut t = man.clone();
        t.refs.get_mut("refs/heads/main").unwrap().sha = "b".repeat(40);
        assert!(t.check().is_err());
        for bad in ["refs/replace/x", "refs/stash", "refs/heads/../x", "refs/heads/.x", "HEAD"] {
            assert!(!ref_ok(bad), "{bad}");
        }
        assert!(ref_ok("refs/tags/v1.2.3"));
    }
}
