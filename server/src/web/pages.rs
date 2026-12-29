//! Calendar, meetup, gallery and login pages, plus their form posts.

use super::dates::{self, format_friendly_date, format_long_date, format_short_epoch, format_time_12h};
use super::ui::{self, doodle, ink_class, submit, user_vase, view_toggle, wobbly_card, Head, Ink, NAV_ARROW, TODAY_LINK};
use super::{enc, form_enc, html, page_error, see_other, session_cookie, with_cookie, Ctx};
use crate::iron::SessionData;
use crate::jsfmt::num;
use crate::meetups::{self, DEFAULT_LOCATION};
use crate::util::{is_valid_date, is_valid_time, now_ms};
use crate::{ApiError, Shared, UserRow};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::{Form, Json};
use maud::{html, Markup};
use serde_json::Value;
use std::collections::HashMap;

type Params = Query<HashMap<String, String>>;

fn user_of(v: &Value) -> UserRow {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    UserRow { id: s("id"), name: s("name"), avatar_shape: s("avatar_shape"), avatar_glaze: s("avatar_glaze"), avatar_pattern: s("avatar_pattern") }
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

const PLAN_LINK: &str = "display:inline-flex;align-items:center;gap:8px;padding:10px 20px;font-family:var(--font-hand);font-size:1rem;color:var(--color-clay-cream);background:var(--color-clay-rust);border:2px solid var(--color-clay-ink);border-radius:10px;box-shadow:2px 3px 0px #2C1810;text-decoration:none";
const H1_SMALL: &str = "font-family:var(--font-hand);font-size:clamp(1.3rem, 4vw, 1.7rem);font-weight:700;color:var(--color-clay-ink);margin:0";

// ── Redirects ───────────────────────────────────────────────────────────────

pub async fn root() -> Response {
    see_other("/calendar")
}

pub async fn calendar_root() -> Response {
    see_other(&format!("/calendar/{}", dates::current_month_param(now_ms())))
}

pub async fn week_root() -> Response {
    see_other(&format!("/calendar/week/{}", dates::current_week_param(now_ms())))
}

// ── Login ───────────────────────────────────────────────────────────────────

/// Post-login destinations: same-site paths only. Browsers drop tabs and
/// newlines and read `\` as `/` in URLs, so `/\t/evil.com` would become
/// `//evil.com`: refuse those outright.
pub fn safe_next(raw: &str) -> String {
    let sneaky = raw.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\');
    if raw.starts_with('/') && !raw.starts_with("//") && !sneaky {
        raw.to_string()
    } else {
        "/calendar".to_string()
    }
}

pub async fn login_page(cx: Ctx, Query(q): Params) -> Response {
    if cx.user().is_some() {
        return see_other("/calendar");
    }
    let error = q.get("error").filter(|e| !e.is_empty());
    let next = q.get("next").filter(|n| !n.is_empty());
    let label = "font-family:var(--font-hand);font-size:1.1rem;color:#2C1810";
    let body = html! {
        main class="flex flex-col items-center min-h-screen px-4 py-8 sm:py-12" {
            div class="w-full max-w-md mx-auto my-auto" {
                div class="text-center mb-6" {
                    h1 class="leading-tight flex items-center justify-center gap-2" style="font-family:var(--font-hand);font-size:clamp(2.4rem, 8vw, 3.2rem);font-weight:700;color:#B85C2A" {
                        "hi, potter! " (doodle("amphora", 32, "#B85C2A"))
                    }
                    p class="mt-1" style="font-family:var(--font-body);font-size:1.05rem;color:var(--color-clay-ink-muted)" { "enter your name + the secret password" }
                }
                (wobbly_card("", false, html! {
                    form method="post" action="/login" class="flex flex-col gap-6" {
                        @if let Some(n) = next { input type="hidden" name="next" value=(n); }
                        @if let Some(e) = error {
                            p role="alert" class="text-sm px-3 py-2 rounded-lg" style="font-family:var(--font-body);color:#2C1810;background:rgba(212,132,122,0.18);border:1.5px solid rgba(212,132,122,0.5)" { (e) }
                        }
                        div class="flex flex-col gap-1" {
                            label for="login-name" style=(label) { "what's your name?" }
                            div class="flex flex-col gap-1 " {
                                input id="login-name" name="name" placeholder="e.g. Maya" required maxlength="50" autocomplete="nickname" style="font-size:1.1rem" class="hand-input";
                            }
                        }
                        div class="flex flex-col gap-1" {
                            label for="login-passcode" class="flex items-center gap-1" style=(label) { "secret password " (doodle("secret", 18, "#2C1810")) }
                            div class="flex flex-col gap-1 " {
                                input id="login-passcode" name="passcode" type="text" placeholder="secret password" required autocomplete="off" style="font-size:1.1rem" class="hand-input";
                            }
                            p style="font-family:var(--font-body);font-size:0.82rem;color:var(--color-clay-ink-muted);margin-top:2px" { "ask a friend for the password" }
                        }
                        (submit(Ink::Primary, "w-full", html! { (doodle("pot", 18, "#F5F0E8")) "let's clay!" }))
                        div class="flex items-center gap-3" {
                            div class="flex-1" style="height:1px;background:rgba(44,24,16,0.15)" {}
                            span style="font-family:var(--font-hand);font-size:0.95rem;color:var(--color-clay-ink-muted);white-space:nowrap" {
                                (doodle("sparkle", 14, "#B85C2A")) " or make a vase (optional) " (doodle("sparkle", 14, "#B85C2A"))
                            }
                            div class="flex-1" style="height:1px;background:rgba(44,24,16,0.15)" {}
                        }
                        // The avatar builder island mounts here (login.js). Without
                        // JS the defaults below are submitted.
                        div id="avatar-builder" style="min-height:420px" {
                            input type="hidden" name="avatarShape" value="round-belly";
                            input type="hidden" name="avatarGlaze" value="terracotta";
                            input type="hidden" name="avatarPattern" value="plain";
                        }
                        div class="flex justify-center pt-2" {
                            (submit(Ink::Soft, "w-full", html! { (doodle("pot", 18, "#2C1810")) "let's clay with my vase!" }))
                        }
                    }
                }))
            }
        }
    };
    html(StatusCode::OK, ui::page(&cx, Head { script: Some("login.js"), ..Default::default() }, body))
}

pub async fn login_post(State(st): State<Shared>, Form(f): Form<HashMap<String, String>>) -> Response {
    let get = |k: &str| f.get(k).map(String::as_str).unwrap_or("");
    let next_raw = get("next");
    let next_path = safe_next(next_raw);
    let body = serde_json::json!({
        "name": get("name"),
        "passcode": get("passcode"),
        "avatar_shape": super::avatar::valid_shape(get("avatarShape")),
        "avatar_glaze": super::avatar::valid_glaze(get("avatarGlaze")),
        "avatar_pattern": super::avatar::valid_pattern(get("avatarPattern")),
    });
    let Ok(b) = serde_json::from_value(body) else { return see_other("/login") };
    match meetups::login(State(st.clone()), Json(b)).await {
        Ok(Json(v)) => {
            let data = SessionData {
                user_id: Some(s(&v, "user_id").into()),
                user_name: Some(s(&v, "user_name").into()),
                role: Some(s(&v, "role").into()),
                santa_key: None,
            };
            with_cookie(see_other(&next_path), session_cookie(&st, &data))
        }
        Err(ApiError::Bad(msg)) => {
            let mut pairs = vec![("error", msg.as_str())];
            if !next_raw.is_empty() {
                pairs.push(("next", next_path.as_str()));
            }
            see_other(&format!("/login?{}", form_enc(&pairs)))
        }
        Err(e) => {
            eprintln!("[claydate] login failed: {e:?}");
            see_other(&format!("/login?{}", form_enc(&[("error", "something went wrong — try again")])))
        }
    }
}

pub async fn logout() -> Response {
    with_cookie(see_other("/login"), super::clear_cookie())
}

// ── Month ───────────────────────────────────────────────────────────────────

pub async fn month(State(st): State<Shared>, cx: Ctx, headers: HeaderMap, Path(param): Path<String>) -> Response {
    if !dates::is_valid_month_param(&param) {
        return see_other(&format!("/calendar/{}", dates::current_month_param(now_ms())));
    }
    let year: i64 = param[..4].parse().unwrap();
    let mon: u32 = param[5..].parse().unwrap();
    let last = crate::ics::days_in_month(year, mon);
    let range = meetups::Range { from: format!("{param}-01"), to: Some(format!("{param}-{last:02}")) };
    let rows = match meetups::list_range(State(st), headers, Query(range)).await {
        Ok(Json(Value::Array(r))) => r,
        Ok(_) => vec![],
        Err(e) => return page_error(&cx, e),
    };
    let today = dates::today_iso(now_ms());
    let current = dates::current_month_param(now_ms());
    let (prev, next) = (dates::prev_month_param(&param), dates::next_month_param(&param));
    let mut by_date: HashMap<&str, Vec<&Value>> = HashMap::new();
    for r in &rows {
        by_date.entry(s(r, "date")).or_default().push(r);
    }
    let weeks = dates::month_grid(year, mon);
    let dow = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let body = html! {
        main class="flex flex-col flex-1 px-4 py-4 sm:px-6 sm:py-6 max-w-3xl mx-auto w-full" {
            div class="flex flex-wrap items-center justify-between gap-2 mb-4" {
                div class="flex items-center gap-2 flex-wrap" {
                    a href={ "/calendar/" (prev) } aria-label={ "Go to " (dates::format_month_name(&prev)) } style=(NAV_ARROW) { "‹" }
                    h2 style="font-family:var(--font-hand);font-size:clamp(1.3rem, 4vw, 1.7rem);font-weight:700;color:var(--color-clay-ink);margin:0;line-height:1.1" { (dates::format_month_name(&param)) }
                    a href={ "/calendar/" (next) } aria-label={ "Go to " (dates::format_month_name(&next)) } style=(NAV_ARROW) { "›" }
                    @if param != current { a href={ "/calendar/" (current) } style=(TODAY_LINK) { "today" } }
                }
                (view_toggle("month"))
            }
            h1 class="sr-only" { (dates::format_month_name(&param)) " — ClayDate calendar" }
            div style="border:1.5px solid rgba(44,24,16,0.18);border-radius:12px;overflow:hidden;background:rgba(245,240,232,0.7)" {
                div style="display:grid;grid-template-columns:repeat(7, 1fr);border-bottom:1.5px solid rgba(44,24,16,0.15)" {
                    @for (i, label) in dow.iter().enumerate() {
                        div style={
                            "padding:6px 0;text-align:center;font-family:var(--font-hand);font-size:0.7rem;color:"
                            (if i == 0 || i == 6 { "var(--color-clay-rust)" } else { "var(--color-clay-ink-muted)" })
                            ";letter-spacing:0.03em" (if i < 6 { ";border-right:1px solid rgba(44,24,16,0.08)" } else { "" })
                        } { (label) }
                    }
                }
                @for (wi, week) in weeks.iter().enumerate() {
                    div style={ "display:grid;grid-template-columns:repeat(7, 1fr)" (if wi + 1 < weeks.len() { ";border-bottom:1px solid rgba(44,24,16,0.1)" } else { "" }) } {
                        @for (di, iso) in week.iter().enumerate() {
                            div style=(if di < 6 { "border-right:1px solid rgba(44,24,16,0.08)" } else { "" }) {
                                (day_cell(iso.as_deref(), iso.as_deref().and_then(|d| by_date.get(d)).map(|v| v.as_slice()).unwrap_or(&[]), iso.as_deref() == Some(today.as_str())))
                            }
                        }
                    }
                }
            }
            @if rows.is_empty() {
                div class="flex flex-col items-center gap-4 mt-10 text-center" aria-label="No meetups this month" {
                    (doodle("squiggle", 40, "var(--color-clay-rust)"))
                    p style="font-family:var(--font-hand);font-size:1.2rem;color:var(--color-clay-ink-muted)" { "no pottery dates this month... yet" }
                    a href="/meetups/new" style=(PLAN_LINK) { (doodle("pot", 18, "var(--color-clay-cream)")) "plan a meetup" }
                }
            }
        }
    };
    html(StatusCode::OK, ui::page(&cx, Head::default(), body))
}

fn day_cell(iso: Option<&str>, meetups: &[&Value], is_today: bool) -> Markup {
    let Some(iso) = iso else { return html! { div aria-hidden="true" style="min-height:56px" {} } };
    let day: u32 = iso[8..].parse().unwrap_or(0);
    let inner = html! {
        div class="flex flex-col gap-0.5 h-full" style="padding:4px 5px;min-height:56px;position:relative" {
            span style={
                "display:inline-flex;align-items:center;justify-content:center;width:22px;height:22px;font-family:var(--font-body);font-size:0.8rem;line-height:1;color:"
                (if is_today { "var(--color-clay-cream)" } else { "var(--color-clay-ink)" })
                ";border-radius:50%;flex-shrink:0;background:" (if is_today { "var(--color-clay-rust)" } else { "transparent" })
                ";border:" (if is_today { "1.5px solid var(--color-clay-ink)" } else { "none" })
                ";font-weight:" (if is_today { "700" } else { "400" })
            } { (day) }
            @if let Some(first) = meetups.first() { (meetup_dot(s(first, "title"), meetups.len())) }
        }
    };
    match meetups.first() {
        Some(first) => {
            let title = if meetups.len() == 1 { s(first, "title").to_string() } else { format!("{} meetups", meetups.len()) };
            html! {
                a href={ "/meetups/" (s(first, "id")) } class="day-cell-link block rounded" style="text-decoration:none;color:inherit" title={ (title) " on " (iso) } { (inner) }
            }
        }
        None => html! { div style="min-height:56px;border-radius:4px" { (inner) } },
    }
}

fn meetup_dot(title: &str, count: usize) -> Markup {
    html! {
        span class="flex items-center gap-0.5 min-w-0" {
            span class="relative flex-shrink-0 sm:hidden" aria-hidden="true" {
                span style="display:inline-block;width:7px;height:7px;border-radius:50%;background:var(--color-clay-rust);border:1px solid var(--color-clay-ink)" {}
                @if count > 1 {
                    span style="position:absolute;top:-4px;right:-6px;font-size:0.5rem;line-height:1;background:var(--color-clay-rust);color:var(--color-clay-cream);border:1px solid var(--color-clay-ink);border-radius:99px;padding:0 2px;font-family:var(--font-hand);font-weight:700" { (count) }
                }
            }
            span class="hidden sm:flex items-center gap-1 min-w-0" style="background:var(--color-clay-rust);color:var(--color-clay-cream);border:1px solid var(--color-clay-ink);border-radius:4px;padding:1px 4px;font-size:0.65rem;font-family:var(--font-hand);line-height:1.3;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;max-width:100%" {
                @if count > 1 {
                    span style="background:var(--color-clay-ink);color:var(--color-clay-cream);border-radius:99px;padding:0 3px;font-size:0.55rem;font-weight:700;flex-shrink:0" { (count) }
                }
                span style="overflow:hidden;white-space:nowrap;text-overflow:ellipsis" { (title) }
            }
        }
    }
}

// ── Upcoming ────────────────────────────────────────────────────────────────

pub async fn upcoming(State(st): State<Shared>, cx: Ctx, headers: HeaderMap) -> Response {
    let today = dates::today_iso(now_ms());
    let rows = match meetups::upcoming(State(st), headers, Query(meetups::Range { from: today, to: None })).await {
        Ok(Json(Value::Array(r))) => r,
        Ok(_) => vec![],
        Err(e) => return page_error(&cx, e),
    };
    let body = html! {
        main class="flex flex-col flex-1 px-4 py-4 sm:px-6 sm:py-6 max-w-2xl mx-auto w-full" {
            div class="flex flex-wrap items-center justify-between gap-2 mb-6" {
                h1 style=(H1_SMALL) { "upcoming" }
                (view_toggle("list"))
            }
            @if rows.is_empty() {
                div class="flex flex-col items-center gap-4 mt-10 text-center" {
                    (doodle("leaf", 44, "var(--color-clay-rust)"))
                    p style="font-family:var(--font-hand);font-size:1.2rem;color:var(--color-clay-ink-muted)" { "no pottery dates lined up... yet" }
                    a href="/meetups/new" style=(PLAN_LINK) { (doodle("pot", 18, "var(--color-clay-cream)")) "plan a meetup" }
                }
            } @else {
                div class="flex flex-col gap-3" {
                    @for m in &rows { (meetup_card(m)) }
                }
            }
        }
    };
    html(StatusCode::OK, ui::page(&cx, Head::default(), body))
}

fn meetup_card(m: &Value) -> Markup {
    let date = s(m, "date");
    let (_, mo, d) = dates::parse_iso(date).unwrap_or((1970, 1, 1));
    let short_month = &dates::MONTHS[(mo as usize).clamp(1, 12) - 1][..3];
    let (yes, maybe) = (m["yes"].as_i64().unwrap_or(0), m["maybe"].as_i64().unwrap_or(0));
    let mut parts = vec![];
    if yes > 0 {
        parts.push(format!("{yes} going"));
    }
    if maybe > 0 {
        parts.push(format!("{maybe} maybe"));
    }
    let summary = if parts.is_empty() { "no RSVPs yet".to_string() } else { parts.join(" · ") };
    html! {
        a href={ "/meetups/" (s(m, "id")) } style="text-decoration:none;display:block" {
            (wobbly_card("flex gap-4 items-start transition-shadow", false, html! {
                div style="display:flex;flex-direction:column;align-items:center;justify-content:center;min-width:52px;padding:6px 8px;background:var(--color-clay-rust);border:1.5px solid var(--color-clay-ink);border-radius:10px;color:var(--color-clay-cream);flex-shrink:0" {
                    span style="font-family:var(--font-hand);font-size:1.8rem;font-weight:700;line-height:1" { (d) }
                    span style="font-family:var(--font-hand);font-size:0.75rem;line-height:1;opacity:0.9;margin-top:2px" { (short_month) }
                }
                div class="flex flex-col gap-1 min-w-0 flex-1" {
                    h3 style="font-family:var(--font-hand);font-size:1.15rem;font-weight:700;color:var(--color-clay-ink);margin:0;line-height:1.2;overflow:hidden;text-overflow:ellipsis;white-space:nowrap" { (s(m, "title")) }
                    p style="font-family:var(--font-body);font-size:0.8rem;color:var(--color-clay-ink-muted);margin:0" { (format_friendly_date(date)) }
                    div class="flex items-center gap-1 flex-wrap" style="font-family:var(--font-body);font-size:0.85rem;color:var(--color-clay-ink)" {
                        (doodle("pot", 14, "var(--color-clay-rust)"))
                        span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:14ch" { (s(m, "location")) }
                        span style="color:rgba(44,24,16,0.4)" { "·" }
                        span { (format_time_12h(s(m, "time"))) }
                    }
                    p style={ "font-family:var(--font-body);font-size:0.8rem;color:" (if parts.is_empty() { "rgba(44,24,16,0.4)" } else { "var(--color-clay-sage)" }) ";margin:0" } { (summary) }
                }
            }))
        }
    }
}

// ── Week ────────────────────────────────────────────────────────────────────

const GRID_START: i64 = 7 * 60;
const GRID_END: i64 = 23 * 60;
const GRID_SPAN: f64 = (GRID_END - GRID_START) as f64;

fn parse_minutes(t: &str) -> i64 {
    let (h, m) = t.split_once(':').unwrap_or((t, "0"));
    h.parse::<i64>().unwrap_or(0) * 60 + m.parse::<i64>().unwrap_or(0)
}

struct Block<'a> {
    m: &'a Value,
    start: i64,
    end: i64,
    col: usize,
}

