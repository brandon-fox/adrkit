use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::config::ResolvedConfig;
use crate::models::{AdrRecord, AdrStatus, AuditSeverity, Diagnostic};
use crate::parser::{discover_adr_files, parse_adr_file};

use super::dag::SupersessionGraph;
use super::LifecycleError;

fn make_diag(
    code: &str,
    file_path: Option<String>,
    line: Option<usize>,
    message: impl Into<String>,
    hint: impl Into<String>,
) -> Diagnostic {
    Diagnostic {
        code: code.to_string(),
        severity: AuditSeverity::Error,
        file_path,
        line_start: line,
        line_end: line,
        message: message.into(),
        remediation_hint: Some(hint.into()),
    }
}

fn check_duplicate_ids(records: &[AdrRecord], out: &mut Vec<Diagnostic>) {
    let mut by_id: BTreeMap<&str, Vec<&AdrRecord>> = BTreeMap::new();
    for rec in records {
        if let Some(ref id) = rec.numeric_id {
            by_id.entry(id.as_str()).or_default().push(rec);
        }
    }
    for (id, group) in by_id {
        if group.len() > 1 {
            for rec in group {
                out.push(make_diag(
                    "ADR001",
                    Some(rec.file_path.clone()),
                    Some(1),
                    format!("Duplicate numeric ADR ID '{id}'."),
                    "Assign unique sequential 4-digit IDs to each ADR file.",
                ));
            }
        }
    }
}

fn check_prefix_status_and_pre_merge(
    records: &[AdrRecord],
    pre_merge: bool,
    out: &mut Vec<Diagnostic>,
) {
    for rec in records {
        if rec.is_draft_xxxx && rec.frontmatter.status != AdrStatus::Proposed {
            out.push(make_diag(
                "ADR002",
                Some(rec.file_path.clone()),
                Some(1),
                format!(
                    "Draft XXXX filename has non-proposed status '{}'.",
                    rec.frontmatter.status.as_str()
                ),
                "Run `adrkeep accept` or `adrkeep reject` to promote this ADR to a numbered ID.",
            ));
        }
        if pre_merge && (rec.is_draft_xxxx || rec.frontmatter.status == AdrStatus::Proposed) {
            out.push(make_diag(
                "ADR006",
                Some(rec.file_path.clone()),
                Some(1),
                "Proposed or XXXX draft ADR cannot be merged onto a protected branch.",
                "Run `adrkeep accept` or `adrkeep reject` before merging.",
            ));
        }
    }
}

fn check_supersession_links(records: &[AdrRecord], out: &mut Vec<Diagnostic>) {
    let by_id: BTreeMap<&str, &AdrRecord> = records
        .iter()
        .filter_map(|r| r.numeric_id.as_deref().map(|id| (id, r)))
        .collect();

    for rec in records {
        if let Some(ref sup_by) = rec.frontmatter.superseded_by {
            match by_id.get(sup_by.as_str()) {
                None => out.push(make_diag(
                    "ADR009",
                    Some(rec.file_path.clone()),
                    Some(1),
                    format!("Broken superseded_by reference to unknown ADR '{sup_by}'."),
                    "Point superseded_by to an existing numbered ADR.",
                )),
                Some(successor) => {
                    if let Some(ref cur_id) = rec.numeric_id {
                        if !successor.frontmatter.supersedes.contains(cur_id) {
                            out.push(make_diag(
                                "ADR009",
                                Some(rec.file_path.clone()),
                                Some(1),
                                format!(
                                    "Asymmetric supersession: ADR '{cur_id}' lists superseded_by '{sup_by}', but '{sup_by}' omits '{cur_id}' in supersedes."
                                ),
                                "Run `adrkeep supersede` to repair reciprocal links.",
                            ));
                        }
                    }
                }
            }
        }
        for old_id in &rec.frontmatter.supersedes {
            if !by_id.contains_key(old_id.as_str()) {
                out.push(make_diag(
                    "ADR009",
                    Some(rec.file_path.clone()),
                    Some(1),
                    format!("Broken supersedes reference to unknown ADR '{old_id}'."),
                    "Ensure the superseded ADR ID exists in records_dir.",
                ));
            }
        }
    }

    let graph = SupersessionGraph::from_records(records);
    let mut seen_cycles = BTreeSet::new();
    for cycle in graph.find_cycles() {
        if seen_cycles.insert(cycle.clone()) {
            out.push(make_diag(
                "ADR009",
                None,
                None,
                format!("Cyclic supersession detected: {cycle}"),
                "Break the cycle in frontmatter supersedes / superseded_by links.",
            ));
        }
    }
}

pub fn run_baseline_audit(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    pre_merge: bool,
) -> Result<Vec<Diagnostic>, LifecycleError> {
    let records_dir = repo_root.join(&cfg.records_dir);
    let paths = discover_adr_files(&records_dir).map_err(|source| LifecycleError::Io {
        path: records_dir.display().to_string(),
        source,
    })?;

    let mut records = Vec::new();
    let mut diagnostics = Vec::new();
    for path in paths {
        match parse_adr_file(repo_root, &path) {
            Ok(rec) => records.push(rec),
            Err(err) => diagnostics.push(err.to_diagnostic()),
        }
    }

    check_duplicate_ids(&records, &mut diagnostics);
    check_prefix_status_and_pre_merge(&records, pre_merge, &mut diagnostics);
    check_supersession_links(&records, &mut diagnostics);

    Ok(diagnostics)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn compat_allows_xxxx_while_pre_merge_blocks_with_adr006() {
        let dir = TempDir::new().expect("tempdir");
        let adr_dir = dir.path().join("docs/adr");
        fs::create_dir_all(&adr_dir).expect("mkdir");
        fs::write(
            adr_dir.join("XXXX-draft.md"),
            "---\nstatus: proposed\ndate: 2026-02-01\n---\n\n# Draft\n\n## Context\n\nPending.\n",
        )
        .expect("write draft");

        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        let compat = run_baseline_audit(dir.path(), &cfg, false).expect("compat");
        assert!(compat.is_empty());

        let pre_merge = run_baseline_audit(dir.path(), &cfg, true).expect("pre-merge");
        assert_eq!(pre_merge.len(), 1);
        assert_eq!(pre_merge[0].code, "ADR006");
    }
}
