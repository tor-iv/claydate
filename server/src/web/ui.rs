//! Page shell and the shared components (ports of `src/components/ui`,
//! `src/components/shared` and the Santa shell).
//!
//! Tailwind reads class names straight out of this directory, so every class
//! must appear here as a complete literal (no `format!("px-{n}")`).

use super::{assets, avatar, doodles, Ctx};
use crate::UserRow;
use maud::{html, Markup, PreEscaped, DOCTYPE};
use std::sync::atomic::{AtomicU64, Ordering};

// ── Icons and avatars ───────────────────────────────────────────────────────

/// `<DoodleIcon name size color />`
pub fn doodle(name: &str, size: u32, color: &str) -> Markup {
    let Some(d) = doodles::by_name(name) else { return html! {} };
    let color = avatar::esc_attr(color);
    let mut s = format!(r#"<svg width="{size}" height="{size}" viewBox="0 0 20 20" fill="none" xmlns="http://www.w3.org/2000/svg" class="" aria-hidden="true">"#);
    let pieces = doodles::pieces(d);
    for (i, p) in pieces.iter().enumerate() {
        s.push_str(p);
        if i + 1 < pieces.len() {
            s.push_str(&color);
        }
    }
    s.push_str("</svg>");
    PreEscaped(s)
}

static AVATAR_SEQ: AtomicU64 = AtomicU64::new(0);

/// `<VaseAvatar … />` for a user row. Ids only need to be unique within a
/// page; a process-wide counter guarantees that.
pub fn vase(shape: &str, glaze: &str, pattern: &str, size: u32, class: Option<&str>) -> Markup {
    let n = AVATAR_SEQ.fetch_add(1, Ordering::Relaxed);
    PreEscaped(avatar::vase_svg(shape, glaze, pattern, size, class, &format!("v{n:x}")))
}

pub fn user_vase(u: &UserRow, size: u32) -> Markup {
    vase(&u.avatar_shape, &u.avatar_glaze, &u.avatar_pattern, size, None)
}

pub fn user_vase_class(u: &UserRow, size: u32, class: &str) -> Markup {
    vase(&u.avatar_shape, &u.avatar_glaze, &u.avatar_pattern, size, Some(class))
}

// ── Primitives ──────────────────────────────────────────────────────────────

pub fn wobbly_card(class: &str, warm: bool, body: Markup) -> Markup {
    let bg = if warm { "#E8D5B0" } else { "#F5F0E8" };
    html! {
        div class={ "relative rounded-xl p-5 " (class) }
            style={ "background:" (bg) ";border:2px solid #2C1810;box-shadow:3px 4px 0px rgba(44, 24, 16, 0.18), 1px 2px 8px rgba(44, 24, 16, 0.08)" } {
            div aria-hidden="true" style="position:absolute;inset:0;border-radius:inherit;background-image:radial-gradient(circle at 30% 20%, rgba(232,213,176,0.4) 0%, transparent 60%);pointer-events:none" {}
            div class="relative" { (body) }
        }
    }
}

pub const INK_BASE: &str = "inline-flex items-center justify-center gap-2 px-5 py-2.5 font-hand text-base leading-none rounded-lg transition-all duration-100 cursor-pointer select-none relative active:translate-y-[1px] active:shadow-none disabled:opacity-50 disabled:cursor-not-allowed disabled:shadow-none disabled:pointer-events-none";
pub const INK_PRIMARY: &str = "bg-clay-rust text-clay-cream border-2 border-clay-ink shadow-[2px_3px_0px_#2C1810] hover:bg-clay-rust-light hover:-translate-y-[1px] hover:shadow-[3px_4px_0px_#2C1810]";
pub const INK_GHOST: &str = "bg-transparent text-clay-ink border-2 border-clay-ink shadow-[2px_3px_0px_rgba(44,24,16,0.18)] hover:bg-clay-warm hover:-translate-y-[1px] hover:shadow-[3px_4px_0px_rgba(44,24,16,0.25)]";
pub const INK_SOFT: &str = "bg-clay-warm text-clay-ink border-2 border-clay-ink shadow-[2px_3px_0px_rgba(44,24,16,0.18)] hover:bg-clay-warm-dark hover:-translate-y-[1px] hover:shadow-[3px_4px_0px_rgba(44,24,16,0.25)]";

#[derive(Clone, Copy)]
pub enum Ink {
    Primary,
    Ghost,
    Soft,
}

pub fn ink_class(v: Ink, extra: &str) -> String {
    let variant = match v {
        Ink::Primary => INK_PRIMARY,
        Ink::Ghost => INK_GHOST,
        Ink::Soft => INK_SOFT,
    };
    format!("{INK_BASE} {variant} {extra}")
}

/// `<InkButton type="submit">` — app.js disables it while the form posts.
pub fn submit(v: Ink, extra: &str, body: Markup) -> Markup {
    html! { button type="submit" class=(ink_class(v, extra)) { (body) } }
}

pub fn notice(error: Option<&str>, ok: Option<&str>) -> Markup {
    html! {
        @if let Some(e) = error.filter(|e| !e.is_empty()) {
            div class="notice mb-4 notice-error" role="alert" { (e) }
        } @else if let Some(n) = ok.filter(|n| !n.is_empty()) {
            div class="notice mb-4 notice-ok" role="status" { (n) }
        }
    }
}

pub fn user_tag(u: &UserRow) -> Markup {
    html! {
        span class="inline-flex items-center gap-2 px-3 py-1.5 rounded-full "
            style="background:rgba(232,213,176,0.6);border:1.5px solid rgba(44,24,16,0.3);font-family:var(--font-hand);color:#2C1810;font-size:0.95rem;line-height:1" {
            (user_vase(u, 22)) (u.name)
        }
    }
}

// ── Shell ───────────────────────────────────────────────────────────────────

pub struct Head<'a> {
    pub title: &'a str,
    pub description: &'a str,
    /// Extra script for this page (only the login page has one)
    pub script: Option<&'static str>,
}

