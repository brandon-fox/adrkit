//! Repository-wide `.gitignore`-aware file walker for `ADR010` and `ADR011`.
//!
//! Uses `ignore::WalkBuilder` and `globset` in a single filesystem pass to verify
//! that frontmatter `affects:` globs match at least one active file (`ADR010`) and
//! that source comments referencing `ADR-NNNN` do not point to rejected,
//! deprecated, superseded, or nonexistent records (`ADR011`).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use globset::{Glob, GlobMatcher};
use ignore::WalkBuilder;

use crate::config::ResolvedConfig;
use crate::lifecycle::rel_path;
use crate::models::{AdrRecord, AdrStatus, AuditFinding, AuditSeverity};

use super::rules::{finding, is_record_grandfathered, ParsedAuditDoc};

// Cap per-file reads for citation scanning so large generated/vendored assets do
// not slow down audits or inflate memory usage.
const MAX_CITATION_SCAN_BYTES: u64 = 512 * 1024;

pub(crate) struct RepoScanResult {
    pub(crate) scanned_source_files: usize,
    pub(crate) findings: Vec<AuditFinding>,
}

struct CompiledScope<'a> {
    doc: &'a ParsedAuditDoc,
    pattern: &'a str,
    matcher: GlobMatcher,
    matched: bool,
}

// Exclude ADR records themselves, BDD/SDD spec fixtures, tests, and top-level
// README/CHANGELOG prose so example IDs in test fixtures do not trigger ADR011.
fn is_source_file_for_citations(rel: &str, records_dir: &str) -> bool {
    let norm_records = records_dir.trim_matches('/');
    if !norm_records.is_empty()
        && (rel == norm_records || rel.starts_with(&format!("{norm_records}/")))
    {
        return false;
    }
    !(rel.starts_with("tests/")
        || rel.starts_with("openspec/")
        || rel.starts_with("specs/")
        || rel.starts_with("schemas/")
        || rel == "README.md"
        || rel == "CHANGELOG.md")
}

fn is_citation_comment_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("//")
        || trimmed.starts_with('#')
        || trimmed.starts_with("/*")
        || trimmed.starts_with('*')
        || trimmed.starts_with("--")
        || trimmed.starts_with("<!--")
        || line.contains("// ADR-")
        || line.contains("# ADR-")
        || line.contains("/* ADR-")
}

