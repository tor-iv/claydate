//! Secret Santa pages (`/santa/*`) and their form posts.

use super::dates::{format_deadline, format_log_time};
use super::ui::{self, ink_class, notice, submit, wobbly_card, Head, Ink};
use super::{form_enc, html, login_redirect, page_error, see_other, session_cookie, session_data, with_cookie, Ctx};
use crate::jsfmt::num;
use crate::santa_api;
use crate::{ApiError, Shared};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::{Form, Json};
use maud::{html, Markup};
use rand::Rng;
use serde_json::Value;
use std::collections::HashMap;

pub struct Alias {
    pub name: &'static str,
    pub emoji: &'static str,
    pub accent: &'static str,
    pub tagline: &'static str,
}

/// The section's name rotates on every page load (src/lib/santa/aliases.ts).
pub const ALIASES: [Alias; 15] = [
    Alias { name: "Secret Santa", emoji: "🎅", accent: "#B85C2A", tagline: "ho ho who?" },
    Alias { name: "Mysterious Moses", emoji: "🌊", accent: "#5A9AB0", tagline: "parting the wrapping paper" },
    Alias { name: "Bashful Buddha", emoji: "🪷", accent: "#7A8C6E", tagline: "let go of knowing who" },
    Alias { name: "Kryptic Krishna", emoji: "🪈", accent: "#5B6FB8", tagline: "a gift plays in the dark" },
    Alias { name: "Guarded Ganesha", emoji: "🐘", accent: "#C9793B", tagline: "remover of gift-obstacles" },
    Alias { name: "Covert Confucius", emoji: "📜", accent: "#8B4520", tagline: "the wise giver tells no one" },
    Alias { name: "Veiled Vishnu", emoji: "🐚", accent: "#4F86A8", tagline: "preserver of surprises" },
    Alias { name: "Low-key Loki", emoji: "🐍", accent: "#6E8F4E", tagline: "trickster, but nice this time" },
    Alias { name: "Obscure Odin", emoji: "🐦‍⬛", accent: "#4A4E69", tagline: "one eye on your wish list" },
    Alias { name: "Enigmatic Elijah", emoji: "🔥", accent: "#C4552D", tagline: "there's an extra seat for you" },
    Alias { name: "Shrouded Shiva", emoji: "🔱", accent: "#3E6B8C", tagline: "destroyer of spoilers" },
    Alias { name: "Furtive Freyja", emoji: "🐈", accent: "#B4657A", tagline: "quietly generous" },
    Alias { name: "Incognito Imam", emoji: "🌙", accent: "#2E7D6B", tagline: "charity, but make it sneaky" },
    Alias { name: "Zipped-lip Zeus", emoji: "⚡", accent: "#D4A03A", tagline: "thunderously discreet" },
    Alias { name: "Anonymous Anubis", emoji: "🐕", accent: "#3B3B58", tagline: "weighing gifts, not hearts" },
];

fn pick_alias() -> &'static Alias {
    &ALIASES[rand::thread_rng().gen_range(0..ALIASES.len())]
}

const MUTED: &str = "color:var(--color-clay-ink-muted)";

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

fn santa_page(cx: &Ctx, alias: &Alias, is_organizer: bool, hero_year: Option<i64>, body: Markup) -> Response {
    let title = format!("{} · ClayDate", alias.name);
    let shell = html! {
        div class="relative flex-1 w-full max-w-3xl mx-auto px-4 py-5 sm:px-6" style={ "--accent:" (alias.accent) } {
            @if let Some(year) = hero_year {
                section class="text-center pb-4" {
                    div style="font-size:3.5rem;line-height:1" aria-hidden="true" { (alias.emoji) }
                    h1 class="text-5xl mt-2" style="color:var(--accent)" { (alias.name) }
                    p class="text-xl" style=(MUTED) { (alias.tagline) @if year != 0 { " · " (year) } }
                }
            } @else {
                div class="flex items-center gap-2 pb-3" {
                    span aria-hidden="true" style="font-size:1.5rem;line-height:1" { (alias.emoji) }
                    a href="/santa" class="font-hand text-2xl no-underline" style="color:var(--accent)" { (alias.name) }
                    span class="hidden sm:inline text-sm" style=(MUTED) { (alias.tagline) }
                }
            }
            nav class="flex flex-wrap gap-x-4 gap-y-1 font-hand text-lg pb-4" style="border-bottom:2px dashed rgba(44,24,16,0.2);margin-bottom:1.25rem" {
                a href="/santa" class="hover:underline" { "home" }
                a href="/santa/wishlists" class="hover:underline" { "wish lists" }
                a href="/santa/me" class="hover:underline" { "my list" }
                @if is_organizer { a href="/santa/organize" class="hover:underline" { "organize" } }
            }
            (body)
        }
    };
    html(StatusCode::OK, ui::page(cx, Head { title: &title, description: alias.tagline, script: None }, shell))
}

