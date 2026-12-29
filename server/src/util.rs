use rand::RngCore;

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

const ALPHABET: &[u8; 64] = b"useandom-26T198340PX75pxJACKVERYMINDBUSHWOLF_GQZbfghjklqvwyzrict";

/// 21-char URL-safe id, same alphabet and length as the `nanoid` npm package.
pub fn nanoid() -> String {
    let mut bytes = [0u8; 21];
    rand::thread_rng().fill_bytes(&mut bytes);
    // 256 is a multiple of 64, so masking keeps the distribution uniform
    bytes.iter().map(|b| ALPHABET[(b & 63) as usize] as char).collect()
}

/// Real calendar date in "YYYY-MM-DD" form.
pub fn is_valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let (Ok(y), Ok(m), Ok(d)) = (s[0..4].parse::<i64>(), s[5..7].parse::<u32>(), s[8..10].parse::<u32>()) else {
        return false;
    };
    if !s[0..4].bytes().chain(s[5..7].bytes()).chain(s[8..10].bytes()).all(|c| c.is_ascii_digit()) {
        return false;
    }
    (1..=12).contains(&m) && d >= 1 && d <= crate::ics::days_in_month(y, m)
}

/// 24-hour "HH:MM".
pub fn is_valid_time(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 5
        && b[2] == b':'
        && s[0..2].bytes().chain(s[3..5].bytes()).all(|c| c.is_ascii_digit())
        && s[0..2].parse::<u32>().map(|h| h < 24).unwrap_or(false)
        && s[3..5].parse::<u32>().map(|m| m < 60).unwrap_or(false)
}

/// JS `String.prototype.length` (UTF-16 units), so limits match the old
/// server actions and the browser's maxLength exactly.
pub fn js_len(s: &str) -> usize {
    s.encode_utf16().count()
}

pub fn js_truncate(s: &str, max: usize) -> String {
    let mut n = 0;
    s.chars()
        .take_while(|c| {
            n += c.len_utf16();
            n <= max
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validators() {
        assert!(is_valid_date("2024-02-29"));
        assert!(!is_valid_date("2023-02-29"));
        assert!(!is_valid_date("2026-13-01"));
        assert!(!is_valid_date("2026-1-01"));
        assert!(is_valid_time("23:59"));
        assert!(!is_valid_time("24:00"));
        assert!(!is_valid_time("99:99"));
        assert_eq!(nanoid().len(), 21);
        assert_eq!(js_len("🎁a"), 3);
        assert_eq!(js_truncate("ab🎁c", 3), "ab");
    }
}
