//! Format v2 parser for YAML frontmatter (`--- ... ---`) ADR documents.

use std::path::Path;

use crate::models::{AdrFrontmatter, AdrLink, AdrRecord, FormatVersion, LinkRelation};

use super::lines::{is_valid_iso_date, parse_filename_identity, sha256_hex};
use super::markdown::parse_markdown_body;
use super::ParseError;

/// Zero-copy slices separating a Format v2 document's YAML header and Markdown body.
#[derive(Debug)]
pub struct SplitFrontmatter<'a> {
    /// Raw YAML slice between the opening and closing `---` fences.
    pub yaml_slice: &'a str,
    /// 1-indexed line number where YAML content starts (line 2).
    pub yaml_start_line: usize,
    /// Markdown content immediately following the closing `---` line.
    pub body: &'a str,
    /// Number of lines occupied by frontmatter so Markdown lines stay file-relative.
    pub body_line_offset: usize,
}

/// Returns `true` when `content` starts with an opening YAML frontmatter fence (`---\n` or `---\r\n`).
pub fn has_frontmatter_prefix(content: &str) -> bool {
    content.starts_with("---\n") || content.starts_with("---\r\n")
}

/// Splits a Format v2 document into YAML frontmatter and Markdown body slices.
///
/// Supports both LF and CRLF line endings and reports `ADR003` at line 1 if the
/// opening or closing `---` fence is missing.
pub fn split_frontmatter<'a>(
    content: &'a str,
    file_path: &str,
) -> Result<SplitFrontmatter<'a>, ParseError> {
    let open_len = if content.starts_with("---\r\n") {
        5
    } else if content.starts_with("---\n") {
        4
    } else {
        return Err(ParseError::adr003(
            file_path,
            1,
            "Expected opening YAML frontmatter fence '---'.",
            "Start Format v2 ADR files with '---' on line 1.",
        ));
    };

    let mut pos = open_len;
    let rest = &content[open_len..];

    for (line_num, raw_line) in (2usize..).zip(rest.split_inclusive('\n')) {
        let trimmed = raw_line.trim_end_matches(['\r', '\n']);
        let yaml_end = pos;
        pos += raw_line.len();
        if trimmed == "---" {
            return Ok(SplitFrontmatter {
                yaml_slice: &content[open_len..yaml_end],
                yaml_start_line: 2,
                body: &content[pos..],
                body_line_offset: line_num,
            });
        }
    }

    Err(ParseError::adr003(
        file_path,
        1,
        "Unclosed YAML frontmatter fence ('---' missing).",
        "Add a closing '---' line after the YAML frontmatter block.",
    ))
}

/// Finds the 1-indexed line number of top-level YAML `key:` inside `yaml_slice`.
pub fn find_yaml_key_line(yaml_slice: &str, key: &str, yaml_start_line: usize) -> usize {
    let prefix = format!("{key}:");
    for (idx, line) in yaml_slice.lines().enumerate() {
        if line.trim_start().starts_with(&prefix) {
            return yaml_start_line + idx;
        }
    }
    yaml_start_line
}

fn build_links(fm: &AdrFrontmatter, yaml_slice: &str, yaml_start_line: usize) -> Vec<AdrLink> {
    let mut links = Vec::new();
    let sup_line = find_yaml_key_line(yaml_slice, "supersedes", yaml_start_line);
    for target in &fm.supersedes {
        links.push(AdrLink {
            target_numeric_id: target.clone(),
            relation_type: LinkRelation::Supersedes,
            is_reciprocal: false,
            line_number: sup_line,
        });
    }
    if let Some(ref target) = fm.superseded_by {
        let by_line = find_yaml_key_line(yaml_slice, "superseded_by", yaml_start_line);
        links.push(AdrLink {
            target_numeric_id: target.clone(),
            relation_type: LinkRelation::SupersededBy,
            is_reciprocal: false,
            line_number: by_line,
        });
    }
    let rel_line = find_yaml_key_line(yaml_slice, "relates_to", yaml_start_line);
    for target in &fm.relates_to {
        links.push(AdrLink {
            target_numeric_id: target.clone(),
            relation_type: LinkRelation::RelatesTo,
            is_reciprocal: false,
            line_number: rel_line,
        });
    }
    links
}

