//! RFC 5545 feed builder, ported from src/lib/ics.ts (byte-identical output).

use hmac::{Hmac, Mac};
use sha2::Sha256;

pub struct MeetupIcs<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub location: &'a str,
    pub date: &'a str,
    pub time: &'a str,
    pub note: Option<&'a str>,
    pub created_at: i64,
}

fn escape_text(s: &str) -> String {
    let s = s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,");
    s.replace("\r\n", "\\n").replace(['\r', '\n'], "\\n")
}

/// Fold at 75 octets (74 after the first line), never splitting a UTF-8 char.
fn fold_line(line: &str) -> String {
    let bytes = line.as_bytes();
    if bytes.len() <= 75 {
        return line.to_string();
    }
    let mut chunks: Vec<&str> = Vec::new();
    let mut pos = 0;
    let mut first = true;
    while pos < bytes.len() {
        let limit = if first { 75 } else { 74 };
        let mut end = pos + limit;
        if end >= bytes.len() {
            chunks.push(&line[pos..]);
            break;
        }
        while end > pos && !line.is_char_boundary(end) {
            end -= 1;
        }
        chunks.push(&line[pos..end]);
        pos = end;
        first = false;
    }
    chunks.join("\r\n ")
}

fn ics_line(name: &str, value: &str) -> String {
    fold_line(&format!("{name}:{value}"))
}

fn parse_dt(date: &str, time: &str) -> (i64, u32, u32, u32, u32) {
    let mut d = date.split('-').map(|x| x.parse::<i64>().unwrap_or(0));
    let mut t = time.split(':').map(|x| x.parse::<u32>().unwrap_or(0));
    (
        d.next().unwrap_or(1970),
        d.next().unwrap_or(1) as u32,
        d.next().unwrap_or(1) as u32,
        t.next().unwrap_or(0),
        t.next().unwrap_or(0),
    )
}

fn local_stamp(y: i64, mo: u32, d: u32, h: u32, m: u32) -> String {
    format!("{y:04}{mo:02}{d:02}T{h:02}{m:02}00")
}

pub fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        _ => 28,
    }
}

/// (year, month, day) for a unix-epoch day count.
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn utc_stamp(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (y, mo, d) = civil_from_days(secs.div_euclid(86_400));
    let sod = secs.rem_euclid(86_400);
    format!("{y:04}{mo:02}{d:02}T{:02}{:02}{:02}Z", sod / 3600, (sod / 60) % 60, sod % 60)
}

/// "YYYY-MM-DD" in UTC for an epoch-ms instant.
pub fn utc_date(ms: i64) -> String {
    let (y, m, d) = civil_from_days(ms.div_euclid(86_400_000));
    format!("{y:04}-{m:02}-{d:02}")
}

const VTIMEZONE_NY: &str = "BEGIN:VTIMEZONE\r\nTZID:America/New_York\r\nBEGIN:DAYLIGHT\r\nTZOFFSETFROM:-0500\r\nTZOFFSETTO:-0400\r\nTZNAME:EDT\r\nDTSTART:19700308T020000\r\nRRULE:FREQ=YEARLY;BYDAY=2SU;BYMONTH=3\r\nEND:DAYLIGHT\r\nBEGIN:STANDARD\r\nTZOFFSETFROM:-0400\r\nTZOFFSETTO:-0500\r\nTZNAME:EST\r\nDTSTART:19701101T020000\r\nRRULE:FREQ=YEARLY;BYDAY=1SU;BYMONTH=11\r\nEND:STANDARD\r\nEND:VTIMEZONE";

fn vevent(m: &MeetupIcs) -> String {
    let (y, mo, d, h, mi) = parse_dt(m.date, m.time);
    // end = start + 2h, rolling the date past midnight
    let (mut ey, mut emo, mut ed, mut eh) = (y, mo, d, h + 2);
    if eh >= 24 {
        eh -= 24;
        ed += 1;
        if ed > days_in_month(ey, emo) {
            ed = 1;
            emo += 1;
            if emo > 12 {
                emo = 1;
                ey += 1;
            }
        }
    }
    let mut lines = vec![
        "BEGIN:VEVENT".to_string(),
        ics_line("UID", &format!("{}@claydate", m.id)),
        ics_line("DTSTAMP", &utc_stamp(m.created_at)),
        ics_line("DTSTART;TZID=America/New_York", &local_stamp(y, mo, d, h, mi)),
        ics_line("DTEND;TZID=America/New_York", &local_stamp(ey, emo, ed, eh, mi)),
        ics_line("SUMMARY", &escape_text(m.title)),
        ics_line("LOCATION", &escape_text(m.location)),
    ];
    if let Some(note) = m.note.filter(|n| !n.is_empty()) {
        lines.push(ics_line("DESCRIPTION", &escape_text(note)));
    }
    lines.push("END:VEVENT".into());
    lines.join("\r\n")
}

pub fn build_feed(meetups: &[MeetupIcs]) -> String {
    let mut parts = vec![
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//claydate//ClayDate//EN\r\nMETHOD:PUBLISH\r\nX-WR-CALNAME:ClayDate\r\nX-WR-TIMEZONE:America/New_York\r\nCALSCALE:GREGORIAN".to_string(),
        VTIMEZONE_NY.to_string(),
    ];
    parts.extend(meetups.iter().map(vevent));
    parts.push("END:VCALENDAR".into());
    parts.join("\r\n") + "\r\n"
}

/// First 20 hex chars of HMAC-SHA256(SESSION_SECRET, "claydate-ics-feed").
pub fn feed_token(secret: &str) -> String {
    let mut h = <Hmac<Sha256> as Mac>::new_from_slice(secret.as_bytes()).expect("any key length");
    h.update(b"claydate-ics-feed");
    hex::encode(h.finalize().into_bytes())[..20].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_and_escapes_like_the_ts_version() {
        let note = "line one\nline two, with; stuff — ".repeat(4);
        let m = MeetupIcs { id: "abc", title: "Wheel, night", location: "Slo Slo Studio", date: "2026-12-31", time: "23:30", note: Some(&note), created_at: 1_764_547_200_123 };
        let feed = build_feed(&[m]);
        assert!(feed.contains("DTSTART;TZID=America/New_York:20261231T233000\r\n"));
        assert!(feed.contains("DTEND;TZID=America/New_York:20270101T013000\r\n"));
        assert!(feed.contains("SUMMARY:Wheel\\, night\r\n"));
        assert!(feed.contains("DTSTAMP:20251201T000000Z\r\n"));
        for line in feed.split("\r\n") {
            assert!(line.len() <= 75, "{line}");
        }
        assert!(feed.ends_with("END:VCALENDAR\r\n"));
        assert_eq!(feed, include_str!("../tests/fixtures/feed.ics"), "differs from src/lib/ics.ts output");
    }

    #[test]
    fn utc_date_math() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(1_709_164_800_000), "2024-02-29");
    }
}