/// Greedy column packing; every block gets the day's total column count.
fn layout_day<'a>(ms: &[&'a Value]) -> (Vec<Block<'a>>, usize) {
    let mut sorted: Vec<&Value> = ms.to_vec();
    sorted.sort_by_key(|m| parse_minutes(s(m, "time")));
    let mut cols: Vec<i64> = vec![];
    let mut out = vec![];
    for m in sorted {
        let start = parse_minutes(s(m, "time"));
        let end = start + 120;
        let col = match cols.iter().position(|&e| e <= start) {
            Some(c) => {
                cols[c] = end;
                c
            }
            None => {
                cols.push(end);
                cols.len() - 1
            }
        };
        out.push(Block { m, start, end, col });
    }
    (out, cols.len())
}

pub async fn week(State(st): State<Shared>, cx: Ctx, headers: HeaderMap, Path(param): Path<String>) -> Response {
    let now = now_ms();
    if !dates::is_valid_week_param(&param) {
        return see_other(&format!("/calendar/week/{}", dates::current_week_param(now)));
    }
    let days = dates::week_days(&param);
    let range = meetups::Range { from: days[0].clone(), to: Some(days[6].clone()) };
    let rows = match meetups::list_range(State(st), headers, Query(range)).await {
        Ok(Json(Value::Array(r))) => r,
        Ok(_) => vec![],
        Err(e) => return page_error(&cx, e),
    };
    let (prev, next, current) = (dates::shift_week(&param, -1), dates::shift_week(&param, 1), dates::current_week_param(now));
    let today = dates::today_iso(now);
    let (now_date, now_min) = dates::now_in_ny(now);
    let now_min = now_min as i64;
    let label = dates::week_range_label(&param);
    let mut by_date: HashMap<&str, Vec<&Value>> = HashMap::new();
    for r in &rows {
        by_date.entry(s(r, "date")).or_default().push(r);
    }
    let today_col = days.iter().position(|d| *d == today).map(|i| i as i64).unwrap_or(-1);
    let now_top = (GRID_START..=GRID_END).contains(&now_min).then(|| (now_min - GRID_START) as f64 / GRID_SPAN * 100.0);
    let hours: Vec<i64> = (7..23).collect();
    let grid_h = format!("calc({} * var(--week-hour-height, 64px))", num(GRID_SPAN / 60.0));
    let dow = ["S", "M", "T", "W", "T", "F", "S"];
    let can_create = cx.can_edit();

    let body = html! {
        main class="flex flex-col flex-1 px-0 py-4 sm:px-4 sm:py-6 max-w-6xl mx-auto w-full" {
            div class="flex flex-wrap items-center justify-between gap-2 mb-4 px-4 sm:px-0" {
                div class="flex items-center gap-2 flex-wrap" {
                    a href={ "/calendar/week/" (prev) } aria-label="Previous week" style=(NAV_ARROW) { "‹" }
                    h2 style="font-family:var(--font-hand);font-size:clamp(1.1rem, 3.5vw, 1.6rem);font-weight:700;color:var(--color-clay-ink);margin:0;line-height:1.1" { (label) }
                    a href={ "/calendar/week/" (next) } aria-label="Next week" style=(NAV_ARROW) { "›" }
                    @if param != current { a href={ "/calendar/week/" (current) } style=(TODAY_LINK) { "today" } }
                }
                (view_toggle("week"))
            }
            h1 class="sr-only" { "Week of " (label) " — ClayDate calendar" }
            div id="week-grid-scroll" data-today-col=(today_col)
                style="overflow-x:auto;overflow-y:visible;max-width:100%;-webkit-overflow-scrolling:touch;scroll-snap-type:x mandatory;border:1.5px solid rgba(44,24,16,0.18);border-radius:12px;background:rgba(245,240,232,0.7);position:relative" {
                div style="display:flex;min-width:max-content" {
                    div class="week-gutter" style="position:sticky;left:0;z-index:10;background:rgba(245,240,232,0.97);border-right:1.5px solid rgba(44,24,16,0.12);width:52px;flex-shrink:0" {
                        div style="height:48px;border-bottom:1.5px solid rgba(44,24,16,0.15)" {}
                        div style="position:relative" {
                            @for h in &hours {
                                @let top = ((h * 60 - GRID_START) as f64) / GRID_SPAN * 100.0;
                                @let label = if *h < 12 { format!("{h} am") } else if *h == 12 { "12 pm".to_string() } else { format!("{} pm", h - 12) };
                                div style={ "position:absolute;top:" (num(top)) "%;left:0;right:0;transform:translateY(-50%);text-align:right;padding-right:6px;font-family:var(--font-hand);font-size:0.62rem;color:var(--color-clay-ink-muted);line-height:1;user-select:none;pointer-events:none" } { (label) }
                            }
                            div style={ "height:" (grid_h) } {}
                        }
                    }
                    @for (ci, iso) in days.iter().enumerate() {
                        @let is_today = *iso == today;
                        @let (blocks, ncols) = layout_day(by_date.get(iso.as_str()).map(|v| v.as_slice()).unwrap_or(&[]));
                        div style={ "width:var(--week-col-width, 130px);min-width:var(--week-col-width, 130px);flex-shrink:0" (if ci < 6 { ";border-right:1px solid rgba(44,24,16,0.08)" } else { "" }) ";scroll-snap-align:start" } {
                            div style={ "height:48px;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:2px;border-bottom:1.5px solid rgba(44,24,16,0.15);background:" (if is_today { "rgba(184,92,42,0.06)" } else { "transparent" }) } {
                                span style={ "font-family:var(--font-hand);font-size:0.65rem;color:" (if is_today { "var(--color-clay-rust)" } else { "var(--color-clay-ink-muted)" }) ";line-height:1;text-transform:uppercase;letter-spacing:0.04em" } { (dow[ci]) }
                                span style={
                                    "display:inline-flex;align-items:center;justify-content:center;width:26px;height:26px;font-family:var(--font-body);font-size:0.88rem;line-height:1;font-weight:" (if is_today { "700" } else { "400" })
                                    ";color:" (if is_today { "var(--color-clay-cream)" } else { "var(--color-clay-ink)" })
                                    ";border-radius:50%;background:" (if is_today { "var(--color-clay-rust)" } else { "transparent" })
                                    ";border:" (if is_today { "1.5px solid var(--color-clay-ink)" } else { "none" }) ";flex-shrink:0"
                                } { (iso[8..].parse::<u32>().unwrap_or(0)) }
                            }
                            div style={ "position:relative;height:" (grid_h) ";background:" (if is_today { "rgba(184,92,42,0.025)" } else { "transparent" }) } {
                                @for h in &hours {
                                    div aria-hidden="true" style={ "position:absolute;top:" (num(((h * 60 - GRID_START) as f64) / GRID_SPAN * 100.0)) "%;left:0;right:0;height:1px;background:rgba(44,24,16,0.08);pointer-events:none" } {}
                                }
                                @if *iso == now_date {
                                    @if let Some(t) = now_top {
                                        div aria-hidden="true" style={ "position:absolute;top:" (num(t)) "%;left:0;right:0;height:2px;background:var(--color-clay-rust);z-index:5;pointer-events:none" } {}
                                        div aria-hidden="true" style={ "position:absolute;top:" (num(t)) "%;left:-4px;width:10px;height:10px;border-radius:50%;background:var(--color-clay-rust);border:1.5px solid var(--color-clay-ink);transform:translateY(-50%);z-index:6;pointer-events:none" } {}
                                    }
                                }
                                @if can_create {
                                    div data-new-meetup=(iso) aria-label={ "Add meetup on " (iso) } style="position:absolute;inset:0;cursor:pointer;z-index:1" {}
                                }
                                @for b in &blocks { (week_block(b, ncols)) }
                            }
                        }
                    }
                }
            }
        }
    };
    html(StatusCode::OK, ui::page(&cx, Head::default(), body))
}

