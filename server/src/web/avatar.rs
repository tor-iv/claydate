//! Vase avatars: a port of `src/lib/avatars.ts`, `src/lib/faceParts.tsx` and
//! `src/components/avatar/VaseAvatar.tsx`.
//!
//! The browser-side avatar builder still uses the TypeScript originals, so
//! this module must stay in lockstep with them. `tests/fixtures/avatars.json`
//! holds React's own markup for a few hundred avatars (regenerate with
//! `pnpm fixtures`) and the tests below demand byte-identical output, apart
//! from the per-instance element ids.

use crate::jsfmt::{clamp, fixed, num, number, parse_float, parse_int};
use std::fmt::Write;

// ── Data ────────────────────────────────────────────────────────────────────

const SHAPES: [(&str, &str); 6] = [
    ("round-belly", "M 26 8 C 24 8 22 10 21.5 12 C 21 14 21.5 17 22 19 C 16 21 11 27 10 34 C 9 41 11 50 16 54 C 19 56 23 57 32 57 C 41 57 45 56 48 54 C 53 50 55 41 54 34 C 53 27 48 21 42 19 C 42.5 17 43 14 42.5 12 C 42 10 40 8 38 8 Z"),
    ("tall-slim", "M 27 6 C 25 6 23 8 22 10 C 21 12 21 15 22 18 C 18 21 16 26 15 33 C 14 40 15 50 18 54 C 20 56 24 58 32 58 C 40 58 44 56 46 54 C 49 50 50 40 49 33 C 48 26 46 21 42 18 C 43 15 43 12 42 10 C 41 8 39 6 37 6 Z"),
    ("amphora", "M 25 6 C 23 6 22 8 22 10 L 22 16 C 18 17 12 20 10 26 L 8 30 C 7 32 8 34 10 34 L 14 34 C 14 41 16 50 19 54 C 22 57 26 58 32 58 C 38 58 42 57 45 54 C 48 50 50 41 50 34 L 54 34 C 56 34 57 32 56 30 L 54 26 C 52 20 46 17 42 16 L 42 10 C 42 8 41 6 39 6 Z"),
    ("squat-wide", "M 23 14 C 21 14 19 16 18 18 C 17 20 17 22 18 24 C 12 27 8 33 8 40 C 8 47 12 53 18 56 C 22 58 27 59 32 59 C 37 59 42 58 46 56 C 52 53 56 47 56 40 C 56 33 52 27 46 24 C 47 22 47 20 46 18 C 45 16 43 14 41 14 Z"),
    ("gourd", "M 28 5 C 26 5 24 7 24 9 C 24 12 25 14 26 16 C 22 18 19 22 19 27 C 19 32 22 35 25 37 C 20 40 16 45 16 51 C 16 56 20 60 32 60 C 44 60 48 56 48 51 C 48 45 44 40 39 37 C 42 35 45 32 45 27 C 45 22 42 18 38 16 C 39 14 40 12 40 9 C 40 7 38 5 36 5 Z"),
    ("flared-rim", "M 16 8 C 14 8 14 10 15 11 C 17 13 22 14 24 15 C 22 17 21 20 21 23 C 20 27 20 32 20 37 C 18 40 14 44 14 50 C 14 55 19 58 32 58 C 45 58 50 55 50 50 C 50 44 46 40 44 37 C 44 32 44 27 43 23 C 43 20 42 17 40 15 C 42 14 47 13 49 11 C 50 10 50 8 48 8 C 44 8 37 10 32 10 C 27 10 20 8 16 8 Z"),
];

const GLAZES: [(&str, &str); 8] = [
    ("terracotta", "#C1622E"),
    ("celadon", "#8FB89A"),
    ("cobalt", "#1F4E8C"),
    ("ivory", "#EDE0C4"),
    ("sage-matte", "#6B7D5C"),
    ("blush-gloss", "#D98B84"),
    ("midnight", "#1A2640"),
    ("honey", "#C98A1A"),
];

pub const PATTERNS: [&str; 5] = ["plain", "stripes", "dots", "squiggle", "flowers"];
const FACE_IDS: [&str; 5] = ["none", "happy", "sleepy", "winky", "surprised"];
const MII_ACCESSORIES: [&str; 5] = ["none", "glasses", "sunglasses", "mustache", "star"];
const INK: &str = "#2C1810";

pub fn is_preset_shape(id: &str) -> bool {
    SHAPES.iter().any(|(s, _)| *s == id)
}
pub fn is_preset_glaze(id: &str) -> bool {
    GLAZES.iter().any(|(g, _)| *g == id)
}
fn shape_path(id: &str) -> &'static str {
    SHAPES.iter().find(|(s, _)| *s == id).unwrap_or(&SHAPES[0]).1
}
/// `getGlaze(id).fill` — preset ids only; anything else is terracotta.
fn glaze_fill(id: &str) -> &'static str {
    GLAZES.iter().find(|(g, _)| *g == id).unwrap_or(&GLAZES[0]).1
}

fn clamp01(v: f64) -> f64 {
    clamp(v, 0.0, 1.0)
}

// ── Shape parsing (parseShape) ──────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Thrown {
    pub h: f64,
    pub b: f64,
    pub n: f64,
    pub l: f64,
    pub f: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct FaceTransform {
    pub s: f64,
    pub x: f64,
    pub y: f64,
    pub a: f64,
}

const DEFAULT_FACE_T: FaceTransform = FaceTransform { s: 1.0, x: 0.0, y: 0.0, a: 0.0 };

fn clamp_face_transform(s: f64, x: f64, y: f64, a: f64) -> FaceTransform {
    let c = |v: f64, lo: f64, hi: f64, d: f64| if v.is_nan() { d } else { lo.max(hi.min(v)) };
    FaceTransform { s: c(s, 0.5, 1.8, 1.0), x: c(x, -12.0, 12.0, 0.0), y: c(y, -14.0, 14.0, 0.0), a: c(a, -0.35, 0.35, 0.0) }
}

