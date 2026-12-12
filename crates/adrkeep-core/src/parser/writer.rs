//! Format-preserving ADR mutation writer and Format v1 -> v2 migrator.
//!
//! Enforces **Invariant I4**: mutating a Format v1 (`MADR 2.1.2`) record updates
//! only the relevant header bullets (`* Status:`, `* Date:`, `* Supersedes:`)
//! and `# <Title>` line in-place while leaving untouched sections and line endings
//! verbatim. All disk writes go through same-directory temp files (`NamedTempFile`)
//! so `persist()` performs an atomic same-filesystem rename.

use std::io::Write as _;
use std::path::Path;

use tempfile::NamedTempFile;

use crate::models::{AdrFrontmatter, AdrStatus, FormatVersion};

use super::frontmatter_v2::{has_frontmatter_prefix, split_frontmatter};
use super::lines::is_valid_iso_date;
use super::markdown::parse_markdown_body;
use super::{parse_adr_str, ParseError};

/// Declarative metadata/title patch applied by lifecycle transitions (`accept`,
/// `reject`, `deprecate`, `supersede`).
#[derive(Debug, Clone, Default)]
pub struct MutationPatch {
    pub title: Option<String>,
    pub status: Option<AdrStatus>,
    pub date: Option<String>,
    pub superseded_by: Option<String>,
    pub add_supersedes: Vec<String>,
    pub deprecation_reason: Option<String>,
}

fn line_ending_of(raw: &str) -> &'static str {
    if raw.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

fn format_v1_status_value(patch: &MutationPatch, existing_line: &str) -> String {
    let status = patch.status.unwrap_or(AdrStatus::Proposed);
    if status == AdrStatus::Superseded {
        if let Some(ref target) = patch.superseded_by {
            return format!("superseded by ADR-{target}");
        }
    }
    if status == AdrStatus::Deprecated {
        if let Some(ref reason) = patch.deprecation_reason {
            if !reason.trim().is_empty() {
                return format!("deprecated: {}", reason.trim());
            }
        }
    }
    if patch.status.is_none() {
        if let Some((_, val)) = existing_line.split_once(':') {
            return val.trim().to_string();
        }
    }
    status.as_str().to_string()
}

fn parse_v1_bullet(trimmed: &str) -> Option<(&'static str, String, &str)> {
    let (marker, bullet) = if let Some(rest) = trimmed.strip_prefix("* ") {
        ("* ", rest)
    } else {
        let rest = trimmed.strip_prefix("- ")?;
        ("- ", rest)
    };
    let (k, v) = bullet.split_once(':')?;
    let key = k.trim().trim_matches('*').trim().to_ascii_lowercase();
    Some((marker, key, v))
}