fn week_block(b: &Block, ncols: usize) -> Markup {
    let cs = b.start.clamp(GRID_START, GRID_END - 1);
    let ce = b.end.clamp(GRID_START + 1, GRID_END);
    let top = (cs - GRID_START) as f64 / GRID_SPAN * 100.0;
    let height = (ce - cs) as f64 / GRID_SPAN * 100.0;
    let (before, after) = (b.start < GRID_START, b.end > GRID_END);
    let width = 100.0 / ncols as f64;
    let left = b.col as f64 * width;
    html! {
        a href={ "/meetups/" (s(b.m, "id")) } data-meetup-block title=(s(b.m, "title"))
            style={
                "position:absolute;top:" (num(top)) "%;height:min(max(" (num(height)) "%, 44px), calc(100% - " (num(top)) "%));left:" (num(left + 1.0)) "%;width:" (num(width - 2.0))
                "%;z-index:2;text-decoration:none;display:flex;flex-direction:column;gap:1px;padding:3px 5px;border-radius:6px;background:var(--color-clay-cream);border:1.5px solid var(--color-clay-rust);box-shadow:1px 2px 0 rgba(44,24,16,0.14);border-left:3px solid var(--color-clay-rust);overflow:hidden"
            } {
            @if before { span aria-label="starts before visible hours" style="font-size:0.55rem;color:var(--color-clay-rust);line-height:1" { "↑" } }
            span style="font-family:var(--font-hand);font-size:0.72rem;color:var(--color-clay-ink);line-height:1.2;overflow:hidden;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical" { (s(b.m, "title")) }
            span style="font-family:var(--font-body);font-size:0.62rem;color:var(--color-clay-ink-muted);line-height:1" { (format_time_12h(s(b.m, "time"))) }
            @if after { span aria-label="ends after visible hours" style="font-size:0.55rem;color:var(--color-clay-rust);line-height:1;margin-top:auto" { "↓" } }
        }
    }
}