#[derive(Debug, Clone)]
pub enum Shape {
    Preset(&'static str),
    Thrown { params: Thrown, face: String },
    Thrown2 { h: f64, widths: Vec<f64>, face: String, edge: f64, face_t: FaceTransform },
}

fn default_shape() -> Shape {
    Shape::Preset("round-belly")
}

fn bands_for_height(h: f64) -> usize {
    (2.0 + (clamp01(h) * 2.0).round()) as usize
}

fn resample_widths(widths: &[f64], target: usize) -> Vec<f64> {
    if widths.len() == target {
        return widths.to_vec();
    }
    if widths.len() == 1 {
        return vec![widths[0]; target];
    }
    (0..target)
        .map(|i| {
            let t = i as f64 / (target as f64 - 1.0);
            let src = t * (widths.len() as f64 - 1.0);
            let lo = src.floor() as usize;
            let hi = (src.ceil() as usize).min(widths.len() - 1);
            let frac = src - lo as f64;
            widths[lo] + (widths[hi] - widths[lo]) * frac
        })
        .collect()
}

fn parse_edge(raw: Option<&str>) -> f64 {
    match raw {
        None | Some("round") => 0.0,
        Some("straight") => 1.0,
        Some(r) => {
            let v = parse_float(r);
            if v.is_nan() {
                0.0
            } else {
                clamp01(v)
            }
        }
    }
}

pub fn parse_shape(shape: &str) -> Shape {
    if shape.is_empty() {
        return default_shape();
    }
    if let Some((id, _)) = SHAPES.iter().find(|(s, _)| *s == shape) {
        return Shape::Preset(id);
    }
    if let Some(rest) = shape.strip_prefix("thrown:") {
        let mut parts = rest.split(';');
        let (Some(params_part), Some(face_part)) = (parts.next(), parts.next()) else {
            return default_shape();
        };
        if params_part.is_empty() || face_part.is_empty() {
            return default_shape();
        }
        let mut map: Vec<(String, f64)> = Vec::new();
        for kv in params_part.split(',') {
            let mut it = kv.split('=');
            let k = it.next().unwrap_or("");
            let v = it.next();
            let num = v.map(parse_float).unwrap_or(f64::NAN);
            if k.is_empty() || num.is_nan() {
                return default_shape();
            }
            let key = k.trim_matches(char::is_whitespace).to_string();
            let val = clamp01(num);
            if let Some(e) = map.iter_mut().find(|(kk, _)| *kk == key) {
                e.1 = val;
            } else {
                map.push((key, val));
            }
        }
        let get = |k: &str| map.iter().find(|(kk, _)| kk == k).map(|(_, v)| *v);
        let (Some(h), Some(b), Some(n), Some(l), Some(f)) = (get("h"), get("b"), get("n"), get("l"), get("f")) else {
            return default_shape();
        };
        // /^face=(.+)$/ — "." stops at line terminators, so those never match.
        let raw_face = face_part
            .strip_prefix("face=")
            .filter(|r| !r.is_empty() && !r.contains(['\n', '\r', '\u{2028}', '\u{2029}']))
            .map(|r| r.trim_matches(char::is_whitespace))
            .unwrap_or("none");
        let face = if FACE_IDS.contains(&raw_face) { raw_face } else { "none" };
        return Shape::Thrown { params: Thrown { h, b, n, l, f }, face: face.to_string() };
    }
    if let Some(rest) = shape.strip_prefix("thrown2:") {
        let mut parts: Vec<(String, String)> = Vec::new();
        for seg in rest.split(';') {
            let Some(eq) = seg.find('=') else {
                return default_shape();
            };
            let k = seg[..eq].trim_matches(char::is_whitespace).to_string();
            let v = seg[eq + 1..].trim_matches(char::is_whitespace).to_string();
            if let Some(e) = parts.iter_mut().find(|(kk, _)| *kk == k) {
                e.1 = v;
            } else {
                parts.push((k, v));
            }
        }
        let get = |k: &str| parts.iter().find(|(kk, _)| kk == k).map(|(_, v)| v.as_str());
        let (Some(hs), Some(ws), Some(raw_face)) = (get("h").filter(|s| !s.is_empty()), get("w").filter(|s| !s.is_empty()), get("face").filter(|s| !s.is_empty())) else {
            return default_shape();
        };
        let h = clamp01(parse_float(hs));
        if h.is_nan() {
            return default_shape();
        }
        let raw: Vec<f64> = ws.split(',').map(parse_float).collect();
        if raw.iter().any(|v| v.is_nan()) || raw.len() < 2 || raw.len() > 6 {
            return default_shape();
        }
        let raw: Vec<f64> = raw.into_iter().map(clamp01).collect();
        let expected = bands_for_height(h);
        let widths = if raw.len() == expected { raw } else { resample_widths(&raw, expected) };
        let face = if raw_face.starts_with("draw:") || raw_face.starts_with("mii:") {
            raw_face.to_string()
        } else if FACE_IDS.contains(&raw_face) {
            raw_face.to_string()
        } else {
            "none".to_string()
        };
        let edge = parse_edge(get("edge"));
        let pf = |k: &str, d: f64| get(k).map(parse_float).unwrap_or(d);
        let face_t = clamp_face_transform(pf("fs", 1.0), pf("fx", 0.0), pf("fy", 0.0), pf("fa", 0.0));
        return Shape::Thrown2 { h, widths, face, edge, face_t };
    }
    default_shape()
}

// ── Canonical encodings (login sanitizing) ──────────────────────────────────

fn encode_thrown(p: &Thrown, face: &str) -> String {
    let face = if FACE_IDS.contains(&face) { face } else { "none" };
    format!(
        "thrown:h={},b={},n={},l={},f={};face={face}",
        fixed(clamp01(p.h), 3),
        fixed(clamp01(p.b), 3),
        fixed(clamp01(p.n), 3),
        fixed(clamp01(p.l), 3),
        fixed(clamp01(p.f), 3)
    )
}

fn encode_thrown2(h: f64, widths: &[f64], face: &str, edge: f64, t: FaceTransform) -> String {
    let w: Vec<String> = widths.iter().map(|w| fixed(clamp01(*w), 3)).collect();
    let face = if face.starts_with("mii:") || face.starts_with("draw:") || FACE_IDS.contains(&face) { face } else { "none" };
    let mut out = format!("thrown2:h={};w={};edge={};face={face}", fixed(clamp01(h), 3), w.join(","), fixed(clamp01(edge), 2));
    let t = clamp_face_transform(t.s, t.x, t.y, t.a);
    if (t.s - 1.0).abs() > 0.001 {
        let _ = write!(out, ";fs={}", fixed(t.s, 2));
    }
    if t.x.abs() > 0.001 {
        let _ = write!(out, ";fx={}", fixed(t.x, 2));
    }
    if t.y.abs() > 0.001 {
        let _ = write!(out, ";fy={}", fixed(t.y, 2));
    }
    if t.a.abs() > 0.001 {
        let _ = write!(out, ";fa={}", fixed(t.a, 3));
    }
    out
}

/// `validShape` from the old login action: presets pass, thrown encodings are
/// parsed, clamped and re-encoded, anything else becomes the default.
pub fn valid_shape(id: &str) -> String {
    if is_preset_shape(id) {
        return id.to_string();
    }
    if id.starts_with("thrown:") {
        if let Shape::Thrown { params, face } = parse_shape(id) {
            return encode_thrown(&params, &face);
        }
    }
    if id.starts_with("thrown2:") {
        if let Shape::Thrown2 { h, widths, face, edge, face_t } = parse_shape(id) {
            return encode_thrown2(h, &widths, &face, edge, face_t);
        }
    }
    "round-belly".to_string()
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn valid_glaze(id: &str) -> String {
    if is_preset_glaze(id) {
        return id.to_string();
    }
    if let Some(hex) = id.strip_prefix('#') {
        if is_hex(hex, 3) || is_hex(hex, 6) {
            return id.to_string();
        }
    }
    "terracotta".to_string()
}

pub fn valid_pattern(id: &str) -> String {
    if PATTERNS.contains(&id) { id } else { "plain" }.to_string()
}

// ── Paths ───────────────────────────────────────────────────────────────────

fn p2(n: f64) -> String {
    fixed(n, 2)
}

fn build_thrown_path(params: &Thrown) -> String {
    let (h, b, n, l, f) = (clamp01(params.h), clamp01(params.b), clamp01(params.n), clamp01(params.l), clamp01(params.f));
    let top_y = 4.0 + (1.0 - h) * 14.0;
    let bottom_y = 60.0;
    let foot_hw = 4.0 + f * 10.0;
    let belly_hw = 10.0 + b * 18.0;
    let neck_hw = 3.0 + n * 9.0;
    let lip_hw = neck_hw + l * 8.0;
    let lip_y = top_y;
    let neck_y = top_y + (bottom_y - top_y) * 0.18;
    let belly_y = top_y + (bottom_y - top_y) * 0.55;
    let foot_y = bottom_y;
    let (r_lip, r_neck, r_belly, r_foot) = (32.0 + lip_hw, 32.0 + neck_hw, 32.0 + belly_hw, 32.0 + foot_hw);
    let (l_lip, l_neck, l_belly, l_foot) = (32.0 - lip_hw, 32.0 - neck_hw, 32.0 - belly_hw, 32.0 - foot_hw);
    let r_ftb1y = foot_y - (foot_y - belly_y) * 0.3;
    let r_ftb2y = belly_y + (foot_y - belly_y) * 0.3;
    let r_btn1y = belly_y - (belly_y - neck_y) * 0.35;
    let r_btn2y = neck_y + (belly_y - neck_y) * 0.35;
    let r_ntl1y = neck_y - (neck_y - lip_y) * 0.4;
    let r_ntl2y = lip_y + (neck_y - lip_y) * 0.4;
    let l_ntl1y = lip_y + (neck_y - lip_y) * 0.4;
    let l_ntl2y = neck_y - (neck_y - lip_y) * 0.4;
    let l_btn1y = neck_y + (belly_y - neck_y) * 0.35;
    let l_btn2y = belly_y - (belly_y - neck_y) * 0.35;
    let l_ftb1y = belly_y + (foot_y - belly_y) * 0.3;
    let l_ftb2y = foot_y - (foot_y - belly_y) * 0.3;
    [
        format!("M {} {}", p2(r_foot), p2(foot_y)),
        format!("C {} {}, {} {}, {} {}", p2(r_foot), p2(r_ftb1y), p2(r_belly), p2(r_ftb2y), p2(r_belly), p2(belly_y)),
        format!("C {} {}, {} {}, {} {}", p2(r_belly), p2(r_btn1y), p2(r_neck), p2(r_btn2y), p2(r_neck), p2(neck_y)),
        format!("C {} {}, {} {}, {} {}", p2(r_neck), p2(r_ntl1y), p2(r_lip), p2(r_ntl2y), p2(r_lip), p2(lip_y)),
        format!("Q 32 {}, {} {}", p2(lip_y - 2.0), p2(l_lip), p2(lip_y)),
        format!("C {} {}, {} {}, {} {}", p2(l_lip), p2(l_ntl1y), p2(l_neck), p2(l_ntl2y), p2(l_neck), p2(neck_y)),
        format!("C {} {}, {} {}, {} {}", p2(l_neck), p2(l_btn1y), p2(l_belly), p2(l_btn2y), p2(l_belly), p2(belly_y)),
        format!("C {} {}, {} {}, {} {}", p2(l_belly), p2(l_ftb1y), p2(l_foot), p2(l_ftb2y), p2(l_foot), p2(foot_y)),
        format!("Q 32 {}, {} {}", p2(foot_y + 1.5), p2(r_foot), p2(foot_y)),
        "Z".to_string(),
    ]
    .join(" ")
}

fn thrown2_lip_y(h: f64) -> f64 {
    35.0 - clamp01(h) * 29.0
}
const THROWN2_FOOT_Y: f64 = 57.0;

fn build_thrown2_path(h: f64, widths: &[f64], edge: f64) -> String {
    let safe_h = clamp01(h);
    let lip_y = thrown2_lip_y(safe_h);
    let bottom_y = THROWN2_FOOT_Y;
    let n = widths.len();
    let band_y: Vec<f64> = (0..n)
        .map(|i| {
            let t = i as f64 / (n as f64 - 1.0);
            bottom_y - t * (bottom_y - lip_y)
        })
        .collect();
    const MIN_HW: f64 = 3.2;
    const MAX_HW: f64 = 26.0;
    let right_x: Vec<f64> = widths.iter().map(|w| 32.0 + (MIN_HW + clamp01(*w) * (MAX_HW - MIN_HW))).collect();
    let lip_right_x = right_x[n - 1] + 1.5;
    let lip_left_x = 32.0 - (lip_right_x - 32.0);
    let right_pts: Vec<(f64, f64)> = right_x.iter().enumerate().map(|(i, rx)| (if i == n - 1 { lip_right_x } else { *rx }, band_y[i])).collect();
    let mut left_pts: Vec<(f64, f64)> = right_pts.iter().map(|(x, y)| (64.0 - x, *y)).rev().collect();
    left_pts[0] = (lip_left_x, band_y[n - 1]);
    let foot_y = band_y[0];
    let r_foot = right_pts[0].0;
    let k = 0.55 - clamp01(edge) * 0.53;
    let smooth = |pts: &[(f64, f64)]| -> Vec<String> {
        pts.windows(2)
            .map(|w| {
                let ((x1, y1), (x2, y2)) = (w[0], w[1]);
                let handle = (y2 - y1).abs() * k;
                let dir = if y2 < y1 { -1.0 } else { 1.0 };
                format!("C {} {}, {} {}, {} {}", p2(x1), p2(y1 + dir * handle), p2(x2), p2(y2 - dir * handle), p2(x2), p2(y2))
            })
            .collect()
    };
    let round = 1.0 - clamp01(edge);
    let mut out = vec![format!("M {} {}", p2(r_foot), p2(foot_y))];
    out.extend(smooth(&right_pts));
    out.push(format!("Q 32 {}, {} {}", p2(lip_y - 2.0 * round), p2(lip_left_x), p2(lip_y)));
    out.extend(smooth(&left_pts));
    out.push(format!("Q 32 {}, {} {}", p2(foot_y + 1.5 * round), p2(r_foot), p2(foot_y)));
    out.push("Z".to_string());
    out.join(" ")
}

// ── Colors ──────────────────────────────────────────────────────────────────

fn hex_rgb(hex: &str) -> Option<(f64, f64, f64)> {
    if !hex.starts_with('#') || hex.len() < 7 {
        return None;
    }
    // parseInt(hex.slice(1,3), 16) reads leading hex digits; preset fills are
    // always clean "#RRGGBB" so a strict parse is equivalent here.
    let p = |s: &str| u8::from_str_radix(s, 16).ok().map(|v| v as f64);
    Some((p(&hex[1..3])?, p(&hex[3..5])?, p(&hex[5..7])?))
}

fn mix(hex: &str, target: (f64, f64, f64), amount: f64) -> String {
    let Some((r, g, b)) = hex_rgb(hex) else {
        return hex.to_string();
    };
    let ch = |c: f64, t: f64| (c + (t - c) * amount).round();
    format!("rgb({},{},{})", num(ch(r, target.0)), num(ch(g, target.1)), num(ch(b, target.2)))
}
fn darken(hex: &str, amount: f64) -> String {
    mix(hex, (24.0, 16.0, 12.0), amount)
}
fn lighten(hex: &str, amount: f64) -> String {
    mix(hex, (248.0, 242.0, 232.0), amount)
}
fn lightness(hex: &str) -> f64 {
    let Some((r, g, b)) = hex_rgb(hex) else {
        return 0.5;
    };
    let (rn, gn, bn) = (r / 255.0, g / 255.0, b / 255.0);
    (rn.max(gn).max(bn) + rn.min(gn).min(bn)) / 2.0
}

// ── Markup helpers (React's renderToStaticMarkup conventions) ──────────────

pub fn esc_attr(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#x27;"),
            c => o.push(c),
        }
    }
    o
}

