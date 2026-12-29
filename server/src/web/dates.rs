//! Calendar helpers (port of `src/lib/dates.ts`) plus America/New_York time.
//!
//! The container has no tz database, so New York's offset comes from the US
//! DST rule in force since 2007: EDT from the second Sunday in March, 02:00
//! local, to the first Sunday in November, 02:00 local.

use crate::ics::{civil_from_days, days_in_month};

pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
pub const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// Days since 1970-01-01 for a proleptic Gregorian date.
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// 0 = Sunday.
pub fn weekday(y: i64, m: u32, d: u32) -> usize {
    (days_from_civil(y, m, d) + 4).rem_euclid(7) as usize
}

/// Day of month of the n-th (1-based) Sunday.
fn nth_sunday(y: i64, m: u32, n: u32) -> u32 {
    let first = weekday(y, m, 1) as u32;
    1 + (7 - first) % 7 + (n - 1) * 7
}

/// New York's UTC offset in hours (4 or 5) at a UTC instant.
pub fn ny_offset_hours(utc_ms: i64) -> i64 {
    let (y, _, _) = civil_from_days(utc_ms.div_euclid(86_400_000));
    let start = (days_from_civil(y, 3, nth_sunday(y, 3, 2)) * 86_400 + 7 * 3600) * 1000;
    let end = (days_from_civil(y, 11, nth_sunday(y, 11, 1)) * 86_400 + 6 * 3600) * 1000;
    if utc_ms >= start && utc_ms < end {
        4
    } else {
        5
    }
}

/// Wall-clock parts in New York for a UTC instant: (y, m, d, hour, minute).
pub fn ny_parts(utc_ms: i64) -> (i64, u32, u32, u32, u32) {
    let local = utc_ms - ny_offset_hours(utc_ms) * 3_600_000;
    let (y, m, d) = civil_from_days(local.div_euclid(86_400_000));
    let sod = local.rem_euclid(86_400_000) / 1000;
    (y, m, d, (sod / 3600) as u32, ((sod / 60) % 60) as u32)
}

pub fn iso(y: i64, m: u32, d: u32) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn parse_iso(s: &str) -> Option<(i64, u32, u32)> {
    let mut it = s.split('-');
    let y = it.next()?.parse().ok()?;
    let m = it.next()?.parse().ok()?;
    let d = it.next()?.parse().ok()?;
    Some((y, m, d))
}

/// Today in New York, "YYYY-MM-DD".
pub fn today_iso(now_ms: i64) -> String {
    let (y, m, d, _, _) = ny_parts(now_ms);
    iso(y, m, d)
}

pub fn current_month_param(now_ms: i64) -> String {
    today_iso(now_ms)[..7].to_string()
}

pub fn is_valid_month_param(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && matches!(&s[5..], "01" | "02" | "03" | "04" | "05" | "06" | "07" | "08" | "09" | "10" | "11" | "12")
        && (1000..=9998).contains(&s[..4].parse::<i64>().unwrap_or(0))
}

/// Shift a date by whole days.
pub fn add_days(y: i64, m: u32, d: u32, n: i64) -> (i64, u32, u32) {
    civil_from_days(days_from_civil(y, m, d) + n)
}

pub fn month_grid(year: i64, month: u32) -> Vec<Vec<Option<String>>> {
    let first_dow = weekday(year, month, 1) as i64;
    let last = days_in_month(year, month) as i64;
    let total = ((first_dow + last) as f64 / 7.0).ceil() as i64 * 7;
    let flat: Vec<Option<String>> = (0..total)
        .map(|i| {
            let day = i - first_dow + 1;
            (1..=last).contains(&day).then(|| iso(year, month, day as u32))
        })
        .collect();
    flat.chunks(7).map(|c| c.to_vec()).collect()
}

/// "June 2026"
/// (year, month) of a "YYYY-MM" param; anything odd reads as January 1970.
fn month_parts(param: &str) -> (i64, i64) {
    let y = param.get(..4).and_then(|v| v.parse().ok()).unwrap_or(1970);
    let m = param.get(5..7).and_then(|v| v.parse().ok()).filter(|m| (1..=12).contains(m)).unwrap_or(1);
    (y, m)
}

