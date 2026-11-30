//! gitseed: git hosting that cannot be taken down. A repository is a set of ordinary BitTorrent
//! files plus a signed manifest, found through the Mainline DHT or any mirror.
//!
//! Layers, lowest first. Each uses only the ones above it in this list:
//! - `model`: data formats and their validation (no I/O)
//! - `store`, `fmt`: this machine's files; formatting
//! - `git`: the git CLI
//! - `net`: transports (DHT, BitTorrent, mirrors, gossip)
//! - `trust`: resolving a project and judging it, all computed locally
//! - `seed`: hosting rules, quotas, gc, health
//! - `ops`: publish, clone, pull, verify
//! - `collab`, `release`: issues and patches; the binary's own releases
//! - `web`: pages and the HTTP server
//! - `index`: mirrors, index dumps, following, the indexer
//! - `daemon`, `cli`: the long-running host and the command line
pub mod cli;
pub mod collab;
pub mod daemon;
pub mod fmt;
pub mod git;
pub mod index;
pub mod model;
pub mod net;
pub mod ops;
pub mod prelude;
pub mod release;
pub mod seed;
pub mod store;
pub mod trust;
pub mod web;

#[cfg(test)]
mod fuzz;
