//! The content-addressed file store (named by sha256, verified on read).
use crate::prelude::*;
use serde::{de::DeserializeOwned};
use sha2::{Digest, Sha256};

/// Path of a stored blob. Anything that is not a sha256 hex string (e.g. `../x` from a hostile
/// mirror index) maps to a path that never exists.
pub fn blob_path(sha: &str) -> PathBuf {
    if is_hex(sha, 64) { home().join("blobs").join(sha) } else { home().join("blobs").join("invalid-hash") }
}

pub fn has_blob(sha: &str) -> bool {
    blob_path(sha).exists()
}

/// Store bytes, return sha256.
pub fn put_blob(bytes: &[u8]) -> Result<String> {
    let sha = sha256_hex(bytes);
    let p = blob_path(&sha);
    if !p.exists() {
        let tmp = home().join("tmp").join(format!("{sha}.{}", std::process::id()));
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(tmp, &p)?;
    }
    Ok(sha)
}

/// Move a downloaded file into the store after verifying its hash.
pub fn adopt_file(path: &Path, expect_sha: &str) -> Result<()> {
    let got = sha256_file(path)?;
    ensure!(got == expect_sha, "hash mismatch: expected {expect_sha}, got {got} (corrupt or malicious source)");
    std::fs::rename(path, blob_path(expect_sha)).or_else(|_| std::fs::copy(path, blob_path(expect_sha)).map(|_| ()))?;
    Ok(())
}

pub fn sha256_file(path: &Path) -> Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

pub fn get_blob(sha: &str) -> Result<Vec<u8>> {
    let b = std::fs::read(blob_path(sha)).with_context(|| format!("blob {sha} not in local store"))?;
    ensure!(sha256_hex(&b) == sha, "local blob {sha} is corrupt");
    Ok(b)
}

pub fn get_doc<T: DeserializeOwned>(sha: &str) -> Result<T> {
    Ok(serde_json::from_slice(&get_blob(sha)?)?)
}
