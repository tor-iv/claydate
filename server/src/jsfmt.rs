//! JavaScript number formatting and parsing, so markup that used to come out
//! of React (avatar SVGs above all) comes out of Rust byte for byte.
//!
//! - `num` is `String(x)` / `${x}`.
//! - `fixed` is `x.toFixed(digits)`, which rounds exact ties up (away from
//!   zero) where Rust's `{:.N}` rounds them to even.
//! - `parse_float`, `number` and `parse_int` follow `parseFloat`, `Number`
//!   and `parseInt(s, 10)`.

/// `String(x)` for a JS number.
pub fn num(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x == 0.0 {
        return "0".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if x < 0.0 {
        return format!("-{}", num(-x));
    }
    // Shortest round-trip digits and exponent, e.g. "3.552713678800501e-15".
    let e = format!("{x:e}");
    let (mant, exp) = e.split_once('e').expect("exp format");
    let exp: i32 = exp.parse().expect("exp digits");
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exp + 1;
    if k <= n && n <= 21 {
        let mut s = digits;
        s.extend(std::iter::repeat('0').take((n - k) as usize));
        s
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{}", "0".repeat((-n) as usize), digits)
    } else {
        let sign = if n - 1 < 0 { '-' } else { '+' };
        let ex = (n - 1).abs();
        if k == 1 {
            format!("{digits}e{sign}{ex}")
        } else {
            format!("{}.{}e{sign}{ex}", &digits[..1], &digits[1..])
        }
    }
}

/// `x.toFixed(digits)`.
pub fn fixed(x: f64, digits: usize) -> String {
    if !x.is_finite() {
        return num(x);
    }
    if x.abs() >= 1e21 {
        return num(x);
    }
    // toFixed prints "-" only for x < 0, so -0 gives "0.00".
    let neg = x < 0.0;
    let a = x.abs();
    let mut out = format!("{a:.digits$}");
    // Rust rounds exact ties to even; JS picks the larger candidate. A tie is
    // only possible when the exact expansion ends in 5 right after `digits`.
    let long = format!("{a:.prec$}", prec = digits + 80);
    let cut = long.find('.').map(|p| p + 1 + digits).unwrap_or(long.len());
    let tail = &long[cut..];
    if tail.starts_with('5') && tail[1..].bytes().all(|b| b == b'0') {
        let truncated = if digits == 0 { &long[..cut - 1] } else { &long[..cut] };
        out = increment_decimal(truncated);
    }
    if neg {
        format!("-{out}")
    } else {
        out
    }
}

/// Add one unit in the last place of a non-negative decimal string.
fn increment_decimal(s: &str) -> String {
    let mut bytes: Vec<u8> = s.bytes().collect();
    let mut i = bytes.len();
    loop {
        if i == 0 {
            bytes.insert(0, b'1');
            break;
        }
        i -= 1;
        match bytes[i] {
            b'.' => continue,
            b'9' => bytes[i] = b'0',
            d => {
                bytes[i] = d + 1;
                break;
            }
        }
    }
    String::from_utf8(bytes).expect("ascii")
}

fn is_js_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{FEFF}'
}

/// Longest prefix of `s` that is a StrDecimalLiteral (sign, digits, dot,
/// exponent), not counting "Infinity".
fn decimal_prefix(s: &str) -> &str {
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let int_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut mant_digits = i - int_start;
    if i < b.len() && b[i] == b'.' {
        let frac_start = i + 1;
        let mut j = frac_start;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if mant_digits > 0 || j > frac_start {
            mant_digits += j - frac_start;
            i = j;
        }
    }
    if mant_digits == 0 {
        return "";
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let exp_start = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > exp_start {
            i = j;
        }
    }
    &s[..i]
}

fn parse_decimal(p: &str) -> f64 {
    // Rust's parser rejects a trailing "." ("5.") and a leading "+": tidy both.
    let p = p.strip_prefix('+').unwrap_or(p);
    let p = p.strip_suffix('.').unwrap_or(p);
    let p = if let Some(rest) = p.strip_prefix("-.") { format!("-0.{rest}") } else if p.starts_with('.') { format!("0{p}") } else { p.to_string() };
    let p = p.replace(".e", "e").replace(".E", "E");
    p.parse::<f64>().unwrap_or(f64::NAN)
}

