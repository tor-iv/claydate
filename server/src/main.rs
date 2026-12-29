//! ClayDate: the whole app in one Rust binary over SQLite.
//!
//! - `web/` renders every page and handles the form posts.
//! - `meetups`, `santa_api` hold the data logic (validation, queries); the
//!   pages call them directly.
//! - `public` serves what browsers and calendar apps fetch on their own:
//!   `/api/upload`, `/api/feed/{token}`, `/api/meetup-ics/{id}`, `/uploads/*`.

mod db;
mod ics;
mod iron;
mod jsfmt;
mod meetups;
mod photos;
mod public;
mod santa;
mod santa_api;
mod util;
mod web;

use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::OptionalExtension;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;

pub const COOKIE_NAME: &str = "claydate-session";
pub const MAX_FILE_BYTES: usize = 5 * 1024 * 1024;
/// Bodies up to this size are read to the end so an oversized photo gets a
/// clean 413 JSON answer; anything bigger is cut off.
pub const UPLOAD_BODY_LIMIT: usize = 25 * 1024 * 1024;

pub struct Config {
    pub session_secret: String,
    pub upload_dir: PathBuf,
    pub friend_passcode: String,
    pub guest_passcode: String,
    pub santa_organizers: Vec<String>,
}

pub struct AppState {
    pub db: db::Db,
    pub cfg: Config,
    pub lockout: santa::Lockout,
    /// Photo decoding holds a full-size bitmap: process one upload at a time
    pub photo_slot: tokio::sync::Semaphore,
    /// Each scrypt hash uses 16 MB: cap how many run at once
    pub hash_slots: tokio::sync::Semaphore,
}

pub type Shared = Arc<AppState>;

// ── Errors ──────────────────────────────────────────────────────────────────

#[derive(Debug)]
pub enum ApiError {
    /// 400 with a user-facing message
    Bad(String),
    Unauthorized,
    Forbidden,
    NotFound,
    Internal(String),
}

impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        ApiError::Internal(e.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, msg) = match self {
            ApiError::Bad(m) => (StatusCode::BAD_REQUEST, m),
            ApiError::Unauthorized => (StatusCode::UNAUTHORIZED, "Unauthorized".into()),
            ApiError::Forbidden => (StatusCode::FORBIDDEN, "Forbidden".into()),
            ApiError::NotFound => (StatusCode::NOT_FOUND, "Not found".into()),
            ApiError::Internal(m) => {
                eprintln!("[claydate] internal error: {m}");
                (StatusCode::INTERNAL_SERVER_ERROR, "Internal error".into())
            }
        };
        (status, Json(serde_json::json!({ "error": msg }))).into_response()
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

pub fn bad<T>(msg: impl Into<String>) -> ApiResult<T> {
    Err(ApiError::Bad(msg.into()))
}

// ── Sessions ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct UserRow {
    pub id: String,
    pub name: String,
    pub avatar_shape: String,
    pub avatar_glaze: String,
    pub avatar_pattern: String,
}

