//! Routes the browser and calendar apps call directly. Status codes, headers
//! and JSON bodies match the old Next.js route handlers exactly.

use crate::ics::{build_feed, feed_token, utc_date, MeetupIcs};
use crate::photos::{self, PhotoError};
use crate::util::{js_truncate, nanoid, now_ms};
use crate::{cookie_value, session, Shared, COOKIE_NAME, MAX_FILE_BYTES};
use axum::body::Body;
use axum::extract::{Multipart, Path, State};
use axum::http::{header, HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Redirect, Response};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde_json::json;
use subtle::ConstantTimeEq;

fn upload_err(status: StatusCode, msg: &str) -> Response {
    (status, Json(json!({ "ok": false, "error": msg }))).into_response()
}

pub fn is_safe_filename(name: &str) -> bool {
    match name.strip_suffix(".jpg") {
        Some(stem) => !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        None => false,
    }
}

pub async fn upload(State(st): State<Shared>, headers: HeaderMap, mut form: Multipart) -> Response {
    let s = match session(&st, &headers).await {
        Ok(Some(s)) => s,
        Ok(None) => return upload_err(StatusCode::UNAUTHORIZED, "Unauthorized"),
        Err(e) => return e.into_response(),
    };
    if !s.can_edit() {
        return upload_err(StatusCode::FORBIDDEN, "Forbidden");
    }

    let mut file: Option<Vec<u8>> = None;
    let mut too_large = false;
    let mut meetup_id: Option<String> = None;
    let mut caption: Option<String> = None;
    loop {
        let mut field = match form.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                too_large = true;
                break;
            }
            Err(_) => return upload_err(StatusCode::BAD_REQUEST, "Invalid form data"),
        };
        match field.name() {
            Some("file") if field.file_name().is_some() || field.content_type().is_some() => {
                // Stream the part, bailing as soon as it passes the limit
                let mut buf = Vec::new();
                loop {
                    match field.chunk().await {
                        Ok(Some(chunk)) => {
                            // Past the limit, keep draining (and dropping) the
                            // body so the client gets a readable 413 instead
                            // of a reset connection mid-upload
                            if too_large || buf.len() + chunk.len() > MAX_FILE_BYTES {
                                too_large = true;
                                buf = Vec::new();
                                continue;
                            }
                            buf.extend_from_slice(&chunk);
                        }
                        Ok(None) => break,
                        Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                            too_large = true;
                            break;
                        }
                        Err(_) => return upload_err(StatusCode::BAD_REQUEST, "Invalid form data"),
                    }
                }
                if !too_large {
                    file = Some(buf);
                }
            }
            Some("meetupId") => meetup_id = field.text().await.ok(),
            Some("caption") => caption = field.text().await.ok(),
            _ => {}
        }
    }

    if too_large {
        return upload_err(StatusCode::PAYLOAD_TOO_LARGE, "File too large (max 5MB)");
    }
    let Some(file) = file else { return upload_err(StatusCode::BAD_REQUEST, "Missing file") };
    let meetup_id = match meetup_id.map(|m| m.trim().to_string()) {
        Some(m) if !m.is_empty() => m,
        _ => return upload_err(StatusCode::BAD_REQUEST, "Missing meetupId"),
    };

    let mid = meetup_id.clone();
    match st.db.read(move |c| c.query_row("SELECT 1 FROM meetups WHERE id = ?1", [&mid], |_| Ok(())).optional()).await {
        Ok(Some(())) => {}
        Ok(None) => return upload_err(StatusCode::NOT_FOUND, "Meetup not found"),
        Err(e) => return crate::ApiError::from(e).into_response(),
    }

    // Decode/resize is CPU- and memory-heavy: one at a time, off the async workers
    let _permit = st.photo_slot.acquire().await;
    let processed = tokio::task::spawn_blocking(move || {
        let fmt = image::guess_format(&file).ok().map(|f| format!("{f:?}").to_lowercase());
        (photos::process(&file), fmt)
    })
    .await;
    let jpeg = match processed {
        Ok((Ok(j), _)) => j,
        Ok((Err(PhotoError::Unsupported), fmt)) => {
            let msg = match fmt {
                Some(f) => format!("Unsupported image format: {f}. Only jpeg, png, and webp are accepted."),
                None => "Unsupported image format. Only jpeg, png, and webp are accepted.".into(),
            };
            return upload_err(StatusCode::UNSUPPORTED_MEDIA_TYPE, &msg);
        }
        Ok((Err(PhotoError::TooLarge), _)) => {
            return upload_err(StatusCode::UNPROCESSABLE_ENTITY, "that photo is too big to process — try a smaller or lower-resolution one");
        }
        Ok((Err(PhotoError::Processing(e)), _)) => {
            eprintln!("[upload] image error: {e}");
            return upload_err(StatusCode::INTERNAL_SERVER_ERROR, "Failed to process image");
        }
        Err(e) => {
            eprintln!("[upload] worker error: {e}");
            return upload_err(StatusCode::INTERNAL_SERVER_ERROR, "Failed to process image");
        }
    };

    let filename = format!("{}.jpg", nanoid());
    if let Err(e) = tokio::fs::write(st.cfg.upload_dir.join(&filename), &jpeg).await {
        eprintln!("[upload] write error: {e}");
        return upload_err(StatusCode::INTERNAL_SERVER_ERROR, "Failed to process image");
    }

    let caption = caption.map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).map(|c| js_truncate(&c, 140));
    let (fname, uid) = (filename.clone(), s.user.id.clone());
    let res = st
        .db
        .write(move |c| {
            c.execute(
                "INSERT INTO gallery_photos (id, meetup_id, user_id, filename, caption, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![nanoid(), meetup_id, uid, fname, caption, now_ms()],
            )
        })
        .await;
    if let Err(e) = res {
        let _ = tokio::fs::remove_file(st.cfg.upload_dir.join(&filename)).await;
        return crate::ApiError::from(e).into_response();
    }
    Json(json!({ "ok": true, "filename": filename })).into_response()
}