// ── Meetup detail ───────────────────────────────────────────────────────────

const MUTED_NOTE: &str = "font-family:var(--font-body);font-size:0.92rem;color:var(--color-clay-ink-muted);font-style:italic";
const CAL_LINK: &str = "font-family:var(--font-hand);color:var(--color-clay-ink);background:transparent;border:2px solid rgba(44,24,16,0.5);text-decoration:none;box-shadow:1px 2px 0px rgba(44,24,16,0.18);line-height:1.2";

/// `<HandInput label …>`: a labelled notebook-style field.
fn hand_field(label: &str, id: &str, field: Markup) -> Markup {
    html! {
        div class="flex flex-col gap-1 " {
            label for=(id) class="text-sm" style="font-family:var(--font-hand);color:var(--color-clay-ink-muted)" { (label) }
            (field)
        }
    }
}

fn google_calendar_url(m: &Value) -> String {
    let (date, time) = (s(m, "date"), s(m, "time"));
    let (y, mo, d) = dates::parse_iso(date).unwrap_or((1970, 1, 1));
    let (h, mi) = time.split_once(':').map(|(h, m)| (h.parse().unwrap_or(0), m.parse().unwrap_or(0))).unwrap_or((0, 0));
    let start = dates::ny_wall_to_utc(y, mo, d, h, mi);
    // end = wall clock + 2h, rolled over midnight, then converted on its own
    let (mut ey, mut emo, mut ed, mut eh) = (y, mo, d, h + 2);
    if eh >= 24 {
        eh -= 24;
        (ey, emo, ed) = dates::add_days(y, mo, d, 1);
    }
    let end = dates::ny_wall_to_utc(ey, emo, ed, eh, mi);
    let dates_param = format!("{}/{}", crate::ics::utc_stamp(start), crate::ics::utc_stamp(end));
    let mut pairs = vec![("action", "TEMPLATE"), ("text", s(m, "title")), ("dates", dates_param.as_str()), ("location", s(m, "location"))];
    let note = m["note"].as_str().filter(|n| !n.is_empty());
    if let Some(n) = note {
        pairs.push(("details", n));
    }
    format!("https://calendar.google.com/calendar/render?{}", form_enc(&pairs))
}

