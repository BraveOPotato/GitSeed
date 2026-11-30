//! Domain-separated ed25519 signatures over canonical JSON.
use super::*;
use crate::prelude::*;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier};

pub(crate) fn sign_bytes(domain: &str, body: &[u8]) -> Vec<u8> {
    let mut v = format!("gitseed-{domain}-v1\n").into_bytes();
    v.extend_from_slice(body);
    v
}

pub trait Signed: Serialize + Clone {
    const DOMAIN: &'static str;
    fn sig_mut(&mut self) -> &mut String;
    fn signer(&self) -> &str;

    fn canonical(&self) -> Vec<u8> {
        let mut c = self.clone();
        c.sig_mut().clear();
        sign_bytes(Self::DOMAIN, &serde_json::to_vec(&c).unwrap())
    }
    fn sign(&mut self, key: &SigningKey) {
        let s = key.sign(&self.canonical());
        *self.sig_mut() = hex::encode(s.to_bytes());
    }
    fn verify_sig(&self) -> Result<()> {
        let pk = parse_pk(self.signer())?;
        let sig: [u8; 64] = hex::decode(self.clone().sig_mut().as_str()).ok().and_then(|v| v.try_into().ok()).ok_or_else(|| anyhow!("malformed signature"))?;
        pk.verify(&self.canonical(), &Signature::from_bytes(&sig)).map_err(|_| anyhow!("{} signature does not verify", Self::DOMAIN))
    }
    fn to_blob(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap()
    }
}