fn extract_adr_citations(line: &str) -> Vec<String> {
    let bytes = line.as_bytes();
    let mut ids = Vec::new();
    let mut pos = 0usize;
    while let Some(offset) = line[pos..].find("ADR-") {
        let idx = pos + offset;
        let id_start = idx + 4;
        if id_start + 4 <= bytes.len() {
            let digits = &bytes[id_start..id_start + 4];
            let next_ok = id_start + 4 == bytes.len() || !bytes[id_start + 4].is_ascii_digit();
            if next_ok && digits.iter().all(u8::is_ascii_digit) {
                if let Ok(id) = String::from_utf8(digits.to_vec()) {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
        }
        pos = id_start;
    }
    ids
}

fn scan_file_citations(
    rel: &str,
    text: &str,
    by_id: &BTreeMap<&str, &AdrRecord>,
    out: &mut Vec<AuditFinding>,
) {
    let is_rust = rel.ends_with(".rs");
    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        // Stop scanning Rust files once inline `#[cfg(test)]` modules start so
        // synthetic unit-test fixtures are not flagged as production ADR citations.
        if is_rust && trimmed == "#[cfg(test)]" {
            break;
        }
        if !line.contains("ADR-") || !is_citation_comment_line(line) {
            continue;
        }
        let line_num = idx + 1;
        for id in extract_adr_citations(line) {
            match by_id.get(id.as_str()) {
                None => out.push(AuditFinding {
                    rule_id: "ADR011".to_string(),
                    severity: AuditSeverity::Warning,
                    file_path: rel.to_string(),
                    adr_id: Some(id.clone()),
                    line_start: line_num,
                    line_end: line_num,
                    is_grandfathered: false,
                    message: format!("Source comment cites missing ADR-{id}."),
                    remediation_hint: "Update or remove the stale ADR reference in source code."
                        .to_string(),
                }),
                Some(rec)
                    if matches!(
                        rec.frontmatter.status,
                        AdrStatus::Rejected | AdrStatus::Deprecated | AdrStatus::Superseded
                    ) =>
                {
                    let extra = match rec.frontmatter.superseded_by {
                        Some(ref next) => format!(" (superseded by ADR-{next})"),
                        None => String::new(),
                    };
                    out.push(AuditFinding {
                        rule_id: "ADR011".to_string(),
                        severity: AuditSeverity::Warning,
                        file_path: rel.to_string(),
                        adr_id: Some(id.clone()),
                        line_start: line_num,
                        line_end: line_num,
                        is_grandfathered: false,
                        message: format!(
                            "Source comment cites {} ADR-{id}{extra}.",
                            rec.frontmatter.status.as_str()
                        ),
                        remediation_hint:
                            "Review source code against the superseding or active ADR.".to_string(),
                    });
                }
                Some(_) => {}
            }
        }
    }
}

pub(crate) fn scan_repo_globs_and_citations(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    docs: &[ParsedAuditDoc],
) -> RepoScanResult {
    let mut scopes = Vec::new();
    for doc in docs {
        for pat in &doc.record.frontmatter.affects {
            if let Ok(glob) = Glob::new(pat) {
                scopes.push(CompiledScope {
                    doc,
                    pattern: pat.as_str(),
                    matcher: glob.compile_matcher(),
                    matched: false,
                });
            }
        }
    }

    let by_id: BTreeMap<&str, &AdrRecord> = docs
        .iter()
        .filter_map(|d| d.record.numeric_id.as_deref().map(|id| (id, &d.record)))
        .collect();

    let mut scanned_source_files = 0usize;
    let mut findings = Vec::new();

    // Respect `.gitignore` / `.ignore` rules via `WalkBuilder` and skip `.git/`.
    let walker = WalkBuilder::new(repo_root)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build();

    for entry in walker.flatten() {
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let path = entry.path();
        let rel = rel_path(repo_root, path);

        for scope in &mut scopes {
            if !scope.matched && scope.matcher.is_match(rel.as_str()) {
                scope.matched = true;
            }
        }

        if cfg.scan_code_refs && is_source_file_for_citations(&rel, &cfg.records_dir) {
            if let Ok(meta) = entry.metadata() {
                if meta.len() > MAX_CITATION_SCAN_BYTES {
                    continue;
                }
            }
            if let Ok(text) = fs::read_to_string(path) {
                scanned_source_files += 1;
                if text.contains("ADR-") {
                    scan_file_citations(&rel, &text, &by_id, &mut findings);
                }
            }
        }
    }

    for scope in scopes {
        if !scope.matched {
            let line = scope
                .doc
                .yaml_key_line("affects", scope.doc.yaml_start_line);
            let grandfathered = is_record_grandfathered(&scope.doc.record, cfg);
            findings.push(finding(
                "ADR010",
                AuditSeverity::Warning,
                &scope.doc.record,
                line,
                grandfathered,
                format!(
                    "Dead affects glob '{}' matches zero non-ignored repository files.",
                    scope.pattern
                ),
                "Update frontmatter affects globs to match active repository paths.",
            ));
        }
    }

    RepoScanResult {
        scanned_source_files,
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::is_source_file_for_citations;

    #[test]
    fn citation_scan_excludes_openspec_and_metadata_directories() {
        assert!(!is_source_file_for_citations(
            "openspec/specs/dual-parser/spec.md",
            "docs/adr"
        ));
        assert!(!is_source_file_for_citations(
            "openspec/changes/add-feature/specs/dual-parser/spec.md",
            "docs/adr"
        ));
        assert!(!is_source_file_for_citations(
            "docs/adr/0001-init.md",
            "docs/adr"
        ));
        assert!(!is_source_file_for_citations(
            "tests/features/m0.feature",
            "docs/adr"
        ));
        assert!(is_source_file_for_citations(
            "crates/adrkeep-core/src/lib.rs",
            "docs/adr"
        ));
        assert!(is_source_file_for_citations("docs/SPEC.md", "docs/adr"));
    }
}
