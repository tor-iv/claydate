//! Secret Santa endpoints. Messages are copied verbatim from the old server
//! actions (src/actions/santa.ts) so the UI reads exactly the same.

use crate::santa::{self, match_people, MatchResult, Mulberry32};
use crate::util::{is_valid_date, js_len, nanoid, now_ms};
use crate::{bad, require_session, ApiError, ApiResult, Session, Shared};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

const UNSEAL_CONFIRMATION: &str = "UNSEAL";
const LIMIT_WISH_TITLE: usize = 120;
const LIMIT_WISH_URL: usize = 500;
const LIMIT_WISH_PRICE: usize = 40;
const LIMIT_HOUSE_RULES: usize = 2000;
const LIMIT_BUDGET: usize = 40;
const LIMIT_NOTE: usize = 80;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/santa/home", get(home))
        .route("/santa/me", get(my_list))
        .route("/santa/wishlists", get(wishlists))
        .route("/santa/wishlists/{user_id}", get(wishlist))
        .route("/santa/organize", get(organize))
        .route("/santa/action/{name}", post(action))
}

// ── Context ─────────────────────────────────────────────────────────────────

struct Ctx {
    s: Session,
    is_organizer: bool,
    participant: Option<(Option<String>, i64)>, // (reveal_pin_hash, joined_at)
}

impl Ctx {
    fn json(&self) -> Value {
        json!({
            "user": { "id": self.s.user.id, "name": self.s.user.name },
            "role": self.s.role,
            "is_organizer": self.is_organizer,
            "participant": self.participant.as_ref().map(|(pin, joined)| json!({ "has_pin": pin.is_some(), "joined_at": joined })),
        })
    }
}

async fn ctx(st: &Shared, headers: &HeaderMap) -> ApiResult<Ctx> {
    let s = require_session(st, headers).await?;
    let uid = s.user.id.clone();
    let participant = st
        .db
        .read(move |c| {
            c.query_row("SELECT reveal_pin_hash, joined_at FROM santa_participants WHERE user_id = ?1", [&uid], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()
        })
        .await?;
    let is_organizer = s.can_edit() && st.cfg.santa_organizers.contains(&s.user.name.to_lowercase());
    Ok(Ctx { s, is_organizer, participant })
}

async fn organizer(st: &Shared, headers: &HeaderMap) -> ApiResult<Ctx> {
    let c = ctx(st, headers).await?;
    if !c.is_organizer {
        return Err(ApiError::Forbidden);
    }
    Ok(c)
}

fn exchange(c: &Connection) -> rusqlite::Result<Map<String, Value>> {
    // The singleton row is created at startup (db::Db::open), so this stays read-only
    c.query_row(
        "SELECT year, budget_text, deadline_date, house_rules, no_mutual_pairs, draw_status, drawn_at, unsealed_at FROM santa_exchange WHERE id = 'singleton'",
        [],
        |r| {
            let v = json!({
                "year": r.get::<_, i64>(0)?, "budget_text": r.get::<_, Option<String>>(1)?, "deadline_date": r.get::<_, Option<String>>(2)?,
                "house_rules": r.get::<_, Option<String>>(3)?, "no_mutual_pairs": r.get::<_, i64>(4)? != 0,
                "draw_status": r.get::<_, String>(5)?, "drawn_at": r.get::<_, Option<i64>>(6)?, "unsealed_at": r.get::<_, Option<i64>>(7)?,
            });
            Ok(v.as_object().cloned().unwrap_or_default())
        },
    )
}

fn draw_status(c: &Connection) -> rusqlite::Result<String> {
    Ok(exchange(c)?["draw_status"].as_str().unwrap_or("none").to_string())
}

fn audit(c: &Connection, actor: &str, action: &str, detail: Option<Value>) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO santa_audit_log (id, actor_id, action, detail, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![nanoid(), actor, action, detail.map(|d| d.to_string()), now_ms()],
    )?;
    Ok(())
}

fn name_of(c: &Connection, id: &str) -> rusqlite::Result<String> {
    Ok(c.query_row("SELECT name FROM users WHERE id = ?1", [id], |r| r.get(0)).optional()?.unwrap_or_else(|| id.to_string()))
}

