//! Serving a folder with the range requests the search page needs.
use crate::prelude::*;
use axum::{
    Router,
    extract::Path as AxPath,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};

pub(crate) fn content_type(p: &str) -> &'static str {
    match p.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript",
        "wasm" => "application/wasm",
        "json" => "application/json",
        "xml" => "application/rss+xml",
        "torrent" => "application/x-bittorrent",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

pub fn static_file(dir: &Path, rel: &str, h: &HeaderMap) -> Response {
    let rel = if rel.is_empty() || rel.ends_with('/') { format!("{rel}index.html") } else { rel.to_string() };
    if !safe_path(&rel) {
        return (StatusCode::NOT_FOUND, "not here").into_response();
    }
    let p = dir.join(&rel);
    let Ok(bytes) = std::fs::read(&p) else { return (StatusCode::NOT_FOUND, "not here").into_response() };
    let len = bytes.len();
    let hdr = |ct: &'static str| [(header::CONTENT_TYPE, ct), (header::ACCEPT_RANGES, "bytes"), (header::CACHE_CONTROL, "no-cache")];
    let range = h.get(header::RANGE).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("bytes=")).and_then(|v| v.split_once('-'));
    if let Some((a, b)) = range {
        let start: usize = a.parse().unwrap_or(len);
        let end: usize = b.parse().map(|e: usize| e.min(len.saturating_sub(1))).unwrap_or(len.saturating_sub(1));
        if start > end || start >= len {
            return (StatusCode::RANGE_NOT_SATISFIABLE, [(header::CONTENT_RANGE, format!("bytes */{len}"))]).into_response();
        }
        return (StatusCode::PARTIAL_CONTENT, hdr(content_type(&rel)), [(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"))], bytes[start..=end].to_vec()).into_response();
    }
    (StatusCode::OK, hdr(content_type(&rel)), bytes).into_response()
}

pub(crate) fn static_router(dir: PathBuf) -> Router {
    let d2 = dir.clone();
    Router::new()
        .route("/", get(move |h: HeaderMap| { let d = d2.clone(); async move { static_file(&d, "", &h) } }))
        .route("/{*path}", get(move |AxPath(p): AxPath<String>, h: HeaderMap| { let d = dir.clone(); async move { static_file(&d, &p, &h) } }))
}