/// `<tag a="v" …></tag>` with React's attribute escaping.
fn el(out: &mut String, tag: &str, attrs: &[(&str, &str)], children: &str) {
    out.push('<');
    out.push_str(tag);
    for (k, v) in attrs {
        let _ = write!(out, " {k}=\"{}\"", esc_attr(v));
    }
    out.push('>');
    out.push_str(children);
    let _ = write!(out, "</{tag}>");
}

fn circle(o: &mut String, cx: f64, cy: f64, r: f64, rest: &[(&str, &str)]) {
    let (cx, cy, r) = (num(cx), num(cy), num(r));
    let mut a: Vec<(&str, &str)> = vec![("cx", &cx), ("cy", &cy), ("r", &r)];
    a.extend_from_slice(rest);
    el(o, "circle", &a, "");
}
fn ellipse(o: &mut String, cx: f64, cy: f64, rx: f64, ry: f64, rest: &[(&str, &str)]) {
    let (cx, cy, rx, ry) = (num(cx), num(cy), num(rx), num(ry));
    let mut a: Vec<(&str, &str)> = vec![("cx", &cx), ("cy", &cy), ("rx", &rx), ("ry", &ry)];
    a.extend_from_slice(rest);
    el(o, "ellipse", &a, "");
}
fn line(o: &mut String, x1: f64, y1: f64, x2: f64, y2: f64, rest: &[(&str, &str)]) {
    let (x1, y1, x2, y2) = (num(x1), num(y1), num(x2), num(y2));
    let mut a: Vec<(&str, &str)> = vec![("x1", &x1), ("y1", &y1), ("x2", &x2), ("y2", &y2)];
    a.extend_from_slice(rest);
    el(o, "line", &a, "");
}
fn path(o: &mut String, d: &str, rest: &[(&str, &str)]) {
    let mut a: Vec<(&str, &str)> = vec![("d", d)];
    a.extend_from_slice(rest);
    el(o, "path", &a, "");
}
fn g(o: &mut String, inner: impl FnOnce(&mut String)) {
    o.push_str("<g>");
    inner(o);
    o.push_str("</g>");
}

/// Quadratic-curve path d through points: `M a b Q c d e f …` with JS
/// template spacing, all coordinates as `${n}`.
macro_rules! d {
    ($($arg:tt)*) => { format!($($arg)*) };
}

