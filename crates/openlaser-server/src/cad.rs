// SPDX-License-Identifier: GPL-3.0-or-later

//! The parametric sketcher: `SolidCraft`'s web build, served from a folder
//! beside the program and embedded in the sketch page. It is an optional
//! download of its own, so without the folder every path answers 404 and
//! the page draws with the built-in sketcher.

use axum::body::Body;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use std::path::PathBuf;
use tokio_util::io::ReaderStream;

/// Where its files are served; the page and the browser guard know it too.
pub const PREFIX: &str = "/solidcraft/";
/// The page to embed, made from the build's own.
const EMBED: &str = "embed.html";

/// It loads and connects to nothing but this server, and only this
/// server's pages may embed it.
pub const POLICY: HeaderValue = HeaderValue::from_static(
    "default-src 'self'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; \
     style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; \
     worker-src 'self' blob:; connect-src 'self' data: blob:; object-src 'none'; \
     base-uri 'self'; form-action 'none'; frame-ancestors 'self'",
);

/// The folder holding the web build.
#[derive(Clone, Debug)]
pub struct CadDir(pub PathBuf);

/// Serves one file of the web build.
pub async fn serve(State(dir): State<CadDir>, UrlPath(path): UrlPath<String>) -> Response {
    let Some(relative) = crate::ui::safe_relative(&path) else {
        return (StatusCode::BAD_REQUEST, "invalid path").into_response();
    };
    if path == EMBED {
        return match tokio::fs::read_to_string(dir.0.join("index.html")).await {
            Ok(page) => (
                [
                    (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                    (header::CACHE_CONTROL, "no-cache"),
                ],
                embedded(&page),
            )
                .into_response(),
            Err(_) => missing(),
        };
    }
    let file = dir.0.join(&relative);
    let Ok(open) = tokio::fs::File::open(&file).await else { return missing() };
    let Ok(about) = open.metadata().await else { return missing() };
    if !about.is_file() {
        return missing();
    }
    // The build names its large files after their content.
    let cache = if hashed(&path) { "public, max-age=31536000, immutable" } else { "no-cache" };
    (
        [
            (header::CONTENT_TYPE, content_type(&relative).to_owned()),
            (header::CACHE_CONTROL, cache.to_owned()),
            (header::CONTENT_LENGTH, about.len().to_string()),
        ],
        // Its program is a quarter of a gigabyte: never read whole.
        Body::from_stream(ReaderStream::with_capacity(open, 256 * 1024)),
    )
        .into_response()
}

fn missing() -> Response {
    (StatusCode::NOT_FOUND, "the parametric sketcher is not installed").into_response()
}

fn content_type(path: &std::path::Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("webmanifest") => "application/manifest+json",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        _ => crate::ui::content_type(path),
    }
}

/// Whether a file name carries the sixteen hexadecimal digits of its content.
fn hashed(name: &str) -> bool {
    name.split(['-', '_', '.']).any(|p| p.len() == 16 && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The build's page without its offline worker: that would keep a second
/// copy of the whole program in the browser, and an old one after an update.
fn embedded(page: &str) -> String {
    let mut out = String::with_capacity(page.len());
    let mut rest = page;
    while let Some(start) = rest.find("<script") {
        let Some(length) = rest[start..].find("</script>") else { break };
        let end = start + length + "</script>".len();
        out.push_str(&rest[..start]);
        if !rest[start..end].contains("serviceWorker.register") {
            out.push_str(&rest[start..end]);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn get(dir: &std::path::Path, path: &str) -> Response {
        serve(State(CadDir(dir.to_path_buf())), UrlPath(path.to_owned())).await
    }

    #[tokio::test]
    async fn serves_the_build_and_nothing_outside_it() {
        let dir = std::env::temp_dir().join(format!("ol-cad-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("icons")).unwrap();
        std::fs::write(dir.join("app-0123456789abcdef_bg.wasm"), b"\0asm").unwrap();
        std::fs::write(
            dir.join("index.html"),
            "<html><script>keep()</script><script>navigator.serviceWorker.register('sw.js')</script><p></html>",
        )
        .unwrap();
        let wasm = get(&dir, "app-0123456789abcdef_bg.wasm").await;
        assert_eq!(wasm.status(), StatusCode::OK);
        assert_eq!(wasm.headers()[header::CONTENT_TYPE], "application/wasm");
        assert_eq!(wasm.headers()[header::CONTENT_LENGTH], "4");
        assert!(wasm.headers()[header::CACHE_CONTROL].to_str().unwrap().contains("immutable"));
        let page = get(&dir, "embed.html").await;
        let page = axum::body::to_bytes(page.into_body(), 10_000).await.unwrap();
        assert_eq!(&page[..], b"<html><script>keep()</script><p></html>");
        assert_eq!(get(&dir, "sw.js").await.status(), StatusCode::NOT_FOUND);
        assert_eq!(get(&dir, "icons").await.status(), StatusCode::NOT_FOUND);
        assert_eq!(get(&dir, "../secret").await.status(), StatusCode::BAD_REQUEST);
        std::fs::remove_dir_all(&dir).unwrap();
        // Not installed: the page is told so instead of getting OpenLaser's own.
        assert_eq!(get(&dir, "embed.html").await.status(), StatusCode::NOT_FOUND);
        assert_eq!(get(&dir, "build.json").await.status(), StatusCode::NOT_FOUND);
    }
}