pub async fn serve_upload(State(st): State<Shared>, Path(filename): Path<String>) -> Response {
    let not_found = || (StatusCode::NOT_FOUND, Json(json!({ "error": "Not found" }))).into_response();
    if !is_safe_filename(&filename) {
        return not_found();
    }
    match tokio::fs::read(st.cfg.upload_dir.join(&filename)).await {
        Ok(bytes) => (
            [(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "public, max-age=31536000, immutable")],
            Body::from(bytes),
        )
            .into_response(),
        Err(_) => not_found(),
    }
}

type IcsRow = (String, String, String, String, String, Option<String>, i64);

fn row_to_ics(r: &rusqlite::Row) -> rusqlite::Result<IcsRow> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
}

fn render(rows: &[IcsRow]) -> String {
    let items: Vec<MeetupIcs> = rows
        .iter()
        .map(|(id, title, location, date, time, note, created_at)| MeetupIcs {
            id,
            title,
            location,
            date,
            time,
            note: note.as_deref(),
            created_at: *created_at,
        })
        .collect();
    build_feed(&items)
}

const ICS_COLS: &str = "id, title, location, date, time, note, created_at";

pub async fn feed(State(st): State<Shared>, Path(token): Path<String>) -> Response {
    let expected = feed_token(&st.cfg.session_secret);
    if !bool::from(token.as_bytes().ct_eq(expected.as_bytes())) {
        return StatusCode::NOT_FOUND.into_response();
    }
    // Recently-past events stay around in subscribed calendars for 60 days
    let since = utc_date(now_ms() - 60 * 24 * 60 * 60 * 1000);
    let rows = st
        .db
        .read(move |c| {
            let mut s = c.prepare_cached(&format!("SELECT {ICS_COLS} FROM meetups WHERE date >= ?1 ORDER BY date"))?;
            let rows = s.query_map([&since], row_to_ics)?.collect::<Result<Vec<_>, _>>();
            rows
        })
        .await;
    match rows {
        Ok(rows) => (
            [
                (header::CONTENT_TYPE, "text/calendar; charset=utf-8"),
                (header::CONTENT_DISPOSITION, "inline; filename=\"claydate.ics\""),
                (header::CACHE_CONTROL, "public, max-age=300"),
            ],
            render(&rows),
        )
            .into_response(),
        Err(e) => crate::ApiError::from(e).into_response(),
    }
}

pub async fn meetup_ics(State(st): State<Shared>, headers: HeaderMap, uri: Uri, Path(id): Path<String>) -> Response {
    // Same gate the Next proxy applied: no session cookie → login, then back here
    if cookie_value(&headers, COOKIE_NAME).is_none() {
        let next = uri.path_and_query().map(|p| p.as_str()).unwrap_or("/");
        let enc = percent_encoding::utf8_percent_encode(next, percent_encoding::NON_ALPHANUMERIC);
        return Redirect::temporary(&format!("/login?next={enc}")).into_response();
    }
    let id2 = id.clone();
    let row = st
        .db
        .read(move |c| c.query_row(&format!("SELECT {ICS_COLS} FROM meetups WHERE id = ?1"), [&id2], row_to_ics).optional())
        .await;
    match row {
        Ok(Some(r)) => {
            let safe: String = id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
            (
                [
                    (header::CONTENT_TYPE, "text/calendar; charset=utf-8".to_string()),
                    (header::CONTENT_DISPOSITION, format!("attachment; filename=\"claydate-{safe}.ics\"")),
                    (header::CACHE_CONTROL, "no-store".to_string()),
                ],
                render(&[r]),
            )
                .into_response()
        }
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => crate::ApiError::from(e).into_response(),
    }
}