// ── Face parts (faceParts.tsx) ──────────────────────────────────────────────

const BLUSH: &str = "rgba(212,132,122,0.55)";
const ROSY: &str = "rgba(220,100,90,0.45)";

fn eye_part(o: &mut String, idx: usize, cx: f64, cy: f64, s: f64, ink: &str) {
    match idx {
        0 => g(o, |o| {
            circle(o, cx - 3.5 * s, cy - 1.0 * s, 1.1 * s, &[("fill", ink)]);
            circle(o, cx + 3.5 * s, cy - 1.0 * s, 1.1 * s, &[("fill", ink)]);
        }),
        1 => g(o, |o| {
            circle(o, cx - 3.5 * s, cy - 1.2 * s, 1.7 * s, &[("fill", ink)]);
            circle(o, cx + 3.5 * s, cy - 1.2 * s, 1.7 * s, &[("fill", ink)]);
            circle(o, cx - 4.0 * s, cy - 1.7 * s, 0.6 * s, &[("fill", "white")]);
            circle(o, cx + 3.0 * s, cy - 1.7 * s, 0.6 * s, &[("fill", "white")]);
        }),
        2 => g(o, |o| {
            let sw = num(1.1 * s);
            let st = [("stroke", ink), ("stroke-width", sw.as_str()), ("fill", "none"), ("stroke-linecap", "round")];
            path(o, &d!("M {} {} Q {} {} {} {}", num(cx - 5.0 * s), num(cy - 0.5 * s), num(cx - 3.5 * s), num(cy - 2.5 * s), num(cx - 2.0 * s), num(cy - 0.5 * s)), &st);
            path(o, &d!("M {} {} Q {} {} {} {}", num(cx + 2.0 * s), num(cy - 0.5 * s), num(cx + 3.5 * s), num(cy - 2.5 * s), num(cx + 5.0 * s), num(cy - 0.5 * s)), &st);
        }),
        3 => g(o, |o| {
            circle(o, cx - 3.5 * s, cy - 1.2 * s, 1.7 * s, &[("fill", ink)]);
            circle(o, cx - 4.0 * s, cy - 1.7 * s, 0.6 * s, &[("fill", "white")]);
            let sw = num(1.1 * s);
            path(o, &d!("M {} {} Q {} {} {} {}", num(cx + 2.3 * s), num(cy - 0.9 * s), num(cx + 3.5 * s), num(cy - 2.4 * s), num(cx + 4.7 * s), num(cy - 0.9 * s)), &[("stroke", ink), ("stroke-width", &sw), ("fill", "none"), ("stroke-linecap", "round")]);
        }),
        4 => g(o, |o| {
            circle(o, cx - 3.5 * s, cy - 1.2 * s, 1.6 * s, &[("fill", ink)]);
            circle(o, cx + 3.5 * s, cy - 1.2 * s, 1.6 * s, &[("fill", ink)]);
            circle(o, cx - 4.2 * s, cy - 1.9 * s, 0.7 * s, &[("fill", "white")]);
            circle(o, cx + 2.8 * s, cy - 1.9 * s, 0.7 * s, &[("fill", "white")]);
            circle(o, cx - 3.5 * s, cy - 0.8 * s, 0.3 * s, &[("fill", "white"), ("fill-opacity", "0.7")]);
            circle(o, cx + 3.5 * s, cy - 0.8 * s, 0.3 * s, &[("fill", "white"), ("fill-opacity", "0.7")]);
        }),
        _ => g(o, |o| {
            let sw = num(1.1 * s);
            circle(o, cx - 3.5 * s, cy - 1.5 * s, 2.0 * s, &[("stroke", ink), ("stroke-width", &sw), ("fill", "white")]);
            circle(o, cx + 3.5 * s, cy - 1.5 * s, 2.0 * s, &[("stroke", ink), ("stroke-width", &sw), ("fill", "white")]);
            circle(o, cx - 3.5 * s, cy - 1.5 * s, 1.0 * s, &[("fill", ink)]);
            circle(o, cx + 3.5 * s, cy - 1.5 * s, 1.0 * s, &[("fill", ink)]);
        }),
    }
}

fn brow_part(o: &mut String, idx: usize, cx: f64, cy: f64, s: f64, ink: &str) {
    match idx {
        0 => {}
        1 => g(o, |o| {
            let sw = num(1.1 * s);
            let st = [("stroke", ink), ("stroke-width", sw.as_str()), ("stroke-linecap", "round")];
            line(o, cx - 5.0 * s, cy - 3.8 * s, cx - 1.5 * s, cy - 3.8 * s, &st);
            line(o, cx + 1.5 * s, cy - 3.8 * s, cx + 5.0 * s, cy - 3.8 * s, &st);
        }),
        2 => g(o, |o| {
            let sw = num(1.1 * s);
            let st = [("stroke", ink), ("stroke-width", sw.as_str()), ("fill", "none"), ("stroke-linecap", "round")];
            path(o, &d!("M {} {} Q {} {} {} {}", num(cx - 5.0 * s), num(cy - 3.5 * s), num(cx - 3.5 * s), num(cy - 5.0 * s), num(cx - 1.5 * s), num(cy - 3.5 * s)), &st);
            path(o, &d!("M {} {} Q {} {} {} {}", num(cx + 1.5 * s), num(cy - 3.5 * s), num(cx + 3.5 * s), num(cy - 5.0 * s), num(cx + 5.0 * s), num(cy - 3.5 * s)), &st);
        }),
        3 => g(o, |o| {
            let sw = num(1.3 * s);
            let st = [("stroke", ink), ("stroke-width", sw.as_str()), ("stroke-linecap", "round")];
            line(o, cx - 5.2 * s, cy - 4.5 * s, cx - 1.5 * s, cy - 3.2 * s, &st);
            line(o, cx + 1.5 * s, cy - 3.2 * s, cx + 5.2 * s, cy - 4.5 * s, &st);
        }),
        _ => g(o, |o| {
            let sw = num(1.1 * s);
            let st = [("stroke", ink), ("stroke-width", sw.as_str()), ("stroke-linecap", "round")];
            line(o, cx - 5.2 * s, cy - 3.2 * s, cx - 1.5 * s, cy - 4.5 * s, &st);
            line(o, cx + 1.5 * s, cy - 4.5 * s, cx + 5.2 * s, cy - 3.2 * s, &st);
        }),
    }
}

