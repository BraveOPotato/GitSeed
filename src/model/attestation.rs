//! A builder's signed statement that a release file is what they built.
use super::*;
use crate::prelude::*;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Attestation {
    pub v: u32,
    /// The project address the release belongs to.
    pub project: String,
    pub tag: String,
    pub file: String,
    pub sha256: String,
    pub builder: String,
    pub seq: i64,
    /// How it was built (toolchain, target, source commit), for other builders to reproduce.
    #[serde(default)]
    pub build: String,
    pub sig: String,
}

impl Signed for Attestation {
    const DOMAIN: &'static str = "attest";
    fn sig_mut(&mut self) -> &mut String {
        &mut self.sig
    }
    fn signer(&self) -> &str {
        &self.builder
    }
}