pub async fn meetup(State(st): State<Shared>, cx: Ctx, headers: HeaderMap, Path(id): Path<String>) -> Response {
    let data = match meetups::detail(State(st.clone()), headers, Path(id.clone())).await {
        Ok(Json(v)) => v,
        Err(e) => return page_error(&cx, e),
    };
    let m = &data["meetup"];
    let creator = data["creator"].is_object().then(|| user_of(&data["creator"]));
    let rsvps = data["rsvps"].as_array().cloned().unwrap_or_default();
    let comments = data["comments"].as_array().cloned().unwrap_or_default();
    let me = cx.user();
    let can_edit = cx.can_edit();
    let my_status = me.and_then(|u| rsvps.iter().find(|r| s(&r["user"], "id") == u.user.id)).map(|r| s(r, "status").to_string());
    let feed_url = format!("webcal://{}/api/feed/{}", if cx.host.is_empty() { "localhost:3000" } else { &cx.host }, crate::ics::feed_token(&st.cfg.session_secret));
    let gcal = google_calendar_url(m);
    let mid = s(m, "id");

    let rsvp_buttons = [("yes", "going!", "sparkle", "#7EB5C8"), ("maybe", "maybe~", "flame", "#D4847A"), ("no", "can't", "squiggle", "transparent")];
    let groups = [("yes", "going"), ("maybe", "maybe~"), ("no", "can't make it")];

    let body = html! {
        main class="flex flex-col items-center px-4 py-8 sm:py-12 min-h-screen" {
            div class="w-full max-w-2xl mx-auto" {
                h1 class="leading-tight mb-6" style="font-family:var(--font-hand);font-size:clamp(2rem, 7vw, 3rem);font-weight:700;color:#B85C2A;overflow-wrap:anywhere" { (s(m, "title")) }
                (wobbly_card("mb-6", false, html! {
                    div class="flex flex-col gap-4" {
                        div class="flex items-start gap-3" {
                            (doodle("calendar", 24, "#B85C2A"))
                            div {
                                p style="font-family:var(--font-hand);font-size:1.1rem;color:#2C1810" { (format_long_date(s(m, "date"))) }
                                p style="font-family:var(--font-body);font-size:0.95rem;color:var(--color-clay-ink-muted)" { (format_time_12h(s(m, "time"))) }
                            }
                        }
                        div class="flex items-center gap-3" {
                            (doodle("pot", 22, "#B85C2A"))
                            p style="font-family:var(--font-body);font-size:1rem;color:#2C1810" { (s(m, "location")) }
                        }
                        @if let Some(note) = m["note"].as_str().filter(|n| !n.is_empty()) {
                            div class="px-3 py-2 rounded-lg" style="background:rgba(44,24,16,0.04);border:1px dashed rgba(44,24,16,0.2)" {
                                p style="font-family:var(--font-body);font-size:0.95rem;color:var(--color-clay-ink-muted);line-height:1.6;white-space:pre-wrap;overflow-wrap:anywhere" { (note) }
                            }
                        }
                        @if let Some(c) = &creator {
                            div class="flex items-center gap-2 pt-1" {
                                span style="font-family:var(--font-body);font-size:0.9rem;color:rgba(92,61,46,0.6)" { "hosted by" }
                                (ui::user_tag(c))
                            }
                        }
                    }
                }))
                (wobbly_card("mb-6", false, html! {
                    div class="flex flex-col gap-3" style="font-family:var(--font-body)" {
                        div class="flex flex-wrap gap-2" {
                            a href=(gcal) target="_blank" rel="noopener noreferrer" class="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-sm" style=(CAL_LINK) {
                                (doodle("calendar", 16, "var(--color-clay-ink)")) "add to google cal"
                            }
                            a href={ "/api/meetup-ics/" (mid) } download={ "claydate-" (mid) ".ics" } class="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-sm" style=(CAL_LINK) {
                                (doodle("apple", 16, "var(--color-clay-ink)")) ".ics for apple / outlook"
                            }
                        }
                        details class="rounded-lg" style="border:1px dashed rgba(44,24,16,0.25);background:rgba(44,24,16,0.03)" {
                            summary class="px-3 py-2 cursor-pointer text-sm select-none flex items-center gap-1.5" style="font-family:var(--font-hand);color:rgba(92,61,46,0.75);list-style:none" {
                                (doodle("calendar", 15, "rgba(92,61,46,0.75)")) " subscribe to all meetups"
                            }
                            div class="px-3 pb-3 pt-1 flex flex-col gap-2" {
                                code class="block px-2 py-1.5 rounded text-xs break-all" style="font-family:monospace;background:rgba(232,213,176,0.5);border:1px solid rgba(44,24,16,0.15);color:#2C1810;user-select:all" { (feed_url) }
                                p class="text-xs" style="color:var(--color-clay-ink-muted);line-height:1.5" {
                                    "paste into " strong { "Google Calendar → Other calendars → From URL" } ", or just tap on iPhone to subscribe automatically."
                                }
                            }
                        }
                    }
                }))
                div id="rsvp" {}
                (wobbly_card("mb-6", true, html! {
                    h2 class="mb-4" style="font-family:var(--font-hand);font-size:1.3rem;color:#2C1810" { "who's coming?" }
                    div class="flex flex-col gap-5" {
                        @if can_edit {
                            form method="post" action={ "/meetups/" (mid) "/rsvp" } class="flex flex-wrap gap-2" {
                                @for (status, label, icon, bg) in rsvp_buttons {
                                    @let on = my_status.as_deref() == Some(status);
                                    button type="submit" name="status" value=(status) aria-pressed=(on)
                                        class="inline-flex items-center gap-1.5 px-4 py-2 rounded-full transition-all duration-100 cursor-pointer select-none active:translate-y-[1px] disabled:opacity-60 disabled:cursor-not-allowed"
                                        style={
                                            "font-family:var(--font-hand);font-size:1rem;background:" (if on { bg } else { "transparent" })
                                            ";border:2px solid #2C1810;color:#2C1810;box-shadow:" (if on { "2px 3px 0px rgba(44,24,16,0.25)" } else { "1px 2px 0px rgba(44,24,16,0.12)" })
                                            (if on { ";transform:translateY(-1px)" } else { "" }) ";font-weight:" (if on { "700" } else { "400" })
                                        } { (doodle(icon, 16, "#2C1810")) (label) }
                                }
                            }
                        } @else {
                            p class="flex items-center gap-1" style=(MUTED_NOTE) { "friends can RSVP — ask for the password " (doodle("secret", 15, "var(--color-clay-ink-muted)")) }
                        }
                        div class="flex flex-col gap-4" {
                            @for (status, label) in groups {
                                @let users: Vec<UserRow> = rsvps.iter().filter(|r| s(r, "status") == status).map(|r| user_of(&r["user"])).collect();
                                div {
                                    p class="text-sm mb-2" style="font-family:var(--font-hand);color:var(--color-clay-ink-muted)" {
                                        (label)
                                        @if !users.is_empty() {
                                            span class="ml-1.5 px-1.5 py-0.5 rounded-full text-xs" style="background:rgba(44,24,16,0.08);color:var(--color-clay-ink-muted)" { (users.len()) }
                                        }
                                    }
                                    @if users.is_empty() {
                                        p class="text-sm italic flex items-center gap-1" style="font-family:var(--font-body);color:rgba(92,61,46,0.45)" {
                                            @if status == "yes" { "no one yet — be first! " (doodle("amphora", 14, "rgba(92,61,46,0.45)")) }
                                            @else if status == "maybe" { "no maybes yet" }
                                            @else { "no one said no yet " (doodle("party", 14, "rgba(92,61,46,0.45)")) }
                                        }
                                    } @else {
                                        div class="flex flex-wrap gap-2" { @for u in &users { (ui::user_tag(u)) } }
                                    }
                                }
                            }
                        }
                    }
                }))
                div id="chatter" {}
                (wobbly_card("", false, html! {
                    h2 class="mb-4 flex items-center gap-1.5" style="font-family:var(--font-hand);font-size:1.3rem;color:#2C1810" { "chatter " (doodle("chat", 20, "#2C1810")) }
                    div class="flex flex-col gap-6" {
                        div class="flex flex-col" {
                            @if comments.is_empty() {
                                p class="text-base italic py-4 flex items-center gap-1" style="font-family:var(--font-body);color:rgba(92,61,46,0.5)" { "no chatter yet — say hi! " (doodle("wave", 18, "rgba(92,61,46,0.5)")) }
                            }
                            @for (i, c) in comments.iter().enumerate() {
                                @let u = user_of(&c["user"]);
                                div {
                                    div class="flex items-start gap-3 py-3" {
                                        (ui::user_vase_class(&u, 32, "flex-shrink-0 mt-0.5"))
                                        div class="flex-1 min-w-0" {
                                            div class="flex items-baseline gap-2 flex-wrap" {
                                                span class="font-semibold" style="font-family:var(--font-hand);font-size:1rem;color:var(--color-clay-ink)" { (u.name) }
                                                span class="text-xs" style="font-family:var(--font-body);color:rgba(92,61,46,0.5)" { (format_short_epoch(c["created_at"].as_i64().unwrap_or(0))) }
                                            }
                                            p class="mt-0.5 break-words" style="font-family:var(--font-body);font-size:0.95rem;color:var(--color-clay-ink);line-height:1.55;white-space:pre-wrap;overflow-wrap:anywhere" { (s(c, "body")) }
                                        }
                                    }
                                    @if i + 1 < comments.len() { div style="height:1px;background:rgba(44,24,16,0.1)" {} }
                                }
                            }
                        }
                        @if can_edit {
                            form method="post" action={ "/meetups/" (mid) "/comments" } class="flex flex-col gap-3" {
                                (hand_field("your comment", "comment-body", html! {
                                    textarea id="comment-body" name="body" placeholder="say something nice" maxlength="500" rows="2" required class="hand-input" {}
                                }))
                                div class="flex justify-end" { (submit(Ink::Soft, "px-4 py-2 text-sm", html! { "post it" })) }
                            }
                        } @else {
                            p class="flex items-center gap-1" style=(MUTED_NOTE) { "friends can leave comments — ask for the password " (doodle("secret", 15, "var(--color-clay-ink-muted)")) }
                        }
                    }
                }))
                div class="mt-4 flex justify-center" {
                    a href={ "/meetups/" (mid) "/gallery" } class="inline-flex items-center gap-2 px-5 py-2.5 rounded-lg" style="font-family:var(--font-hand);font-size:1rem;color:#2C1810;background:rgba(232,213,176,0.6);border:2px solid rgba(44,24,16,0.3);text-decoration:none" {
                        (doodle("camera", 18, "#2C1810")) " what we made"
                    }
                }
            }
        }
    };
    html(StatusCode::OK, ui::page(&cx, Head::default(), body))
}