fn mouth_part(o: &mut String, idx: usize, cx: f64, cy: f64, s: f64, ink: &str) {
    match idx {
        0 => {
            let sw = num(1.1 * s);
            path(o, &d!("M {} {} Q {} {} {} {}", num(cx - 3.0 * s), num(cy + 2.5 * s), num(cx), num(cy + 5.5 * s), num(cx + 3.0 * s), num(cy + 2.5 * s)), &[("stroke", ink), ("stroke-width", &sw), ("fill", "none"), ("stroke-linecap", "round")]);
        }
        1 => g(o, |o| {
            let sw = num(1.0 * s);
            path(o, &d!("M {} {} Q {} {} {} {} Z", num(cx - 3.5 * s), num(cy + 2.0 * s), num(cx), num(cy + 6.0 * s), num(cx + 3.5 * s), num(cy + 2.0 * s)), &[("stroke", ink), ("stroke-width", &sw), ("fill", ink), ("stroke-linecap", "round")]);
            let sw2 = num(0.9 * s);
            line(o, cx - 2.0 * s, cy + 2.5 * s, cx + 2.0 * s, cy + 2.5 * s, &[("stroke", "white"), ("stroke-width", &sw2), ("stroke-linecap", "round")]);
        }),
        2 => ellipse(o, cx, cy + 3.5 * s, 1.5 * s, 1.8 * s, &[("fill", ink)]),
        3 => g(o, |o| {
            let sw = num(1.0 * s);
            path(o, &d!("M {} {} Q {} {} {} {} Q {} {} {} {}", num(cx - 3.0 * s), num(cy + 2.5 * s), num(cx - 2.0 * s), num(cy + 4.5 * s), num(cx), num(cy + 3.0 * s), num(cx + 2.0 * s), num(cy + 4.5 * s), num(cx + 3.0 * s), num(cy + 2.5 * s)), &[("stroke", ink), ("stroke-width", &sw), ("fill", "none"), ("stroke-linecap", "round"), ("stroke-linejoin", "round")]);
        }),
        4 => {
            let sw = num(1.1 * s);
            line(o, cx - 2.5 * s, cy + 3.5 * s, cx + 2.5 * s, cy + 3.5 * s, &[("stroke", ink), ("stroke-width", &sw), ("stroke-linecap", "round")]);
        }
        _ => g(o, |o| {
            let sw = num(1.0 * s);
            path(o, &d!("M {} {} Q {} {} {} {}", num(cx - 2.6 * s), num(cy + 1.8 * s), num(cx), num(cy + 4.2 * s), num(cx + 2.6 * s), num(cy + 1.8 * s)), &[("stroke", ink), ("stroke-width", &sw), ("fill", "none"), ("stroke-linecap", "round")]);
            let ind = "\n              ";
            let tongue = d!(
                "M {} {}{ind}L {} {}{ind}Q {} {} {} {}{ind}Q {} {} {} {}{ind}L {} {}{ind}Z",
                num(cx - 0.9 * s), num(cy + 2.6 * s),
                num(cx - 0.9 * s), num(cy + 4.0 * s),
                num(cx - 0.9 * s), num(cy + 5.6 * s), num(cx + 0.6 * s), num(cy + 5.6 * s),
                num(cx + 2.1 * s), num(cy + 5.6 * s), num(cx + 2.1 * s), num(cy + 4.0 * s),
                num(cx + 2.1 * s), num(cy + 3.1 * s)
            );
            let sw2 = num(0.55 * s);
            path(o, &tongue, &[("fill", "#E0766A"), ("stroke", ink), ("stroke-width", &sw2), ("stroke-linejoin", "round")]);
            let sw3 = num(0.45 * s);
            path(o, &d!("M {} {} L {} {}", num(cx + 0.6 * s), num(cy + 3.4 * s), num(cx + 0.6 * s), num(cy + 5.0 * s)), &[("stroke", ink), ("stroke-width", &sw3), ("fill", "none"), ("stroke-linecap", "round"), ("stroke-opacity", "0.65")]);
        }),
    }
}

fn cheek_part(o: &mut String, idx: usize, cx: f64, cy: f64, s: f64) {
    match idx {
        0 => {}
        1 => g(o, |o| {
            ellipse(o, cx - 5.0 * s, cy + 2.0 * s, 2.2 * s, 1.4 * s, &[("fill", BLUSH)]);
            ellipse(o, cx + 5.0 * s, cy + 2.0 * s, 2.2 * s, 1.4 * s, &[("fill", BLUSH)]);
        }),
        2 => g(o, |o| {
            for (dx, dy, r) in [(-5.5, 1.5, 0.5), (-4.5, 2.5, 0.45), (-6.0, 2.8, 0.4), (5.5, 1.5, 0.5), (4.5, 2.5, 0.45), (6.0, 2.8, 0.4)] {
                let x = if dx < 0.0 { cx - (-dx) * s } else { cx + dx * s };
                circle(o, x, cy + dy * s, r * s, &[("fill", BLUSH)]);
            }
        }),
        _ => g(o, |o| {
            ellipse(o, cx - 5.0 * s, cy + 2.0 * s, 3.0 * s, 2.0 * s, &[("fill", ROSY)]);
            ellipse(o, cx + 5.0 * s, cy + 2.0 * s, 3.0 * s, 2.0 * s, &[("fill", ROSY)]);
        }),
    }
}

fn accessory_part(o: &mut String, id: &str, cx: f64, cy: f64, s: f64, ink: &str) {
    match id {
        "glasses" => g(o, |o| {
            let sw = num(0.9 * s);
            circle(o, cx - 3.5 * s, cy - 1.0 * s, 2.2 * s, &[("stroke", "#2C1810"), ("stroke-width", &sw), ("fill", "none")]);
            circle(o, cx + 3.5 * s, cy - 1.0 * s, 2.2 * s, &[("stroke", "#2C1810"), ("stroke-width", &sw), ("fill", "none")]);
            let sw7 = num(0.7 * s);
            let st = [("stroke", "#2C1810"), ("stroke-width", sw7.as_str()), ("stroke-linecap", "round")];
            line(o, cx - 1.3 * s, cy - 1.0 * s, cx + 1.3 * s, cy - 1.0 * s, &st);
            line(o, cx - 5.7 * s, cy - 1.0 * s, cx - 6.8 * s, cy - 0.2 * s, &st);
            line(o, cx + 5.7 * s, cy - 1.0 * s, cx + 6.8 * s, cy - 0.2 * s, &st);
        }),
        "sunglasses" => g(o, |o| {
            circle(o, cx - 3.5 * s, cy - 1.0 * s, 2.2 * s, &[("fill", "rgba(44,24,16,0.82)")]);
            circle(o, cx + 3.5 * s, cy - 1.0 * s, 2.2 * s, &[("fill", "rgba(44,24,16,0.82)")]);
            let sw7 = num(0.7 * s);
            line(o, cx - 1.3 * s, cy - 1.0 * s, cx + 1.3 * s, cy - 1.0 * s, &[("stroke", "#2C1810"), ("stroke-width", &sw7), ("stroke-linecap", "round")]);
            circle(o, cx - 4.3 * s, cy - 1.8 * s, 0.55 * s, &[("fill", "rgba(255,255,255,0.35)")]);
            circle(o, cx + 2.7 * s, cy - 1.8 * s, 0.55 * s, &[("fill", "rgba(255,255,255,0.35)")]);
        }),
        "mustache" => g(o, |o| {
            let sw = num(1.0 * s);
            let st = [("stroke", ink), ("stroke-width", sw.as_str()), ("fill", "none"), ("stroke-linecap", "round")];
            path(o, &d!("M {} {} Q {} {} {} {} Q {} {} {} {}", num(cx), num(cy + 5.5 * s), num(cx - 1.5 * s), num(cy + 4.5 * s), num(cx - 3.5 * s), num(cy + 5.0 * s), num(cx - 5.0 * s), num(cy + 5.5 * s), num(cx - 4.5 * s), num(cy + 6.2 * s)), &st);
            path(o, &d!("M {} {} Q {} {} {} {} Q {} {} {} {}", num(cx), num(cy + 5.5 * s), num(cx + 1.5 * s), num(cy + 4.5 * s), num(cx + 3.5 * s), num(cy + 5.0 * s), num(cx + 5.0 * s), num(cy + 5.5 * s), num(cx + 4.5 * s), num(cy + 6.2 * s)), &st);
        }),
        "star" => {
            let star_cx = cx + 6.0 * s;
            let star_cy = cy - 3.0 * s;
            let r = 1.2 * s;
            let ri = r * 0.45;
            let pi = std::f64::consts::PI;
            let mut pts = Vec::with_capacity(10);
            for i in 0..5 {
                let ao = -pi / 2.0 + (i as f64 * 2.0 * pi) / 5.0;
                let ai = ao + pi / 5.0;
                pts.push(format!("{},{}", fixed(star_cx + ao.cos() * r, 2), fixed(star_cy + ao.sin() * r, 2)));
                pts.push(format!("{},{}", fixed(star_cx + ai.cos() * ri, 2), fixed(star_cy + ai.sin() * ri, 2)));
            }
            let sw = num(0.5 * s);
            el(o, "polygon", &[("points", &pts.join(" ")), ("fill", "#C9901A"), ("stroke", "#2C1810"), ("stroke-width", &sw), ("stroke-linejoin", "round")], "");
        }
        _ => {}
    }
}

// ── Faces ───────────────────────────────────────────────────────────────────

struct Mii {
    eyes: usize,
    brows: usize,
    mouth: usize,
    cheeks: usize,
    accessory: String,
    ink: String,
}