/// Parses a Format v2 (YAML frontmatter + Markdown) ADR string into an [`AdrRecord`].
///
/// Validates YAML syntax, strict `YYYY-MM-DD` calendar dates (`date` and optional
/// `review_after`), and the presence of an H1 `# <Title>` heading.
pub fn parse_v2_record(content: &str, file_path: &str) -> Result<AdrRecord, ParseError> {
    let split = split_frontmatter(content, file_path)?;
    let fm: AdrFrontmatter = serde_yaml::from_str(split.yaml_slice).map_err(|err| {
        let line = err.location().map_or(split.yaml_start_line, |loc| {
            split.yaml_start_line + loc.line()
        });
        ParseError::adr003(
            file_path,
            line,
            format!("Invalid YAML frontmatter metadata: {err}"),
            "Ensure frontmatter defines valid 'status' and ISO 'date' (YYYY-MM-DD).",
        )
    })?;

    if !is_valid_iso_date(&fm.date) {
        let line = find_yaml_key_line(split.yaml_slice, "date", split.yaml_start_line);
        return Err(ParseError::adr003(
            file_path,
            line,
            format!("Invalid calendar date '{}' in frontmatter 'date'.", fm.date),
            "Use a valid ISO-8601 calendar date formatted as YYYY-MM-DD.",
        ));
    }

    if let Some(ref review) = fm.review_after {
        if !is_valid_iso_date(review) {
            let line = find_yaml_key_line(split.yaml_slice, "review_after", split.yaml_start_line);
            return Err(ParseError::adr003(
                file_path,
                line,
                format!("Invalid calendar date '{review}' in frontmatter 'review_after'."),
                "Use a valid ISO-8601 calendar date formatted as YYYY-MM-DD.",
            ));
        }
    }

    let md = parse_markdown_body(split.body, file_path, split.body_line_offset)?;
    let (numeric_id, is_draft_xxxx, slug) = parse_filename_identity(Path::new(file_path));
    let links = build_links(&fm, split.yaml_slice, split.yaml_start_line);

    Ok(AdrRecord {
        adr_uid: file_path.to_string(),
        numeric_id,
        is_draft_xxxx,
        slug,
        file_path: file_path.to_string(),
        format_version: FormatVersion::V2Frontmatter,
        title: md.title,
        frontmatter: fm,
        sections: md.sections,
        links,
        content_sha256: sha256_hex(content),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AdrStatus;

    #[test]
    fn parses_v2_record_with_exact_section_and_link_lines() {
        let doc = "---\nstatus: accepted\ndate: 2026-12-11\nsupersedes:\n  - \"0001\"\n---\n\n# Modern Format\n\n## Context\n\nDetails.\n";
        let rec = parse_v2_record(doc, "docs/adr/0002-modern-format.md").expect("valid v2");
        assert_eq!(rec.format_version, FormatVersion::V2Frontmatter);
        assert_eq!(rec.frontmatter.status, AdrStatus::Accepted);
        assert_eq!(rec.numeric_id.as_deref(), Some("0002"));
        assert_eq!(rec.links.len(), 1);
        assert_eq!(rec.links[0].line_number, 4);
        assert_eq!(rec.sections[0].line_start, 10);
    }

    #[test]
    fn rejects_impossible_calendar_date_with_line_number() {
        let doc = "---\nstatus: accepted\ndate: 2026-02-30\n---\n\n# Bad Date\n";
        let err = parse_v2_record(doc, "docs/adr/0009-bad.md").expect_err("must fail");
        let diag = err.to_diagnostic();
        assert_eq!(diag.code, "ADR003");
        assert_eq!(diag.line_start, Some(3));
    }
}
