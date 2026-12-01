//! Users, meetups, RSVPs, comments and gallery rows.

use crate::util::{is_valid_date, is_valid_time, js_len, nanoid, now_ms};
use crate::{bad, require_session, session, ApiError, ApiResult, Shared, UserRow};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const DEFAULT_LOCATION: &str = "Slo Slo Studio";

// ── Me / login ──────────────────────────────────────────────────────────────

pub async fn me(State(st): State<Shared>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    Ok(Json(match session(&st, &headers).await? {
        Some(s) => json!({ "user": s.user, "role": s.role }),
        None => json!({ "user": null, "role": null }),
    }))
}

#[derive(Deserialize)]
pub struct LoginBody {
    name: String,
    passcode: String,
    /// Already sanitized by the Next login action (lib/avatars.ts owns the
    /// avatar grammar); capped here as a backstop.
    avatar_shape: String,
    avatar_glaze: String,
    avatar_pattern: String,
}

pub async fn login(State(st): State<Shared>, Json(b): Json<LoginBody>) -> ApiResult<Json<Value>> {
    // Passcode BEFORE touching the DB — a wrong password must never log anyone in
    let code = b.passcode.trim().to_lowercase();
    let role = if code == st.cfg.friend_passcode {
        "friend"
    } else if code == st.cfg.guest_passcode {
        "guest"
    } else {
        return bad("that's not the password — ask a friend");
    };
    let name = b.name.trim().to_string();
    if name.is_empty() {
        return bad("Name can't be empty — what do your friends call you?");
    }
    if js_len(&name) > 50 {
        return bad("That name is a bit long! Keep it under 50 characters.");
    }
    if [&b.avatar_shape, &b.avatar_glaze, &b.avatar_pattern].iter().any(|s| s.len() > 400) {
        return bad("that avatar is too fancy — try again");
    }

    let (id, name) = st
        .db
        .write(move |c| {
            let tx = c.transaction()?;
            let existing: Option<(String, String)> = tx
                .query_row("SELECT id, name FROM users WHERE lower(name) = lower(?1) LIMIT 1", [&name], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?;
            let out = match existing {
                Some((id, original)) => {
                    tx.execute(
                        "UPDATE users SET avatar_shape = ?1, avatar_glaze = ?2, avatar_pattern = ?3 WHERE id = ?4",
                        params![b.avatar_shape, b.avatar_glaze, b.avatar_pattern, id],
                    )?;
                    (id, original) // keep the original casing
                }
                None => {
                    let id = nanoid();
                    tx.execute(
                        "INSERT INTO users (id, name, avatar_shape, avatar_glaze, avatar_pattern, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![id, name, b.avatar_shape, b.avatar_glaze, b.avatar_pattern, now_ms()],
                    )?;
                    (id, name)
                }
            };
            tx.commit()?;
            Ok(out)
        })
        .await?;
    Ok(Json(json!({ "user_id": id, "user_name": name, "role": role })))
}

// ── Calendar reads ──────────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct Range {
    from: String,
    to: Option<String>,
}