fn parse_mii(s: &str) -> Mii {
    let mut m = Mii { eyes: 0, brows: 0, mouth: 0, cheeks: 1, accessory: "none".into(), ink: INK.into() };
    let Some(data) = s.strip_prefix("mii:") else {
        return m;
    };
    let idx = |val: &str, count: f64, cur: usize| match parse_int(val) {
        Some(n) => clamp(n, 0.0, count - 1.0) as usize,
        None => cur,
    };
    for token in data.split('~') {
        let mut chars = token.chars();
        let Some(key) = chars.next() else {
            continue;
        };
        let val = chars.as_str();
        match key {
            'e' => m.eyes = idx(val, 6.0, m.eyes),
            'b' => m.brows = idx(val, 5.0, m.brows),
            'm' => m.mouth = idx(val, 6.0, m.mouth),
            'c' => m.cheeks = idx(val, 4.0, m.cheeks),
            'a' => m.accessory = if MII_ACCESSORIES.contains(&val) { val } else { "none" }.to_string(),
            'i' => {
                if is_hex(val, 6) {
                    m.ink = format!("#{val}");
                }
            }
            _ => {}
        }
    }
    m
}

struct Stroke {
    points: Vec<f64>,
    color: Option<String>,
    width: Option<u32>,
}

fn parse_drawing(face: &str) -> Vec<Stroke> {
    let Some(data) = face.strip_prefix("draw:") else {
        return vec![];
    };
    if data.is_empty() {
        return vec![];
    }
    let pts = |s: &str| -> Vec<f64> { s.split(',').map(number).filter(|v| !v.is_nan()).collect() };
    data.split('|')
        .map(|seg| {
            if seg.starts_with('c') || seg.starts_with('w') {
                let mut rest = seg;
                let mut color = None;
                let mut width = None;
                let b = rest.as_bytes();
                if b.len() >= 9 && b[0] == b'c' && b[1] == b'#' && b[2..8].iter().all(u8::is_ascii_hexdigit) && (b[8] == b'~' || b[8] == b';') {
                    color = Some(rest[1..8].to_string());
                    rest = &rest[9..];
                }
                let b = rest.as_bytes();
                if b.len() >= 3 && b[0] == b'w' && (b'1'..=b'9').contains(&b[1]) && (b[2] == b'~' || b[2] == b';') {
                    width = Some((b[1] - b'0') as u32);
                    rest = &rest[3..];
                }
                Stroke { points: pts(rest), color, width }
            } else {
                Stroke { points: pts(seg), color: None, width: None }
            }
        })
        .filter(|s| s.points.len() >= 4)
        .collect()
}

fn smooth_stroke_path(raw: &[(f64, f64)]) -> String {
    let pts: Vec<(f64, f64)> = raw.iter().enumerate().filter(|(i, p)| *i == 0 || p.0 != raw[i - 1].0 || p.1 != raw[i - 1].1).map(|(_, p)| *p).collect();
    match pts.len() {
        0 => String::new(),
        1 => format!("M {} {} l 0.01 0", p2(pts[0].0), p2(pts[0].1)),
        2 => format!("M {} {} L {} {}", p2(pts[0].0), p2(pts[0].1), p2(pts[1].0), p2(pts[1].1)),
        n => {
            let mut d = format!("M {} {}", p2(pts[0].0), p2(pts[0].1));
            for i in 1..n - 1 {
                let mx = (pts[i].0 + pts[i + 1].0) / 2.0;
                let my = (pts[i].1 + pts[i + 1].1) / 2.0;
                let _ = write!(d, " Q {} {} {} {}", p2(pts[i].0), p2(pts[i].1), p2(mx), p2(my));
            }
            let last = pts[n - 1];
            let _ = write!(d, " L {} {}", p2(last.0), p2(last.1));
            d
        }
    }
}

fn face_overlay(o: &mut String, face: &str, cx: f64, cy: f64, scale: f64) {
    if face.is_empty() || face == "none" {
        return;
    }
    if face.starts_with("draw:") {
        let strokes = parse_drawing(face);
        if strokes.is_empty() {
            return;
        }
        let zw = 14.0 * scale;
        let zh = 12.0 * scale;
        g(o, |o| {
            for st in &strokes {
                if st.points.len() < 4 {
                    continue;
                }
                let mut pts = Vec::new();
                let mut i = 0;
                while i + 1 < st.points.len() {
                    pts.push(((st.points[i] / 100.0) * zw - zw / 2.0 + cx, (st.points[i + 1] / 100.0) * zh - zh / 2.0 + cy));
                    i += 2;
                }
                let color = st.color.clone().unwrap_or_else(|| INK.to_string());
                let w = st.width.unwrap_or(1) as f64;
                let sw = num((0.8 + w * 0.45) * scale);
                path(o, &smooth_stroke_path(&pts), &[("stroke", &color), ("stroke-width", &sw), ("fill", "none"), ("stroke-linecap", "round"), ("stroke-linejoin", "round")]);
            }
        });
        return;
    }
    if face.starts_with("mii:") {
        let m = parse_mii(face);
        let s = scale;
        let ink = if m.ink.is_empty() { INK.to_string() } else { m.ink.clone() };
        g(o, |o| {
            cheek_part(o, m.cheeks, cx, cy, s);
            eye_part(o, m.eyes, cx, cy, s, &ink);
            brow_part(o, m.brows, cx, cy, s, &ink);
            mouth_part(o, m.mouth, cx, cy, s, &ink);
            accessory_part(o, &m.accessory, cx, cy, s, &ink);
        });
        return;
    }
    let ink = INK;
    let s = scale;
    match face {
        "happy" => g(o, |o| {
            circle(o, cx - 3.5 * s, cy - 1.0 * s, 1.1 * s, &[("fill", ink)]);
            circle(o, cx + 3.5 * s, cy - 1.0 * s, 1.1 * s, &[("fill", ink)]);
            let sw = num(1.1 * s);
            path(o, &d!("M {} {} Q {} {} {} {}", num(cx - 3.0 * s), num(cy + 2.5 * s), num(cx), num(cy + 5.5 * s), num(cx + 3.0 * s), num(cy + 2.5 * s)), &[("stroke", ink), ("stroke-width", &sw), ("fill", "none"), ("stroke-linecap", "round")]);
            ellipse(o, cx - 5.0 * s, cy + 2.0 * s, 2.2 * s, 1.4 * s, &[("fill", BLUSH)]);
            ellipse(o, cx + 5.0 * s, cy + 2.0 * s, 2.2 * s, 1.4 * s, &[("fill", BLUSH)]);
        }),
        "sleepy" => g(o, |o| {
            let sw = num(1.1 * s);
            let st = [("stroke", ink), ("stroke-width", sw.as_str()), ("fill", "none"), ("stroke-linecap", "round")];
            path(o, &d!("M {} {} Q {} {} {} {}", num(cx - 5.0 * s), num(cy - 0.5 * s), num(cx - 3.5 * s), num(cy - 2.5 * s), num(cx - 2.0 * s), num(cy - 0.5 * s)), &st);
            path(o, &d!("M {} {} Q {} {} {} {}", num(cx + 2.0 * s), num(cy - 0.5 * s), num(cx + 3.5 * s), num(cy - 2.5 * s), num(cx + 5.0 * s), num(cy - 0.5 * s)), &st);
            circle(o, cx + 5.8 * s, cy - 3.0 * s, 0.7 * s, &[("fill", ink), ("fill-opacity", "0.6")]);
            circle(o, cx + 7.2 * s, cy - 4.5 * s, 0.5 * s, &[("fill", ink), ("fill-opacity", "0.4")]);
            let sw1 = num(1.0 * s);
            path(o, &d!("M {} {} Q {} {} {} {}", num(cx - 2.5 * s), num(cy + 3.0 * s), num(cx), num(cy + 5.0 * s), num(cx + 2.5 * s), num(cy + 3.0 * s)), &[("stroke", ink), ("stroke-width", &sw1), ("fill", "none"), ("stroke-linecap", "round")]);
        }),
        "winky" => g(o, |o| {
            circle(o, cx - 3.5 * s, cy - 1.0 * s, 1.1 * s, &[("fill", ink)]);
            let sw = num(1.1 * s);
            let st = [("stroke", ink), ("stroke-width", sw.as_str()), ("fill", "none"), ("stroke-linecap", "round")];
            path(o, &d!("M {} {} Q {} {} {} {}", num(cx + 2.0 * s), num(cy - 1.0 * s), num(cx + 3.5 * s), num(cy - 3.0 * s), num(cx + 5.0 * s), num(cy - 1.0 * s)), &st);
            path(o, &d!("M {} {} Q {} {} {} {}", num(cx - 3.5 * s), num(cy + 2.0 * s), num(cx), num(cy + 6.0 * s), num(cx + 3.5 * s), num(cy + 2.0 * s)), &st);
            ellipse(o, cx + 5.5 * s, cy + 2.5 * s, 2.0 * s, 1.3 * s, &[("fill", BLUSH)]);
        }),
        "surprised" => g(o, |o| {
            circle(o, cx - 3.5 * s, cy - 1.5 * s, 1.7 * s, &[("fill", ink)]);
            circle(o, cx + 3.5 * s, cy - 1.5 * s, 1.7 * s, &[("fill", ink)]);
            circle(o, cx - 4.0 * s, cy - 2.0 * s, 0.6 * s, &[("fill", "white")]);
            circle(o, cx + 3.0 * s, cy - 2.0 * s, 0.6 * s, &[("fill", "white")]);
            ellipse(o, cx, cy + 3.5 * s, 2.0 * s, 2.5 * s, &[("fill", ink)]);
            let inner = lighten("#B85C2A", 0.6);
            ellipse(o, cx, cy + 3.5 * s, 1.2 * s, 1.7 * s, &[("fill", &inner)]);
        }),
        _ => {}
    }
}

