//! Indexes, the "site" (PLAN §3.6): a mirror folder plus `index.sqlite` and a static search page,
//! signed as a dump, published as a torrent under the indexer's key, followed and re-served by anyone.
//! Nothing in an index is trusted: every entry is signed by its publisher and re-verified locally.
pub mod crawl;
pub mod dump;
pub mod export;
pub mod follow;
pub mod import;
pub mod indexer;
pub mod serve;
pub mod site;
pub mod sqlite;
pub use dump::*;
pub use export::*;
pub use follow::*;
pub use import::*;
pub use indexer::*;
pub use serve::*;
pub use site::*;
pub use sqlite::*;
use crate::prelude::*;

/// BEP44 salt of an indexer's dump pointer.
pub const INDEX_SALT: &[u8] = b"gitseed-index";

pub(crate) fn log(s: &str) {
    eprintln!("{} {s}", fmt_time(now_us()).trim_end_matches(" UTC"));
}
