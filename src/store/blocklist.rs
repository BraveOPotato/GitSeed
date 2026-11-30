//! Projects this machine refuses to host, serve or list.
use crate::prelude::*;

pub fn blocked() -> BTreeSet<String> {
    std::fs::read_to_string(home().join("blocked.txt")).unwrap_or_default().lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect()
}
