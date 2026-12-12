//! Format v1 parser for legacy `pyadr` / MADR 2.1.2 bullet-metadata ADRs.
//!
//! Recognizes `* Status:`, `* Date:`, `* Deciders:`, and `* Supersedes:` bullets
//! (with either `* ` or `- ` markers, in any order) between `# <Title>` and the
//! first `##` section, assigning `"legacy-madr2"` as the inferred archetype.

use std::path::Path;

use crate::models::{AdrFrontmatter, AdrLink, AdrRecord, AdrStatus, FormatVersion, LinkRelation};

use super::lines::{is_valid_iso_date, parse_filename_identity, sha256_hex};
use super::markdown::parse_markdown_body;
use super::ParseError;

#[derive(Default)]
struct MadrBullets {
    status: Option<(usize, String)>,
    date: Option<(usize, String)>,
    deciders: Vec<String>,
    supersedes: Vec<(usize, String)>,
}

fn parse_bullet_kv(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    let rest = trimmed
        .strip_prefix("* ")
        .or_else(|| trimmed.strip_prefix("- "))?;
    let (raw_key, raw_val) = rest.split_once(':')?;
    let clean_key = raw_key.trim().trim_matches('*').trim().to_ascii_lowercase();
    let clean_val = raw_val.trim().trim_start_matches('*').trim().to_string();
    Some((clean_key, clean_val))
}

// Scans only the header window strictly between `# <Title>` and the first `##`
// heading so body bullets later in the ADR are never misinterpreted as metadata.
fn collect_madr_bullets(content: &str, title_line: usize, stop_line: Option<usize>) -> MadrBullets {
    let mut bullets = MadrBullets::default();
    let end_line = stop_line.unwrap_or(usize::MAX);

    for (idx, line) in content.lines().enumerate() {
        let line_num = idx + 1;
        if line_num <= title_line {
            continue;
        }
        if line_num >= end_line {
            break;
        }
        if let Some((key, val)) = parse_bullet_kv(line) {
            match key.as_str() {
                "status" if bullets.status.is_none() => bullets.status = Some((line_num, val)),
                "date" if bullets.date.is_none() => bullets.date = Some((line_num, val)),
                "deciders" => {
                    bullets.deciders.extend(
                        val.split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToString::to_string),
                    );
                }
                "supersedes" => {
                    for target_id in extract_all_four_digit_ids(&val) {
                        bullets.supersedes.push((line_num, target_id));
                    }
                }
                _ => {}
            }
        }
    }

    bullets
}