fn wish_items(c: &Connection, user_id: &str) -> rusqlite::Result<Vec<Value>> {
    let mut s = c.prepare_cached("SELECT id, title, url, price_note, position FROM santa_wish_items WHERE user_id = ?1 ORDER BY position")?;
    let rows = s
        .query_map([user_id], |r| {
            Ok(json!({ "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "url": r.get::<_, Option<String>>(2)?, "price_note": r.get::<_, Option<String>>(3)?, "position": r.get::<_, i64>(4)? }))
        })?
        .collect::<Result<Vec<_>, _>>();
    rows
}

// ── Pages ───────────────────────────────────────────────────────────────────

async fn home(State(st): State<Shared>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let cx = ctx(&st, &headers).await?;
    let uid = cx.s.user.id.clone();
    let pin_hash = cx.participant.as_ref().and_then(|p| p.0.clone());
    let unlocked = match (&pin_hash, &cx.s.santa_key) {
        (Some(h), Some(k)) => santa::session_key_for(h) == *k,
        _ => false,
    };
    let is_participant = cx.participant.is_some();
    let data = st
        .db
        .read(move |c| {
            let ex = exchange(c)?;
            let participant_count: i64 = c.query_row("SELECT count(*) FROM santa_participants", [], |r| r.get(0))?;
            let my_items: i64 = c.query_row("SELECT count(*) FROM santa_wish_items WHERE user_id = ?1", [&uid], |r| r.get(0))?;
            let my_assignment = if is_participant {
                c.query_row(
                    "SELECT a.receiver_id, u.name FROM santa_assignments a JOIN users u ON u.id = a.receiver_id WHERE a.giver_id = ?1",
                    [&uid],
                    |r| Ok(json!({ "has": true, "receiver_id": r.get::<_, String>(0)?, "receiver_name": r.get::<_, String>(1)? })),
                )
                .optional()?
            } else {
                None
            };
            Ok((ex, participant_count, my_items, my_assignment))
        })
        .await?;
    let (ex, participant_count, my_items, assignment) = data;
    // The receiver's identity only leaves this service once the PIN is entered
    let my_assignment = assignment.map(|a| if unlocked { a } else { json!({ "has": true }) });
    Ok(Json(json!({
        "ctx": cx.json(), "exchange": ex, "participant_count": participant_count, "my_items": my_items,
        "my_assignment": my_assignment, "unlocked": unlocked, "organizers_configured": !st.cfg.santa_organizers.is_empty(),
    })))
}

async fn my_list(State(st): State<Shared>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let cx = ctx(&st, &headers).await?;
    let uid = cx.s.user.id.clone();
    let items = st.db.read(move |c| wish_items(c, &uid)).await?;
    Ok(Json(json!({ "ctx": cx.json(), "items": items })))
}

async fn wishlists(State(st): State<Shared>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let cx = ctx(&st, &headers).await?;
    let rows = st
        .db
        .read(|c| {
            let mut s = c.prepare_cached(
                "SELECT u.id, u.name, count(w.id) FROM santa_participants p JOIN users u ON u.id = p.user_id
                 LEFT JOIN santa_wish_items w ON w.user_id = u.id GROUP BY u.id ORDER BY u.name",
            )?;
            let rows = s
                .query_map([], |r| Ok(json!({ "id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "items": r.get::<_, i64>(2)? })))?
                .collect::<Result<Vec<_>, _>>();
            rows
        })
        .await?;
    Ok(Json(json!({ "ctx": cx.json(), "rows": rows })))
}

async fn wishlist(State(st): State<Shared>, headers: HeaderMap, Path(user_id): Path<String>) -> ApiResult<Json<Value>> {
    let cx = ctx(&st, &headers).await?;
    let out = st
        .db
        .read(move |c| {
            let Some(name) = c.query_row("SELECT name FROM users WHERE id = ?1", [&user_id], |r| r.get::<_, String>(0)).optional()? else {
                return Ok(None);
            };
            Ok(Some((json!({ "id": user_id, "name": name }), wish_items(c, &user_id)?)))
        })
        .await?;
    let (person, items) = out.ok_or(ApiError::NotFound)?;
    Ok(Json(json!({ "ctx": cx.json(), "person": person, "items": items })))
}

async fn organize(State(st): State<Shared>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let cx = organizer(&st, &headers).await?;
    let data = st
        .db
        .read(|c| {
            let ex = exchange(c)?;
            let mut s = c.prepare_cached(
                "SELECT u.id, u.name, p.reveal_pin_hash IS NOT NULL, p.joined_at FROM santa_participants p JOIN users u ON u.id = p.user_id ORDER BY u.name",
            )?;
            let roster = s
                .query_map([], |r| Ok(json!({ "id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "has_pin": r.get::<_, bool>(2)?, "joined_at": r.get::<_, i64>(3)? })))?
                .collect::<Result<Vec<_>, _>>()?;
            let mut s = c.prepare_cached("SELECT id, name FROM users WHERE id NOT IN (SELECT user_id FROM santa_participants) ORDER BY name")?;
            let others = s
                .query_map([], |r| Ok(json!({ "id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)? })))?
                .collect::<Result<Vec<_>, _>>()?;
            let mut s = c.prepare_cached("SELECT a_id, b_id, note FROM santa_exclusions ORDER BY rowid")?;
            let exclusions = s
                .query_map([], |r| Ok(json!({ "a_id": r.get::<_, String>(0)?, "b_id": r.get::<_, String>(1)?, "note": r.get::<_, Option<String>>(2)? })))?
                .collect::<Result<Vec<_>, _>>()?;
            let total: i64 = c.query_row("SELECT count(*) FROM santa_assignments", [], |r| r.get(0))?;
            let revealed: i64 = c.query_row("SELECT count(*) FROM santa_assignments WHERE revealed_at IS NOT NULL", [], |r| r.get(0))?;
            let mut s = c.prepare_cached(
                "SELECT l.id, l.action, l.detail, l.created_at, u.name FROM santa_audit_log l LEFT JOIN users u ON u.id = l.actor_id ORDER BY l.created_at LIMIT 200",
            )?;
            let log = s
                .query_map([], |r| {
                    Ok(json!({ "id": r.get::<_, String>(0)?, "action": r.get::<_, String>(1)?, "detail": r.get::<_, Option<String>>(2)?, "created_at": r.get::<_, i64>(3)?, "actor_name": r.get::<_, Option<String>>(4)? }))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            // Only the unsealed state ever joins receivers to names for the organizer
            let pairs = if ex["draw_status"] == "unsealed" {
                let mut s = c.prepare_cached(
                    "SELECT g.name, r.name, a.revealed_at FROM santa_assignments a JOIN users g ON g.id = a.giver_id JOIN users r ON r.id = a.receiver_id ORDER BY g.name",
                )?;
                let rows = s
                    .query_map([], |r| Ok(json!({ "giver": r.get::<_, String>(0)?, "receiver": r.get::<_, String>(1)?, "revealed": r.get::<_, Option<i64>>(2)? })))?
                    .collect::<Result<Vec<_>, _>>()?;
                rows
            } else {
                vec![]
            };
            Ok(json!({ "exchange": ex, "roster": roster, "others": others, "exclusions": exclusions, "total_assignments": total, "revealed": revealed, "log": log, "pairs": pairs }))
        })
        .await?;
    let mut data = data;
    data["ctx"] = cx.json();
    Ok(Json(data))
}

// ── Actions ─────────────────────────────────────────────────────────────────

type Form = HashMap<String, Value>;

fn field(f: &Form, k: &str) -> String {
    match f.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn notice(msg: impl Into<String>) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "notice": msg.into() })))
}

fn ok() -> ApiResult<Json<Value>> {
    Ok(Json(json!({})))
}

fn clean_url(raw: &str) -> Result<Option<String>, ()> {
    let s = raw.trim();
    if s.is_empty() {
        return Ok(None);
    }
    if js_len(s) > LIMIT_WISH_URL {
        return Err(());
    }
    let lower = s.to_ascii_lowercase();
    let with_scheme = if lower.starts_with("http://") || lower.starts_with("https://") { s.to_string() } else { format!("https://{s}") };
    match url::Url::parse(&with_scheme) {
        Ok(u) if u.scheme() == "http" || u.scheme() == "https" => Ok(Some(u.to_string())),
        _ => Err(()),
    }
}

/// Roster and exclusion edits are only allowed before a draw or after an unseal.
fn assert_editable(c: &Connection) -> ApiResult<()> {
    if draw_status(c)? == "drawn" {
        return bad("the draw already happened — unseal or re-draw before changing people or exclusions");
    }
    Ok(())
}

fn load_match_input(c: &Connection) -> rusqlite::Result<(Vec<String>, Vec<(String, String)>, bool)> {
    let mut s = c.prepare_cached("SELECT user_id FROM santa_participants ORDER BY rowid")?;
    let people = s.query_map([], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
    let mut s = c.prepare_cached("SELECT a_id, b_id FROM santa_exclusions ORDER BY rowid")?;
    let ex = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<_>, _>>()?;
    let no_mutual = exchange(c)?["no_mutual_pairs"].as_bool().unwrap_or(false);
    Ok((people, ex, no_mutual))
}

fn human_reason(c: &Connection, reason: String, blocked: Option<String>) -> rusqlite::Result<String> {
    Ok(match blocked {
        Some(id) => reason.replacen(&id, &name_of(c, &id)?, 1),
        None => reason,
    })
}

/// Draw and write assignments atomically if the status is still one we expect.
fn write_draw(c: &mut Connection, expect: &[&str]) -> ApiResult<usize> {
    let tx = c.transaction()?;
    let (people, ex, no_mutual) = load_match_input(&tx)?;
    let pairs = match match_people(&people, &ex, no_mutual, &mut Mulberry32::new(santa::random_seed()), None) {
        MatchResult::Ok(p) => p,
        MatchResult::Err { reason, blocked_id } => return bad(human_reason(&tx, reason, blocked_id)?),
    };
    let status = draw_status(&tx)?;
    if !expect.contains(&status.as_str()) {
        return bad("the draw state changed under you — refresh and look again");
    }
    tx.execute("DELETE FROM santa_assignments", [])?;
    {
        let mut ins = tx.prepare_cached("INSERT INTO santa_assignments (giver_id, receiver_id, revealed_at) VALUES (?1, ?2, NULL)")?;
        for (g, r) in &pairs {
            ins.execute([g, r])?;
        }
    }
    tx.execute("UPDATE santa_exchange SET draw_status = 'drawn', drawn_at = ?1, unsealed_at = NULL WHERE id = 'singleton'", [now_ms()])?;
    tx.commit()?;
    Ok(pairs.len())
}

async fn action(State(st): State<Shared>, headers: HeaderMap, Path(name): Path<String>, Json(f): Json<Form>) -> ApiResult<Json<Value>> {
    match name.as_str() {
        // ── participant actions ──
        "join" => {
            let cx = ctx(&st, &headers).await?;
            if !cx.s.can_edit() {
                return bad("guests can watch but not join — ask for the friend password");
            }
            let uid = cx.s.user.id.clone();
            st.db
                .write_api(move |c| {
                    if draw_status(c)? == "drawn" {
                        return bad("the draw already happened — ask the organizer to add you");
                    }
                    c.execute("INSERT OR IGNORE INTO santa_participants (user_id, joined_at) VALUES (?1, ?2)", params![uid, now_ms()])?;
                    audit(c, &uid, "joined", None)?;
                    notice("you're in! add a few wish list ideas.")
                })
                .await
        }
        "leave" => {
            let cx = ctx(&st, &headers).await?;
            let uid = cx.s.user.id.clone();
            st.db
                .write_api(move |c| {
                    if draw_status(c)? == "drawn" {
                        return bad("too late to leave — the draw already happened");
                    }
                    c.execute("DELETE FROM santa_participants WHERE user_id = ?1", [&uid])?;
                    audit(c, &uid, "left", None)?;
                    notice("you're out. come back any time before the draw.")
                })
                .await
        }
        "set-pin" => {
            let cx = ctx(&st, &headers).await?;
            if cx.participant.is_none() {
                return bad("you're not in the exchange");
            }
            let (pin, confirm) = (field(&f, "pin"), field(&f, "confirm"));
            if !santa::is_valid_passcode(&pin) {
                return bad("your pin must be 4 to 6 digits");
            }
            if pin != confirm {
                return bad("those two pins don't match");
            }
            let hash = tokio::task::spawn_blocking(move || santa::hash_passcode(&pin)).await.map_err(|e| ApiError::Internal(e.to_string()))?;
            let uid = cx.s.user.id.clone();
            let h2 = hash.clone();
            let changed = st
                .db
                .write(move |c| {
                    let n = c.execute("UPDATE santa_participants SET reveal_pin_hash = ?1 WHERE user_id = ?2 AND reveal_pin_hash IS NULL", params![h2, uid])?;
                    if n == 1 {
                        c.execute("UPDATE santa_assignments SET revealed_at = COALESCE(revealed_at, ?1) WHERE giver_id = ?2", params![now_ms(), uid])?;
                    }
                    Ok(n)
                })
                .await?;
            if changed != 1 {
                return bad("a pin was already set — enter it instead");
            }
            Ok(Json(json!({ "santa_key": santa::session_key_for(&hash) })))
        }
        "unlock" => {
            let cx = ctx(&st, &headers).await?;
            let Some(hash) = cx.participant.as_ref().and_then(|p| p.0.clone()) else { return bad("set a pin first") };
            let uid = cx.s.user.id.clone();
            let now = now_ms();
            if st.lockout.is_locked(&uid, now) {
                return bad("too many tries — wait a few minutes");
            }
            // Count before verifying so a burst of parallel guesses is counted up front
            st.lockout.register_failed(&uid, now);
            let pin = field(&f, "pin");
            let h2 = hash.clone();
            let ok = santa::is_valid_passcode(&pin)
                && tokio::task::spawn_blocking(move || santa::verify_passcode(&pin, &h2)).await.map_err(|e| ApiError::Internal(e.to_string()))?;
            if !ok {
                return bad("that's not your pin");
            }
            st.lockout.clear(&uid);
            st.db
                .write(move |c| c.execute("UPDATE santa_assignments SET revealed_at = COALESCE(revealed_at, ?1) WHERE giver_id = ?2", params![now_ms(), uid]))
                .await?;
            Ok(Json(json!({ "santa_key": santa::session_key_for(&hash) })))
        }
        "wish-add" => {
            let cx = ctx(&st, &headers).await?;
            if !cx.s.can_edit() {
                return bad("guests can't keep a list");
            }
            let title = field(&f, "title").trim().to_string();
            let url = clean_url(&field(&f, "url"));
            let price = field(&f, "price").trim().to_string();
            if title.is_empty() {
                return bad("what is it? give it a name");
            }
            if js_len(&title) > LIMIT_WISH_TITLE {
                return bad("keep the name a bit shorter");
            }
            let Ok(url) = url else { return bad("that link doesn't look right") };
            if js_len(&price) > LIMIT_WISH_PRICE {
                return bad("keep the price note short");
            }
            let uid = cx.s.user.id.clone();
            st.db
                .write(move |c| {
                    c.execute(
                        "INSERT INTO santa_wish_items (id, user_id, title, url, price_note, position, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, (SELECT COALESCE(MAX(position), 0) + 1 FROM santa_wish_items WHERE user_id = ?2), ?6)",
                        params![nanoid(), uid, title, url, Some(price).filter(|p| !p.is_empty()), now_ms()],
                    )
                })
                .await?;
            ok()
        }
        "wish-remove" => {
            let cx = ctx(&st, &headers).await?;
            let (id, uid) = (field(&f, "id"), cx.s.user.id.clone());
            st.db.write(move |c| c.execute("DELETE FROM santa_wish_items WHERE id = ?1 AND user_id = ?2", [&id, &uid])).await?;
            ok()
        }
        "wish-move" => {
            let cx = ctx(&st, &headers).await?;
            let (id, uid) = (field(&f, "id"), cx.s.user.id.clone());
            let dir: isize = if field(&f, "dir") == "up" { -1 } else { 1 };
            st.db
                .write(move |c| {
                    let tx = c.transaction()?;
                    let items: Vec<(String, i64)> = {
                        let mut s = tx.prepare_cached("SELECT id, position FROM santa_wish_items WHERE user_id = ?1 ORDER BY position")?;
                        let rows = s.query_map([&uid], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<_>, _>>()?;
                        rows
                    };
                    if let Some(idx) = items.iter().position(|i| i.0 == id) {
                        let swap = idx as isize + dir;
                        if swap >= 0 && (swap as usize) < items.len() {
                            let (a, b) = (&items[idx], &items[swap as usize]);
                            tx.execute("UPDATE santa_wish_items SET position = ?1 WHERE id = ?2", params![b.1, a.0])?;
                            tx.execute("UPDATE santa_wish_items SET position = ?1 WHERE id = ?2", params![a.1, b.0])?;
                        }
                    }
                    tx.commit()
                })
                .await?;
            ok()
        }

        // ── organizer actions ──
        "settings" => {
            let cx = organizer(&st, &headers).await?;
            let budget = field(&f, "budget").trim().to_string();
            let deadline = field(&f, "deadline").trim().to_string();
            let house_rules = field(&f, "houseRules").trim().to_string();
            let no_mutual = field(&f, "noMutual") == "on";
            if js_len(&budget) > LIMIT_BUDGET {
                return bad("keep the budget note short");
            }
            if !deadline.is_empty() && !is_valid_date(&deadline) {
                return bad("deadline must be a real date (YYYY-MM-DD)");
            }
            if js_len(&house_rules) > LIMIT_HOUSE_RULES {
                return bad("house rules are a bit long");
            }
            let uid = cx.s.user.id.clone();
            st.db
                .write_api(move |c| {
                    let ex = exchange(c)?;
                    // The chain rule is fixed once drawn (the checkbox is disabled, so it isn't posted)
                    let chain = if ex["draw_status"] == "drawn" { ex["no_mutual_pairs"].as_bool().unwrap_or(false) } else { no_mutual };
                    let opt = |s: &str| Some(s.to_string()).filter(|x| !x.is_empty());
                    c.execute(
                        "UPDATE santa_exchange SET budget_text = ?1, deadline_date = ?2, house_rules = ?3, no_mutual_pairs = ?4 WHERE id = 'singleton'",
                        params![opt(&budget), opt(&deadline), opt(&house_rules), chain],
                    )?;
                    audit(c, &uid, "settings_saved", Some(json!({ "budget": budget, "deadline": deadline, "noMutual": chain })))?;
                    notice("rules saved")
                })
                .await
        }
        "participant-add" | "participant-remove" => {
            let cx = organizer(&st, &headers).await?;
            let (target, uid, adding) = (field(&f, "userId"), cx.s.user.id.clone(), name == "participant-add");
            st.db
                .write_api(move |c| {
                    assert_editable(c)?;
                    let Some(user_name) = c.query_row("SELECT name FROM users WHERE id = ?1", [&target], |r| r.get::<_, String>(0)).optional()? else {
                        return if adding { bad("pick someone from the list") } else { ok() };
                    };
                    if adding {
                        c.execute("INSERT OR IGNORE INTO santa_participants (user_id, joined_at) VALUES (?1, ?2)", params![target, now_ms()])?;
                        audit(c, &uid, "participant_added", Some(json!({ "name": user_name })))?;
                        notice(format!("{user_name} is in"))
                    } else {
                        c.execute("DELETE FROM santa_participants WHERE user_id = ?1", [&target])?;
                        audit(c, &uid, "participant_removed", Some(json!({ "name": user_name })))?;
                        notice(format!("{user_name} is out"))
                    }
                })
                .await
        }
        "pin-reset" => {
            let cx = organizer(&st, &headers).await?;
            let (target, uid) = (field(&f, "userId"), cx.s.user.id.clone());
            st.lockout.clear(&target);
            st.db
                .write(move |c| {
                    c.execute("UPDATE santa_participants SET reveal_pin_hash = NULL WHERE user_id = ?1", [&target])?;
                    audit(c, &uid, "pin_reset", Some(json!({ "userId": target })))
                })
                .await?;
            notice("pin cleared — they can set a new one")
        }
        "exclusion-add" => {
            let cx = organizer(&st, &headers).await?;
            let (a, b) = (field(&f, "a"), field(&f, "b"));
            let note = field(&f, "note").trim().to_string();
            let uid = cx.s.user.id.clone();
            st.db
                .write_api(move |c| {
                    assert_editable(c)?;
                    if a == b {
                        return bad("pick two different people");
                    }
                    let (a, b) = if a < b { (a, b) } else { (b, a) };
                    if js_len(&note) > LIMIT_NOTE {
                        return bad("keep the note short");
                    }
                    let opt_note = Some(note.clone()).filter(|n| !n.is_empty());
                    if c.execute("INSERT INTO santa_exclusions (a_id, b_id, note) VALUES (?1, ?2, ?3)", params![a, b, opt_note]).is_err() {
                        return bad("that pair is already excluded (or one of them isn't in the exchange)");
                    }
                    audit(c, &uid, "exclusion_added", Some(json!({ "pair": [name_of(c, &a)?, name_of(c, &b)?], "note": note })))?;
                    notice("exclusion added")
                })
                .await
        }
        "exclusion-remove" => {
            let cx = organizer(&st, &headers).await?;
            let (a, b, uid) = (field(&f, "a"), field(&f, "b"), cx.s.user.id.clone());
            st.db
                .write_api(move |c| {
                    assert_editable(c)?;
                    c.execute("DELETE FROM santa_exclusions WHERE a_id = ?1 AND b_id = ?2", [&a, &b])?;
                    audit(c, &uid, "exclusion_removed", Some(json!({ "pair": [name_of(c, &a)?, name_of(c, &b)?] })))?;
                    notice("exclusion removed")
                })
                .await
        }
        "check" => {
            organizer(&st, &headers).await?;
            st.db
                .read(|c| {
                    let (people, ex, no_mutual) = load_match_input(c)?;
                    Ok(match match_people(&people, &ex, no_mutual, &mut Mulberry32::new(santa::random_seed()), None) {
                        MatchResult::Ok(_) => notice(format!("looks good — {} people, a valid draw exists", people.len())),
                        MatchResult::Err { reason, blocked_id } => bad(human_reason(c, reason, blocked_id)?),
                    })
                })
                .await?
        }
        "draw" => {
            let cx = organizer(&st, &headers).await?;
            let uid = cx.s.user.id.clone();
            st.db
                .write_api(move |c| {
                    let n = write_draw(c, &["none"])?;
                    audit(c, &uid, "draw", Some(json!({ "participants": n })))?;
                    notice(format!("drawn! {n} people have a person. shh."))
                })
                .await
        }
        "redraw" => {
            let cx = organizer(&st, &headers).await?;
            let uid = cx.s.user.id.clone();
            st.db
                .write_api(move |c| {
                    let status = draw_status(c)?;
                    if status == "none" {
                        return bad("nothing to re-draw yet");
                    }
                    let revealed: i64 = c.query_row("SELECT count(*) FROM santa_assignments WHERE revealed_at IS NOT NULL", [], |r| r.get(0))?;
                    if status == "drawn" && revealed > 0 {
                        return bad(format!("{revealed} {} already looked — unseal first if you really must", if revealed == 1 { "person has" } else { "people have" }));
                    }
                    let n = write_draw(c, &["drawn", "unsealed"])?;
                    audit(c, &uid, "redraw", Some(json!({ "participants": n, "previouslyRevealed": revealed })))?;
                    notice(format!("re-drawn. {n} people have a new person."))
                })
                .await
        }
        "unseal" => {
            let cx = organizer(&st, &headers).await?;
            if field(&f, "confirm").trim() != UNSEAL_CONFIRMATION {
                return bad(format!("type {UNSEAL_CONFIRMATION} to confirm"));
            }
            let uid = cx.s.user.id.clone();
            st.db
                .write_api(move |c| {
                    if draw_status(c)? != "drawn" {
                        return bad("nothing sealed right now");
                    }
                    // Log before the pairs become visible so the record always exists
                    let tx = c.transaction()?;
                    audit(&tx, &uid, "unseal", None)?;
                    tx.execute("UPDATE santa_exchange SET draw_status = 'unsealed', unsealed_at = ?1 WHERE id = 'singleton'", [now_ms()])?;
                    tx.commit()?;
                    notice("unsealed. the pairs are below — this is logged.")
                })
                .await
        }
        _ => Err(ApiError::NotFound),
    }
}
