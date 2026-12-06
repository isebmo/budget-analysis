//! Bank statement importers.

pub mod boursorama;

use crate::model::Money;
use chrono::NaiveDate;

/// Decode bytes as UTF-8 (BOM stripped) or, failing that, Windows-1252.
pub fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

/// Parse `-1 234,56`, `1234.56`, `-12,5 €` into cents.
pub fn parse_amount(raw: &str) -> Option<Money> {
    let cleaned: String = raw
        .chars()
        .filter(|c| {
            !c.is_whitespace() && *c != '\u{a0}' && *c != '\u{202f}' && *c != '€' && *c != '+'
        })
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    // "1.234,56" → thousands dot + decimal comma
    let normalised = if cleaned.contains(',') {
        cleaned.replace('.', "").replace(',', ".")
    } else {
        cleaned
    };
    let neg = normalised.starts_with('-');
    let body = normalised.trim_start_matches('-');
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    let int: i64 = if int.is_empty() { 0 } else { int.parse().ok()? };
    let frac = format!("{:0<2}", frac);
    let cents: i64 = frac.get(..2)?.parse().ok()?;
    let v = int * 100 + cents;
    Some(if neg { -v } else { v })
}

pub fn parse_date(raw: &str) -> Option<NaiveDate> {
    let s = raw.trim();
    ["%Y-%m-%d", "%d/%m/%Y", "%d/%m/%y", "%d-%m-%Y"]
        .iter()
        .find_map(|f| NaiveDate::parse_from_str(s, f).ok())
}

/// FNV-1a 64-bit: stable across Rust versions, unlike `DefaultHasher`.
pub fn stable_hash(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts() {
        assert_eq!(parse_amount("-1 234,56"), Some(-123456));
        assert_eq!(parse_amount("12,5"), Some(1250));
        assert_eq!(parse_amount("1234.56"), Some(123456));
        assert_eq!(parse_amount("-0,99 €"), Some(-99));
        assert_eq!(parse_amount("1.234,00"), Some(123400));
        assert_eq!(parse_amount(""), None);
    }

    #[test]
    fn dates() {
        assert_eq!(
            parse_date("2024-03-12"),
            NaiveDate::from_ymd_opt(2024, 3, 12)
        );
        assert_eq!(
            parse_date("12/03/2024"),
            NaiveDate::from_ymd_opt(2024, 3, 12)
        );
    }
}
