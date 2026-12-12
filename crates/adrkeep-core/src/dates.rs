//! Calendar-date helpers backed by `jiff` (replaces the unmaintained `chrono`, RUSTSEC-2026-0543).

pub use jiff::civil::Date;

/// Parses a strict `YYYY-MM-DD` date.
pub fn parse_ymd(s: &str) -> Option<Date> {
    Date::strptime("%Y-%m-%d", s).ok()
}

/// Today's date in the system's local time zone.
pub fn today() -> Date {
    jiff::Zoned::now().date()
}

/// Whole days from `from` to `to` (negative if `to` is earlier).
pub fn days_between(from: Date, to: Date) -> i64 {
    // `Date::until` uses days as the largest unit by default, so this is exact.
    from.until(to).map_or(0, |span| i64::from(span.get_days()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_diffs_dates() {
        let a = parse_ymd("2025-01-01").expect("valid");
        let b = parse_ymd("2025-03-01").expect("valid");
        assert_eq!(days_between(a, b), 59);
        assert_eq!(days_between(b, a), -59);
        assert!(parse_ymd("2025-13-01").is_none());
        assert!(parse_ymd("not-a-date").is_none());
        assert_eq!(a.to_string(), "2025-01-01");
    }
}