/// Santa reads that fail: signed out → login (back to /santa), else the
/// usual error page.
fn santa_error(cx: &Ctx, e: ApiError) -> Response {
    match e {
        ApiError::Unauthorized => login_redirect("/santa"),
        e => page_error(cx, e),
    }
}

fn plural(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn act(name: &str) -> String {
    format!("/santa/action/{name}")
}

// ── Home ────────────────────────────────────────────────────────────────────

pub async fn home(State(st): State<Shared>, cx: Ctx, headers: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Response {
    let d = match santa_api::home(State(st), headers).await {
        Ok(Json(v)) => v,
        Err(e) => return santa_error(&cx, e),
    };
    let ctx = &d["ctx"];
    let ex = &d["exchange"];
    let count = d["participant_count"].as_i64().unwrap_or(0);
    let my_items = d["my_items"].as_i64().unwrap_or(0);
    let assignment = d["my_assignment"].is_object().then(|| &d["my_assignment"]);
    let unlocked = d["unlocked"].as_bool().unwrap_or(false);
    let participant = ctx["participant"].is_object();
    let drawn = s(ex, "draw_status") != "none";
    let pin_set = ctx["participant"]["has_pin"].as_bool().unwrap_or(false);
    let friend = s(ctx, "role") != "guest";
    let alias = pick_alias();
    let pin_input = |name: &str, auto: &str, id: &str| html! {
        input id=(id) name=(name) type="password" inputmode="numeric" pattern="[0-9]{4,6}" autocomplete=(auto) required class="hand-input";
    };

    let body = html! {
        (notice(q.get("error").map(String::as_str), q.get("notice").map(String::as_str)))
        div class="flex flex-col gap-5 animate-pop-in" {
            (wobbly_card("", true, html! {
                h2 class="text-2xl mb-2" { "your person" }
                @if !participant && !drawn {
                    form method="post" action=(act("join")) class="flex items-center gap-3 flex-wrap" {
                        span { (count) " " (if count == 1 { "person is" } else { "people are" }) " in so far. you?" }
                        @if friend { (submit(Ink::Primary, "", html! { "count me in" })) } @else { span class="text-sm" { "(guests can watch)" } }
                    }
                }
                @if !participant && drawn { p { "the draw already happened without you — ask the organizer." } }
                @if participant && !drawn {
                    div class="flex items-center gap-3 flex-wrap" {
                        span { "you're in, with " (plural(count - 1, "other", "others")) ". the draw hasn't happened yet." }
                        form method="post" action=(act("leave")) { button type="submit" class="font-hand hover:underline cursor-pointer text-sm" { "count me out" } }
                    }
                }
                @if participant && drawn && assignment.is_none() { p { "hmm, you weren't in the draw — ask the organizer." } }
                @if let (true, true, Some(a)) = (participant, drawn, assignment) {
                    @if !pin_set {
                        form method="post" action=(act("set-pin")) class="flex flex-col gap-3 max-w-xs" {
                            p { "it's decided! pick a 4 to 6 digit pin first — everyone shares the ClayDate password, so this keeps your person yours." }
                            (field("pin", "pin-new", "", pin_input("pin", "new-password", "pin-new")))
                            (field("again", "pin-confirm", "", pin_input("confirm", "new-password", "pin-confirm")))
                            div { (submit(Ink::Primary, "", html! { "reveal 🎁" })) }
                        }
                    } @else if !unlocked {
                        form method="post" action=(act("unlock")) class="flex items-end gap-3 flex-wrap" {
                            (field("your pin", "pin-current", "w-32", pin_input("pin", "current-password", "pin-current")))
                            (submit(Ink::Primary, "", html! { "reveal 🎁" }))
                        }
                    } @else {
                        div class="flex flex-col gap-2" {
                            p class="text-3xl font-hand" { "you've got " span style="color:var(--accent)" { (s(a, "receiver_name")) } }
                            div class="flex gap-4 items-center" {
                                a href={ "/santa/wishlists/" (s(a, "receiver_id")) } class="font-hand text-lg hover:underline" { "see their wish list →" }
                                form method="post" action="/santa/hide" { button type="submit" class="font-hand text-sm hover:underline cursor-pointer" { "hide" } }
                            }
                        }
                    }
                }
            }))
            (wobbly_card("", false, html! {
                h2 class="text-2xl mb-2" { "the rules" }
                dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1" {
                    dt class="font-hand text-lg" { "budget" }
                    dd { (ex["budget_text"].as_str().filter(|b| !b.is_empty()).unwrap_or("not set yet")) }
                    dt class="font-hand text-lg" { "gifts by" }
                    dd { (ex["deadline_date"].as_str().filter(|b| !b.is_empty()).map(format_deadline).unwrap_or_else(|| "not set yet".into())) }
                    @if ex["no_mutual_pairs"].as_bool().unwrap_or(false) {
                        dt class="font-hand text-lg" { "chain" }
                        dd { "one big gift chain — nobody draws the person who drew them" }
                    }
                }
                @if let Some(r) = ex["house_rules"].as_str().filter(|r| !r.is_empty()) { p class="mt-3 whitespace-pre-line" { (r) } }
                @if !d["organizers_configured"].as_bool().unwrap_or(false) {
                    p class="mt-3 text-sm" style=(MUTED) { "no organizer configured yet (SANTA_ORGANIZERS)." }
                }
            }))
            (wobbly_card("", false, html! {
                div class="flex items-baseline justify-between gap-3" {
                    h2 class="text-2xl" { "your wish list" }
                    a href="/santa/me" class="font-hand text-lg hover:underline" { "edit →" }
                }
                p style=(MUTED) {
                    @if my_items == 0 { "empty! your person will thank you for a few ideas." } @else { (my_items) " idea" (if my_items == 1 { "" } else { "s" }) " so far." }
                }
                a href="/santa/wishlists" class="inline-block mt-3 font-hand text-lg hover:underline" { "browse everyone's lists →" }
            }))
        }
    };
    santa_page(&cx, alias, ctx["is_organizer"].as_bool().unwrap_or(false), Some(ex["year"].as_i64().unwrap_or(0)), body)
}

/// `<HandInput label …>` with a separate `<label for>`.
fn field(label: &str, id: &str, class: &str, input: Markup) -> Markup {
    html! {
        div class={ "flex flex-col gap-1 " (class) } {
            label for=(id) class="text-sm" style="font-family:var(--font-hand);color:var(--color-clay-ink-muted)" { (label) }
            (input)
        }
    }
}

// ── Wish lists ──────────────────────────────────────────────────────────────

fn wish_item(i: &Value) -> Markup {
    html! {
        div class="text-lg" {
            @if let Some(url) = i["url"].as_str().filter(|u| !u.is_empty()) {
                a href=(url) target="_blank" rel="noreferrer" class="underline" { (s(i, "title")) }
            } @else { (s(i, "title")) }
        }
        @if let Some(p) = i["price_note"].as_str().filter(|p| !p.is_empty()) { div class="text-sm" style=(MUTED) { (p) } }
    }
}

pub async fn my_list(State(st): State<Shared>, cx: Ctx, headers: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Response {
    let d = match santa_api::my_list(State(st), headers).await {
        Ok(Json(v)) => v,
        Err(e) => return santa_error(&cx, e),
    };
    let items = d["items"].as_array().cloned().unwrap_or_default();
    let friend = s(&d["ctx"], "role") != "guest";
    let n = items.len();
    let body = html! {
        div class="animate-pop-in flex flex-col gap-5" {
            h1 class="text-4xl" { "your wish list" }
            (notice(q.get("error").map(String::as_str), q.get("notice").map(String::as_str)))
            (wobbly_card("", false, html! {
                @if items.is_empty() {
                    p style=(MUTED) { "nothing yet. add a few ideas below — links help!" }
                } @else {
                    ol class="flex flex-col gap-3" {
                        @for (k, i) in items.iter().enumerate() {
                            li class="flex items-start gap-3" {
                                span class="font-hand text-xl" style="color:var(--accent)" { (k + 1) "." }
                                div class="flex-1" { (wish_item(i)) }
                                div class="flex gap-1" {
                                    form method="post" action=(act("wish-move")) { input type="hidden" name="id" value=(s(i, "id")); input type="hidden" name="dir" value="up"; button type="submit" class="px-2 cursor-pointer" aria-label="move up" disabled[k == 0] { "↑" } }
                                    form method="post" action=(act("wish-move")) { input type="hidden" name="id" value=(s(i, "id")); input type="hidden" name="dir" value="down"; button type="submit" class="px-2 cursor-pointer" aria-label="move down" disabled[k + 1 == n] { "↓" } }
                                    form method="post" action=(act("wish-remove")) { input type="hidden" name="id" value=(s(i, "id")); button type="submit" class="px-2 cursor-pointer" aria-label="remove" style="color:var(--color-clay-blush)" { "✕" } }
                                }
                            }
                        }
                    }
                }
            }))
            @if friend {
                (wobbly_card("", true, html! {
                    h2 class="text-2xl mb-2" { "add an idea" }
                    form method="post" action=(act("wish-add")) class="flex flex-col gap-3" {
                        (field("what", "wish-title", "", html! { input id="wish-title" name="title" placeholder="wool socks, the good kind" maxlength="120" required class="hand-input"; }))
                        (field("link (optional)", "wish-url", "", html! { input id="wish-url" name="url" placeholder="https://…" inputmode="url" class="hand-input"; }))
                        (field("price-ish (optional)", "wish-price", "", html! { input id="wish-price" name="price" placeholder="about $20" maxlength="40" class="hand-input"; }))
                        div { (submit(Ink::Primary, "", html! { "add it" })) }
                    }
                }))
            }
        }
    };
    santa_page(&cx, pick_alias(), d["ctx"]["is_organizer"].as_bool().unwrap_or(false), None, body)
}

pub async fn wishlists(State(st): State<Shared>, cx: Ctx, headers: HeaderMap) -> Response {
    let d = match santa_api::wishlists(State(st), headers).await {
        Ok(Json(v)) => v,
        Err(e) => return santa_error(&cx, e),
    };
    let me = s(&d["ctx"]["user"], "id").to_string();
    let rows = d["rows"].as_array().cloned().unwrap_or_default();
    let body = html! {
        h1 class="text-4xl mb-4" { "everyone's wish lists" }
        @if rows.is_empty() { p style=(MUTED) { "nobody has joined yet." } }
        div class="grid grid-cols-2 sm:grid-cols-3 gap-3" {
            @for p in &rows {
                @let mine = s(p, "id") == me;
                @let items = p["items"].as_i64().unwrap_or(0);
                a href=(if mine { "/santa/me".to_string() } else { format!("/santa/wishlists/{}", s(p, "id")) }) class="no-underline" {
                    (wobbly_card("hover:-translate-y-0.5 transition-transform", mine, html! {
                        div class="font-hand text-2xl" { (s(p, "name")) @if mine { " (you)" } }
                        div class="text-sm" style=(MUTED) { @if items == 0 { "nothing yet" } @else { (items) " idea" (if items == 1 { "" } else { "s" }) } }
                    }))
                }
            }
        }
    };
    santa_page(&cx, pick_alias(), d["ctx"]["is_organizer"].as_bool().unwrap_or(false), None, body)
}

pub async fn wishlist(State(st): State<Shared>, cx: Ctx, headers: HeaderMap, Path(user_id): Path<String>) -> Response {
    let d = match santa_api::wishlist(State(st), headers, Path(user_id)).await {
        Ok(Json(v)) => v,
        Err(e) => return santa_error(&cx, e),
    };
    let person = &d["person"];
    if s(person, "id") == s(&d["ctx"]["user"], "id") {
        return see_other("/santa/me");
    }
    let name = s(person, "name");
    let items = d["items"].as_array().cloned().unwrap_or_default();
    let body = html! {
        a href="/santa/wishlists" class="font-hand text-lg hover:underline" { "← all lists" }
        h1 class="text-4xl mt-2 mb-4" { (name) "'s wish list" }
        (wobbly_card("", false, html! {
            @if items.is_empty() {
                p style=(MUTED) { (name) " hasn't written anything yet. surprise them!" }
            } @else {
                ol class="flex flex-col gap-3" {
                    @for (k, i) in items.iter().enumerate() {
                        li class="flex gap-3" {
                            span class="font-hand text-xl" style="color:var(--accent)" { (k + 1) "." }
                            div { (wish_item(i)) }
                        }
                    }
                }
            }
        }))
    };
    santa_page(&cx, pick_alias(), d["ctx"]["is_organizer"].as_bool().unwrap_or(false), None, body)
}

// ── Organize ────────────────────────────────────────────────────────────────

/// Audit details are JSON; show them as "key: value · …".
fn format_detail(raw: &str) -> String {
    let Ok(v) = serde_json::from_str::<Value>(raw) else { return raw.to_string() };
    let js = |x: &Value| match x {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.as_f64().map(num).unwrap_or_else(|| n.to_string()),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        Value::Array(a) => a.iter().map(|e| if let Value::String(s) = e { s.clone() } else { e.to_string() }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    };
    match &v {
        Value::Object(map) => map
            .iter()
            .filter(|(_, x)| !matches!(x, Value::Null) && x.as_str() != Some(""))
            .map(|(k, x)| match x {
                Value::Array(a) => format!("{k}: {}", a.iter().map(js).collect::<Vec<_>>().join(" & ")),
                x => format!("{k}: {}", js(x)),
            })
            .collect::<Vec<_>>()
            .join(" · "),
        other => js(other),
    }
}

pub async fn organize(State(st): State<Shared>, cx: Ctx, headers: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Response {
    let d = match santa_api::organize(State(st), headers).await {
        Ok(Json(v)) => v,
        Err(ApiError::Forbidden) => return see_other("/santa"),
        Err(e) => return santa_error(&cx, e),
    };
    let ex = &d["exchange"];
    let arr = |k: &str| d[k].as_array().cloned().unwrap_or_default();
    let (roster, others, exclusions, log, pairs) = (arr("roster"), arr("others"), arr("exclusions"), arr("log"), arr("pairs"));
    let total = d["total_assignments"].as_i64().unwrap_or(0);
    let revealed = d["revealed"].as_i64().unwrap_or(0);
    let status = s(ex, "draw_status");
    let editable = status != "drawn";
    let name_of = |id: &str| roster.iter().find(|p| s(p, "id") == id).map(|p| s(p, "name").to_string()).unwrap_or_default();
    let label_style = "color:var(--color-clay-ink-muted)";

    let body = html! {
        div class="animate-pop-in flex flex-col gap-6" {
            h1 class="text-4xl" { "organize" }
            (notice(q.get("error").map(String::as_str), q.get("notice").map(String::as_str)))
            (wobbly_card("", true, html! {
                h2 class="text-2xl mb-2" { "the draw" }
                p class="mb-3" {
                    "status: " strong class="font-hand text-xl" { (match status { "none" => "not drawn yet", "drawn" => "drawn & sealed", _ => "unsealed" }) }
                    @if status != "none" { " · " (revealed) " of " (total) " revealed" }
                    @if status == "none" { " · " (roster.len()) " in" }
                }
                div class="flex flex-wrap gap-3" {
                    form method="post" action=(act("check")) { (submit(Ink::Ghost, "", html! { "check rules" })) }
                    @if status == "none" { form method="post" action=(act("draw")) { (submit(Ink::Primary, "", html! { "run the draw" })) } }
                    @if status != "none" {
                        form method="post" action=(act("redraw")) {
                            button type="submit" class=(ink_class(Ink::Soft, "")) disabled[status == "drawn" && revealed > 0] { "re-draw" }
                        }
                    }
                }
                @if status == "drawn" && revealed > 0 {
                    p class="mt-2 text-sm" style=(MUTED) { "re-draw is off because people have already looked. unsealing shows you every pair and is logged." }
                }
                @if status == "drawn" {
                    form method="post" action=(act("unseal")) class="mt-4 flex flex-wrap items-end gap-3" {
                        (field("type UNSEAL to see all pairs", "unseal-confirm", "w-44", html! { input id="unseal-confirm" name="confirm" autocomplete="off" class="hand-input"; }))
                        (submit(Ink::Ghost, "", html! { "unseal" }))
                    }
                }
                @if status == "unsealed" {
                    table class="mt-4 w-full" {
                        thead { tr class="text-left font-hand text-lg" { th { "giver" } th { "→ receiver" } th { "revealed?" } } }
                        tbody { @for p in &pairs { tr { td { (s(p, "giver")) } td { (s(p, "receiver")) } td { (if p["revealed"].is_number() { "yes" } else { "no" }) } } } }
                    }
                }
            }))
            (wobbly_card("", false, html! {
                h2 class="text-2xl mb-2" { "rules" }
                form method="post" action=(act("settings")) class="flex flex-col gap-3" {
                    (field("budget", "s-budget", "", html! { input id="s-budget" name="budget" value=(s(ex, "budget_text")) placeholder="$25-ish" maxlength="40" class="hand-input"; }))
                    (field("gifts by", "s-deadline", "", html! { input id="s-deadline" name="deadline" type="date" value=(s(ex, "deadline_date")) class="hand-input"; }))
                    label class="flex items-center gap-2 font-hand text-lg" {
                        input type="checkbox" name="noMutual" checked[ex["no_mutual_pairs"].as_bool().unwrap_or(false)] disabled[status == "drawn"];
                        "one big gift chain (nobody draws the person who drew them)"
                    }
                    (field("house rules (shown to everyone)", "s-rules", "", html! { textarea id="s-rules" name="houseRules" placeholder="handmade encouraged. no gift cards." maxlength="2000" class="hand-input" { (s(ex, "house_rules")) } }))
                    div { (submit(Ink::Primary, "", html! { "save rules" })) }
                }
            }))
            (wobbly_card("", false, html! {
                h2 class="text-2xl mb-2" { "who's in" }
                @if !editable { p class="mb-2 text-sm" style=(MUTED) { "locked while the draw is sealed." } }
                @if roster.is_empty() { p style=(MUTED) { "nobody yet. people can join from the santa home page, or add them below." } }
                ul class="flex flex-col gap-2" {
                    @for p in &roster {
                        li class="flex flex-wrap items-center gap-3" {
                            span class="font-hand text-xl" { (s(p, "name")) }
                            span class="text-sm" style=(MUTED) { (if p["has_pin"].as_bool().unwrap_or(false) { "pin set" } else { "no pin yet" }) }
                            @if p["has_pin"].as_bool().unwrap_or(false) {
                                form method="post" action=(act("pin-reset")) { input type="hidden" name="userId" value=(s(p, "id")); button type="submit" class="font-hand cursor-pointer hover:underline" { "reset pin" } }
                            }
                            @if editable {
                                form method="post" action=(act("participant-remove")) { input type="hidden" name="userId" value=(s(p, "id")); button type="submit" class="font-hand cursor-pointer hover:underline" style="color:var(--color-clay-blush)" { "remove" } }
                            }
                        }
                    }
                }
                @if editable && !others.is_empty() {
                    form method="post" action=(act("participant-add")) class="mt-4 flex items-end gap-3" {
                        label class="flex flex-col gap-1 font-hand" {
                            span class="text-sm" style=(label_style) { "add a ClayDate friend" }
                            select name="userId" class="hand-input" required { @for u in &others { option value=(s(u, "id")) { (s(u, "name")) } } }
                        }
                        (submit(Ink::Soft, "", html! { "add" }))
                    }
                }
            }))
            (wobbly_card("", false, html! {
                h2 class="text-2xl mb-2" { "who can't draw whom" }
                @if exclusions.is_empty() { p style=(MUTED) { "no exclusions. couples and last year's pairs go here." } }
                ul class="flex flex-col gap-1" {
                    @for e in &exclusions {
                        li class="flex flex-wrap items-center gap-2" {
                            span { (name_of(s(e, "a_id"))) " ↔ " (name_of(s(e, "b_id"))) }
                            @if let Some(n) = e["note"].as_str().filter(|n| !n.is_empty()) { span class="text-sm" style=(MUTED) { "(" (n) ")" } }
                            @if editable {
                                form method="post" action=(act("exclusion-remove")) {
                                    input type="hidden" name="a" value=(s(e, "a_id")); input type="hidden" name="b" value=(s(e, "b_id"));
                                    button type="submit" class="font-hand cursor-pointer hover:underline" style="color:var(--color-clay-blush)" { "remove" }
                                }
                            }
                        }
                    }
                }
                @if editable && roster.len() >= 2 {
                    form method="post" action=(act("exclusion-add")) class="mt-4 flex flex-wrap items-end gap-3" {
                        label class="flex flex-col gap-1 font-hand" {
                            span class="text-sm" style=(label_style) { "this person" }
                            select name="a" class="hand-input" required { @for p in &roster { option value=(s(p, "id")) { (s(p, "name")) } } }
                        }
                        label class="flex flex-col gap-1 font-hand" {
                            span class="text-sm" style=(label_style) { "and this person" }
                            select name="b" class="hand-input" required { @for p in &roster { option value=(s(p, "id")) { (s(p, "name")) } } }
                        }
                        (field("why (optional)", "x-note", "w-40", html! { input id="x-note" name="note" placeholder="married" maxlength="80" class="hand-input"; }))
                        (submit(Ink::Soft, "", html! { "exclude" }))
                    }
                }
            }))
            (wobbly_card("", false, html! {
                h2 class="text-2xl mb-2" { "log" }
                @if log.is_empty() { p style=(MUTED) { "nothing yet." } } @else {
                    ul class="text-sm flex flex-col gap-1" {
                        @for l in log.iter().rev().take(30) {
                            li {
                                span style=(MUTED) { (format_log_time(l["created_at"].as_i64().unwrap_or(0))) }
                                " · " (l["actor_name"].as_str().unwrap_or("system")) " · " strong { (s(l, "action")) }
                                @if let Some(det) = l["detail"].as_str().filter(|x| !x.is_empty()) { span style=(MUTED) { " " (format_detail(det)) } }
                            }
                        }
                    }
                }
            }))
        }
    };
    santa_page(&cx, pick_alias(), true, None, body)
}

// ── Posts ───────────────────────────────────────────────────────────────────

/// Which page an action lands back on.
fn page_for(name: &str) -> Option<&'static str> {
    Some(match name {
        "join" | "leave" | "set-pin" | "unlock" => "/santa",
        "wish-add" | "wish-remove" | "wish-move" => "/santa/me",
        "settings" | "participant-add" | "participant-remove" | "pin-reset" | "exclusion-add" | "exclusion-remove" | "check" | "draw" | "redraw" | "unseal" => "/santa/organize",
        _ => return None,
    })
}

fn go(page: &str, error: Option<&str>, notice: Option<&str>) -> Response {
    let mut pairs = vec![];
    if let Some(e) = error.filter(|e| !e.is_empty()) {
        pairs.push(("error", e));
    }
    if let Some(n) = notice.filter(|n| !n.is_empty()) {
        pairs.push(("notice", n));
    }
    if pairs.is_empty() {
        see_other(page)
    } else {
        see_other(&format!("{page}?{}", form_enc(&pairs)))
    }
}

pub async fn action_post(State(st): State<Shared>, cx: Ctx, headers: HeaderMap, Path(name): Path<String>, Form(f): Form<HashMap<String, String>>) -> Response {
    let Some(page) = page_for(&name) else { return super::not_found(&cx) };
    let form: santa_api::Form = f.into_iter().map(|(k, v)| (k, Value::String(v))).collect();
    match santa_api::action(State(st.clone()), headers, Path(name.clone()), Json(form)).await {
        Ok(Json(v)) => {
            if let Some(key) = v["santa_key"].as_str() {
                // PIN accepted: remember it in the session and show the match
                let Some(sess) = cx.user() else { return login_redirect("/santa") };
                let mut data = session_data(sess);
                data.santa_key = Some(key.to_string());
                return with_cookie(see_other("/santa"), session_cookie(&st, &data));
            }
            go(page, None, v["notice"].as_str())
        }
        Err(ApiError::Unauthorized) => login_redirect("/santa"),
        Err(ApiError::Forbidden) => see_other("/santa"),
        Err(ApiError::Bad(msg)) => go(page, Some(&msg), None),
        Err(ApiError::NotFound) => go(page, Some("that's gone — refresh and try again"), None),
        Err(e) => page_error(&cx, e),
    }
}

pub async fn hide_post(State(st): State<Shared>, cx: Ctx) -> Response {
    let Some(sess) = cx.user() else { return login_redirect("/santa") };
    let mut data = session_data(sess);
    data.santa_key = None;
    with_cookie(see_other("/santa"), session_cookie(&st, &data))
}

#[cfg(test)]
mod tests {
    use super::format_detail;
    #[test]
    fn audit_details_read_like_before() {
        assert_eq!(format_detail(r#"{"pairs":3,"who":["Tor","Maya"],"note":""}"#), "pairs: 3 · who: Tor & Maya");
        assert_eq!(format_detail("not json"), "not json");
        assert_eq!(format_detail("\"plain\""), "plain");
    }
}