/// `parseFloat(s)`.
pub fn parse_float(s: &str) -> f64 {
    let t = s.trim_start_matches(is_js_space);
    for (lit, v) in [("Infinity", f64::INFINITY), ("+Infinity", f64::INFINITY), ("-Infinity", f64::NEG_INFINITY)] {
        if t.starts_with(lit) {
            return v;
        }
    }
    let p = decimal_prefix(t);
    if p.is_empty() {
        f64::NAN
    } else {
        parse_decimal(p)
    }
}

/// `Number(s)` for a string.
pub fn number(s: &str) -> f64 {
    let t = s.trim_matches(is_js_space);
    if t.is_empty() {
        return 0.0;
    }
    match t {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    for (prefix, radix) in [("0x", 16), ("0X", 16), ("0o", 8), ("0O", 8), ("0b", 2), ("0B", 2)] {
        if let Some(rest) = t.strip_prefix(prefix) {
            if rest.is_empty() || !rest.chars().all(|c| c.is_digit(radix)) {
                return f64::NAN;
            }
            return rest.chars().fold(0.0, |acc, c| acc * radix as f64 + c.to_digit(radix).unwrap() as f64);
        }
    }
    let p = decimal_prefix(t);
    if p.len() != t.len() {
        return f64::NAN;
    }
    parse_decimal(p)
}

/// `parseInt(s, 10)`; `None` stands for NaN.
pub fn parse_int(s: &str) -> Option<f64> {
    let t = s.trim_start_matches(is_js_space);
    let (neg, rest) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let v = digits.parse::<f64>().unwrap_or(f64::INFINITY);
    Some(if neg { -v } else { v })
}

/// `Math.max(lo, Math.min(hi, v))` for JS numbers.
pub fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v.is_nan() {
        return f64::NAN;
    }
    lo.max(hi.min(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_to_string_matches_js() {
        assert_eq!(num(1.0), "1");
        assert_eq!(num(-0.0), "0");
        assert_eq!(num(28.799999999999997), "28.799999999999997");
        assert_eq!(num(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(num(3.552713678800501e-15), "3.552713678800501e-15");
        assert_eq!(num(1e21), "1e+21");
        assert_eq!(num(123456789012345680000.0), "123456789012345680000");
        assert_eq!(num(0.000001), "0.000001");
        assert_eq!(num(0.0000001), "1e-7");
        assert_eq!(num(-2.5), "-2.5");
        assert_eq!(num(1.5e-10), "1.5e-10");
    }

    #[test]
    fn to_fixed_matches_js() {
        assert_eq!(fixed(0.125, 2), "0.13"); // exact tie: JS rounds up
        assert_eq!(fixed(0.375, 2), "0.38");
        assert_eq!(fixed(2.5, 0), "3");
        assert_eq!(fixed(1.005, 2), "1.00"); // 1.00499999… in binary
        assert_eq!(fixed(-0.001, 2), "-0.00");
        assert_eq!(fixed(-0.0, 2), "0.00");
        assert_eq!(fixed(-1.125, 2), "-1.13");
        assert_eq!(fixed(9.995, 2), "9.99");
        assert_eq!(fixed(99.995, 2), "100.00");
        assert_eq!(fixed(0.9995, 3), "1.000"); // 0.99950000000000005…
        assert_eq!(fixed(0.5, 0), "1");
        assert_eq!(fixed(45.0, 2), "45.00");
    }

    #[test]
    fn parsing_matches_js() {
        assert_eq!(parse_float("0.5abc"), 0.5);
        assert_eq!(parse_float("  -.5e1x"), -5.0);
        assert!(parse_float("abc").is_nan());
        assert_eq!(parse_float("5."), 5.0);
        assert_eq!(parse_float("1e"), 1.0);
        assert_eq!(number(""), 0.0);
        assert_eq!(number(" 12 "), 12.0);
        assert_eq!(number("0x10"), 16.0);
        assert!(number("12px").is_nan());
        assert_eq!(number("1e2"), 100.0);
        assert_eq!(parse_int("3abc"), Some(3.0));
        assert_eq!(parse_int("-2"), Some(-2.0));
        assert_eq!(parse_int("x"), None);
    }
}
