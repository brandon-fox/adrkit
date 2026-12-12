//! Dual Format v1 (`MADR 2.1.2`) and Format v2 (`YAML` frontmatter) ADR parser and writer.
//!
//! Format detection is automatic per file: documents beginning with `---\n` or `---\r\n`
//! route to [`crate::parser::frontmatter_v2::parse_v2_record`], while all others route to
//! [`crate::parser::madr_v1::parse_v1_record`].

pub mod frontmatter_v2;
pub mod lines;
pub mod madr_v1;
pub mod markdown;
pub mod writer;

use std::fs;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::models::{AdrRecord, AuditSeverity, Diagnostic};

use frontmatter_v2::{has_frontmatter_prefix, parse_v2_record};
use lines::parse_filename_identity;
use madr_v1::parse_v1_record;

/// Errors raised while discovering, reading, resolving, or parsing ADR files.
#[derive(Debug, Error)]
pub enum ParseError {
    /// Filesystem read failure when opening an ADR file or scanning `records_dir`.
    #[error("failed to read ADR file '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// No ADR file matched the caller's numeric ID, stem, slug, or path query.
    #[error("could not find ADR matching '{query}' in '{records_dir}'")]
    NotFound { query: String, records_dir: String },
    /// Multiple ADR files matched the caller's query (e.g. duplicate stems/IDs).
    #[error("query '{query}' matched multiple ADRs: {}", matches.join(", "))]
    AmbiguousTarget { query: String, matches: Vec<String> },
    /// Structural or core metadata defect (`ADR003`) with exact 1-indexed line bounds.
    #[error("ADR003 in '{file_path}' at line {line_start}: {message}")]
    Adr003 {
        file_path: String,
        line_start: usize,
        line_end: usize,
        message: String,
        remediation_hint: String,
    },
}

impl ParseError {
    /// Constructs a single-line `ADR003` parse error clamped to line >= 1.
    pub fn adr003(
        file_path: impl Into<String>,
        line: usize,
        message: impl Into<String>,
        remediation_hint: impl Into<String>,
    ) -> Self {
        let clamped = line.max(1);
        Self::Adr003 {
            file_path: file_path.into(),
            line_start: clamped,
            line_end: clamped,
            message: message.into(),
            remediation_hint: remediation_hint.into(),
        }
    }

    /// Maps parse errors to CLI exit codes (`1` for `ADR003` data errors, `2` for usage/I/O errors).
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Adr003 { .. } => 1,
            Self::Io { .. } | Self::NotFound { .. } | Self::AmbiguousTarget { .. } => 2,
        }
    }

    /// Converts this error into a structured [`Diagnostic`] for `--json` envelopes.
    pub fn to_diagnostic(&self) -> Diagnostic {
        match self {
            Self::Adr003 {
                file_path,
                line_start,
                line_end,
                message,
                remediation_hint,
            } => Diagnostic {
                code: "ADR003".to_string(),
                severity: AuditSeverity::Error,
                file_path: Some(file_path.clone()),
                line_start: Some(*line_start),
                line_end: Some(*line_end),
                message: message.clone(),
                remediation_hint: Some(remediation_hint.clone()),
            },
            Self::NotFound { query, .. } => Diagnostic {
                code: "ADR_NOT_FOUND".to_string(),
                severity: AuditSeverity::Error,
                file_path: None,
                line_start: None,
                line_end: None,
                message: self.to_string(),
                remediation_hint: Some(format!(
                    "Run `adr list --json` to inspect valid ADR IDs and filenames instead of '{query}'."
                )),
            },
            Self::AmbiguousTarget { .. } => Diagnostic {
                code: "AMBIGUOUS_ADR_TARGET".to_string(),
                severity: AuditSeverity::Error,
                file_path: None,
                line_start: None,
                line_end: None,
                message: self.to_string(),
                remediation_hint: Some(
                    "Provide a full 4-digit ID, filename stem, or file path.".to_string(),
                ),
            },
            Self::Io { path, .. } => Diagnostic {
                code: "IO_ERROR".to_string(),
                severity: AuditSeverity::Error,
                file_path: Some(path.clone()),
                line_start: None,
                line_end: None,
                message: self.to_string(),
                remediation_hint: Some("Verify the file path exists and is readable UTF-8.".to_string()),
            },
        }
    }
}

/// Parses an in-memory ADR Markdown document, auto-detecting Format v2 vs Format v1.
pub fn parse_adr_str(content: &str, file_path: &str) -> Result<AdrRecord, ParseError> {
    if has_frontmatter_prefix(content) {
        parse_v2_record(content, file_path)
    } else {
        parse_v1_record(content, file_path)
    }
}

