//! Governance audit engine implementing rules `ADR001`–`ADR011`.
//!
//! # Execution Pipeline
//!
//! 1. Optional auto-fix pass (`AuditOptions::fix`): calls [`crate::lifecycle::sync_filenames`] to resolve `ADR002` slug drift.
//! 2. Discovers and parses all ADRs under `<records_dir>` (converting any `ADR003` parse failures directly into findings).
//! 3. Evaluates cross-record rules (`ADR001` duplicate IDs, `ADR009` supersession links/DAG cycles).
//! 4. Evaluates per-record rules (`ADR002`, `ADR004`, `ADR005`, `ADR006`, `ADR007`, `ADR008`), applying
//!    `strict_after_id` / `strict_after_date` grandfathering watermarks.
//! 5. Walks non-ignored repository files via `ignore` to check `affects:` globs (`ADR010`) and
//!    in-code `ADR-NNNN` comments (`ADR011`), skipped under `AuditMode::CompatPyadr`.

pub mod repo_scan;
pub mod reporters;
pub mod rules;

use std::fs;
use std::path::Path;

use crate::dates::{self, Date};

use crate::config::ResolvedConfig;
use crate::lifecycle::{rel_path, sync_filenames, LifecycleError};
use crate::models::{AuditFinding, AuditMode, AuditReport, AuditSeverity};
use crate::parser::{discover_adr_files, parse_adr_file};

use repo_scan::scan_repo_globs_and_citations;
use rules::{
    check_adr002, check_adr006, check_duplicate_ids, check_record_archetype_placeholders_and_dates,
    check_supersession_links, ParsedAuditDoc,
};

/// Options configuring an [`run_audit`] pass.
#[derive(Debug, Clone, Copy)]
pub struct AuditOptions {
    /// Execution mode (`Full`, `PreMerge`, or `CompatPyadr`).
    pub mode: AuditMode,
    /// When `true`, repairs `ADR002` filename/title-slug drift before auditing.
    pub fix: bool,
    /// Optional clock override for deterministic `ADR007`/`ADR008` unit testing.
    pub today: Option<Date>,
}

impl Default for AuditOptions {
    fn default() -> Self {
        Self {
            mode: AuditMode::Full,
            fix: false,
            today: None,
        }
    }
}