/// Extracts all distinct 4-digit ADR IDs (e.g. `0001` from `"ADR-0001"`) in order of appearance.
///
/// Requires non-digit boundaries on both sides so years or 5-digit numbers are not split.
pub fn extract_all_four_digit_ids(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut ids = Vec::new();
    for start in 0..bytes.len() {
        if start + 4 > bytes.len() {
            break;
        }
        let slice = &bytes[start..start + 4];
        let prev_ok = start == 0 || !bytes[start - 1].is_ascii_digit();
        let next_ok = start + 4 == bytes.len() || !bytes[start + 4].is_ascii_digit();
        if prev_ok && next_ok && slice.iter().all(u8::is_ascii_digit) {
            if let Ok(id) = String::from_utf8(slice.to_vec()) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
    }
    ids
}

/// Returns the first 4-digit ADR ID embedded in `text`, if any.
pub fn extract_four_digit_id(text: &str) -> Option<String> {
    extract_all_four_digit_ids(text).into_iter().next()
}

fn parse_status_value(
    raw_status: &str,
    line_num: usize,
    file_path: &str,
) -> Result<(AdrStatus, Option<String>, Option<String>), ParseError> {
    let mut parts = raw_status.splitn(2, char::is_whitespace);
    let head = parts.next().unwrap_or("");
    let phrase = parts.next().map(str::trim).filter(|s| !s.is_empty());

    let Some(status) = AdrStatus::parse_token(head) else {
        return Err(ParseError::adr003(
            file_path,
            line_num,
            format!("Unrecognized Format v1 ADR status '{raw_status}'."),
            "Use one of: proposed, accepted, rejected, deprecated, superseded.",
        ));
    };

    let superseded_by = if status == AdrStatus::Superseded {
        phrase.and_then(extract_four_digit_id)
    } else {
        None
    };

    let deprecation_reason = if status == AdrStatus::Deprecated {
        phrase.map(|p| p.trim_start_matches(':').trim().to_string())
    } else {
        None
    };

    Ok((status, superseded_by, deprecation_reason))
}

/// Parses a legacy Format v1 (MADR 2.1.2) ADR string into a normalized [`AdrRecord`].
pub fn parse_v1_record(content: &str, file_path: &str) -> Result<AdrRecord, ParseError> {
    let md = parse_markdown_body(content, file_path, 0)?;
    let first_section_line = md.sections.first().map(|s| s.line_start);
    let bullets = collect_madr_bullets(content, md.title_line, first_section_line);

    let (status_line, raw_status) = bullets.status.ok_or_else(|| {
        ParseError::adr003(
            file_path,
            md.title_line,
            "Missing required '* Status:' metadata bullet in Format v1 ADR.",
            "Add '* Status: proposed|accepted|rejected|deprecated|superseded' below '# <Title>'.",
        )
    })?;
    let (status, superseded_by, deprecation_reason) =
        parse_status_value(&raw_status, status_line, file_path)?;

    let (date_line, raw_date) = bullets.date.ok_or_else(|| {
        ParseError::adr003(
            file_path,
            md.title_line,
            "Missing required '* Date:' metadata bullet in Format v1 ADR.",
            "Add '* Date: YYYY-MM-DD' below '# <Title>'.",
        )
    })?;
    if !is_valid_iso_date(&raw_date) {
        return Err(ParseError::adr003(
            file_path,
            date_line,
            format!("Invalid calendar date '{raw_date}' in '* Date:' bullet."),
            "Format the date as a valid ISO-8601 YYYY-MM-DD string.",
        ));
    }

    let mut links = Vec::new();
    let mut supersedes = Vec::new();
    for (line_num, target) in bullets.supersedes {
        if !supersedes.contains(&target) {
            supersedes.push(target.clone());
        }
        links.push(AdrLink {
            target_numeric_id: target,
            relation_type: LinkRelation::Supersedes,
            is_reciprocal: true,
            line_number: line_num,
        });
    }
    if let Some(ref target) = superseded_by {
        links.push(AdrLink {
            target_numeric_id: target.clone(),
            relation_type: LinkRelation::SupersededBy,
            is_reciprocal: false,
            line_number: status_line,
        });
    }

    let (numeric_id, is_draft_xxxx, slug) = parse_filename_identity(Path::new(file_path));
    let frontmatter = AdrFrontmatter {
        status,
        date: raw_date,
        archetype: "legacy-madr2".to_string(),
        owners: Vec::new(),
        deciders: bullets.deciders,
        tags: Vec::new(),
        affects: Vec::new(),
        review_after: None,
        supersedes,
        superseded_by,
        relates_to: Vec::new(),
        deprecation_reason,
    };

    Ok(AdrRecord {
        adr_uid: file_path.to_string(),
        numeric_id,
        is_draft_xxxx,
        slug,
        file_path: file_path.to_string(),
        format_version: FormatVersion::V1Madr2,
        title: md.title,
        frontmatter,
        sections: md.sections,
        links,
        content_sha256: sha256_hex(content),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_legacy_madr_v1_with_deciders_and_supersession_phrase() {
        let md = "# Use Postgres\n\n* Status: superseded by ADR-0014\n* Deciders: Alice, Bob\n* Date: 2025-11-02\n\n## Context\n\nLegacy rationale.\n";
        let rec = parse_v1_record(md, "doc/adr/0003-use-postgres.md").expect("valid v1");
        assert_eq!(rec.format_version, FormatVersion::V1Madr2);
        assert_eq!(rec.frontmatter.status, AdrStatus::Superseded);
        assert_eq!(rec.frontmatter.superseded_by.as_deref(), Some("0014"));
        assert_eq!(rec.frontmatter.deciders, vec!["Alice", "Bob"]);
        assert_eq!(rec.links.len(), 1);
    }

    #[test]
    fn parses_legacy_madr_v1_supersedes_bullet() {
        let md = "# Use SQLite\n\n* Status: accepted\n* Supersedes: ADR-0001, ADR-0002\n* Date: 2026-01-10\n\n## Context\n\nReplaced older engines.\n";
        let rec = parse_v1_record(md, "docs/adr/0005-use-sqlite.md").expect("valid v1");
        assert_eq!(rec.frontmatter.supersedes, vec!["0001", "0002"]);
        assert_eq!(rec.links.len(), 2);
    }
}
