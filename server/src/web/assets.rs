//! Static files compiled into the binary. CSS and JS get a content hash in
//! their URL so they can be cached forever; fonts are named by content.

use axum::extract::Path;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

pub struct Asset {
    /// Name as written in the source tree, e.g. "app.css"
    pub name: &'static str,
    /// Served path, e.g. "/assets/app.3f2a9c1e.css"
    pub url: String,
    pub bytes: &'static [u8],
    pub mime: &'static str,
}

macro_rules! asset {
    ($name:literal, $mime:literal, hashed) => {
        ($name, $mime, true, include_bytes!(concat!("../../assets/", $name)).as_slice())
    };
    ($name:literal, $mime:literal) => {
        ($name, $mime, false, include_bytes!(concat!("../../assets/", $name)).as_slice())
    };
}

pub static ASSETS: LazyLock<Vec<Asset>> = LazyLock::new(|| {
    [
        asset!("app.css", "text/css; charset=utf-8", hashed),
        asset!("app.js", "text/javascript; charset=utf-8", hashed),
        asset!("login.js", "text/javascript; charset=utf-8", hashed),
        asset!("icon.svg", "image/svg+xml", hashed),
        asset!("fonts/caveat-cyrillic-ext.woff2", "font/woff2"),
        asset!("fonts/caveat-cyrillic.woff2", "font/woff2"),
        asset!("fonts/caveat-latin-ext.woff2", "font/woff2"),
        asset!("fonts/caveat-latin.woff2", "font/woff2"),
        asset!("fonts/patrick-hand-vietnamese.woff2", "font/woff2"),
        asset!("fonts/patrick-hand-latin-ext.woff2", "font/woff2"),
        asset!("fonts/patrick-hand-latin.woff2", "font/woff2"),
    ]
    .into_iter()
    .map(|(name, mime, hashed, bytes)| {
        let url = if hashed {
            let h = hex::encode(&Sha256::digest(bytes)[..5]);
            let (stem, ext) = name.rsplit_once('.').unwrap();
            format!("/assets/{stem}.{h}.{ext}")
        } else {
            format!("/assets/{name}")
        };
        Asset { name, url, bytes, mime }
    })
    .collect()
});

/// The hashed URL of a bundled file.
pub fn url(name: &str) -> &'static str {
    ASSETS.iter().find(|a| a.name == name).map(|a| a.url.as_str()).expect("asset is bundled")
}

fn serve(a: &Asset) -> Response {
    let mut r = a.bytes.into_response();
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(a.mime));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
    r
}

pub async fn get(Path(file): Path<String>) -> Response {
    let want = format!("/assets/{file}");
    match ASSETS.iter().find(|a| a.url == want) {
        Some(a) => serve(a),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

pub async fn icon() -> Response {
    let a = ASSETS.iter().find(|a| a.name == "icon.svg").unwrap();
    let mut r = serve(a);
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=86400"));
    r
}
