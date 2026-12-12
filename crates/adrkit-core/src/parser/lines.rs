//! Low-level line-offset, digest, calendar date, and filename helpers.

use std::fmt::Write as _;
use std::path::Path;

use chrono::NaiveDate;
use sha2::{Digest, Sha256};

/// Maps 0-indexed UTF-8 byte offsets to 1-indexed line numbers in `O(log N)` time.
///
/// Built once per parsed Markdown body so `pulldown-cmark` byte ranges can emit
/// accurate `line_start` and `line_end` spans for diagnostics and SARIF output.
#[derive(Debug, Clone)]
pub struct LineIndex {
    line_starts: Vec<usize>,
}

impl LineIndex {
    /// Scans `src` for `\n` boundaries and records the starting byte offset of each line.
    pub fn new(src: &str) -> Self {
        let mut line_starts = vec![0];
        for (idx, b) in src.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(idx + 1);
            }
        }
        Self { line_starts }
    }

    /// Returns the 1-indexed line number containing byte `offset`.
    pub fn line_at_byte(&self, offset: usize) -> usize {
        self.line_starts
            .partition_point(|&start| start <= offset)
            .max(1)
    }
}

/// Computes the lowercase hex SHA-256 digest of `content` for change tracking.
pub fn sha256_hex(content: &str) -> String {
    let digest = Sha256::digest(content.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

/// Returns `true` only when `raw` is a strict `YYYY-MM-DD` calendar date.
///
/// Rejects single-digit months/days (`2026-12-1`) and impossible dates (`2026-02-30`).
pub fn is_valid_iso_date(raw: &str) -> bool {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    trimmed.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").is_ok()
}

/// Extracts `(numeric_id, is_draft_xxxx, slug)` from an ADR filename stem.
///
/// - `0042-use-rust.md` -> `(Some("0042"), false, "use-rust")`
/// - `XXXX-draft-item.md` -> `(None, true, "draft-item")`
/// - `unnumbered.md` -> `(None, false, "unnumbered")`
pub fn parse_filename_identity(path: &Path) -> (Option<String>, bool, String) {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    if let Some((prefix, rest)) = stem.split_once('-') {
        if prefix.len() == 4 && prefix.bytes().all(|b| b.is_ascii_digit()) {
            return (Some(prefix.to_string()), false, rest.to_string());
        }
        if prefix.eq_ignore_ascii_case("xxxx") {
            return (None, true, rest.to_string());
        }
    } else if stem.eq_ignore_ascii_case("xxxx") {
        return (None, true, String::new());
    }
    (None, false, stem.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_index_maps_byte_offsets_to_one_indexed_lines() {
        let text = "line1\nline2\nline3";
        let idx = LineIndex::new(text);
        assert_eq!(idx.line_at_byte(0), 1);
        assert_eq!(idx.line_at_byte(6), 2);
        assert_eq!(idx.line_at_byte(12), 3);
    }

    #[test]
    fn iso_date_validator_rejects_impossible_calendar_dates() {
        assert!(is_valid_iso_date("2026-12-11"));
        assert!(!is_valid_iso_date("2026-02-30"));
        assert!(!is_valid_iso_date("2026-12-1"));
        assert!(!is_valid_iso_date("not-a-date"));
    }

    #[test]
    fn filename_identity_extracts_numeric_and_xxxx_prefixes() {
        assert_eq!(
            parse_filename_identity(Path::new("docs/adr/0042-use-rust.md")),
            (Some("0042".to_string()), false, "use-rust".to_string())
        );
        assert_eq!(
            parse_filename_identity(Path::new("docs/adr/XXXX-draft-item.md")),
            (None, true, "draft-item".to_string())
        );
        assert_eq!(
            parse_filename_identity(Path::new("docs/adr/unnumbered.md")),
            (None, false, "unnumbered".to_string())
        );
    }
}