fn back_to_meetup(id: &str, fragment: &str) -> Response {
    see_other(&format!("/meetups/{}#{fragment}", enc(id)))
}

pub async fn rsvp_post(State(st): State<Shared>, cx: Ctx, headers: HeaderMap, Path(id): Path<String>, Form(f): Form<HashMap<String, String>>) -> Response {
    if !cx.can_edit() {
        return back_to_meetup(&id, "rsvp");
    }
    let status = f.get("status").cloned().unwrap_or_default();
    let Ok(body) = serde_json::from_value(serde_json::json!({ "status": status })) else { return back_to_meetup(&id, "rsvp") };
    match meetups::rsvp(State(st), headers, Path(id.clone()), Json(body)).await {
        Ok(_) | Err(ApiError::Bad(_)) => back_to_meetup(&id, "rsvp"),
        Err(e) => page_error(&cx, e),
    }
}

pub async fn comment_post(State(st): State<Shared>, cx: Ctx, headers: HeaderMap, Path(id): Path<String>, Form(f): Form<HashMap<String, String>>) -> Response {
    let text = f.get("body").map(|b| b.trim().to_string()).unwrap_or_default();
    // Empty or too-long comments are ignored, as before (the textarea caps at 500)
    if cx.can_edit() && !text.is_empty() {
        let Ok(body) = serde_json::from_value(serde_json::json!({ "body": text })) else { return back_to_meetup(&id, "chatter") };
        match meetups::comment(State(st), headers, Path(id.clone()), Json(body)).await {
            Ok(_) | Err(ApiError::Bad(_)) => {}
            Err(e) => return page_error(&cx, e),
        }
    }
    back_to_meetup(&id, "chatter")
}

