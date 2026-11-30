//! Data formats and their validation: everything signed or exchanged, with no I/O.
pub mod address;
pub mod attestation;
pub mod dump;
pub mod manifest;
pub mod mirror;
pub mod policy;
pub mod proof;
pub mod record;
pub mod signed;
pub mod version;
pub use address::*;
pub use attestation::*;
pub use dump::*;
pub use manifest::*;
pub use mirror::*;
pub use policy::*;
pub use proof::*;
pub use record::*;
pub use signed::*;
pub use version::*;
use sha2::{Digest, Sha256};

/// Clients reject documents dated further than this into the future (stops `seq = MAX` freezes).
pub const MAX_FUTURE_US: i64 = 10 * 60 * 1_000_000;

pub fn now_us() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_micros() as i64
}

pub fn sha256_hex(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

/// Short fingerprint for display. Long enough (80 bits) that vanity-grinding a lookalike is impractical.
/// Total on any input: it also formats keys quoted by hostile proof pages and indexes.
pub fn fpr(pk: &str) -> String {
    let p: Vec<char> = pk.chars().take(20).collect();
    p.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

pub fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())
}