impl Default for Head<'_> {
    fn default() -> Self {
        Head { title: "ClayDate", description: "Pottery meetup calendar for friends at Slo Slo Studio, LES NYC", script: None }
    }
}

pub fn page(cx: &Ctx, head: Head, main: Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang="en" class="h-full antialiased" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (head.title) }
                meta name="description" content=(head.description);
                link rel="icon" href=(assets::url("icon.svg")) sizes="any" type="image/svg+xml";
                link rel="preload" href="/assets/fonts/caveat-latin.woff2" as="font" crossorigin="" type="font/woff2";
                link rel="preload" href="/assets/fonts/patrick-hand-latin.woff2" as="font" crossorigin="" type="font/woff2";
                link rel="stylesheet" href=(assets::url("app.css"));
                script src=(assets::url("app.js")) defer {}
                @if let Some(s) = head.script {
                    script src=(assets::url(s)) defer {}
                }
            }
            body class="min-h-full flex flex-col" {
                svg width="0" height="0" style="position:absolute;overflow:hidden" aria-hidden="true" {
                    defs {
                        filter id="wobbly-filter" x="-5%" y="-5%" width="110%" height="110%" {
                            feTurbulence type="fractalNoise" baseFrequency="0.02" numOctaves="3" seed="2" result="noise" {}
                            feDisplacementMap in="SourceGraphic" in2="noise" scale="3" xChannelSelector="R" yChannelSelector="G" {}
                        }
                    }
                }
                div class="paper-texture min-h-full flex flex-col flex-1" {
                    (header(cx))
                    (main)
                }
            }
        }
    }
}

fn header(cx: &Ctx) -> Markup {
    let user = cx.user();
    let is_friend = user.map(|u| u.can_edit()).unwrap_or(false);
    html! {
        header class="flex flex-wrap items-center justify-between gap-y-2 px-4 py-3 sm:px-6 sm:py-4"
            style="border-bottom:2px solid rgba(44,24,16,0.2);background:rgba(245,240,232,0.85);backdrop-filter:blur(8px);position:sticky;top:0;z-index:50" {
            a class="flex items-center gap-2 no-underline" href="/calendar" {
                (doodle("pot", 28, "#B85C2A"))
                span class="leading-none" style="font-family:var(--font-hand);font-size:1.9rem;font-weight:700;color:#2C1810;letter-spacing:-0.01em" { "ClayDate" }
                span class="hidden sm:inline-flex items-center gap-0.5" style="font-family:var(--font-body);font-size:0.8rem;color:#7A8C6E;margin-left:4px;margin-top:2px" {
                    "pottery dates at slo slo " (doodle("amphora", 14, "#7A8C6E"))
                }
            }
            (nav_links(&cx.path, user.is_some() && is_friend))
            div class="flex items-center gap-2" {
                @if let Some(u) = user {
                    @if !is_friend {
                        span class="inline-flex items-center gap-1"
                            style="font-family:var(--font-hand);font-size:0.78rem;color:#5C3D2E;background:rgba(232,213,176,0.8);border:1.5px solid rgba(44,24,16,0.25);border-radius:999px;padding:2px 9px;line-height:1.5;white-space:nowrap" {
                            (doodle("eyes", 14, "#5C3D2E")) " guest"
                        }
                    }
                    (user_tag(&u.user))
                    form method="post" action="/logout" {
                        button type="submit" class="px-3 py-1.5 rounded-lg text-sm transition-colors"
                            style="font-family:var(--font-hand);font-size:0.9rem;color:var(--color-clay-ink-muted);background:transparent;border:1.5px solid rgba(44,24,16,0.25);cursor:pointer" { "bye!" }
                    }
                } @else {
                    a href="/login" class="px-4 py-1.5 rounded-full text-sm"
                        style="font-family:var(--font-hand);background:#B85C2A;color:#F5F0E8;border:1.5px solid #2C1810;font-size:0.95rem" { "Sign in" }
                }
            }
        }
    }
}

