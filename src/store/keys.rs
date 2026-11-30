//! Signing keys.
use crate::prelude::*;
use ed25519_dalek::SigningKey;

pub fn key_path(name: &str) -> PathBuf {
    home().join("keys").join(format!("{name}.key"))
}

pub fn write_key(path: &Path, k: &SigningKey) -> Result<()> {
    ensure!(!path.exists(), "{} already exists, refusing to overwrite a key", path.display());
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    std::io::Write::write_all(&mut o.open(path)?, hex::encode(k.to_bytes()).as_bytes())?;
    Ok(())
}

pub fn load_key_file(path: &Path) -> Result<SigningKey> {
    let s = std::fs::read_to_string(path).with_context(|| format!("reading key {}", path.display()))?;
    let b: [u8; 32] = hex::decode(s.trim()).ok().and_then(|v| v.try_into().ok()).ok_or_else(|| anyhow!("malformed key file {}", path.display()))?;
    Ok(SigningKey::from_bytes(&b))
}

/// Key named `name`, or from $GITSEED_KEY_FILE (for CI).
pub fn load_key(name: &str) -> Result<SigningKey> {
    if let Some(p) = std::env::var_os("GITSEED_KEY_FILE") {
        return load_key_file(Path::new(&p));
    }
    load_key_file(&key_path(name)).map_err(|e| anyhow!("{e:#}\nhint: run `gitseed keygen` first"))
}

pub fn new_key() -> SigningKey {
    let mut b = [0u8; 32];
    rand::fill(&mut b);
    SigningKey::from_bytes(&b)
}

pub fn pk_hex(k: &SigningKey) -> String {
    hex::encode(k.verifying_key().to_bytes())
}
