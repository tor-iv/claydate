//! The website: every page is rendered here, server-side, with maud.
//!
//! Nothing runs in Node any more. The few interactive pieces are small
//! prebuilt scripts in `server/assets/` (built from `src/client/` by
//! `pnpm build:assets`) that are compiled into the binary:
//! - `app.js` — form double-submit guard, photo uploader, week-grid tap to
//!   create, mobile scroll-to-today;
//! - `login.js` — the avatar builder (React), loaded on the login page only.

pub mod assets;
pub mod avatar;
pub mod dates;
pub mod doodles;
pub mod pages;
pub mod santa_pages;
pub mod ui;

use crate::iron::{self, SessionData};
use crate::{session, ApiError, Session, Shared, COOKIE_NAME};
use axum::extract::{FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Redirect, Response};
use maud::Markup;

/// ~1 year, same as the old iron-session config.
pub const SESSION_TTL_SECS: i64 = 365 * 24 * 60 * 60;

/// Per-request context for page handlers: the signed-in user (resolved once
/// by [`gate`]) and the request path for nav highlighting and `?next=`.
#[derive(Clone)]
pub struct Ctx {
    pub session: Option<Session>,
    pub path: String,
    pub query: String,
    pub host: String,
}

impl Ctx {
    pub fn user(&self) -> Option<&Session> {
        self.session.as_ref()
    }
    pub fn can_edit(&self) -> bool {
        self.session.as_ref().map(|s| s.can_edit()).unwrap_or(false)
    }
    pub fn path_and_query(&self) -> String {
        if self.query.is_empty() {
            self.path.clone()
        } else {
            format!("{}?{}", self.path, self.query)
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Ctx {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts.extensions.get::<Ctx>().cloned().ok_or_else(|| StatusCode::INTERNAL_SERVER_ERROR.into_response())
    }
}

fn is_public(path: &str) -> bool {
    path == "/login"
        || path.starts_with("/login/")
        || path == "/api/upload"
        || path.starts_with("/uploads/")
        || path.starts_with("/api/feed/")
        || path.starts_with("/assets/")
        || matches!(path, "/icon.svg" | "/favicon.ico" | "/healthz")
}

pub fn login_redirect(next: &str) -> Response {
    if next == "/" || next.is_empty() {
        return see_other("/login");
    }
    see_other(&format!("/login?next={}", enc(next)))
}

/// `encodeURIComponent`
pub fn enc(s: &str) -> String {
    const SET: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'!')
        .remove(b'~')
        .remove(b'*')
        .remove(b'\'')
        .remove(b'(')
        .remove(b')');
    percent_encoding::utf8_percent_encode(s, SET).to_string()
}

/// `URLSearchParams` style (`+` for spaces), for `?error=` / `?notice=`.
pub fn form_enc(pairs: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new()).extend_pairs(pairs).finish()
}

pub fn see_other(to: &str) -> Response {
    // Every caller passes an encoded path, but never panic on a bad header value
    match HeaderValue::from_str(to) {
        Ok(_) => Redirect::to(to).into_response(),
        Err(_) => Redirect::to("/").into_response(),
    }
}

/// Middleware on every route: same-origin check for POSTs, then the
/// session, then the sign-in wall (what Next's `proxy.ts` used to do).
pub async fn gate(State(st): State<Shared>, mut req: Request, next: Next) -> Response {
    let headers = req.headers().clone();
    let host = headers
        .get("x-forwarded-host")
        .or_else(|| headers.get(header::HOST))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    if req.method() == Method::POST && !same_origin(&headers, &host) {
        return (StatusCode::FORBIDDEN, "cross-site form posts are not allowed").into_response();
    }

    let path = req.uri().path().to_string();
    let query = req.uri().query().unwrap_or("").to_string();
    if path.starts_with("/assets/") || path == "/healthz" {
        return next.run(req).await;
    }
    let session = match session(&st, &headers).await {
        Ok(s) => s,
        Err(e) => return e.into_response(),
    };
    if session.is_none() && !is_public(&path) {
        // After signing in, `next` is opened with a GET: for a form post,
        // send them back to the page the form was on instead.
        let full = if req.method() == Method::GET || req.method() == Method::HEAD {
            if query.is_empty() { path.clone() } else { format!("{path}?{query}") }
        } else {
            referer_path(&headers, &host).unwrap_or_default()
        };
        return login_redirect(&full);
    }
    req.extensions_mut().insert(Ctx { session, path, query, host });
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    // No framing: keeps the RSVP and Santa buttons safe from clickjacking
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    res
}