/// Face centre and scale (getFacePosition).
fn face_position(shape: &Shape) -> (f64, f64, f64) {
    match shape {
        Shape::Thrown { params, .. } => {
            let top_y = 4.0 + (1.0 - params.h) * 14.0;
            let face_y = top_y + (60.0 - top_y) * 0.52;
            (32.0, face_y, 0.55 + params.b * 0.35)
        }
        Shape::Thrown2 { h, widths, .. } => {
            let lip_y = thrown2_lip_y(*h);
            let foot_y = THROWN2_FOOT_Y;
            let n = widths.len();
            const MIN_HW: f64 = 3.2;
            const MAX_HW: f64 = 26.0;
            let mut band_y = Vec::with_capacity(n);
            let mut band_hw = Vec::with_capacity(n);
            for (i, w) in widths.iter().enumerate() {
                let t = i as f64 / (1.max(n - 1)) as f64;
                band_y.push(foot_y - t * (foot_y - lip_y));
                band_hw.push(MIN_HW + w.max(0.0).min(1.0) * (MAX_HW - MIN_HW));
            }
            let half_width_at = |y: f64| -> f64 {
                if y >= band_y[0] {
                    return band_hw[0];
                }
                if y <= band_y[n - 1] {
                    return band_hw[n - 1];
                }
                for i in 0..n - 1 {
                    let (ybot, ytop) = (band_y[i], band_y[i + 1]);
                    if y <= ybot && y >= ytop {
                        let f = (ybot - y) / (ybot - ytop);
                        return band_hw[i] + f * (band_hw[i + 1] - band_hw[i]);
                    }
                }
                band_hw[n - 1]
            };
            let lo = (n as f64 * 0.25).floor() as usize;
            let hi = (n as f64 * 0.75).ceil() as usize;
            let mut max_w = -1.0;
            let mut max_idx = (n as f64 * 0.5).floor() as usize;
            let mut i = lo;
            while i <= hi.min(n - 1) {
                if widths[i] > max_w {
                    max_w = widths[i];
                    max_idx = i;
                }
                i += 1;
            }
            let face_y = band_y[max_idx];
            let natural = (0.4 + widths[max_idx] * 0.28).min(0.66);
            let span_top = face_y - 6.0 * natural;
            let span_bot = face_y + 6.0 * natural;
            let mut min_hw = f64::INFINITY;
            for k in 0..=8 {
                let y = span_top + (span_bot - span_top) * (k as f64 / 8.0);
                min_hw = min_hw.min(half_width_at(y));
            }
            let fit = (min_hw * 0.58) / 7.2;
            (32.0, face_y, 0.3f64.max(natural.min(fit)))
        }
        Shape::Preset(_) => (32.0, 36.0, 0.9),
    }
}

// ── VaseAvatar ──────────────────────────────────────────────────────────────