pub fn format_month_name(param: &str) -> String {
    let (y, m) = month_parts(param);
    format!("{} {y}", MONTHS[m as usize - 1])
}

pub fn prev_month_param(param: &str) -> String {
    let (mut y, mut m) = month_parts(param);
    m -= 1;
    if m < 1 {
        m = 12;
        y -= 1;
    }
    format!("{y:04}-{m:02}")
}

pub fn next_month_param(param: &str) -> String {
    let (mut y, mut m) = month_parts(param);
    m += 1;
    if m > 12 {
        m = 1;
        y += 1;
    }
    format!("{y:04}-{m:02}")
}

fn short(s: &str) -> &str {
    &s[..3]
}

/// "Sat, Jun 20"
pub fn format_friendly_date(iso_s: &str) -> String {
    let Some((y, m, d)) = parse_iso(iso_s) else { return iso_s.to_string() };
    format!("{}, {} {d}", short(WEEKDAYS[weekday(y, m, d)]), short(MONTHS[m as usize - 1]))
}

/// "Saturday, June 20"
pub fn format_long_date(iso_s: &str) -> String {
    let Some((y, m, d)) = parse_iso(iso_s) else { return iso_s.to_string() };
    format!("{}, {} {d}", WEEKDAYS[weekday(y, m, d)], MONTHS[m as usize - 1])
}

/// "Jun 12" in New York time for an epoch-ms instant.
pub fn format_short_epoch(ms: i64) -> String {
    let (_, m, d, _, _) = ny_parts(ms);
    format!("{} {d}", short(MONTHS[m as usize - 1]))
}

/// `toLocaleString("en-US", {month:"short", day:"numeric", hour:"numeric",
/// minute:"2-digit", timeZone:"America/New_York"})` → "Dec 28, 3:46 PM".
pub fn format_log_time(ms: i64) -> String {
    let (_, m, d, h, mi) = ny_parts(ms);
    let (h12, ap) = match h {
        0 => (12, "AM"),
        1..=11 => (h, "AM"),
        12 => (12, "PM"),
        _ => (h - 12, "PM"),
    };
    format!("{} {d}, {h12}:{mi:02} {ap}", short(MONTHS[m as usize - 1]))
}

/// "Sun, Dec 20" (formatDeadline): shape-checked only, day overflow rolls
/// forward like `Date.UTC`.
pub fn format_deadline(s: &str) -> String {
    let b = s.as_bytes();
    let shaped = b.len() == 10 && b[4] == b'-' && b[7] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
    let Some((y, m, d)) = parse_iso(s).filter(|(_, m, d)| shaped && (1..=12).contains(m) && *d >= 1) else {
        return s.to_string();
    };
    let (yy, mm, dd) = civil_from_days(days_from_civil(y, m, 1) + d as i64 - 1);
    format_friendly_date(&iso(yy, mm, dd))
}

/// "6:00 pm"
pub fn format_time_12h(time: &str) -> String {
    let (hs, ms) = time.split_once(':').unwrap_or((time, "00"));
    let h = crate::jsfmt::parse_int(hs).unwrap_or(f64::NAN);
    let suffix = if h >= 12.0 { "pm" } else { "am" };
    let h = if h == 0.0 { 12.0 } else if h > 12.0 { h - 12.0 } else { h };
    format!("{}:{ms} {suffix}", crate::jsfmt::num(h))
}

// ── Weeks ───────────────────────────────────────────────────────────────────

pub fn current_week_param(now_ms: i64) -> String {
    let (y, m, d, _, _) = ny_parts(now_ms);
    let (sy, sm, sd) = add_days(y, m, d, -(weekday(y, m, d) as i64));
    iso(sy, sm, sd)
}

pub fn is_valid_week_param(s: &str) -> bool {
    crate::util::is_valid_date(s)
        && match parse_iso(s) {
            Some((y, m, d)) => (1000..=9998).contains(&y) && weekday(y, m, d) == 0,
            None => false,
        }
}

pub fn week_days(param: &str) -> Vec<String> {
    let (y, m, d) = parse_iso(param).unwrap_or((1970, 1, 4));
    (0..7).map(|i| {
        let (a, b, c) = add_days(y, m, d, i);
        iso(a, b, c)
    })
    .collect()
}

