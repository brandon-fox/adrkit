//! Read-only release readiness engine.
//!
//! release-please owns the release PR, `CHANGELOG.md`, version bumps, tags, and publishing.
//! This module evaluates gates REL001-REL010 and recommends a SemVer bump; it never mutates
//! the repository.

pub mod commits;
pub mod gates;
pub mod manifests;
pub mod semver;

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::ResolvedConfig;
use crate::git::GitClient;

use commits::{analyze_commits, CommitAnalysisSummary};
use gates::{evaluate_context, GateCheckResult, GateOptions, ReleaseGateMode};
use semver::BumpLevel;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseAction {
    ReleaseStatus,
    ReleaseGates,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseReport {
    pub action: ReleaseAction,
    pub mode: Option<ReleaseGateMode>,
    pub ready: bool,
    pub current_version: Option<String>,
    pub target_version: Option<String>,
    pub latest_tag: Option<String>,
    pub recommended_bump: BumpLevel,
    pub commit_summary: Option<CommitAnalysisSummary>,
    pub gates: Vec<GateCheckResult>,
}

/// Summarizes releasable Conventional Commits since the latest (or an explicit) tag and
/// evaluates only the status-relevant gates (REL002, REL008).
pub fn release_status(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    since_tag: Option<&str>,
    require_conventional: bool,
    no_git: bool,
) -> ReleaseReport {
    let opts = GateOptions {
        mode: Some(ReleaseGateMode::Ci),
        allow_dirty: true,
        allow_branch: true,
        no_git,
        require_conventional,
        ..GateOptions::default()
    };
    let mut ctx = evaluate_context(repo_root, cfg, &opts);

    if let Some(explicit_tag) = since_tag {
        let git = GitClient::new(repo_root);
        if !no_git && git.is_inside_work_tree() {
            if let Ok(msgs) = git.commit_messages_since(Some(explicit_tag)) {
                ctx.latest_tag = Some(explicit_tag.to_string());
                ctx.commit_summary = ctx
                    .current_version
                    .as_ref()
                    .map(|cur| analyze_commits(cur, &msgs, Some(explicit_tag.to_string())));
                ctx.recommended_bump = ctx
                    .commit_summary
                    .as_ref()
                    .map(|c| c.recommended_bump)
                    .unwrap_or(BumpLevel::None);
            }
        }
    }

    let gates = gates::filter_status_gates(ctx.gates);
    let ready = gates.iter().all(|g| g.passed);
    ReleaseReport {
        action: ReleaseAction::ReleaseStatus,
        mode: Some(ctx.mode),
        ready,
        current_version: ctx.current_version.map(|v| v.to_string()),
        target_version: None,
        latest_tag: ctx.latest_tag,
        recommended_bump: ctx.recommended_bump,
        commit_summary: ctx.commit_summary,
        gates,
    }
}

pub fn check_release_gates(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    opts: &GateOptions,
) -> ReleaseReport {
    let ctx = evaluate_context(repo_root, cfg, opts);
    let ready = ctx.gates.iter().all(|g| g.passed);
    ReleaseReport {
        action: ReleaseAction::ReleaseGates,
        mode: Some(ctx.mode),
        ready,
        current_version: ctx.current_version.map(|v| v.to_string()),
        target_version: ctx.target_version.map(|v| v.to_string()),
        latest_tag: ctx.latest_tag,
        recommended_bump: ctx.recommended_bump,
        commit_summary: ctx.commit_summary,
        gates: ctx.gates,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::fs;

    #[test]
    fn gates_report_is_read_only_and_flags_missing_release_please_config() {
        let dir = tempfile::TempDir::new().unwrap();
        fs::write(
            dir.path().join("Cargo.toml"),
            "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        let before: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        let report = check_release_gates(
            dir.path(),
            &cfg,
            &GateOptions {
                mode: Some(ReleaseGateMode::Ci),
                no_git: true,
                ..GateOptions::default()
            },
        );
        assert!(!report.ready);
        assert!(report
            .gates
            .iter()
            .any(|g| g.gate_id == "REL002" && !g.passed));
        assert_eq!(before.len(), fs::read_dir(dir.path()).unwrap().count());
    }
}
