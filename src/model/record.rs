//! BEP44 records: signed, mutable pointers to the newest policy or manifest.
use super::*;
use crate::prelude::*;
use ed25519_dalek::{Signature, SigningKey, Verifier};
use mainline::MutableItem;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Record {
    pub k: String,
    pub salt: String, // hex
    pub seq: i64,
    pub v: String, // the raw value (JSON text)
    pub sig: String,
}

impl Record {
    pub fn new(key: &SigningKey, salt: &[u8], p: &Pointer) -> Self {
        let v = serde_json::to_string(p).unwrap();
        let item = MutableItem::new(key.clone(), v.as_bytes(), now_us(), Some(salt));
        Self::from_item(&item)
    }
    pub fn from_item(i: &MutableItem) -> Self {
        Record {
            k: hex::encode(i.key()),
            salt: hex::encode(i.salt().unwrap_or_default()),
            seq: i.seq(),
            v: String::from_utf8_lossy(i.value()).into_owned(),
            sig: hex::encode(i.signature()),
        }
    }
    pub fn verify(&self) -> Result<Pointer> {
        let pk = parse_pk(&self.k)?;
        let salt = hex::decode(&self.salt)?;
        let sig: [u8; 64] = hex::decode(&self.sig)?.try_into().map_err(|_| anyhow!("bad record signature"))?;
        // BEP44 signable: 4:salt<len>:<salt>3:seqi<seq>e1:v<len>:<v>
        let mut signable = format!("4:salt{}:", salt.len()).into_bytes();
        signable.extend_from_slice(&salt);
        signable.extend_from_slice(format!("3:seqi{}e1:v{}:", self.seq, self.v.len()).as_bytes());
        signable.extend_from_slice(self.v.as_bytes());
        pk.verify(&signable, &Signature::from_bytes(&sig)).map_err(|_| anyhow!("record signature invalid"))?;
        ensure!(self.seq <= now_us() + MAX_FUTURE_US, "record dated in the future");
        let p: Pointer = serde_json::from_str(&self.v)?;
        ensure!(is_hex(&p.d, 64) && is_hex(&p.ih, 40), "malformed record value");
        Ok(p)
    }
    pub fn item(&self) -> Result<MutableItem> {
        let k: [u8; 32] = hex::decode(&self.k)?.try_into().map_err(|_| anyhow!("bad key"))?;
        let sig: [u8; 64] = hex::decode(&self.sig)?.try_into().map_err(|_| anyhow!("bad sig"))?;
        Ok(MutableItem::new_signed_unchecked(k, sig, self.v.as_bytes(), self.seq, Some(&hex::decode(&self.salt)?)))
    }
    pub fn target(&self) -> String {
        let k: [u8; 32] = hex::decode(&self.k).unwrap_or_default().try_into().unwrap_or([0; 32]);
        hex::encode(MutableItem::target_from_key(&k, Some(&hex::decode(&self.salt).unwrap_or_default())).as_bytes())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Pointer {
    /// sha256 of the pointed-to document (policy.json or manifest.json)
    pub d: String,
    pub ih: String,
}

pub fn policy_salt(name: &str) -> Vec<u8> {
    format!("gitseed:{name}").into_bytes()
}

/// Salt of a maintainer's snapshot pointer. Independent of the root key so it survives rotations.
pub fn pointer_salt(name: &str) -> Vec<u8> {
    format!("gitseed-m:{name}").into_bytes()
}