pub fn shift_week(param: &str, weeks: i64) -> String {
    let (y, m, d) = parse_iso(param).unwrap_or((1970, 1, 4));
    let (a, b, c) = add_days(y, m, d, 7 * weeks);
    iso(a, b, c)
}

/// "Jun 14 – 20" or "Jun 28 – Jul 4"
pub fn week_range_label(param: &str) -> String {
    let days = week_days(param);
    let (sy, sm, sd) = parse_iso(&days[0]).unwrap();
    let (ey, em, ed) = parse_iso(&days[6]).unwrap();
    let sun = format!("{} {sd}", short(MONTHS[sm as usize - 1]));
    let sat = if sm != em || sy != ey { format!("{} {ed}", short(MONTHS[em as usize - 1])) } else { ed.to_string() };
    format!("{sun} – {sat}")
}

/// (date ISO, minutes since midnight) in New York.
pub fn now_in_ny(now_ms: i64) -> (String, u32) {
    let (y, m, d, h, mi) = ny_parts(now_ms);
    (iso(y, m, d), h * 60 + mi)
}

/// UTC instant for a New York wall-clock time (nyWallToUtc): EST is tried
/// first, then EDT; times that never happen fall back to EST.
pub fn ny_wall_to_utc(y: i64, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
    for off in [5i64, 4] {
        let utc = (days_from_civil(y, mo, d) * 86_400 + (h as i64 + off) * 3600 + mi as i64 * 60) * 1000;
        if ny_parts(utc) == (y, mo, d, h, mi) {
            return utc;
        }
    }
    (days_from_civil(y, mo, d) * 86_400 + (h as i64 + 5) * 3600 + mi as i64 * 60) * 1000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_york_offsets() {
        // 2026-03-08 06:59Z is still EST; 07:00Z is EDT
        let at = |y: i64, m: u32, d: u32, h: i64| (days_from_civil(y, m, d) * 86_400 + h * 3600) * 1000;
        assert_eq!(ny_offset_hours(at(2026, 3, 8, 6) + 59 * 60_000), 5);
        assert_eq!(ny_offset_hours(at(2026, 3, 8, 7)), 4);
        assert_eq!(ny_offset_hours(at(2026, 11, 1, 5) + 59 * 60_000), 4);
        assert_eq!(ny_offset_hours(at(2026, 11, 1, 6)), 5);
        assert_eq!(today_iso(at(2026, 12, 30, 3)), "2026-12-29");
        assert_eq!(weekday(2026, 12, 27), 0);
        assert_eq!(current_week_param(at(2026, 12, 29, 15)), "2026-12-27");
    }

    #[test]
    fn labels() {
        assert_eq!(format_month_name("2026-06"), "June 2026");
        assert_eq!(prev_month_param("2026-01"), "2025-12");
        assert_eq!(next_month_param("2026-12"), "2027-01");
        assert_eq!(format_friendly_date("2026-06-20"), "Sat, Jun 20");
        assert_eq!(format_long_date("2026-12-29"), "Tuesday, December 29");
        assert_eq!(format_time_12h("00:05"), "12:05 am");
        assert_eq!(format_time_12h("18:00"), "6:00 pm");
        assert_eq!(format_time_12h("12:30"), "12:30 pm");
        assert_eq!(week_range_label("2026-12-27"), "Dec 27 – Jan 2");
        assert_eq!(week_range_label("2026-06-14"), "Jun 14 – 20");
        assert_eq!(format_deadline("2026-12-20"), "Sun, Dec 20");
        assert_eq!(format_deadline("2026-02-30"), "Mon, Mar 2");
        assert!(is_valid_week_param("2026-12-27"));
        assert!(!is_valid_week_param("2026-12-28"));
        let g = month_grid(2026, 12);
        assert_eq!(g.len(), 5);
        assert_eq!(g[0][2].as_deref(), Some("2026-12-01"));
        // 18:00 EST on Dec 29 is 23:00Z
        assert_eq!(ny_wall_to_utc(2026, 12, 29, 18, 0), (days_from_civil(2026, 12, 29) * 86_400 + 23 * 3600) * 1000);
    }
}