/// Render one avatar. `uid` must be unique within the page (it names the
/// clip path, pattern and gradients).
pub fn vase_svg(shape: &str, glaze: &str, pattern: &str, size: u32, class: Option<&str>, uid: &str) -> String {
    let parsed = parse_shape(shape);
    let vase_path = match &parsed {
        Shape::Thrown { params, .. } => build_thrown_path(params),
        Shape::Thrown2 { h, widths, edge, .. } => build_thrown2_path(*h, widths, *edge),
        Shape::Preset(id) => shape_path(id).to_string(),
    };
    let fill = glaze_fill(glaze);
    let face: &str = match &parsed {
        Shape::Thrown { face, .. } | Shape::Thrown2 { face, .. } => face,
        _ => "none",
    };
    let clip_id = format!("clip-{uid}");
    let pat_id = format!("pat-{uid}");
    let glaze_id = format!("glaze-{uid}");
    let spec_id = format!("spec-{uid}");
    let rim_id = format!("rim-{uid}");

    let l = lightness(fill);
    let is_dark = l < 0.35;
    let is_very_light = l > 0.7;
    let rim_light = lighten(fill, if is_dark { 0.45 } else { 0.32 });
    let pool_dark = darken(fill, if is_dark { 0.18 } else { 0.30 });
    let spec_high = lighten(fill, if is_very_light { 0.55 } else if is_dark { 0.70 } else { 0.65 });
    let pattern_fill = darken(fill, 0.28);
    let pattern_fill_light = lighten(fill, 0.35);

    let mut o = String::with_capacity(4096);
    let size_s = size.to_string();
    let mut svg_attrs: Vec<(&str, &str)> = vec![("width", &size_s), ("height", &size_s), ("viewBox", "0 0 64 64"), ("fill", "none"), ("xmlns", "http://www.w3.org/2000/svg")];
    if let Some(c) = class {
        svg_attrs.push(("class", c));
    }
    svg_attrs.push(("aria-hidden", "true"));
    o.push_str("<svg");
    for (k, v) in &svg_attrs {
        let _ = write!(o, " {k}=\"{}\"", esc_attr(v));
    }
    o.push('>');

    // <defs>
    o.push_str("<defs>");
    {
        let mut clip = String::new();
        path(&mut clip, &vase_path, &[]);
        el(&mut o, "clipPath", &[("id", &clip_id)], &clip);
    }
    match pattern {
        "stripes" => {
            let mut c = String::new();
            line_raw(&mut c, &pattern_fill);
            el(&mut o, "pattern", &[("id", &pat_id), ("width", "8"), ("height", "8"), ("patternUnits", "userSpaceOnUse"), ("patternTransform", "rotate(35)")], &c);
        }
        "dots" => {
            let mut c = String::new();
            el(&mut c, "circle", &[("cx", "5"), ("cy", "5"), ("r", "1.8"), ("fill", &pattern_fill), ("fill-opacity", "0.55")], "");
            el(&mut o, "pattern", &[("id", &pat_id), ("width", "10"), ("height", "10"), ("patternUnits", "userSpaceOnUse")], &c);
        }
        "squiggle" => {
            let mut c = String::new();
            path(&mut c, "M 0 6 C 2 3 4 3 7 6 C 10 9 12 9 14 6", &[("stroke", &pattern_fill), ("stroke-width", "1.4"), ("stroke-opacity", "0.55"), ("fill", "none"), ("stroke-linecap", "round")]);
            el(&mut o, "pattern", &[("id", &pat_id), ("width", "14"), ("height", "12"), ("patternUnits", "userSpaceOnUse")], &c);
        }
        "flowers" => {
            let mut petals = String::new();
            for deg in [0, 60, 120, 180, 240, 300] {
                let tr = format!("rotate({deg})");
                el(&mut petals, "ellipse", &[("cx", "0"), ("cy", "-3"), ("rx", "1.2"), ("ry", "2.4"), ("fill", &pattern_fill), ("fill-opacity", "0.5"), ("transform", &tr)], "");
            }
            el(&mut petals, "circle", &[("cx", "0"), ("cy", "0"), ("r", "1.2"), ("fill", &pattern_fill_light), ("fill-opacity", "0.8")], "");
            let mut gg = String::new();
            el(&mut gg, "g", &[("transform", "translate(7,7)")], &petals);
            el(&mut o, "pattern", &[("id", &pat_id), ("width", "14"), ("height", "14"), ("patternUnits", "userSpaceOnUse")], &gg);
        }
        _ => {}
    }
    {
        let mut stops = String::new();
        let lt10 = lighten(fill, 0.10);
        let dk = darken(fill, if is_dark { 0.12 } else { 0.20 });
        for (off, col) in [("0%", rim_light.as_str()), ("25%", lt10.as_str()), ("55%", fill), ("80%", dk.as_str()), ("100%", pool_dark.as_str())] {
            el(&mut stops, "stop", &[("offset", off), ("stop-color", col), ("stop-opacity", "1")], "");
        }
        el(&mut o, "linearGradient", &[("id", &glaze_id), ("x1", "0"), ("y1", "0"), ("x2", "0"), ("y2", "1"), ("gradientUnits", "objectBoundingBox")], &stops);
    }
    {
        let mut stops = String::new();
        for (off, op) in [("0%", "0.75"), ("45%", "0.20"), ("100%", "0")] {
            el(&mut stops, "stop", &[("offset", off), ("stop-color", &spec_high), ("stop-opacity", op)], "");
        }
        el(&mut o, "radialGradient", &[("id", &spec_id), ("cx", "36%"), ("cy", "22%"), ("r", "38%"), ("fx", "32%"), ("fy", "17%"), ("gradientUnits", "objectBoundingBox")], &stops);
    }
    {
        let mut stops = String::new();
        for (off, op) in [("0%", "0.13"), ("7%", "0.05"), ("15%", "0")] {
            el(&mut stops, "stop", &[("offset", off), ("stop-color", INK), ("stop-opacity", op)], "");
        }
        el(&mut o, "linearGradient", &[("id", &rim_id), ("x1", "0"), ("y1", "0"), ("x2", "0"), ("y2", "1"), ("gradientUnits", "objectBoundingBox")], &stops);
    }
    o.push_str("</defs>");

    let round = [("stroke-linecap", "round"), ("stroke-linejoin", "round")];
    path(&mut o, &vase_path, &[("fill", fill), round[0], round[1]]);
    for id in [&glaze_id, &spec_id, &rim_id] {
        let u = format!("url(#{id})");
        path(&mut o, &vase_path, &[("fill", &u), round[0], round[1]]);
    }
    if pattern != "plain" {
        let u = format!("url(#{pat_id})");
        let cu = format!("url(#{clip_id})");
        el(&mut o, "rect", &[("x", "0"), ("y", "0"), ("width", "64"), ("height", "64"), ("fill", &u), ("clip-path", &cu)], "");
    }
    if face != "none" {
        let (fcx, fcy, fscale) = face_position(&parsed);
        let t = match &parsed {
            Shape::Thrown2 { face_t, .. } => *face_t,
            _ => DEFAULT_FACE_T,
        };
        let face_cx = fcx + t.x;
        let face_cy = fcy + t.y;
        let face_size_scale = (size as f64 / 64.0) * fscale * t.s;
        let mut inner = String::new();
        face_overlay(&mut inner, face, face_cx, face_cy, face_size_scale);
        if t.a.abs() > 0.001 {
            let tr = format!(
                "translate({} {}) scale({} {}) translate({} {})",
                num(face_cx),
                num(face_cy),
                num(1.0 + t.a),
                num(1.0 - t.a),
                num(-face_cx),
                num(-face_cy)
            );
            el(&mut o, "g", &[("transform", &tr)], &inner);
        } else {
            el(&mut o, "g", &[], &inner);
        }
    }
    let sw = if size < 40 { "1.8" } else { "2.2" };
    path(&mut o, &vase_path, &[("fill", "none"), ("stroke", INK), ("stroke-width", sw), round[0], round[1]]);
    let sw2 = if size < 40 { "1" } else { "1.2" };
    let cu = format!("url(#{clip_id})");
    path(
        &mut o,
        &vase_path,
        &[("fill", "none"), ("stroke", &spec_high), ("stroke-width", sw2), round[0], round[1], ("stroke-dasharray", "4 28"), ("stroke-dashoffset", "6"), ("opacity", "0.55"), ("clip-path", &cu)],
    );
    o.push_str("</svg>");
    o
}

fn line_raw(o: &mut String, stroke: &str) {
    el(o, "line", &[("x1", "0"), ("y1", "0"), ("x2", "0"), ("y2", "8"), ("stroke", stroke), ("stroke-width", "3"), ("stroke-opacity", "0.5")], "");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// React writes useId-based ids; ours are counters. Compare with both
    /// normalised to the order they first appear.
    fn normalise_ids(s: &str) -> String {
        let mut out = s.to_string();
        let mut seen: Vec<String> = Vec::new();
        for prefix in ["clip-", "pat-", "glaze-", "spec-", "rim-"] {
            let mut search = 0;
            while let Some(pos) = out[search..].find(&format!("id=\"{prefix}")) {
                let start = search + pos + 4 + prefix.len();
                let end = start + out[start..].find('"').unwrap();
                let id = out[start..end].to_string();
                if !seen.contains(&id) {
                    seen.push(id);
                }
                search = end;
            }
        }
        for (i, id) in seen.iter().enumerate() {
            if !id.is_empty() {
                out = out.replace(&format!("-{id}\""), &format!("-ID{i}\"")).replace(&format!("-{id})"), &format!("-ID{i})"));
            }
        }
        out
    }

    #[test]
    fn avatars_match_react_markup() {
        let raw = include_str!("../../tests/fixtures/avatars.json");
        let cases: Vec<serde_json::Value> = serde_json::from_str(raw).unwrap();
        assert!(cases.len() > 100);
        let mut failures = 0;
        for c in &cases {
            let s = |k: &str| c[k].as_str().unwrap_or("").to_string();
            let size = c["size"].as_u64().unwrap() as u32;
            let class = c["class"].as_str();
            let ours = vase_svg(&s("shape"), &s("glaze"), &s("pattern"), size, class, "X");
            let a = normalise_ids(&ours);
            let b = normalise_ids(&s("html"));
            if a != b {
                failures += 1;
                if failures <= 3 {
                    let at = a.bytes().zip(b.bytes()).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
                    eprintln!("MISMATCH shape={} glaze={} pattern={} size={size}\n ours: …{}\nreact: …{}", s("shape"), s("glaze"), s("pattern"), &a[at.saturating_sub(80)..(at + 120).min(a.len())], &b[at.saturating_sub(80)..(at + 120).min(b.len())]);
                }
            }
        }
        assert_eq!(failures, 0, "{failures} of {} avatars differ", cases.len());
    }

    #[test]
    fn login_sanitizers_match_ts() {
        let raw = include_str!("../../tests/fixtures/avatar-sanitize.json");
        let cases: Vec<serde_json::Value> = serde_json::from_str(raw).unwrap();
        for c in &cases {
            let (kind, input, want) = (c["kind"].as_str().unwrap(), c["in"].as_str().unwrap(), c["out"].as_str().unwrap());
            let got = match kind {
                "shape" => valid_shape(input),
                "glaze" => valid_glaze(input),
                _ => valid_pattern(input),
            };
            assert_eq!(got, want, "{kind} {input:?}");
        }
    }

    #[test]
    fn hostile_avatar_fields_stay_inside_attributes() {
        let evil = "\"><script>alert(1)</script><x a=\"";
        let shapes = [evil.to_string(), format!("thrown2:h=0.5;w=0.4,0.5;face=mii:e1;k={evil}"), format!("thrown2:h=0.5;w=0.4,0.5;face=draw:{evil}"), format!("preset:{evil}")];
        for shape in &shapes {
            for (glaze, pattern) in [(evil, "plain"), ("terracotta", evil), (evil, evil)] {
                let svg = vase_svg(shape, glaze, pattern, 40, Some(evil), "v1");
                assert!(!svg.contains("<script") && !svg.contains("<x "), "escaped: {svg}");
            }
        }
    }
}
