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

/// README / .md rendering. Untrusted input: raw HTML is shown as text, images are not fetched
/// (a remote <img> would tell its host who is reading), and only http(s)/mailto/relative links stay.
pub(crate) fn md_html(src: &str) -> String {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
    let ev = Parser::new_ext(src, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS).filter_map(|e| match e {
        Event::Html(t) | Event::InlineHtml(t) => Some(Event::Text(t)),
        Event::Start(Tag::Image { .. }) | Event::End(TagEnd::Image) => None, // keeps the alt text
        Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
            let ok = dest_url.starts_with(['#', '/', '.']) || ["http://", "https://", "mailto:"].iter().any(|p| dest_url.to_lowercase().starts_with(p)) || !dest_url.contains(':');
            Some(Event::Start(Tag::Link { link_type, dest_url: if ok { dest_url } else { "#".into() }, title, id }))
        }
        e => Some(e),
    });
    let mut out = String::new();
    pulldown_cmark::html::push_html(&mut out, ev);
    out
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

#[cfg(test)]
mod tests {
    #[test]
    fn markdown_is_inert() {
        let h = super::md_html("# T\n<script>alert(1)</script>\n[x](javascript:alert(1)) ![i](http://evil/p.png)\n");
        assert!(h.contains("<h1>T</h1>") && !h.contains("<script") && !h.contains("javascript:") && !h.contains("<img"), "{h}");
    }
}