fn format_adr_id_list(ids: &[String]) -> String {
    ids.iter()
        .map(|id| format!("ADR-{id}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn merge_v1_supersedes(existing_val: &str, added: &[String]) -> String {
    let mut ids = super::madr_v1::extract_all_four_digit_ids(existing_val);
    for id in added {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    format_adr_id_list(&ids)
}

/// Number of leading lines that form the v1 header (title and metadata bullets):
/// everything before the first `##`-level section the Markdown reader recognises.
fn v1_header_end_line(raw: &str) -> usize {
    parse_markdown_body(raw, "", 0)
        .ok()
        .and_then(|md| md.sections.first().map(|s| s.line_start.saturating_sub(1)))
        .unwrap_or(usize::MAX)
}

fn patch_v1(raw: &str, patch: &MutationPatch) -> String {
    let eol = line_ending_of(raw);
    let had_trailing_nl = raw.ends_with('\n');
    // Metadata bullets live only in the header region: every line before the first
    // section heading, as the reader sees it (ATX or Setext, never inside a fence).
    // Bullets in the body are prose (Invariant I4, #52).
    let header_end = v1_header_end_line(raw);
    let has_supersedes_bullet = raw.lines().take(header_end).any(|line| {
        parse_v1_bullet(line.trim_start())
            .map(|(_, k, _)| k == "supersedes")
            .unwrap_or(false)
    });
    let mut updated_title = false;
    let mut in_header = true;
    let mut out_lines = Vec::new();

    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim_start();
        if in_header && idx >= header_end {
            in_header = false;
        }
        if !in_header {
            out_lines.push(line.to_string());
            continue;
        }
        if !updated_title && trimmed.starts_with("# ") {
            updated_title = true;
            if let Some(ref new_title) = patch.title {
                out_lines.push(format!("# {new_title}"));
                continue;
            }
        }
        if let Some((marker, key, val_raw)) = parse_v1_bullet(trimmed) {
            if key == "status" {
                let bullet = trimmed.trim_start_matches(marker);
                let out_line = if patch.status.is_some()
                    || patch.superseded_by.is_some()
                    || patch.deprecation_reason.is_some()
                {
                    let val = format_v1_status_value(patch, bullet);
                    format!("{marker}Status: {val}")
                } else {
                    line.to_string()
                };
                out_lines.push(out_line);
                // If the Format v1 file had no `* Supersedes:` bullet yet, insert one
                // directly below `* Status:` using the same bullet marker style (`* ` or `- `).
                if !has_supersedes_bullet && !patch.add_supersedes.is_empty() {
                    out_lines.push(format!(
                        "{marker}Supersedes: {}",
                        format_adr_id_list(&patch.add_supersedes)
                    ));
                }
                continue;
            }
            if key == "date" {
                if let Some(ref new_date) = patch.date {
                    out_lines.push(format!("{marker}Date: {new_date}"));
                    continue;
                }
            }
            if key == "supersedes" && !patch.add_supersedes.is_empty() {
                let merged = merge_v1_supersedes(val_raw, &patch.add_supersedes);
                out_lines.push(format!("{marker}Supersedes: {merged}"));
                continue;
            }
        }
        out_lines.push(line.to_string());
    }

    let mut result = out_lines.join(eol);
    if had_trailing_nl {
        result.push_str(eol);
    }
    result
}

fn replace_h1_title(body: &str, new_title: &str, eol: &str) -> String {
    let had_trailing_nl = body.ends_with('\n');
    let mut replaced = false;
    let mut lines = Vec::new();
    for line in body.lines() {
        if !replaced && line.trim_start().starts_with("# ") {
            replaced = true;
            lines.push(format!("# {new_title}"));
        } else {
            lines.push(line.to_string());
        }
    }
    let mut out = lines.join(eol);
    if had_trailing_nl {
        out.push_str(eol);
    }
    out
}

fn patch_v2(raw: &str, patch: &MutationPatch) -> Result<String, ParseError> {
    let split = split_frontmatter(raw, "<memory>")?;
    let invalid_yaml = |err: serde_yaml::Error| {
        ParseError::adr003(
            "<memory>",
            split.yaml_start_line,
            format!("Invalid YAML frontmatter during write: {err}"),
            "Fix malformed YAML frontmatter before mutating.",
        )
    };
    // Validate against the typed model, but mutate the raw mapping so fields the
    // model doesn't know about (archetype-specific keys) survive the write.
    let _: AdrFrontmatter = serde_yaml::from_str(split.yaml_slice).map_err(invalid_yaml)?;
    let mut fm: serde_yaml::Mapping =
        serde_yaml::from_str(split.yaml_slice).map_err(invalid_yaml)?;
    let set = |fm: &mut serde_yaml::Mapping, key: &str, value: &str| {
        fm.insert(key.into(), value.into());
    };

    if let Some(status) = patch.status {
        set(&mut fm, "status", status.as_str());
    }
    if let Some(ref date) = patch.date {
        if !is_valid_iso_date(date) {
            return Err(ParseError::adr003(
                "<memory>",
                split.yaml_start_line,
                format!("Invalid ISO date '{date}' in mutation patch."),
                "Provide a valid YYYY-MM-DD calendar date.",
            ));
        }
        set(&mut fm, "date", date);
    }
    if let Some(ref sup_by) = patch.superseded_by {
        set(&mut fm, "superseded_by", sup_by);
    }
    if !patch.add_supersedes.is_empty() {
        let entry = fm
            .entry("supersedes".into())
            .or_insert_with(|| serde_yaml::Value::Sequence(Vec::new()));
        if !entry.is_sequence() {
            *entry = serde_yaml::Value::Sequence(Vec::new());
        }
        if let serde_yaml::Value::Sequence(ids) = entry {
            for old_id in &patch.add_supersedes {
                let id = serde_yaml::Value::from(old_id.as_str());
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
    }
    if let Some(ref reason) = patch.deprecation_reason {
        set(&mut fm, "deprecation_reason", reason);
    }

    let yaml = serde_yaml::to_string(&fm).map_err(|err| {
        ParseError::adr003(
            "<memory>",
            1,
            format!("Failed to serialize YAML frontmatter: {err}"),
            "Ensure all metadata values serialize cleanly to YAML.",
        )
    })?;
    let eol = line_ending_of(raw);
    let yaml = if eol == "\n" {
        yaml
    } else {
        yaml.replace('\n', eol)
    };
    let body = match patch.title {
        Some(ref new_title) => replace_h1_title(split.body, new_title, eol),
        None => split.body.to_string(),
    };

    Ok(format!("---{eol}{yaml}---{eol}{body}"))
}

/// Applies `patch` to `raw` in memory while preserving its original [`FormatVersion`].
pub fn apply_patch(
    raw: &str,
    format: FormatVersion,
    patch: &MutationPatch,
) -> Result<String, ParseError> {
    match format {
        FormatVersion::V1Madr2 => Ok(patch_v1(raw, patch)),
        FormatVersion::V2Frontmatter => patch_v2(raw, patch),
    }
}

/// Converts a legacy Format v1 (`MADR 2.1.2`) ADR into Format v2 YAML frontmatter.
///
/// Extracts status, date, deciders, and supersession metadata into YAML frontmatter,
/// strips those header bullets below `# <Title>`, and preserves the prose body verbatim.
/// Already-v2 documents are returned unchanged.
pub fn migrate_v1_to_v2(raw: &str, file_path: &str) -> Result<String, ParseError> {
    if has_frontmatter_prefix(raw) {
        return Ok(raw.to_string());
    }
    let rec = parse_adr_str(raw, file_path)?;
    let mut fm = rec.frontmatter;
    if fm.archetype == "legacy-madr2" {
        fm.archetype = "default".to_string();
    }
    let yaml = serde_yaml::to_string(&fm).map_err(|err| {
        ParseError::adr003(
            file_path,
            1,
            format!("Failed to serialize migrated frontmatter: {err}"),
            "Verify ADR metadata fields before migration.",
        )
    })?;

    let eol = line_ending_of(raw);
    let mut seen_h1 = false;
    let mut in_meta_header = false;
    let mut body_lines = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim_start();
        if !seen_h1 && trimmed.starts_with("# ") {
            seen_h1 = true;
            in_meta_header = true;
            body_lines.push(line.to_string());
            continue;
        }
        if in_meta_header {
            if trimmed.starts_with("## ") {
                in_meta_header = false;
            } else if let Some((_, key, _)) = parse_v1_bullet(trimmed) {
                if matches!(key.as_str(), "status" | "date" | "deciders" | "supersedes") {
                    continue;
                }
            }
        }
        body_lines.push(line.to_string());
    }

    let mut body = body_lines.join(eol);
    if raw.ends_with('\n') {
        body.push_str(eol);
    }

    Ok(format!("---{eol}{yaml}---{eol}{eol}{body}"))
}

/// Stages `content` into a flushed [`NamedTempFile`] inside `target`'s parent directory.
///
/// Creating the temp file in the same directory guarantees `persist()` executes
/// an atomic same-filesystem `rename` without `EXDEV` cross-device errors.
pub fn stage_temp_file(target: &Path, content: &str) -> Result<NamedTempFile, std::io::Error> {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let mut tmp = NamedTempFile::new_in(parent)?;
    tmp.write_all(content.as_bytes())?;
    tmp.flush()?;
    Ok(tmp)
}

/// Atomically writes `content` to `target` via [`stage_temp_file`] + `persist`.
pub fn atomic_write_str(target: &Path, content: &str) -> Result<(), std::io::Error> {
    let tmp = stage_temp_file(target, content)?;
    tmp.persist(target).map_err(|err| err.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_adr_str;
    use tempfile::TempDir;

    #[test]
    fn format_preserving_v1_patch_leaves_body_untouched() {
        let v1 = "# Use Rust\n\n* Status: proposed\n* Deciders: Alice\n* Date: 2026-01-01\n\n## Decision\n\nKeep formatting exact.\n";
        let patch = MutationPatch {
            status: Some(AdrStatus::Accepted),
            date: Some("2026-12-11".to_string()),
            ..Default::default()
        };
        let updated = apply_patch(v1, FormatVersion::V1Madr2, &patch).expect("patch v1");
        assert!(updated.contains("* Status: accepted"));
        assert!(updated.contains("* Deciders: Alice"));
        assert!(updated.contains("* Date: 2026-12-11"));
        assert!(updated.ends_with("## Decision\n\nKeep formatting exact.\n"));
        assert!(!has_frontmatter_prefix(&updated));
    }

    #[test]
    fn format_preserving_v1_patch_maintains_supersedes_bullet() {
        let v1 =
            "# New Store\n\n* Status: accepted\n* Date: 2026-12-11\n\n## Context\n\nDetails.\n";
        let patch = MutationPatch {
            add_supersedes: vec!["0001".to_string()],
            ..Default::default()
        };
        let updated = apply_patch(v1, FormatVersion::V1Madr2, &patch).expect("patch v1");
        assert!(updated.contains("* Supersedes: ADR-0001"));
        let reparsed = parse_adr_str(&updated, "docs/adr/0002-new-store.md").expect("reparse");
        assert_eq!(reparsed.frontmatter.supersedes, vec!["0001"]);
    }

    // Issue #6.3: body bullets and fenced code must stay byte-identical.
    #[test]
    fn v1_patch_only_touches_header_bullets() {
        let body = "## Context\n\n* Status: active in the old system\n- Date: 2024-01-01 was the cutover\n\n```\n* Status: example\n```\n";
        let v1 = format!("# Use Foo\n\n* Status: proposed\n* Date: 2026-12-01\n\n{body}");
        let patch = MutationPatch {
            status: Some(AdrStatus::Accepted),
            date: Some("2026-12-12".to_string()),
            add_supersedes: vec!["0001".to_string()],
            ..Default::default()
        };
        let updated = apply_patch(&v1, FormatVersion::V1Madr2, &patch).expect("patch v1");
        assert!(updated.starts_with(
            "# Use Foo\n\n* Status: accepted\n* Supersedes: ADR-0001\n* Date: 2026-12-12\n\n"
        ));
        assert!(updated.ends_with(body), "body changed:\n{updated}");
    }

    /// Applies an accept-style patch to a v1 record and returns (header, body) split
    /// at `body`, asserting the body came through byte-identical.
    fn accept_v1_keeps_body(header: &str, body: &str) -> String {
        let v1 = format!("{header}{body}");
        let patch = MutationPatch {
            status: Some(AdrStatus::Accepted),
            date: Some("2026-12-12".to_string()),
            ..Default::default()
        };
        let updated = apply_patch(&v1, FormatVersion::V1Madr2, &patch).expect("patch v1");
        assert!(updated.ends_with(body), "body changed:\n{updated}");
        updated[..updated.len() - body.len()].to_string()
    }

    // Issue #52: a Setext section heading ends the header region like `##` does.
    #[test]
    fn v1_patch_leaves_body_under_setext_heading_untouched() {
        let header = accept_v1_keeps_body(
            "# Use Foo\n\n* Status: proposed\n* Date: 2026-12-01\n\n",
            "Context\n-------\n\n* Status: example in body\n* Date: 2024-01-01\n",
        );
        assert_eq!(
            header,
            "# Use Foo\n\n* Status: accepted\n* Date: 2026-12-12\n\n"
        );
    }

    // Issue #52: a `##` line inside a fence in the header is not a section boundary.
    #[test]
    fn v1_patch_ignores_heading_lookalike_inside_fence() {
        let header = accept_v1_keeps_body(
            "# Use Foo\n\n```\n## not a heading\n```\n\n* Status: proposed\n* Date: 2026-12-01\n\n",
            "## Context\n\n* Status: example\n",
        );
        assert!(
            header.contains("* Status: accepted\n* Date: 2026-12-12"),
            "{header}"
        );
    }

    // Issue #6.4: unknown frontmatter fields survive and CRLF stays CRLF.
    #[test]
    fn v2_patch_preserves_custom_fields_and_crlf() {
        let v2 = "---\r\nstatus: proposed\r\ndate: 2026-12-01\r\ncustom_field: hello\r\nnested:\r\n  key: [1, 2]\r\n---\r\n\r\n# Use Bar\r\n\r\nBody.\r\n";
        let patch = MutationPatch {
            status: Some(AdrStatus::Accepted),
            date: Some("2026-12-12".to_string()),
            ..Default::default()
        };
        let updated = apply_patch(v2, FormatVersion::V2Frontmatter, &patch).expect("patch v2");
        assert!(updated.contains("custom_field: hello"), "{updated}");
        assert!(updated.contains("nested:"), "{updated}");
        assert!(
            !updated.replace("\r\n", "").contains('\n'),
            "mixed EOL: {updated:?}"
        );
        let reparsed = parse_adr_str(&updated, "docs/adr/0001-use-bar.md").expect("reparse");
        assert_eq!(reparsed.frontmatter.status, AdrStatus::Accepted);
        assert_eq!(reparsed.frontmatter.date, "2026-12-12");
        assert!(updated.ends_with("# Use Bar\r\n\r\nBody.\r\n"));
    }

    #[test]
    fn migrate_v1_to_v2_preserves_metadata_and_strips_legacy_bullets() {
        let v1 = "# Adopt Tooling\n\n* Status: accepted\n* Deciders: Alice, Bob\n* Date: 2026-05-01\n\n## Context\n\nOriginal prose.\n";
        let migrated = migrate_v1_to_v2(v1, "docs/adr/0001-adopt-tooling.md").expect("migrate");
        assert!(has_frontmatter_prefix(&migrated));
        assert!(!migrated.contains("* Status:"));
        let reparsed =
            parse_adr_str(&migrated, "docs/adr/0001-adopt-tooling.md").expect("valid v2");
        assert_eq!(reparsed.format_version, FormatVersion::V2Frontmatter);
        assert_eq!(reparsed.frontmatter.status, AdrStatus::Accepted);
        assert_eq!(reparsed.frontmatter.deciders, vec!["Alice", "Bob"]);
        assert_eq!(reparsed.sections[0].body_markdown, "Original prose.");
    }

    #[test]
    fn atomic_write_persists_cleanly_in_directory() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("0001-test.md");
        atomic_write_str(&file, "hello adrkeep\n").expect("atomic write");
        assert_eq!(
            std::fs::read_to_string(&file).expect("read"),
            "hello adrkeep\n"
        );
    }
}

#[cfg(test)]
mod patch_tests {
    use super::*;

    const V1: &str = "# Old Title\n\n* Status: accepted\n* Date: 2024-01-01\n* Supersedes: ADR-0001\n\n## Context\n\nBody.\n";
    const V2: &str = "---\nstatus: accepted\ndate: 2024-01-01\nsupersedes:\n  - \"0004\"\ncustom_key: keep\n---\n\n# Old Title\n\nBody.\n";

    #[test]
    fn v1_deprecation_supersession_and_titles() {
        let out = apply_patch(
            V1,
            FormatVersion::V1Madr2,
            &MutationPatch {
                status: Some(AdrStatus::Deprecated),
                deprecation_reason: Some(" obsolete ".into()),
                add_supersedes: vec!["0001".into(), "0002".into()],
                title: Some("New Title".into()),
                ..MutationPatch::default()
            },
        )
        .expect("patch");
        assert!(out.contains("deprecated: obsolete"), "{out}");
        assert!(
            out.contains("ADR-0001") && out.contains("ADR-0002"),
            "{out}"
        );
        assert!(
            out.contains("# New Title") && out.ends_with("Body.\n"),
            "{out}"
        );

        let out = apply_patch(
            V1,
            FormatVersion::V1Madr2,
            &MutationPatch {
                status: Some(AdrStatus::Superseded),
                superseded_by: Some("0009".into()),
                ..MutationPatch::default()
            },
        )
        .expect("patch");
        assert!(out.contains("superseded by ADR-0009"), "{out}");

        let crlf = V1.replace('\n', "\r\n");
        let out = apply_patch(
            &crlf,
            FormatVersion::V1Madr2,
            &MutationPatch {
                date: Some("2025-02-02".into()),
                ..MutationPatch::default()
            },
        )
        .expect("patch");
        assert!(out.contains("\r\n") && out.contains("accepted"), "{out}");
    }

    #[test]
    fn v2_patch_keeps_unknown_keys_and_dedupes_supersedes() {
        let out = apply_patch(
            V2,
            FormatVersion::V2Frontmatter,
            &MutationPatch {
                status: Some(AdrStatus::Deprecated),
                date: Some("2025-03-03".into()),
                add_supersedes: vec!["0004".into(), "0004".into()],
                deprecation_reason: Some("why".into()),
                superseded_by: Some("0005".into()),
                title: Some("Renamed".into()),
            },
        )
        .expect("patch");
        assert!(out.contains("custom_key: keep"), "{out}");
        assert_eq!(
            out.matches("'0004'").count()
                + out.matches("\"0004\"").count()
                + out.matches("- 0004").count(),
            1,
            "{out}"
        );
        assert!(
            out.contains("deprecation_reason: why") && out.contains("# Renamed"),
            "{out}"
        );

        let err = apply_patch(
            V2,
            FormatVersion::V2Frontmatter,
            &MutationPatch {
                date: Some("2025-13-40".into()),
                ..MutationPatch::default()
            },
        );
        assert!(err.is_err());
        let bad = "---\nstatus: [unclosed\n---\n# T\n";
        assert!(apply_patch(bad, FormatVersion::V2Frontmatter, &MutationPatch::default()).is_err());

        let crlf = V2.replace('\n', "\r\n");
        let out = apply_patch(
            &crlf,
            FormatVersion::V2Frontmatter,
            &MutationPatch::default(),
        )
        .expect("patch");
        assert!(!out.replace("\r\n", "").contains('\n'), "{out:?}");
    }
}