/// Audits all ADR records and (unless `CompatPyadr`) repository source files against `ADR001`–`ADR011`.
///
/// Grandfathered findings stay in `AuditReport::findings` with `is_grandfathered = true`
/// for transparency while being excluded from `error_count` and `warning_count`.
pub fn run_audit(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    opts: &AuditOptions,
) -> Result<AuditReport, LifecycleError> {
    let mut fixed_files = Vec::new();
    if opts.fix {
        let sync_rep = sync_filenames(repo_root, cfg)?;
        fixed_files = sync_rep.affected_files;
    }

    let records_dir = repo_root.join(&cfg.records_dir);
    let paths = discover_adr_files(&records_dir).map_err(|source| LifecycleError::Io {
        path: records_dir.display().to_string(),
        source,
    })?;

    let mut docs = Vec::new();
    let mut findings = Vec::new();
    for path in paths {
        let rel = rel_path(repo_root, &path);
        let raw = fs::read_to_string(&path).map_err(|source| LifecycleError::Io {
            path: rel.clone(),
            source,
        })?;
        match parse_adr_file(repo_root, &path) {
            Ok(rec) => docs.push(ParsedAuditDoc::from_raw(rec, raw)),
            Err(err) => {
                let diag = err.to_diagnostic();
                findings.push(AuditFinding {
                    rule_id: diag.code,
                    severity: diag.severity,
                    file_path: diag.file_path.unwrap_or(rel),
                    adr_id: None,
                    line_start: diag.line_start.unwrap_or(1).max(1),
                    line_end: diag.line_end.unwrap_or(1).max(1),
                    is_grandfathered: false,
                    message: diag.message,
                    remediation_hint: diag
                        .remediation_hint
                        .unwrap_or_else(|| "Fix ADR formatting error.".to_string()),
                });
            }
        }
    }

    let today = opts.today.unwrap_or_else(dates::today);
    let is_compat = opts.mode == AuditMode::CompatPyadr;
    let is_pre_merge = opts.mode == AuditMode::PreMerge;

    check_duplicate_ids(&docs, &mut findings);
    check_supersession_links(&docs, &mut findings);

    for doc in &docs {
        check_adr002(doc, cfg, !is_compat, &mut findings);
        if is_pre_merge {
            check_adr006(doc, &mut findings);
        }
        if !is_compat {
            check_record_archetype_placeholders_and_dates(
                repo_root,
                cfg,
                doc,
                today,
                &mut findings,
            );
        }
    }

    let scanned_source_files = if is_compat {
        0
    } else {
        let scan = scan_repo_globs_and_citations(repo_root, cfg, &docs);
        findings.extend(scan.findings);
        scan.scanned_source_files
    };

    findings.sort_by(|a, b| {
        a.file_path
            .cmp(&b.file_path)
            .then(a.line_start.cmp(&b.line_start))
            .then(a.rule_id.cmp(&b.rule_id))
    });

    // Grandfathered findings are recorded for audit visibility but never fail CI gates.
    let error_count = findings
        .iter()
        .filter(|f| !f.is_grandfathered && f.severity == AuditSeverity::Error)
        .count();
    let warning_count = findings
        .iter()
        .filter(|f| !f.is_grandfathered && f.severity == AuditSeverity::Warning)
        .count();
    let grandfathered_count = findings.iter().filter(|f| f.is_grandfathered).count();

    Ok(AuditReport {
        mode: opts.mode,
        records_dir: cfg.records_dir.clone(),
        checked_records: docs.len(),
        scanned_source_files,
        error_count,
        warning_count,
        grandfathered_count,
        fixed_files,
        findings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::reporters::{render_audit_github, render_audit_sarif};
    use std::collections::BTreeMap;
    use tempfile::TempDir;

    #[test]
    fn grandfathering_suppresses_old_ids_and_dates_while_flagging_new_records() {
        let dir = TempDir::new().expect("tempdir");
        fs::write(
            dir.path().join(".adr.toml"),
            "records_dir = \"docs/adr\"\n[audit]\nenforce_strict_after_id = 45\n",
        )
        .expect("write .adr.toml");
        let adr_dir = dir.path().join("docs/adr");
        fs::create_dir_all(&adr_dir).expect("mkdir");
        fs::write(
            adr_dir.join("0010-old-legacy.md"),
            "# Old Legacy\n\n* Status: accepted\n* Date: 2022-01-01\n\n## Notes\n\nTBD item.\n",
        )
        .expect("write 0010");
        fs::write(
            adr_dir.join("0046-new-decision.md"),
            "---\nstatus: accepted\ndate: 2026-12-11\n---\n\n# New Decision\n\n## Context\n\nCtx.\n\n## Decision\n\nTBD here.\n\n## Consequences\n\nConseq.\n",
        )
        .expect("write 0046");

        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        let report = run_audit(dir.path(), &cfg, &AuditOptions::default()).expect("audit");

        assert!(report.grandfathered_count >= 1);
        assert!(report
            .findings
            .iter()
            .any(|f| f.adr_id.as_deref() == Some("0046")
                && f.rule_id == "ADR005"
                && !f.is_grandfathered));
        assert!(!report
            .findings
            .iter()
            .any(|f| f.adr_id.as_deref() == Some("0010")
                && !f.is_grandfathered
                && f.severity == AuditSeverity::Error));
    }

    #[test]
    fn enforces_ttl_expiry_dead_globs_stale_code_citations_and_reporters() {
        let dir = TempDir::new().expect("tempdir");
        let adr_dir = dir.path().join("docs/adr");
        fs::create_dir_all(dir.path().join("src")).expect("mkdir src");
        fs::create_dir_all(&adr_dir).expect("mkdir adr");

        fs::write(
            adr_dir.join("0001-superseded-cache.md"),
            "---\nstatus: superseded\ndate: 2025-01-01\nsuperseded_by: \"0002\"\n---\n\n# Superseded Cache\n\n## Context\n\nC.\n\n## Decision\n\nD.\n\n## Consequences\n\nQ.\n",
        )
        .expect("write 0001");
        fs::write(
            adr_dir.join("0002-new-cache.md"),
            "---\nstatus: accepted\ndate: 2026-01-01\nsupersedes:\n  - \"0001\"\naffects:\n  - \"missing/path/**\"\n---\n\n# New Cache\n\n## Context\n\nC.\n\n## Decision\n\nD.\n\n## Consequences\n\nQ.\n",
        )
        .expect("write 0002");
        fs::write(
            adr_dir.join("0003-expired-waiver.md"),
            "---\nstatus: accepted\ndate: 2025-01-01\narchetype: security-waiver\nreview_after: 2025-03-01\nowners:\n  - \"@sec\"\n---\n\n# Expired Waiver\n\n## Context\n\nC.\n\n## Decision\n\nD.\n\n## Consequences\n\nQ.\n",
        )
        .expect("write 0003");
        fs::write(
            dir.path().join("src/app.rs"),
            "// Per ADR-0001 keep local LRU\npub fn run() {}\n",
        )
        .expect("write src/app.rs");

        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        let report = run_audit(
            dir.path(),
            &cfg,
            &AuditOptions {
                today: Some(jiff::civil::date(2026, 12, 11)),
                ..Default::default()
            },
        )
        .expect("audit");

        let rules: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();
        for expected in ["ADR004", "ADR008", "ADR010", "ADR011"] {
            assert!(rules.contains(&expected), "missing {expected} in {rules:?}");
        }

        let sarif = render_audit_sarif(&report);
        assert_eq!(sarif["version"], "2.1.0");
        assert_eq!(
            sarif["runs"][0]["tool"]["driver"]["rules"]
                .as_array()
                .unwrap()
                .len(),
            11
        );

        let gh = render_audit_github(&report);
        assert!(gh.contains("::error"));
        assert!(gh.contains("::warning"));
    }

    #[test]
    fn audits_200_adrs_quickly_under_full_rule_set() {
        let dir = TempDir::new().expect("tempdir");
        let adr_dir = dir.path().join("docs/adr");
        fs::create_dir_all(&adr_dir).expect("mkdir");
        for i in 1..=200 {
            let body = format!(
                "---\nstatus: accepted\ndate: 2026-06-01\n---\n\n# Decision {i}\n\n## Context\n\nCtx {i}.\n\n## Decision\n\nDec {i}.\n\n## Consequences\n\nCon {i}.\n"
            );
            fs::write(adr_dir.join(format!("{i:04}-decision-{i}.md")), body).expect("write adr");
        }
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        let report = run_audit(dir.path(), &cfg, &AuditOptions::default()).expect("audit");
        assert_eq!(report.checked_records, 200);
        assert_eq!(report.error_count, 0);
    }
}

#[cfg(test)]
mod rule_scenarios {
    use super::*;
    use crate::models::AuditSeverity;
    use std::collections::BTreeMap;
    use tempfile::TempDir;

    fn adr(status: &str, extra: &str, title: &str) -> String {
        format!(
            "---\nstatus: {status}\ndate: 2026-01-01\n{extra}---\n\n# {title}\n\n## Context\n\nC.\n\n## Decision\n\nD.\n\n## Consequences\n\nQ.\n"
        )
    }

    fn audit(files: &[(&str, String)], cfg_toml: &str) -> AuditReport {
        let dir = TempDir::new().expect("tempdir");
        let adr_dir = dir.path().join("docs/adr");
        fs::create_dir_all(&adr_dir).expect("mkdir");
        for (name, body) in files {
            fs::write(adr_dir.join(name), body).expect("write");
        }
        fs::write(dir.path().join(".adr.toml"), cfg_toml).expect("cfg");
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        run_audit(
            dir.path(),
            &cfg,
            &AuditOptions {
                today: Some(jiff::civil::date(2026, 12, 11)),
                mode: AuditMode::PreMerge,
                ..Default::default()
            },
        )
        .expect("audit")
    }

    fn has(report: &AuditReport, rule: &str, needle: &str) -> bool {
        report
            .findings
            .iter()
            .any(|f| f.rule_id == rule && f.message.contains(needle))
    }

    #[test]
    fn duplicate_ids_and_status_filename_mismatches() {
        let r = audit(
            &[
                ("0001-alpha.md", adr("accepted", "", "Alpha")),
                ("0001-beta.md", adr("accepted", "", "Beta")),
                ("0002-gamma.md", adr("proposed", "", "Gamma")),
                ("XXXX-delta.md", adr("accepted", "", "Delta")),
            ],
            "",
        );
        assert!(
            has(&r, "ADR001", "Duplicate numeric ADR ID '0001'"),
            "{r:#?}"
        );
        assert!(has(&r, "ADR002", "still has 'proposed' status"));
        assert!(has(&r, "ADR002", "non-proposed status 'accepted'"));
    }

    #[test]
    fn broken_asymmetric_and_invalid_supersession_links() {
        let r = audit(
            &[
                (
                    "0001-old.md",
                    adr("superseded", "superseded_by: \"0002\"\n", "Old"),
                ),
                ("0002-new.md", adr("rejected", "", "New")),
                (
                    "0003-dangling.md",
                    adr(
                        "superseded",
                        "superseded_by: \"0099\"\nsupersedes:\n  - \"0098\"\n",
                        "Dangling",
                    ),
                ),
            ],
            "",
        );
        assert!(has(&r, "ADR009", "Asymmetric supersession"), "{r:#?}");
        assert!(has(&r, "ADR009", "invalid status 'rejected'"));
        assert!(has(&r, "ADR009", "unknown ADR '0099'"));
        assert!(has(&r, "ADR009", "unknown ADR '0098'"));
    }

    #[test]
    fn supersession_cycles_are_reported() {
        let r = audit(
            &[
                (
                    "0001-a.md",
                    adr(
                        "superseded",
                        "superseded_by: \"0002\"\nsupersedes:\n  - \"0002\"\n",
                        "A",
                    ),
                ),
                (
                    "0002-b.md",
                    adr(
                        "superseded",
                        "superseded_by: \"0001\"\nsupersedes:\n  - \"0001\"\n",
                        "B",
                    ),
                ),
            ],
            "",
        );
        assert!(has(&r, "ADR009", "Cyclic supersession"), "{r:#?}");
    }

    #[test]
    fn unknown_archetype_and_strict_after_grandfathering() {
        let r = audit(
            &[
                ("0001-old.md", adr("accepted", "archetype: nope\n", "Old")),
                ("0002-new.md", adr("accepted", "archetype: nope\n", "New")),
            ],
            "[audit]\nenforce_strict_after_id = 1\n",
        );
        let unknown: Vec<_> = r
            .findings
            .iter()
            .filter(|f| f.rule_id == "ADR004" && f.message.contains("Unknown archetype"))
            .collect();
        assert_eq!(unknown.len(), 2, "{r:#?}");
        assert!(unknown.iter().any(|f| f.is_grandfathered));
        assert!(unknown.iter().any(|f| !f.is_grandfathered));

        let r = audit(
            &[("0001-old.md", adr("accepted", "archetype: nope\n", "Old"))],
            "[audit]\nenforce_strict_after_date = \"2026-06-01\"\n",
        );
        assert!(r.findings.iter().all(|f| f.is_grandfathered), "{r:#?}");
        assert_eq!(r.error_count, 0);
    }

    #[test]
    fn stale_drafts_and_expired_review_dates() {
        let r = audit(
            &[
                ("XXXX-stale.md", adr("proposed", "", "Stale")),
                (
                    "0001-review.md",
                    adr("accepted", "review_after: 2026-06-01\n", "Review"),
                ),
            ],
            "[audit]\nmax_proposed_age_days = 30\n",
        );
        assert!(has(&r, "ADR007", "open"), "{r:#?}");
        assert!(r
            .findings
            .iter()
            .any(|f| f.rule_id == "ADR008" && f.severity == AuditSeverity::Warning));
        assert!(has(&r, "ADR006", ""));
    }
}
