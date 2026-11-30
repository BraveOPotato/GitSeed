//! Project addresses (`gitseed://<root key>/<name>`), names and public keys.
use crate::prelude::*;
use ed25519_dalek::VerifyingKey;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub root: String, // hex ed25519 public key
    pub name: String,
}

impl Address {
    pub fn parse(s: &str) -> Result<Self> {
        let rest = s.strip_prefix("gitseed://").ok_or_else(|| anyhow!("address must start with gitseed://"))?;
        let (root, name) = rest.split_once('/').ok_or_else(|| anyhow!("address must be gitseed://<key>/<name>"))?;
        let name = name.trim_end_matches('/');
        parse_pk(root)?;
        valid_name(name)?;
        Ok(Self { root: root.to_lowercase(), name: name.to_string() })
    }
    /// `<root>.<name>`: how an address appears in file names and URLs.
    pub fn file_id(&self) -> String {
        format!("{}.{}", self.root, self.name)
    }
    /// The inverse of `file_id`.
    pub fn from_file_id(id: &str) -> Result<Self> {
        let (root, name) = id.split_once('.').ok_or_else(|| anyhow!("not a project id: {id}"))?;
        Self::parse(&format!("gitseed://{root}/{name}"))
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "gitseed://{}/{}", self.root, self.name)
    }
}

pub fn valid_name(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty() && name.len() <= 48 && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && !name.starts_with('.'),
        "project name must be 1-48 chars of [A-Za-z0-9-_.]"
    );
    Ok(())
}

pub fn parse_pk(hex_pk: &str) -> Result<VerifyingKey> {
    let b: [u8; 32] = hex::decode(hex_pk).ok().and_then(|v| v.try_into().ok()).ok_or_else(|| anyhow!("bad public key {hex_pk}"))?;
    VerifyingKey::from_bytes(&b).map_err(|_| anyhow!("bad public key {hex_pk}"))
}