// ── New meetup ──────────────────────────────────────────────────────────────

#[derive(Default)]
struct NewForm {
    title: String,
    date: String,
    time: String,
    location: String,
    note: String,
}

pub async fn new_meetup(cx: Ctx, Query(q): Params) -> Response {
    if !cx.can_edit() {
        return html(StatusCode::OK, ui::page(&cx, Head::default(), guest_wall()));
    }
    let date = q.get("date").filter(|d| is_valid_date(d)).cloned().unwrap_or_default();
    let time = q.get("time").filter(|t| is_valid_time(t)).cloned().unwrap_or_default();
    let form = NewForm { date, time, location: DEFAULT_LOCATION.into(), ..Default::default() };
    html(StatusCode::OK, ui::page(&cx, Head::default(), new_meetup_form(q.get("error").map(String::as_str), &form)))
}

pub async fn new_meetup_post(State(st): State<Shared>, cx: Ctx, headers: HeaderMap, Form(f): Form<HashMap<String, String>>) -> Response {
    if !cx.can_edit() {
        return see_other("/calendar");
    }
    let get = |k: &str| f.get(k).cloned().unwrap_or_default();
    let form = NewForm { title: get("title"), date: get("date"), time: get("time"), location: get("location"), note: get("note") };
    let body = serde_json::json!({ "title": form.title, "date": form.date, "time": form.time, "location": form.location, "note": form.note });
    let Ok(body) = serde_json::from_value(body) else { return see_other("/meetups/new") };
    match meetups::create(State(st), headers, Json(body)).await {
        Ok(Json(v)) => see_other(&format!("/meetups/{}", s(&v, "id"))),
        // Show the form again with what they typed instead of wiping it
        Err(ApiError::Bad(msg)) => html(StatusCode::UNPROCESSABLE_ENTITY, ui::page(&cx, Head::default(), new_meetup_form(Some(&msg), &form))),
        Err(ApiError::Forbidden) => see_other("/calendar"),
        Err(e) => page_error(&cx, e),
    }
}

fn guest_wall() -> Markup {
    html! {
        main class="flex flex-col items-center min-h-screen px-4 py-8 sm:py-12" {
            div class="w-full max-w-md mx-auto my-auto text-center" {
                (doodle("amphora", 48, "#B85C2A"))
                h1 class="leading-tight mb-3" style="font-family:var(--font-hand);font-size:clamp(1.8rem, 6vw, 2.4rem);font-weight:700;color:#B85C2A" { "friends-only thing" }
                (wobbly_card("", false, html! {
                    p style="font-family:var(--font-body);font-size:1rem;color:var(--color-clay-ink-muted);line-height:1.65;margin-bottom:1.25rem" {
                        "planning pottery dates is for friends only ask for the friends password to unlock this!"
                    }
                    a href="/calendar" class="inline-flex items-center gap-2 px-5 py-2.5 rounded-lg" style="font-family:var(--font-hand);font-size:1rem;color:#2C1810;background:rgba(232,213,176,0.6);border:2px solid rgba(44,24,16,0.3);text-decoration:none" { "back to calendar" }
                }))
            }
        }
    }
}

fn new_meetup_form(error: Option<&str>, f: &NewForm) -> Markup {
    let label = "font-family:var(--font-hand);color:var(--color-clay-ink-muted)";
    html! {
        main class="flex flex-col items-center min-h-screen px-4 py-8 sm:py-12" {
            div class="w-full max-w-md mx-auto my-auto" {
                div class="text-center mb-6" {
                    h1 class="leading-tight flex items-center justify-center gap-2" style="font-family:var(--font-hand);font-size:clamp(2rem, 7vw, 2.8rem);font-weight:700;color:#B85C2A" {
                        "plan a pottery date " (doodle("amphora", 28, "#B85C2A"))
                    }
                    p class="mt-1" style="font-family:var(--font-body);font-size:1.05rem;color:var(--color-clay-ink-muted)" { "set up a meetup for your crew" }
                }
                (wobbly_card("", false, html! {
                    form method="post" action="/meetups/new" class="flex flex-col gap-6" {
                        @if let Some(e) = error.filter(|e| !e.is_empty()) {
                            p role="alert" class="text-sm px-3 py-2 rounded-lg" style="font-family:var(--font-body);color:#2C1810;background:rgba(212,132,122,0.18);border:1.5px solid rgba(212,132,122,0.5)" { (e) }
                        }
                        (hand_field("what are you making?", "meetup-title", html! {
                            input id="meetup-title" name="title" placeholder="e.g. Sunday wheel-throwing session" required maxlength="80" value=(f.title) class="hand-input";
                        }))
                        div class="flex flex-col gap-1" {
                            label for="meetup-date" class="text-sm flex items-center gap-1" style=(label) { "when is it? " (doodle("calendar", 16, "var(--color-clay-ink-muted)")) }
                            input type="date" id="meetup-date" name="date" required value=(f.date) class="hand-input";
                        }
                        div class="flex flex-col gap-1" {
                            label for="meetup-time" class="text-sm" style=(label) { "what time?" }
                            input type="time" id="meetup-time" name="time" required value=(f.time) class="hand-input";
                        }
                        (hand_field("where?", "meetup-location", html! {
                            input id="meetup-location" name="location" value=(f.location) placeholder=(DEFAULT_LOCATION) maxlength="80" class="hand-input";
                        }))
                        (hand_field("any notes? (optional)", "meetup-note", html! {
                            textarea id="meetup-note" name="note" placeholder="bring your fave apron, we'll have snacks" maxlength="500" rows="3" class="hand-input" { (f.note) }
                        }))
                        div class="flex justify-center pt-2" {
                            (submit(Ink::Primary, "w-full", html! { (doodle("sparkle", 18, "#F5F0E8")) "let's make it!" }))
                        }
                    }
                }))
            }
        }
    }
}

// ── Gallery ─────────────────────────────────────────────────────────────────