/// Path and query of a same-site Referer.
fn referer_path(headers: &HeaderMap, host: &str) -> Option<String> {
    let u = url::Url::parse(headers.get(header::REFERER)?.to_str().ok()?).ok()?;
    let authority = match u.port() {
        Some(p) => format!("{}:{p}", u.host_str()?),
        None => u.host_str()?.to_string(),
    };
    if !authority.eq_ignore_ascii_case(host) || u.path().starts_with("/login") {
        return None;
    }
    Some(match u.query() {
        Some(q) => format!("{}?{q}", u.path()),
        None => u.path().to_string(),
    })
}

/// A POST must come from a page on this site. Browsers send `Origin` on
/// every form post and fetch; a missing header (old clients, curl) is let
/// through because the SameSite=Lax cookie already stays home.
fn same_origin(headers: &HeaderMap, host: &str) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return true;
    };
    match url::Url::parse(origin) {
        Ok(u) => {
            let authority = match (u.host_str(), u.port()) {
                (Some(h), Some(p)) => format!("{h}:{p}"),
                (Some(h), None) => h.to_string(),
                _ => return false,
            };
            !host.is_empty() && authority.eq_ignore_ascii_case(host)
        }
        Err(_) => false,
    }
}

// ── Cookies ─────────────────────────────────────────────────────────────────

fn secure_cookies() -> bool {
    std::env::var("HTTPS").map(|v| v == "true").unwrap_or(false)
}

pub fn session_cookie(st: &Shared, data: &SessionData) -> HeaderValue {
    let sealed = iron::seal(data, &st.cfg.session_secret, crate::util::now_ms(), SESSION_TTL_SECS * 1000);
    // iron-session subtracts its 60s skew from Max-Age
    let mut c = format!("{COOKIE_NAME}={sealed}; Max-Age={}; Path=/; HttpOnly; SameSite=Lax", SESSION_TTL_SECS - 60);
    if secure_cookies() {
        c.push_str("; Secure");
    }
    HeaderValue::from_str(&c).expect("cookie is ascii")
}

pub fn clear_cookie() -> HeaderValue {
    let mut c = format!("{COOKIE_NAME}=; Max-Age=0; Path=/; HttpOnly; SameSite=Lax");
    if secure_cookies() {
        c.push_str("; Secure");
    }
    HeaderValue::from_str(&c).expect("cookie is ascii")
}

pub fn with_cookie(mut resp: Response, cookie: HeaderValue) -> Response {
    resp.headers_mut().append(header::SET_COOKIE, cookie);
    resp
}

/// The session as stored, for re-sealing after a change.
pub fn session_data(s: &Session) -> SessionData {
    SessionData { user_id: Some(s.user.id.clone()), user_name: Some(s.user.name.clone()), role: Some(s.role.clone()), santa_key: s.santa_key.clone() }
}

// ── Responses ───────────────────────────────────────────────────────────────

pub fn html(status: StatusCode, m: Markup) -> Response {
    let mut r = (status, Html(m.into_string())).into_response();
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    r
}

pub fn not_found(cx: &Ctx) -> Response {
    html(StatusCode::NOT_FOUND, ui::not_found_page(cx))
}

/// Turn an error from one of the JSON handlers into what a page shows.
pub fn page_error(cx: &Ctx, e: ApiError) -> Response {
    match e {
        ApiError::Unauthorized => login_redirect(&cx.path_and_query()),
        ApiError::NotFound | ApiError::Forbidden => not_found(cx),
        ApiError::Bad(m) => html(StatusCode::BAD_REQUEST, ui::error_page(cx, &m)),
        ApiError::Internal(m) => {
            eprintln!("[claydate] internal error: {m}");
            html(StatusCode::INTERNAL_SERVER_ERROR, ui::error_page(cx, "Something went wrong on our side. Try again in a moment."))
        }
    }
}

pub async fn fallback(cx: Ctx) -> Response {
    not_found(&cx)
}
