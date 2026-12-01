//! The HTTP server: local UI, mirror endpoints, gossip endpoints.
use super::*;
use crate::prelude::*;
use crate::seed;
use crate::net::{Net};
use axum::{
    Router,
    extract::{Path as AxPath, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use std::sync::Arc;

pub(crate) struct AppState {
    net: Arc<Net>,
    token: String,
    port: u16,
}

pub(crate) fn token() -> String {
    let p = home().join("token");
    if let Ok(t) = std::fs::read_to_string(&p) {
        return t.trim().to_string();
    }
    let mut b = [0u8; 16];
    rand::fill(&mut b);
    let t = hex::encode(b);
    let _ = std::fs::write(&p, &t);
    t
}

pub(crate) fn local_host(h: &HeaderMap, port: u16) -> bool {
    let host = h.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    [format!("127.0.0.1:{port}"), format!("localhost:{port}"), format!("[::1]:{port}")].iter().any(|x| x == host)
}

pub async fn serve(net: Arc<Net>, listen: &str) -> Result<()> {
    let l = tokio::net::TcpListener::bind(listen).await?;
    let port = l.local_addr()?.port();
    let st = Arc::new(AppState { net, token: token(), port });
    let app = Router::new()
        .route("/", get(|State(s): State<Arc<AppState>>, h: HeaderMap, Query(q): Query<BTreeMap<String, String>>| async move {
            let t = local_host(&h, s.port).then_some(s.token.as_str());
            Html(home_html(q.get("q").map(String::as_str).unwrap_or(""), t))
        }))
        .route("/p/{id}", get(|State(s): State<Arc<AppState>>, h: HeaderMap, AxPath(id): AxPath<String>| async move {
            let id = id.trim_end_matches(".html");
            let Ok(a) = Address::from_file_id(id) else { return (StatusCode::NOT_FOUND, "no such project").into_response() };
            if blocked().contains(&a.to_string()) {
                return (StatusCode::GONE, "blocked on this mirror").into_response();
            }
            let live = local_host(&h, s.port);
            Html(project_html(&s.net, &a, live, live.then_some(s.token.as_str()), "code").await).into_response()
        }))
        .route("/p/{id}/{kind}", get(|State(s): State<Arc<AppState>>, h: HeaderMap, AxPath((id, kind)): AxPath<(String, String)>, Query(q): Query<BTreeMap<String, String>>| async move {
            let Some(a) = Address::from_file_id(&id).ok() else { return (StatusCode::NOT_FOUND, "no such project").into_response() };
            if blocked().contains(&a.to_string()) {
                return (StatusCode::GONE, "blocked on this mirror").into_response();
            }
            if kind == "releases" {
                let live = local_host(&h, s.port);
                return Html(project_html(&s.net, &a, live, live.then_some(s.token.as_str()), "releases").await).into_response();
            }
            if kind == "raw" {
                // Never HTML: plain text (or opaque bytes), no sniffing, and a sandboxing CSP in case a browser tries anyway.
                return match raw(&a, &q) {
                    Ok(b) => ([("content-type", if b.contains(&0) { "application/octet-stream" } else { "text/plain; charset=utf-8" }), ("x-content-type-options", "nosniff"), ("content-security-policy", "sandbox; default-src 'none'")], b).into_response(),
                    Err(e) => (StatusCode::NOT_FOUND, format!("{e:#}")).into_response(),
                };
            }
            match browse(&a, &kind, &q, local_host(&h, s.port)) {
                Ok(html) => Html(html).into_response(),
                Err(e) => (StatusCode::NOT_FOUND, Html(page(&a.name, &format!("<nav class=top><a class=brand href='/'>gitseed</a></nav><div class=err><h1 class=taxon style='font-size:3rem'>{}</h1><p>{}</p><p class=muted><a href='/p/{}.html'>Back to the project page</a></p></div>", esc(&a.name), esc(&format!("{e:#}")), a.file_id()), None))).into_response(),
            }
        }))
        .route("/records/{id}", get(|AxPath(id): AxPath<String>| async move {
            let Some(a) = Address::from_file_id(&id).ok() else { return axum::Json(vec![]) };
            axum::Json(records_for(&project_keys(&a)))
        }))
        .route("/api/records", post(|body: axum::body::Bytes| async move {
            // anyone may hand us signed records: kept only if valid, newer, and about a project we know
            if body.len() > 256 << 10 {
                return (StatusCode::PAYLOAD_TOO_LARGE, "too large".to_string());
            }
            let Ok(recs) = serde_json::from_slice::<Vec<Record>>(&body) else { return (StatusCode::BAD_REQUEST, "bad records".into()) };
            let known: std::collections::BTreeSet<String> = known_projects().iter().flat_map(|(a, _)| project_keys(a)).collect();
            let n = recs.iter().take(64).filter(|r| known.contains(&r.k) && store_record(r).is_ok()).count();
            (StatusCode::OK, format!("{n}"))
        }))
        .route("/api/follow", post(|State(s): State<Arc<AppState>>, h: HeaderMap, body: String| async move {
            if !local_host(&h, s.port) || h.get("x-gitseed-token").and_then(|v| v.to_str().ok()) != Some(s.token.as_str()) {
                return (StatusCode::FORBIDDEN, "forbidden".to_string());
            }
            match Address::parse(body.trim()).and_then(|a| seed::add_follow(&a, None)) {
                Ok(()) => (StatusCode::OK, "ok".into()),
                Err(e) => (StatusCode::BAD_REQUEST, format!("{e:#}")),
            }
        }))
        .route("/index.json", get(|| async { axum::Json(build_index(&[], false)) }))
        .route("/rss.xml", get(|| async { ([(header::CONTENT_TYPE, "application/rss+xml")], seed::rss().unwrap_or_default()) }))
        .route("/health", get(|| async {
            let b = std::fs::read(home().join("health.json")).unwrap_or_else(|_| b"{}".to_vec());
            ([(header::CONTENT_TYPE, "application/json")], b)
        }))
        .route("/fonts/{f}", get(|AxPath(f): AxPath<String>| async move {
            match FONTS.iter().find(|(n, _)| *n == f) {
                Some((_, b)) => ([(header::CONTENT_TYPE, "font/woff2"), (header::CACHE_CONTROL, "public, max-age=31536000, immutable")], *b).into_response(),
                None => (StatusCode::NOT_FOUND, "no such font").into_response(),
            }
        }))
        .route("/blobs/{sha}", get(|AxPath(sha): AxPath<String>| async move { blob_response(&sha) }))
        .with_state(st);
    axum::serve(l, app).await?;
    Ok(())
}

/// Keys whose records belong to a project we know: its roots and maintainers.
pub(crate) fn project_keys(a: &Address) -> Vec<String> {
    let pol = load_pin(a).ok().flatten().map(|p| p.policy).or_else(|| Catalog::current().entries.get(&a.to_string()).map(|e| e.policy.clone())).and_then(|s| get_doc::<Policy>(&s).ok());
    let mut k = vec![a.root.clone()];
    if let Some(p) = pol {
        k.extend([p.root.clone(), p.next_root.clone()]);
        k.extend(p.maintainers.into_iter().map(|m| m.key));
    }
    k
}

pub(crate) fn blob_response(sha: &str) -> Response {
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return (StatusCode::BAD_REQUEST, "bad hash").into_response();
    }
    let allowed: std::collections::BTreeSet<String> = build_index(&[], false).projects.iter().filter_map(|e| Address::parse(&e.address).ok()).filter_map(|a| load_pin(&a).ok().flatten()).flat_map(|p| project_blobs(&p)).collect();
    if !allowed.contains(sha) {
        return (StatusCode::NOT_FOUND, "not here").into_response();
    }
    match std::fs::read(blob_path(sha)) {
        Ok(b) => ([(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "public, max-age=31536000, immutable")], b).into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "not here").into_response(),
    }
}