pub async fn gallery(State(st): State<Shared>, cx: Ctx, headers: HeaderMap, Path(id): Path<String>) -> Response {
    let data = match meetups::photos(State(st), headers, Path(id.clone())).await {
        Ok(Json(v)) => v,
        Err(e) => return page_error(&cx, e),
    };
    let photos = data["photos"].as_array().cloned().unwrap_or_default();
    let me = cx.user().map(|u| u.user.id.clone());
    let mid = s(&data["meetup"], "id");
    let body = html! {
        main class="flex flex-col items-center px-4 py-8 sm:py-12 min-h-screen" {
            div class="w-full max-w-2xl mx-auto" {
                a href={ "/meetups/" (mid) } style="font-family:var(--font-body);font-size:0.9rem;color:var(--color-clay-rust);text-decoration:underline;text-underline-offset:3px;display:inline-block;margin-bottom:1rem" { "← back to meetup" }
                h1 class="leading-tight mb-6" style="font-family:var(--font-hand);font-size:clamp(1.75rem, 6vw, 2.75rem);font-weight:700;color:#B85C2A;overflow-wrap:anywhere" { "what we made @ " (s(&data["meetup"], "title")) }
                @if cx.can_edit() {
                    (wobbly_card("mb-6", true, html! {
                        h2 class="mb-4 flex items-center gap-1.5" style="font-family:var(--font-hand);font-size:1.2rem;color:#2C1810" { "share a photo " (doodle("camera", 18, "#2C1810")) }
                        (photo_uploader(mid))
                    }))
                } @else {
                    (wobbly_card("mb-6", false, html! {
                        p class="flex items-center gap-1" style=(MUTED_NOTE) { "friends can upload photos — ask for the password " (doodle("secret", 16, "var(--color-clay-ink-muted)")) }
                    }))
                }
                @if photos.is_empty() {
                    div class="flex flex-col items-center gap-3 py-12" style="text-align:center" {
                        (doodle("amphora", 48, "#B85C2A"))
                        p style="font-family:var(--font-hand);font-size:1.2rem;color:rgba(44,24,16,0.5)" { "no photos yet — make something pretty!" }
                    }
                } @else {
                    div class="columns-2 sm:columns-3 gap-3" style="column-gap:12px" {
                        @for p in &photos {
                            @let u = user_of(&p["user"]);
                            @let caption = p["caption"].as_str().filter(|c| !c.is_empty());
                            div class="break-inside-avoid mb-3" {
                                div class="relative rounded-xl overflow-hidden" style="background:var(--color-clay-cream);border:2px solid var(--color-clay-ink);box-shadow:3px 4px 0px rgba(44,24,16,0.18), 1px 2px 8px rgba(44,24,16,0.06);padding:8px 8px 12px" {
                                    img src={ "/uploads/" (s(p, "filename")) } alt=(caption.map(str::to_string).unwrap_or_else(|| format!("photo by {}", u.name))) loading="lazy" class="w-full rounded-lg" style="display:block;object-fit:cover";
                                    div class="mt-2 flex flex-col gap-1.5" {
                                        @if let Some(c) = caption {
                                            p style="font-family:var(--font-body);font-size:0.85rem;color:var(--color-clay-ink);line-height:1.45;word-break:break-word" { (c) }
                                        }
                                        div class="flex items-center justify-between gap-1 flex-wrap" {
                                            span class="inline-flex items-center gap-2 px-3 py-1.5 rounded-full text-xs" style="background:rgba(232,213,176,0.6);border:1.5px solid rgba(44,24,16,0.3);font-family:var(--font-hand);color:#2C1810;font-size:0.95rem;line-height:1" {
                                                (user_vase(&u, 22)) (u.name)
                                            }
                                            span style="font-family:var(--font-body);font-size:0.75rem;color:rgba(92,61,46,0.5);white-space:nowrap" { (format_short_epoch(p["created_at"].as_i64().unwrap_or(0))) }
                                        }
                                        @if cx.can_edit() && me.as_deref() == Some(u.id.as_str()) {
                                            form method="post" action={ "/photos/" (s(p, "id")) "/delete" } class="flex justify-end mt-0.5" data-confirm="remove this photo?" {
                                                button type="submit" aria-label="remove this photo" data-busy-label="removing…" style="font-family:var(--font-body);font-size:0.75rem;color:var(--color-clay-rust);opacity:0.85;background:none;border:none;cursor:pointer;padding:2px 4px;text-decoration:underline;text-underline-offset:2px" { "remove" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    html(StatusCode::OK, ui::page(&cx, Head::default(), body))
}

/// Markup for app.js's uploader: both states are rendered and toggled.
fn photo_uploader(meetup_id: &str) -> Markup {
    html! {
        form data-uploader=(meetup_id) class="flex flex-col gap-4" {
            div data-drop role="button" tabindex="0" aria-label="Click or drag a photo to upload" class="relative rounded-xl cursor-pointer transition-colors duration-150"
                style="border:2.5px dashed rgba(44,24,16,0.35);background:rgba(245,240,232,0.7);padding:32px 16px;min-height:120px;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:8px" {
                div data-preview class="w-full flex flex-col items-center gap-2" hidden {
                    img alt="Preview of selected photo" class="rounded-lg object-cover w-full" style="max-height:220px;object-fit:cover";
                    p style="font-family:var(--font-body);font-size:0.8rem;color:rgba(92,61,46,0.6)" { "tap to pick a different photo" }
                }
                div data-placeholder class="flex flex-col items-center gap-2" {
                    (doodle("amphora", 36, "#B85C2A"))
                    p style="font-family:var(--font-hand);font-size:1.1rem;color:rgba(44,24,16,0.55);text-align:center" {
                        "drag a photo here" br; span style="font-size:0.9rem" { "or tap to pick one" }
                    }
                    p style="font-family:var(--font-body);font-size:0.8rem;color:rgba(92,61,46,0.45)" { "jpeg · png · webp · max 5MB" }
                }
            }
            input type="file" name="file" accept="image/jpeg,image/png,image/webp" class="sr-only" tabindex="-1" aria-hidden="true";
            div data-after-pick class="flex flex-col gap-4" hidden {
                (hand_field("caption (optional)", "photo-caption", html! {
                    input id="photo-caption" name="caption" placeholder="what did you make?" maxlength="140" class="hand-input";
                }))
            }
            p data-error role="alert" style="font-family:var(--font-body);font-size:0.9rem;color:var(--color-clay-rust)" hidden {}
            div data-after-pick class="flex items-center gap-3 flex-wrap" hidden {
                button type="submit" class=(ink_class(Ink::Primary, "")) data-busy-label="glazing…" { "add to gallery" }
                button type="button" data-cancel class=(ink_class(Ink::Ghost, "")) { "cancel" }
            }
        }
    }
}

pub async fn delete_photo_post(State(st): State<Shared>, cx: Ctx, headers: HeaderMap, Path(id): Path<String>) -> Response {
    if !cx.can_edit() {
        return see_other("/calendar");
    }
    match meetups::delete_photo(State(st), headers, Path(id)).await {
        Ok(Json(v)) => match v["meetup_id"].as_str() {
            Some(m) => see_other(&format!("/meetups/{}/gallery", enc(m))),
            None => see_other("/calendar"),
        },
        Err(e) => page_error(&cx, e),
    }
}

#[cfg(test)]
mod tests {
    use super::safe_next;
    #[test]
    fn next_stays_on_site() {
        assert_eq!(safe_next("/santa?x=1"), "/santa?x=1");
        for bad in ["//evil.com", "/\\evil.com", "/\t/evil.com", "/\n/evil.com", "https://evil.com", "", "evil"] {
            assert_eq!(safe_next(bad), "/calendar", "{bad:?}");
        }
    }
}