fn nav_links(path: &str, show_new: bool) -> Markup {
    let mut links = vec![("/calendar", "Calendar"), ("/calendar/upcoming", "Upcoming"), ("/santa", "🎁 Santa")];
    if show_new {
        links.push(("/meetups/new", "New Meetup"));
    }
    html! {
        nav class="order-3 w-full md:order-none md:w-auto flex items-center justify-center gap-1" {
            @for (href, label) in links {
                @let active = if href == "/santa" { path.starts_with("/santa") } else { path == href };
                a href=(href) aria-current=[active.then_some("page")] class="px-3 py-1.5 rounded-lg text-sm transition-colors"
                    style={
                        "font-family:var(--font-hand);color:" (if active { "#F5F0E8" } else { "#2C1810" })
                        ";background:" (if active { "#B85C2A" } else { "transparent" })
                        ";border:" (if active { "1.5px solid #2C1810" } else { "1.5px solid transparent" })
                        ";font-size:1rem"
                    } { (label) }
            }
        }
    }
}

/// Next's default 404 page, in the app's chrome.
pub fn not_found_page(cx: &Ctx) -> Markup {
    page(
        cx,
        Head { title: "404: This page could not be found.", ..Default::default() },
        html! {
            main class="flex flex-col flex-1 items-center justify-center gap-4 px-4 py-16 text-center" {
                (doodle("squiggle", 40, "#B85C2A"))
                h1 style="font-family:var(--font-hand);font-size:2.2rem;font-weight:700;color:#2C1810" { "404 — nothing on this shelf" }
                p style="font-family:var(--font-body);color:var(--color-clay-ink-muted)" { "This page could not be found." }
                a href="/calendar" class=(ink_class(Ink::Primary, "")) { "back to the calendar" }
            }
        },
    )
}

pub fn error_page(cx: &Ctx, msg: &str) -> Markup {
    page(
        cx,
        Head::default(),
        html! {
            main class="flex flex-col flex-1 items-center justify-center gap-4 px-4 py-16 text-center" {
                (doodle("crystal", 40, "#B85C2A"))
                h1 style="font-family:var(--font-hand);font-size:2.2rem;font-weight:700;color:#2C1810" { "oops, a crack in the glaze" }
                p style="font-family:var(--font-body);color:var(--color-clay-ink-muted)" { (msg) }
                a href="/calendar" class=(ink_class(Ink::Primary, "")) { "back to the calendar" }
            }
        },
    )
}

// ── Calendar chrome ─────────────────────────────────────────────────────────

pub fn view_toggle(active: &str) -> Markup {
    let views = [("month", "Month", "/calendar"), ("week", "Week", "/calendar/week"), ("list", "List", "/calendar/upcoming")];
    html! {
        div class="inline-flex rounded-full p-0.5" style="background:rgba(232,213,176,0.5);border:1.5px solid rgba(44,24,16,0.2)" {
            @for (id, label, href) in views {
                @let on = id == active;
                a href=(href) class="px-4 py-1.5 text-sm rounded-full transition-all leading-none" aria-current=[on.then_some("page")]
                    style=(if on { "background:#2C1810;color:#F5F0E8;font-family:var(--font-hand);border:1.5px solid #2C1810" } else { "background:transparent;color:#2C1810;font-family:var(--font-hand);border:1.5px solid rgba(44,24,16,0.35)" }) { (label) }
            }
        }
    }
}

pub const NAV_ARROW: &str = "display:inline-flex;align-items:center;justify-content:center;width:32px;height:32px;border-radius:8px;border:1.5px solid rgba(44,24,16,0.3);background:transparent;color:var(--color-clay-ink);font-family:var(--font-hand);font-size:1rem;text-decoration:none;transition:background 0.1s;flex-shrink:0";
pub const TODAY_LINK: &str = "margin-left:4px;font-size:0.8rem;font-family:var(--font-hand);color:var(--color-clay-rust);text-decoration:none;border:1.5px solid rgba(184,92,42,0.4);border-radius:6px;padding:2px 8px;white-space:nowrap";
