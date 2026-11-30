//! Pages for the local web UI and for static mirrors. The local UI verifies, because it IS the
//! client; a static page on someone else's server can lie, so it says so.
pub mod glyph;
pub mod pages;
pub mod server;
pub use glyph::*;
pub use pages::*;
pub use server::*;
use crate::prelude::*;

/// Fonts shipped in the binary (SIL Open Font License, see assets/fonts/).
pub const FONTS: &[(&str, &[u8])] = &[("bodoni-moda.woff2", include_bytes!("../../assets/fonts/bodoni-moda.woff2")), ("jost.woff2", include_bytes!("../../assets/fonts/jost.woff2"))];

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

// The look: the landing page's natural-history-museum identity, seen from the archive side.
// Paper and ink, the brand's mint for "verified" and orange for "check this", one fail red.
// Bodoni Moda only for project names (the taxon on a specimen label), Jost for everything else,
// monospace only where people compare characters. Fonts ship inside the binary: mirrors and onion
// services must not depend on, or leak visitors to, a font CDN.
pub(crate) const CSS: &str = include_str!("../../assets/explorer.css");

/// Copy buttons: work on http (no clipboard API outside secure contexts) and say what happened.
pub(crate) const COPY_JS: &str = include_str!("../../assets/copy.js");
pub(crate) const FOLLOW_JS: &str = include_str!("../../assets/follow.js");

pub fn page(title: &str, body: &str, token: Option<&str>) -> String {
    format!(
        "<!doctype html><html lang=en><head><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>{}<title>{}</title><style>{CSS}</style></head><body><main>{body}</main><script>{COPY_JS}</script></body></html>",
        token.map(|t| format!("<meta name=gs-token content='{t}'>")).unwrap_or_default(),
        esc(title)
    )
}

pub(crate) fn copy_cmd(cmd: &str, label: &str) -> String {
    format!("<div class=cmd><code>{}</code><button type=button data-copy>{label}</button></div>", esc(cmd))
}

pub(crate) fn meta(items: &[(&str, String)]) -> String {
    let inner: String = items.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("<div><dt>{k}</dt><dd>{v}</dd></div>")).collect();
    format!("<dl class=meta>{inner}</dl>")
}

pub(crate) fn claims_of(policy_sha: &str) -> String {
    get_doc::<Policy>(policy_sha).ok().map(|p| p.proofs.iter().map(|u| esc(&proof_domain(u))).collect::<Vec<_>>().join(", ")).unwrap_or_default()
}