pub async fn list_range(State(st): State<Shared>, headers: HeaderMap, Query(q): Query<Range>) -> ApiResult<Json<Value>> {
    require_session(&st, &headers).await?;
    let to = q.to.unwrap_or_else(|| "9999-12-31".into());
    let rows = st
        .db
        .read(move |c| {
            let mut s = c.prepare_cached("SELECT id, title, date, time FROM meetups WHERE date >= ?1 AND date <= ?2 ORDER BY date, time")?;
            let rows = s
                .query_map([&q.from, &to], |r| {
                    Ok(json!({ "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "date": r.get::<_, String>(2)?, "time": r.get::<_, String>(3)? }))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .await?;
    Ok(Json(Value::Array(rows)))
}

pub async fn upcoming(State(st): State<Shared>, headers: HeaderMap, Query(q): Query<Range>) -> ApiResult<Json<Value>> {
    require_session(&st, &headers).await?;
    let rows = st
        .db
        .read(move |c| {
            // One pass: RSVP counts aggregated per meetup in the same query
            let mut s = c.prepare_cached(
                "SELECT m.id, m.title, m.location, m.date, m.time,
                        COALESCE(SUM(r.status = 'yes'), 0), COALESCE(SUM(r.status = 'maybe'), 0)
                 FROM meetups m LEFT JOIN rsvps r ON r.meetup_id = m.id
                 WHERE m.date >= ?1
                 GROUP BY m.id ORDER BY m.date, m.time",
            )?;
            let rows = s
                .query_map([&q.from], |r| {
                    Ok(json!({
                        "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "location": r.get::<_, String>(2)?,
                        "date": r.get::<_, String>(3)?, "time": r.get::<_, String>(4)?,
                        "yes": r.get::<_, i64>(5)?, "maybe": r.get::<_, i64>(6)?,
                    }))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .await?;
    Ok(Json(Value::Array(rows)))
}

// ── Meetup detail ───────────────────────────────────────────────────────────

#[derive(Serialize)]
struct MeetupRow {
    id: String,
    title: String,
    location: String,
    date: String,
    time: String,
    note: Option<String>,
    created_by: String,
    created_at: i64,
}

pub async fn detail(State(st): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    require_session(&st, &headers).await?;
    let out = st
        .db
        .read(move |c| {
            let Some(m) = c
                .query_row(
                    "SELECT id, title, location, date, time, note, created_by, created_at FROM meetups WHERE id = ?1",
                    [&id],
                    |r| {
                        Ok(MeetupRow {
                            id: r.get(0)?, title: r.get(1)?, location: r.get(2)?, date: r.get(3)?, time: r.get(4)?,
                            note: r.get(5)?, created_by: r.get(6)?, created_at: r.get(7)?,
                        })
                    },
                )
                .optional()?
            else {
                return Ok(None);
            };
            let creator = c
                .query_row(&format!("SELECT {} FROM users WHERE id = ?1", UserRow::COLS), [&m.created_by], |r| UserRow::from_row(r, 0))
                .optional()?;
            let mut s = c.prepare_cached(&format!(
                "SELECT r.status, {} FROM rsvps r JOIN users u ON u.id = r.user_id WHERE r.meetup_id = ?1 ORDER BY r.rowid",
                prefixed("u")
            ))?;
            let rsvps = s
                .query_map([&id], |r| {
                    let u = UserRow::from_row(r, 1)?;
                    Ok(json!({ "status": r.get::<_, String>(0)?, "user": u }))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let mut s = c.prepare_cached(&format!(
                "SELECT c.id, c.body, c.created_at, {} FROM comments c JOIN users u ON u.id = c.user_id WHERE c.meetup_id = ?1 ORDER BY c.created_at",
                prefixed("u")
            ))?;
            let comments = s
                .query_map([&id], |r| {
                    Ok(json!({ "id": r.get::<_, String>(0)?, "body": r.get::<_, String>(1)?, "created_at": r.get::<_, i64>(2)?, "user": UserRow::from_row(r, 3)? }))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Some(json!({ "meetup": m, "creator": creator, "rsvps": rsvps, "comments": comments })))
        })
        .await?;
    out.map(Json).ok_or(ApiError::NotFound)
}

fn prefixed(alias: &str) -> String {
    UserRow::COLS.split(", ").map(|c| format!("{alias}.{c}")).collect::<Vec<_>>().join(", ")
}

// ── Writes ──────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct NewMeetup {
    #[serde(default)]
    title: String,
    #[serde(default)]
    date: String,
    #[serde(default)]
    time: String,
    #[serde(default)]
    location: String,
    #[serde(default)]
    note: String,
}

pub async fn create(State(st): State<Shared>, headers: HeaderMap, Json(b): Json<NewMeetup>) -> ApiResult<Json<Value>> {
    let s = require_session(&st, &headers).await?;
    if !s.can_edit() {
        return Err(ApiError::Forbidden);
    }
    let title = b.title.trim().to_string();
    if title.is_empty() {
        return bad("Title can't be empty!");
    }
    if js_len(&title) > 80 {
        return bad("Title must be 80 characters or fewer.");
    }
    let date = b.date.trim().to_string();
    if date.len() != 10 || !date.bytes().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == b'-' } else { c.is_ascii_digit() }) {
        return bad("Please pick a valid date!");
    }
    if !is_valid_date(&date) {
        return bad("That date doesn't exist!");
    }
    let time = b.time.trim().to_string();
    if !is_valid_time(&time) {
        return bad("Please pick a valid time!");
    }
    let location = match b.location.trim() {
        "" => DEFAULT_LOCATION.to_string(),
        l => l.to_string(),
    };
    if js_len(&location) > 80 {
        return bad("Location must be 80 characters or fewer.");
    }
    let note = Some(b.note.trim().to_string()).filter(|n| !n.is_empty());
    if note.as_deref().map(js_len).unwrap_or(0) > 500 {
        return bad("Note must be 500 characters or fewer.");
    }

    let id = nanoid();
    let user_id = s.user.id.clone();
    let mid = id.clone();
    st.db
        .write(move |c| {
            let now = now_ms();
            let tx = c.transaction()?;
            tx.execute(
                "INSERT INTO meetups (id, title, location, date, time, note, created_by, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![mid, title, location, date, time, note, user_id, now],
            )?;
            // Creator auto-RSVPs "yes" — they're hosting!
            tx.execute(
                "INSERT INTO rsvps (id, meetup_id, user_id, status, updated_at) VALUES (?1, ?2, ?3, 'yes', ?4)",
                params![nanoid(), mid, user_id, now],
            )?;
            tx.commit()
        })
        .await?;
    Ok(Json(json!({ "id": id })))
}

#[derive(Deserialize)]
pub struct RsvpBody {
    status: String,
}

pub async fn rsvp(State(st): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(b): Json<RsvpBody>) -> ApiResult<StatusCode> {
    let s = require_session(&st, &headers).await?;
    if !s.can_edit() {
        return Err(ApiError::Forbidden);
    }
    if !matches!(b.status.as_str(), "yes" | "no" | "maybe") {
        return bad("bad status");
    }
    let changed = st
        .db
        .write(move |c| {
            // INSERT … SELECT only fires when the meetup exists
            c.execute(
                "INSERT INTO rsvps (id, meetup_id, user_id, status, updated_at)
                 SELECT ?1, id, ?3, ?4, ?5 FROM meetups WHERE id = ?2
                 ON CONFLICT(meetup_id, user_id) DO UPDATE SET status = excluded.status, updated_at = excluded.updated_at",
                params![nanoid(), id, s.user.id, b.status, now_ms()],
            )
        })
        .await?;
    if changed == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct CommentBody {
    body: String,
}

pub async fn comment(State(st): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(b): Json<CommentBody>) -> ApiResult<StatusCode> {
    let s = require_session(&st, &headers).await?;
    if !s.can_edit() {
        return Err(ApiError::Forbidden);
    }
    let body = b.body.trim().to_string();
    if body.is_empty() || js_len(&body) > 500 {
        return bad("comments are 1 to 500 characters");
    }
    let changed = st
        .db
        .write(move |c| {
            c.execute(
                "INSERT INTO comments (id, meetup_id, user_id, body, created_at) SELECT ?1, id, ?3, ?4, ?5 FROM meetups WHERE id = ?2",
                params![nanoid(), id, s.user.id, body, now_ms()],
            )
        })
        .await?;
    if changed == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

// ── Gallery ─────────────────────────────────────────────────────────────────

pub async fn photos(State(st): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    require_session(&st, &headers).await?;
    let out = st
        .db
        .read(move |c| {
            let Some(title) = c.query_row("SELECT title FROM meetups WHERE id = ?1", [&id], |r| r.get::<_, String>(0)).optional()? else {
                return Ok(None);
            };
            let mut s = c.prepare_cached(&format!(
                "SELECT p.id, p.filename, p.caption, p.created_at, {} FROM gallery_photos p JOIN users u ON u.id = p.user_id
                 WHERE p.meetup_id = ?1 ORDER BY p.created_at DESC",
                prefixed("u")
            ))?;
            let photos = s
                .query_map([&id], |r| {
                    Ok(json!({
                        "id": r.get::<_, String>(0)?, "filename": r.get::<_, String>(1)?, "caption": r.get::<_, Option<String>>(2)?,
                        "created_at": r.get::<_, i64>(3)?, "user": UserRow::from_row(r, 4)?,
                    }))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Some(json!({ "meetup": { "id": id, "title": title }, "photos": photos })))
        })
        .await?;
    out.map(Json).ok_or(ApiError::NotFound)
}

pub async fn delete_photo(State(st): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let s = require_session(&st, &headers).await?;
    if !s.can_edit() {
        return Err(ApiError::Forbidden);
    }
    // Only the owner may delete; the row goes first so a failed unlink never orphans it
    let deleted = st
        .db
        .write(move |c| {
            c.query_row(
                "DELETE FROM gallery_photos WHERE id = ?1 AND user_id = ?2 RETURNING filename, meetup_id",
                params![id, s.user.id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()
        })
        .await?;
    let Some((filename, meetup_id)) = deleted else {
        return Ok(Json(json!({ "deleted": false })));
    };
    if crate::public::is_safe_filename(&filename) {
        if let Err(e) = tokio::fs::remove_file(st.cfg.upload_dir.join(&filename)).await {
            if e.kind() != std::io::ErrorKind::NotFound {
                eprintln!("[gallery] failed to unlink {filename}: {e}");
            }
        }
    }
    Ok(Json(json!({ "deleted": true, "meetup_id": meetup_id })))
}
