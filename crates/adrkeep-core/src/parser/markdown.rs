//! Streaming CommonMark heading and section parser backed by `pulldown-cmark`.
//!
//! Uses `Parser::into_offset_iter()` instead of line-splitting heuristics so fenced
//! code blocks containing `#` comments are never mistaken for Markdown headings.

use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};

use crate::models::AdrSection;

use super::lines::LineIndex;
use super::ParseError;

/// Extracted H1 title and `##`–`######` sections from an ADR Markdown body.
#[derive(Debug, Clone)]
pub struct ParsedMarkdown {
    /// Text of the first non-empty `# <Title>` heading.
    pub title: String,
    /// 1-indexed file line where the H1 title begins.
    pub title_line: usize,
    /// Ordered sections (`heading_level >= 2`) with exact file-relative line bounds.
    pub sections: Vec<AdrSection>,
}

#[derive(Debug, Clone)]
struct RawHeading {
    level: u8,
    text: String,
    start_byte: usize,
    end_byte: usize,
    line_start: usize,
}

fn heading_level_num(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn collect_headings(body: &str, lines: &LineIndex, base_line_offset: usize) -> Vec<RawHeading> {
    let mut headings = Vec::new();
    let mut active: Option<(u8, usize, String)> = None;

    for (event, range) in Parser::new(body).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                active = Some((heading_level_num(level), range.start, String::new()));
            }
            Event::Text(txt) | Event::Code(txt) => {
                if let Some((_, _, ref mut buf)) = active {
                    buf.push_str(&txt);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some((_, _, ref mut buf)) = active {
                    buf.push(' ');
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((lvl, start_byte, text)) = active.take() {
                    // Add `base_line_offset` so Format v2 lines account for the YAML frontmatter header.
                    let line_start = base_line_offset + lines.line_at_byte(start_byte);
                    headings.push(RawHeading {
                        level: lvl,
                        text: text.trim().to_string(),
                        start_byte,
                        end_byte: range.end,
                        line_start,
                    });
                }
            }
            _ => {}
        }
    }

    headings
}

fn compute_line_end(
    body: &str,
    lines: &LineIndex,
    base_line_offset: usize,
    section_line_start: usize,
    body_end: usize,
) -> usize {
    let trimmed = body[..body_end].trim_end();
    if trimmed.is_empty() {
        return section_line_start;
    }
    let last_line = base_line_offset + lines.line_at_byte(trimmed.len().saturating_sub(1));
    last_line.max(section_line_start)
}

/// Parses an ADR Markdown body starting at `base_line_offset` (0 for Format v1, or
/// the line after closing `---` for Format v2).
///
/// Emits `ParseError::Adr003` if no non-empty H1 `# <Title>` heading is present.
pub fn parse_markdown_body(
    body: &str,
    file_path: &str,
    base_line_offset: usize,
) -> Result<ParsedMarkdown, ParseError> {
    let lines = LineIndex::new(body);
    let headings = collect_headings(body, &lines, base_line_offset);

    let Some(h1) = headings.iter().find(|h| h.level == 1 && !h.text.is_empty()) else {
        return Err(ParseError::adr003(
            file_path,
            base_line_offset + 1,
            "Missing required H1 '# <Title>' heading in ADR document.",
            "Add a non-empty '# <Title>' heading at the top of the ADR Markdown body.",
        ));
    };

    let mut sections = Vec::new();
    for (idx, h) in headings.iter().enumerate() {
        if h.level < 2 {
            continue;
        }
        // Each section spans until the next heading of equal or shallower depth
        // (`next.level <= h.level`), preserving nested subheadings inside parent sections.
        let next_idx = headings
            .iter()
            .enumerate()
            .skip(idx + 1)
            .find(|(_, next)| next.level <= h.level)
            .map(|(j, _)| j);

        let body_end = next_idx.map_or(body.len(), |j| headings[j].start_byte);
        let section_body = body[h.end_byte..body_end].trim().to_string();
        let line_end = compute_line_end(body, &lines, base_line_offset, h.line_start, body_end);

        sections.push(AdrSection {
            heading_level: h.level,
            heading_text: h.text.clone(),
            line_start: h.line_start,
            line_end,
            body_markdown: section_body,
        });
    }

    Ok(ParsedMarkdown {
        title: h1.text.clone(),
        title_line: h1.line_start,
        sections,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_h1_title_and_line_accurate_sections() {
        let md = "# Adopt Rust\n\n## Context\n\nOld tools fail.\n\n## Decision\n\nBuild in Rust.\n";
        let parsed = parse_markdown_body(md, "docs/adr/0001.md", 4).expect("valid markdown");
        assert_eq!(parsed.title, "Adopt Rust");
        assert_eq!(parsed.title_line, 5);
        assert_eq!(parsed.sections.len(), 2);
        assert_eq!(parsed.sections[0].heading_text, "Context");
        assert_eq!(parsed.sections[0].line_start, 7);
        assert_eq!(parsed.sections[0].line_end, 9);
        assert_eq!(parsed.sections[1].heading_text, "Decision");
        assert_eq!(parsed.sections[1].line_start, 11);
        assert_eq!(parsed.sections[1].line_end, 13);
    }

    #[test]
    fn missing_h1_triggers_adr003() {
        let md = "## Context Only\n\nMissing top-level title.\n";
        let err = parse_markdown_body(md, "docs/adr/0002.md", 0).expect_err("must fail ADR003");
        assert_eq!(err.to_diagnostic().code, "ADR003");
    }
}
