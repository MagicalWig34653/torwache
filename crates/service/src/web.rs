//! The management page: the built files of `frontend/`, embedded at build time (`build.rs`).

use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};

include!(concat!(env!("OUT_DIR"), "/assets.rs"));

/// Only the own files and requests to the own address; the page is never framed.
const POLICY: &str = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' \
data:; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";

/// Shown if the program was built without `frontend/dist`.
const NOT_BUILT: &str = "<!doctype html><html lang=\"de\"><meta charset=\"utf-8\">\
<title>Torwache</title><p>Die Oberfläche ist in diesem Programm nicht enthalten.";

fn content_type(path: &str) -> &'static str {
    match path.rsplit_once('.').map_or("", |(_, ext)| ext) {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "webmanifest" => "application/manifest+json",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn file(path: &str) -> Option<&'static [u8]> {
    ASSETS
        .iter()
        .find(|(name, _)| *name == path)
        .map(|(_, body)| *body)
}

fn answer(path: &str, body: &'static [u8]) -> Response {
    // the built assets have their content in the name, the rest is asked for again
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    (
        [
            (header::CONTENT_TYPE, content_type(path)),
            (header::CACHE_CONTROL, cache),
            (header::CONTENT_SECURITY_POLICY, POLICY),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        body,
    )
        .into_response()
}

/// A file of the page, else the page itself (its addresses are handled there). The API and MCP
/// never answer with the page.
pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("admin/") || path == "admin" || path == "mcp" {
        return StatusCode::NOT_FOUND.into_response();
    }
    if let Some(body) = file(path) {
        return answer(path, body);
    }
    if path.starts_with("assets/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    answer(
        "index.html",
        file("index.html").unwrap_or(NOT_BUILT.as_bytes()),
    )
}
