//! Baseline `pyadr` / `git-adr` audit wrapper preserved for M2 compatibility callers.

use std::path::Path;

use crate::audit::{run_audit, AuditOptions};
use crate::config::ResolvedConfig;
use crate::models::{AuditMode, Diagnostic};

use super::LifecycleError;

/// Runs [`run_audit`] in either [`AuditMode::PreMerge`] or [`AuditMode::CompatPyadr`]
/// mode and maps non-grandfathered findings into flat [`Diagnostic`] values.
pub fn run_baseline_audit(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    pre_merge: bool,
) -> Result<Vec<Diagnostic>, LifecycleError> {
    let mode = if pre_merge {
        AuditMode::PreMerge
    } else {
        AuditMode::CompatPyadr
    };
    let report = run_audit(
        repo_root,
        cfg,
        &AuditOptions {
            mode,
            fix: false,
            today: None,
        },
    )?;

    Ok(report
        .findings
        .into_iter()
        .filter(|f| !f.is_grandfathered)
        .map(|f| Diagnostic {
            code: f.rule_id,
            severity: f.severity,
            file_path: Some(f.file_path),
            line_start: Some(f.line_start),
            line_end: Some(f.line_end),
            message: f.message,
            remediation_hint: Some(f.remediation_hint),
        })
        .collect())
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
        let today = chrono::Local::now().date_naive().format("%Y-%m-%d");
        fs::write(
            adr_dir.join("XXXX-draft.md"),
            format!(
                "---\nstatus: proposed\ndate: {today}\n---\n\n# Draft\n\n## Context\n\nPending.\n\n## Decision\n\nChoose option A.\n\n## Consequences\n\nTracked.\n"
            ),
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