impl UserRow {
    pub const COLS: &'static str = "id, name, avatar_shape, avatar_glaze, avatar_pattern";
    pub fn from_row(r: &rusqlite::Row, off: usize) -> rusqlite::Result<Self> {
        Ok(UserRow {
            id: r.get(off)?,
            name: r.get(off + 1)?,
            avatar_shape: r.get(off + 2)?,
            avatar_glaze: r.get(off + 3)?,
            avatar_pattern: r.get(off + 4)?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Session {
    pub user: UserRow,
    /// "friend" | "guest"; cookies from before roles existed count as friend
    pub role: String,
    pub santa_key: Option<String>,
}

impl Session {
    pub fn can_edit(&self) -> bool {
        self.role != "guest"
    }
}

pub fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

/// The logged-in user, or None. A cookie whose user row no longer exists
/// (e.g. a wiped DB) counts as logged out instead of failing later on a
/// foreign key.
pub async fn session(state: &Shared, headers: &HeaderMap) -> ApiResult<Option<Session>> {
    let Some(raw) = cookie_value(headers, COOKIE_NAME) else { return Ok(None) };
    let raw = percent_encoding::percent_decode_str(raw).decode_utf8_lossy();
    let Some(data) = iron::unseal(&raw, &state.cfg.session_secret, util::now_ms()) else { return Ok(None) };
    let (Some(user_id), Some(_)) = (data.user_id, data.user_name) else { return Ok(None) };
    let user = state
        .db
        .read(move |c| {
            c.query_row(&format!("SELECT {} FROM users WHERE id = ?1", UserRow::COLS), [&user_id], |r| UserRow::from_row(r, 0))
                .optional()
        })
        .await?;
    Ok(user.map(|user| Session {
        user,
        role: if data.role.as_deref() == Some("guest") { "guest".into() } else { "friend".into() },
        santa_key: data.santa_key,
    }))
}

pub async fn require_session(state: &Shared, headers: &HeaderMap) -> ApiResult<Session> {
    session(state, headers).await?.ok_or(ApiError::Unauthorized)
}

// ── Boot ────────────────────────────────────────────────────────────────────

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn load_config() -> Config {
    let production = env("NODE_ENV").as_deref() == Some("production") || env("CLAYDATE_ENV").as_deref() == Some("production");
    let session_secret = match env("SESSION_SECRET") {
        Some(s) if s.len() >= 32 => s,
        _ if production => panic!("SESSION_SECRET must be set to a 32+ character value in production"),
        _ => {
            eprintln!("claydate: SESSION_SECRET not set — using insecure dev secret");
            "dev-only-secret-never-used-in-production".into()
        }
    };
    let passcode = |name: &str, default: &str| env(name).unwrap_or_else(|| default.into()).trim().to_lowercase();
    Config {
        session_secret,
        upload_dir: PathBuf::from(env("DATA_DIR").unwrap_or_else(|| "./data/uploads".into())),
        friend_passcode: passcode("FRIEND_PASSCODE", "sloslo"),
        guest_passcode: passcode("GUEST_PASSCODE", "throw"),
        santa_organizers: env("SANTA_ORGANIZERS")
            .unwrap_or_default()
            .split(',')
            .map(|n| n.trim().to_lowercase())
            .filter(|n| !n.is_empty())
            .collect(),
    }
}

pub fn router(state: Shared) -> Router {
    use web::{assets, pages as p, santa_pages as sp};
    Router::new()
        .route("/", get(p::root))
        .route("/login", get(p::login_page).post(p::login_post))
        .route("/logout", post(p::logout))
        .route("/calendar", get(p::calendar_root))
        .route("/calendar/upcoming", get(p::upcoming))
        .route("/calendar/week", get(p::week_root))
        .route("/calendar/week/{week}", get(p::week))
        .route("/calendar/{month}", get(p::month))
        .route("/meetups/new", get(p::new_meetup).post(p::new_meetup_post))
        .route("/meetups/{id}", get(p::meetup))
        .route("/meetups/{id}/rsvp", post(p::rsvp_post))
        .route("/meetups/{id}/comments", post(p::comment_post))
        .route("/meetups/{id}/gallery", get(p::gallery))
        .route("/photos/{id}/delete", post(p::delete_photo_post))
        .route("/santa", get(sp::home))
        .route("/santa/me", get(sp::my_list))
        .route("/santa/wishlists", get(sp::wishlists))
        .route("/santa/wishlists/{user_id}", get(sp::wishlist))
        .route("/santa/organize", get(sp::organize))
        .route("/santa/action/{name}", post(sp::action_post))
        .route("/santa/hide", post(sp::hide_post))
        .route("/healthz", get(|| async { "ok" }))
        .route("/api/upload", post(public::upload).layer(DefaultBodyLimit::max(UPLOAD_BODY_LIMIT)))
        .route("/api/feed/{token}", get(public::feed))
        .route("/api/meetup-ics/{id}", get(public::meetup_ics))
        .route("/uploads/{filename}", get(public::serve_upload))
        .route("/assets/{*file}", get(assets::get))
        .route("/icon.svg", get(assets::icon))
        .route("/favicon.ico", get(assets::icon))
        .fallback(web::fallback)
        .layer(middleware::from_fn_with_state(state.clone(), web::gate))
        // A bug in one handler answers 500 instead of taking the server down
        .layer(tower_http::catch_panic::CatchPanicLayer::new())
        .layer(tower_http::compression::CompressionLayer::new().gzip(true).quality(tower_http::CompressionLevel::Fastest))
        .with_state(state)
}

fn main() {
    let cfg = load_config();
    let db_path = PathBuf::from(env("DB_PATH").unwrap_or_else(|| "./data/claydate.db".into()));
    if let Some(dir) = db_path.parent() {
        std::fs::create_dir_all(dir).expect("create DB dir");
    }
    std::fs::create_dir_all(&cfg.upload_dir).expect("create upload dir");

    if std::env::args().nth(1).as_deref() == Some("seed") {
        let db = rusqlite::Connection::open(&db_path).expect("open database");
        db.execute_batch(db::SCHEMA).and_then(|_| db.execute_batch(include_str!("../seed.sql"))).expect("seed");
        println!("Seed complete: Maya + Jordan, 2 meetups, 3 RSVPs, 2 comments ({})", db_path.display());
        return;
    }

    let threads: usize = env("API_THREADS").and_then(|v| v.parse().ok()).unwrap_or(2);
    let readers: usize = env("DB_READERS").and_then(|v| v.parse().ok()).unwrap_or(4);
    let db = db::Db::open(&db_path, readers).expect("open database");
    let state = Arc::new(AppState {
        db,
        cfg,
        lockout: santa::Lockout::default(),
        photo_slot: tokio::sync::Semaphore::new(1),
        hash_slots: tokio::sync::Semaphore::new(2),
    });

    let addr = env("ADDR").or_else(|| env("PORT").map(|p| format!("0.0.0.0:{p}"))).unwrap_or_else(|| "127.0.0.1:3000".into());
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(threads)
        .max_blocking_threads(16)
        .enable_all()
        .build()
        .expect("tokio runtime")
        .block_on(async move {
            let listener = tokio::net::TcpListener::bind(&addr).await.expect("bind ADDR");
            println!("claydate listening on http://{addr} (db {})", db_path.display());
            axum::serve(listener, router(state))
                .with_graceful_shutdown(async {
                    let ctrl_c = tokio::signal::ctrl_c();
                    #[cfg(unix)]
                    {
                        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signal");
                        tokio::select! { _ = ctrl_c => {}, _ = term.recv() => {} }
                    }
                    #[cfg(not(unix))]
                    ctrl_c.await.ok();
                })
                .await
                .expect("server");
        });
}
