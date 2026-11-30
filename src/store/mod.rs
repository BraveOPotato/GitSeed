//! This machine's files: the data directory, blobs, keys, pins, records, catalog, blocklist.
pub mod blobs;
pub mod blocklist;
pub mod catalog;
pub mod file;
pub mod keys;
pub mod listing;
pub mod paths;
pub mod pins;
pub mod records;
pub use blobs::*;
pub use blocklist::*;
pub use catalog::*;
pub use file::*;
pub use keys::*;
pub use listing::*;
pub use paths::*;
pub use pins::*;
pub use records::*;
use crate::prelude::*;
use serde::{de::DeserializeOwned};

pub fn read_json<T: DeserializeOwned>(p: &Path) -> Result<Option<T>> {
    match std::fs::read(p) {
        Ok(b) => Ok(Some(serde_json::from_slice(&b).with_context(|| format!("parsing {}", p.display()))?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn write_json<T: Serialize>(p: &Path, v: &T) -> Result<()> {
    write_atomic(p, &serde_json::to_vec_pretty(v)?)
}