/// Reads and parses an ADR file on disk, normalizing `file_path` relative to `repo_root`.
pub fn parse_adr_file(repo_root: &Path, path: &Path) -> Result<AdrRecord, ParseError> {
    let raw = fs::read_to_string(path).map_err(|source| ParseError::Io {
        path: path.display().to_string(),
        source,
    })?;
    let rel = path
        .strip_prefix(repo_root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/");
    parse_adr_str(&raw, &rel)
}

/// Lists sorted ADR `*.md` paths inside `records_dir`, skipping non-ADR helper files
/// (`index.md`, `README.md`, and `template.md`).
///
/// Returns an empty `Vec` when `records_dir` does not exist yet.
pub fn discover_adr_files(records_dir: &Path) -> Result<Vec<PathBuf>, std::io::Error> {
    if !records_dir.exists() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(records_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !ext.eq_ignore_ascii_case("md") {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(name.as_str(), "index.md" | "readme.md" | "template.md") {
            continue;
        }
        files.push(path);
    }
    files.sort();
    Ok(files)
}

fn normalize_numeric_query(query: &str) -> Option<String> {
    let trimmed = query.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let num: u32 = trimmed.parse().ok()?;
    if num > 9999 {
        return None;
    }
    Some(format!("{num:04}"))
}

/// Resolves a user/agent ADR query to a concrete file inside `repo_root` / `records_dir`.
///
/// Resolution order:
/// 1. Direct file path relative to `repo_root` or `records_dir`.
/// 2. 4-digit numeric ID match (supporting shorthand integers like `"42"` -> `"0042"`).
/// 3. Case-insensitive filename stem or slug match.
pub fn resolve_adr_target(
    repo_root: &Path,
    records_dir: &Path,
    query: &str,
) -> Result<PathBuf, ParseError> {
    let trimmed = query.trim();
    let direct_repo = repo_root.join(trimmed);
    if direct_repo.is_file() {
        return Ok(direct_repo);
    }
    let direct_records = records_dir.join(trimmed);
    if direct_records.is_file() {
        return Ok(direct_records);
    }

    let candidates = discover_adr_files(records_dir).map_err(|source| ParseError::Io {
        path: records_dir.display().to_string(),
        source,
    })?;

    let target_num = normalize_numeric_query(trimmed);
    let mut matches = Vec::new();

    for path in candidates {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let (num_id, _, slug) = parse_filename_identity(&path);
        let num_hit = target_num.is_some() && num_id == target_num;
        let stem_hit = stem.eq_ignore_ascii_case(trimmed) || slug.eq_ignore_ascii_case(trimmed);
        if num_hit || stem_hit {
            matches.push(path);
        }
    }

    match matches.len() {
        0 => Err(ParseError::NotFound {
            query: trimmed.to_string(),
            records_dir: records_dir.display().to_string(),
        }),
        1 => Ok(matches.remove(0)),
        _ => Err(ParseError::AmbiguousTarget {
            query: trimmed.to_string(),
            matches: matches.iter().map(|p| p.display().to_string()).collect(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AdrStatus, FormatVersion};
    use proptest::prelude::*;
    use tempfile::TempDir;
    use writer::{apply_patch, MutationPatch};

    #[test]
    fn resolve_target_handles_numeric_shorthand_stem_and_path() {
        let dir = TempDir::new().expect("tempdir");
        let adr_dir = dir.path().join("docs/adr");
        fs::create_dir_all(&adr_dir).expect("mkdir");
        fs::write(adr_dir.join("0042-use-rust.md"), "# Use Rust\n").expect("write");
        fs::write(adr_dir.join("XXXX-draft-thing.md"), "# Draft Thing\n").expect("write");
        fs::write(adr_dir.join("index.md"), "# Index\n").expect("write");

        let by_short = resolve_adr_target(dir.path(), &adr_dir, "42").expect("resolve 42");
        assert!(by_short.ends_with("0042-use-rust.md"));

        let by_stem =
            resolve_adr_target(dir.path(), &adr_dir, "XXXX-draft-thing").expect("resolve stem");
        assert!(by_stem.ends_with("XXXX-draft-thing.md"));

        let discovered = discover_adr_files(&adr_dir).expect("discover");
        assert_eq!(discovered.len(), 2);
    }

    proptest! {
        #[test]
        fn v2_patch_and_reparse_roundtrip_preserves_title_and_status(
            raw_title in "[A-Za-z0-9][A-Za-z0-9 ]{2,25}",
            body_line in "[A-Za-z0-9 ,.]{5,40}",
        ) {
            let title = raw_title.trim().to_string();
            let doc = format!(
                "---\nstatus: proposed\ndate: 2026-01-10\n---\n\n# {title}\n\n## Context\n\n{body_line}\n"
            );
            let patch = MutationPatch {
                status: Some(AdrStatus::Accepted),
                date: Some("2026-12-11".to_string()),
                ..Default::default()
            };
            let mutated = apply_patch(&doc, FormatVersion::V2Frontmatter, &patch).expect("patch");
            let parsed = parse_adr_str(&mutated, "docs/adr/0001-test.md").expect("reparse");
            prop_assert_eq!(parsed.title, title);
            prop_assert_eq!(parsed.frontmatter.status, AdrStatus::Accepted);
            prop_assert_eq!(parsed.frontmatter.date, "2026-12-11");
            prop_assert_eq!(parsed.sections[0].body_markdown.as_str(), body_line.trim());
        }
    }
}
