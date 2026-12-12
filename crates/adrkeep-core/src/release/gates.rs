use std::path::Path;

use std::fs;

use serde::{Deserialize, Serialize};

use crate::audit::{run_audit, AuditOptions};
use crate::config::ResolvedConfig;
use crate::git::GitClient;
use crate::lifecycle::render_index_preview;
use crate::models::{AuditMode, AuditSeverity};

use super::commits::{analyze_commits, non_conventional_subjects, CommitAnalysisSummary};
use super::manifests::{release_please_issues, ManifestSnapshot};
use super::semver::{bump_between, BumpLevel, SemVer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseGateMode {
    Ci,
    PreCut,
    VerifyCut,
    Tag,
}

impl ReleaseGateMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ci" => Some(Self::Ci),
            "pre-cut" | "pre_cut" | "precut" => Some(Self::PreCut),
            "verify-cut" | "verify_cut" | "verifycut" => Some(Self::VerifyCut),
            "tag" => Some(Self::Tag),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateCheckResult {
    pub gate_id: String,
    pub name: String,
    pub passed: bool,
    pub severity: AuditSeverity,
    pub file_path: Option<String>,
    pub line_start: Option<usize>,
    pub message: String,
    pub remediation_hint: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct GateOptions {
    pub mode: Option<ReleaseGateMode>,
    pub target_version: Option<String>,
    pub verify_tag: Option<String>,
    pub allow_empty: bool,
    pub allow_dirty: bool,
    pub allow_branch: bool,
    pub no_git: bool,
    /// Require every non-merge commit since the latest tag to be a Conventional Commit.
    pub require_conventional: bool,
    /// Analyze commits since this tag instead of the latest release tag (ci/pre-cut modes).
    pub since_tag: Option<String>,
}

pub(crate) struct EvaluatedContext {
    pub mode: ReleaseGateMode,
    pub current_version: Option<SemVer>,
    pub target_version: Option<SemVer>,
    pub latest_tag: Option<String>,
    pub commit_summary: Option<CommitAnalysisSummary>,
    pub recommended_bump: BumpLevel,
    pub gates: Vec<GateCheckResult>,
}

fn pass_gate(
    gate_id: &str,
    name: &str,
    severity: AuditSeverity,
    file_path: Option<String>,
    message: impl Into<String>,
) -> GateCheckResult {
    GateCheckResult {
        gate_id: gate_id.to_string(),
        name: name.to_string(),
        passed: true,
        severity,
        file_path,
        line_start: None,
        message: message.into(),
        remediation_hint: None,
    }
}

fn fail_gate(
    gate_id: &str,
    name: &str,
    file_path: Option<String>,
    line_start: Option<usize>,
    message: impl Into<String>,
    hint: impl Into<String>,
) -> GateCheckResult {
    GateCheckResult {
        gate_id: gate_id.to_string(),
        name: name.to_string(),
        passed: false,
        severity: AuditSeverity::Error,
        file_path,
        line_start: line_start.map(|l| l.max(1)),
        message: message.into(),
        remediation_hint: Some(hint.into()),
    }
}

pub(crate) fn evaluate_context(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    opts: &GateOptions,
) -> EvaluatedContext {
    let mode = opts.mode.unwrap_or(ReleaseGateMode::PreCut);
    let manifest = ManifestSnapshot::load(repo_root);
    let current_version = manifest.cargo_version.clone();

    let git = GitClient::new(repo_root);
    let git_available = !opts.no_git && git.is_inside_work_tree();

    let mut parsed_tags: Vec<(SemVer, String)> = Vec::new();
    if git_available {
        if let Ok(raw_tags) = git.list_version_tags() {
            for tag in raw_tags {
                if let Ok(sv) = SemVer::parse_tag(&tag) {
                    parsed_tags.push((sv, tag));
                }
            }
            parsed_tags.sort_by(|a, b| a.0.cmp(&b.0));
        }
    }
    let latest_tag = parsed_tags.last().map(|(_, t)| t.clone());

    // The tag that history (bump recommendation, REL003, REL004 alignment, REL008) is read from.
    // In verify-cut/tag mode the current version may already be tagged at HEAD, so compare
    // against the previous release (the highest tag strictly below the manifest version).
    let previous_release: Option<(SemVer, String)> = match (mode, &current_version) {
        (ReleaseGateMode::VerifyCut | ReleaseGateMode::Tag, Some(cur)) => {
            parsed_tags.iter().rev().find(|(tv, _)| tv < cur).cloned()
        }
        _ => None,
    };
    let history_base: Option<String> = match mode {
        ReleaseGateMode::VerifyCut | ReleaseGateMode::Tag => {
            previous_release.as_ref().map(|(_, t)| t.clone())
        }
        _ => opts.since_tag.clone().or_else(|| latest_tag.clone()),
    };

    // A failed history read is kept as an error so dependent gates fail instead of treating
    // the range as empty.
    let commit_history: Result<Vec<String>, String> = if git_available {
        git.commit_messages_since(history_base.as_deref())
            .map_err(|e| {
                format!(
                    "Failed to read commit history since {}: {e}",
                    history_base.as_deref().unwrap_or("repository start")
                )
            })
    } else {
        Ok(Vec::new())
    };
    let commit_messages: &[String] = commit_history.as_deref().unwrap_or(&[]);
    let history_error: Option<&String> = commit_history.as_ref().err();

    // Bumps are relative to the release the commits build on.
    let bump_base = previous_release
        .as_ref()
        .map(|(v, _)| v.clone())
        .or_else(|| current_version.clone());
    let commit_summary = match (&bump_base, history_error) {
        (Some(base), None) => Some(analyze_commits(base, commit_messages, history_base.clone())),
        _ => None,
    };

    let recommended_bump = commit_summary
        .as_ref()
        .map(|c| c.recommended_bump)
        .unwrap_or(BumpLevel::None);

    let target_parse_result: Result<Option<SemVer>, String> =
        match (&current_version, opts.target_version.as_deref()) {
            (Some(cur), Some(spec)) => cur.resolve_target(spec).map(Some),
            (None, Some(spec)) => {
                if BumpLevel::parse_cut_bump(spec).is_some() {
                    Err(
                        "Cannot calculate relative bump because Cargo.toml has no valid version."
                            .to_string(),
                    )
                } else {
                    SemVer::parse(spec).map(Some)
                }
            }
            (Some(cur), None) if mode == ReleaseGateMode::PreCut => {
                if recommended_bump > BumpLevel::None {
                    cur.next_for_bump(recommended_bump).map(Some)
                } else {
                    Ok(None)
                }
            }
            _ => Ok(None),
        };
    let target_version = target_parse_result.as_ref().ok().and_then(|o| o.clone());

    let mut gates = Vec::new();

    // REL001: Manifest SemVer & Parity
    let parity_issues = manifest.parity_issues();
    if parity_issues.is_empty() {
        let ver_disp = current_version
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_else(|| "unknown".to_string());
        gates.push(pass_gate(
            "REL001",
            "Manifest SemVer & Parity",
            AuditSeverity::Error,
            Some("Cargo.toml".to_string()),
            format!("Cargo.toml, Cargo.lock, and pyproject.toml are synchronized at '{ver_disp}'."),
        ));
    } else {
        let (file, _msg) = &parity_issues[0];
        let joined = parity_issues
            .iter()
            .map(|(f, m)| format!("{f}: {m}"))
            .collect::<Vec<_>>()
            .join("; ");
        gates.push(fail_gate(
            "REL001",
            "Manifest SemVer & Parity",
            Some(file.clone()),
            Some(1),
            joined,
            "Synchronize versions across Cargo.toml, Cargo.lock, and pyproject.toml (PEP 440 aligned).",
        ));
    }

    // REL002: release-please configuration integrity
    let rp_issues = release_please_issues(repo_root, current_version.as_ref());
    if rp_issues.is_empty() {
        gates.push(pass_gate(
            "REL002",
            "Release-Please Config Integrity",
            AuditSeverity::Error,
            Some("release-please-config.json".to_string()),
            "release-please config and manifest are consistent with Cargo.toml/pyproject.toml/Cargo.lock (CHANGELOG.md, tags, and publishing are owned by release-please).",
        ));
    } else {
        let (file, _) = &rp_issues[0];
        let joined = rp_issues
            .iter()
            .map(|(f, m)| format!("{f}: {m}"))
            .collect::<Vec<_>>()
            .join("; ");
        gates.push(fail_gate(
            "REL002",
            "Release-Please Config Integrity",
            Some(file.clone()),
            Some(1),
            joined,
            "Restore release-please-config.json / .release-please-manifest.json so extra-files bump Cargo.toml, pyproject.toml and Cargo.lock and the tracked version matches Cargo.toml.",
        ));
    }

    // REL003: Releasable change delta (Conventional Commits since the latest tag)
    let releasable = commit_summary
        .as_ref()
        .map(|c| c.releasable_commits)
        .unwrap_or(0);
    match mode {
        ReleaseGateMode::PreCut if history_error.is_some() => gates.push(fail_gate(
            "REL003",
            "Releasable Change Delta",
            None,
            None,
            history_error.cloned().unwrap_or_default(),
            "Fetch full history and tags (e.g. `git fetch --tags --unshallow`) and re-run.",
        )),
        ReleaseGateMode::PreCut => {
            if opts.allow_empty || releasable > 0 {
                gates.push(pass_gate(
                    "REL003",
                    "Releasable Change Delta",
                    AuditSeverity::Error,
                    None,
                    format!(
                        "{releasable} releasable Conventional Commit(s) since {} (recommended bump: {}).",
                        history_base.as_deref().unwrap_or("repository start"),
                        recommended_bump.as_str()
                    ),
                ));
            } else {
                gates.push(fail_gate(
                    "REL003",
                    "Releasable Change Delta",
                    None,
                    None,
                    format!(
                        "No releasable feat/fix/perf/breaking commits since {}.",
                        history_base.as_deref().unwrap_or("repository start")
                    ),
                    "Merge a Conventional Commit (`feat:`, `fix:`, `perf:` or `!`) before cutting, or pass `--allow-empty`.",
                ));
            }
        }
        _ => gates.push(pass_gate(
            "REL003",
            "Releasable Change Delta",
            AuditSeverity::Info,
            None,
            "Delta check applies to pre-cut mode only; release-please decides when to open the release PR.",
        )),
    }

    // REL004: SemVer monotonicity & bump alignment
    match mode {
        ReleaseGateMode::Ci => gates.push(pass_gate(
            "REL004",
            "SemVer Monotonicity & Bump Alignment",
            AuditSeverity::Info,
            Some("Cargo.toml".to_string()),
            "Skipped target bump monotonicity check in CI mode.",
        )),
        ReleaseGateMode::PreCut => {
            if let Err(err_msg) = &target_parse_result {
                gates.push(fail_gate(
                    "REL004",
                    "SemVer Monotonicity & Bump Alignment",
                    Some("Cargo.toml".to_string()),
                    Some(1),
                    err_msg.clone(),
                    "Specify `patch`, `minor`, `major`, or a valid SemVer `X.Y.Z` target.",
                ));
            } else if let (Some(ref cur), Some(ref target)) = (&current_version, &target_version) {
                let mut err: Option<(String, String)> = None;
                if target.to_pep440().is_none() {
                    err = Some((
                        format!("Target version '{target}' has no valid PEP 440 equivalent, so the Python package could not be built."),
                        "Use a release or a prerelease of the form alpha.N, beta.N, rc.N or dev.N.".to_string(),
                    ));
                } else if target <= cur {
                    err = Some((
                        format!("Target version '{target}' must be strictly greater than current version '{cur}'."),
                        "Choose a higher SemVer bump or version.".to_string(),
                    ));
                } else if let Some((max_tag, _)) = parsed_tags.last() {
                    if target <= max_tag {
                        err = Some((
                            format!("Target version '{target}' must exceed latest git tag 'v{max_tag}'."),
                            "Select a version greater than all existing release tags.".to_string(),
                        ));
                    }
                }
                if err.is_none() && recommended_bump > BumpLevel::None {
                    let actual = bump_between(cur, target).unwrap_or(BumpLevel::None);
                    if actual < recommended_bump {
                        err = Some((
                            format!(
                                "Target '{cur}' -> '{target}' ({}) is smaller than the '{}' bump required by Conventional Commits.",
                                actual.as_str(),
                                recommended_bump.as_str()
                            ),
                            format!("Target at least a '{}' bump.", recommended_bump.as_str()),
                        ));
                    }
                }
                match err {
                    Some((msg, hint)) => gates.push(fail_gate(
                        "REL004",
                        "SemVer Monotonicity & Bump Alignment",
                        Some("Cargo.toml".to_string()),
                        Some(1),
                        msg,
                        hint,
                    )),
                    None => gates.push(pass_gate(
                        "REL004",
                        "SemVer Monotonicity & Bump Alignment",
                        AuditSeverity::Error,
                        Some("Cargo.toml".to_string()),
                        format!("Target '{target}' satisfies SemVer monotonicity and bump requirements from '{cur}'."),
                    )),
                }
            } else {
                gates.push(pass_gate(
                    "REL004",
                    "SemVer Monotonicity & Bump Alignment",
                    AuditSeverity::Info,
                    Some("Cargo.toml".to_string()),
                    "No explicit target and no pending bump-requiring commits.",
                ));
            }
        }
        ReleaseGateMode::VerifyCut | ReleaseGateMode::Tag => match &current_version {
            Some(cur) => {
                let cur_tag = format!("v{cur}");
                let newer = parsed_tags
                    .iter()
                    .find(|(tv, tname)| tname != &cur_tag && tv >= cur);
                let misaligned: Option<(String, String)> = match (&previous_release, history_error) {
                    (_, Some(err)) => Some((
                        err.clone(),
                        "Fetch full history and tags (e.g. `git fetch --tags --unshallow`) and re-run.".to_string(),
                    )),
                    (Some((prev, prev_tag)), None) => {
                        let actual = bump_between(prev, cur).unwrap_or(BumpLevel::None);
                        (actual < recommended_bump).then(|| {
                            (
                                format!(
                                    "Release '{prev_tag}' -> '{cur}' is a '{}' bump, but commits since '{prev_tag}' require at least '{}'.",
                                    actual.as_str(),
                                    recommended_bump.as_str()
                                ),
                                format!("Release at least a '{}' bump.", recommended_bump.as_str()),
                            )
                        })
                    }
                    (None, None) => None,
                };
                match (newer, misaligned) {
                    (Some((_, tname)), _) => gates.push(fail_gate(
                        "REL004",
                        "SemVer Monotonicity & Bump Alignment",
                        Some("Cargo.toml".to_string()),
                        Some(1),
                        format!("Manifest version '{cur}' does not strictly exceed existing tag '{tname}'."),
                        "Ensure the active version strictly exceeds all prior release tags.",
                    )),
                    (None, Some((msg, hint))) => gates.push(fail_gate(
                        "REL004",
                        "SemVer Monotonicity & Bump Alignment",
                        Some("Cargo.toml".to_string()),
                        Some(1),
                        msg,
                        hint,
                    )),
                    (None, None) => gates.push(pass_gate(
                        "REL004",
                        "SemVer Monotonicity & Bump Alignment",
                        AuditSeverity::Error,
                        Some("Cargo.toml".to_string()),
                        format!("Version '{cur}' is monotonic across release tags and covers the bump its commits require."),
                    )),
                }
            }
            None => gates.push(fail_gate(
                "REL004",
                "SemVer Monotonicity & Bump Alignment",
                Some("Cargo.toml".to_string()),
                Some(1),
                "Missing Cargo.toml version for monotonicity check.",
                "Restore valid SemVer version in Cargo.toml.",
            )),
        },
    }

    // REL005: Strict ADR Governance Gate
    match run_audit(
        repo_root,
        cfg,
        &AuditOptions {
            mode: AuditMode::PreMerge,
            fix: false,
            today: None,
        },
    ) {
        Ok(audit_report) => {
            if audit_report.error_count == 0 && audit_report.warning_count == 0 {
                gates.push(pass_gate(
                    "REL005",
                    "Strict ADR Governance Gate",
                    AuditSeverity::Error,
                    Some(cfg.records_dir.clone()),
                    format!(
                        "Pre-merge ADR audit passed across {} record(s) with 0 errors and 0 active warnings.",
                        audit_report.checked_records
                    ),
                ));
            } else {
                let first_active = audit_report.findings.iter().find(|f| !f.is_grandfathered);
                gates.push(fail_gate(
                    "REL005",
                    "Strict ADR Governance Gate",
                    first_active.map(|f| f.file_path.clone()),
                    first_active.map(|f| f.line_start),
                    format!(
                        "ADR pre-merge audit failed with {} error(s) and {} warning(s){}.",
                        audit_report.error_count,
                        audit_report.warning_count,
                        first_active
                            .map(|f| format!(" ({}: {})", f.rule_id, f.message))
                            .unwrap_or_default()
                    ),
                    "Resolve all ADR errors, warnings, unaccepted proposed drafts (ADR006), and expired waivers (ADR008).",
                ));
            }
        }
        Err(err) => {
            gates.push(fail_gate(
                "REL005",
                "Strict ADR Governance Gate",
                Some(cfg.records_dir.clone()),
                Some(1),
                format!("Failed to execute ADR governance audit: {err}"),
                "Run `adr init` or inspect `records_dir` permissions.",
            ));
        }
    }

    // REL006: ADR Index Freshness
    let index_rel = format!("{}/index.md", cfg.records_dir.trim_end_matches('/'));
    let index_path = repo_root.join(&cfg.records_dir).join("index.md");
    if !index_path.is_file() {
        gates.push(fail_gate(
            "REL006",
            "ADR Index Freshness",
            Some(index_rel),
            Some(1),
            "ADR index.md is missing.",
            "Run `adr index --mermaid` to generate index.md.",
        ));
    } else {
        match fs::read_to_string(&index_path) {
            Ok(existing) => {
                let include_mermaid = existing.contains("```mermaid");
                match render_index_preview(repo_root, cfg, include_mermaid) {
                    Ok(expected) => {
                        if existing.replace("\r\n", "\n") == expected.replace("\r\n", "\n") {
                            gates.push(pass_gate(
                                "REL006",
                                "ADR Index Freshness",
                                AuditSeverity::Error,
                                Some(index_rel),
                                "ADR index.md matches live ADR records.",
                            ));
                        } else {
                            gates.push(fail_gate(
                                "REL006",
                                "ADR Index Freshness",
                                Some(index_rel),
                                Some(1),
                                "ADR index.md is out of date with records in docs/adr.",
                                "Run `adr index --mermaid` (or `adr index`) and commit the updated index.md.",
                            ));
                        }
                    }
                    Err(err) => gates.push(fail_gate(
                        "REL006",
                        "ADR Index Freshness",
                        Some(index_rel),
                        Some(1),
                        format!("Failed to render expected ADR index: {err}"),
                        "Fix invalid ADR files preventing index generation.",
                    )),
                }
            }
            Err(err) => gates.push(fail_gate(
                "REL006",
                "ADR Index Freshness",
                Some(index_rel),
                Some(1),
                format!("Failed to read ADR index.md: {err}"),
                "Ensure index.md is readable UTF-8.",
            )),
        }
    }

    // REL007: Supply-Chain & Portability Invariants
    let mut supply_errs = Vec::new();
    if manifest.pyproject_present {
        if !manifest.pyproject_zero_deps {
            supply_errs
                .push("pyproject.toml [project].dependencies MUST remain empty `[]`.".to_string());
        }
        if !manifest.pyproject_maturin_bin {
            supply_errs
                .push("pyproject.toml [tool.maturin].bindings MUST equal \"bin\".".to_string());
        }
    }
    if !manifest.cargo_has_unsafe_forbid {
        supply_errs.push(
            "Cargo.toml MUST enforce `[workspace.lints.rust] unsafe_code = \"forbid\"`."
                .to_string(),
        );
    }
    if !manifest.cargo_lock_banned_crates.is_empty() {
        supply_errs.push(format!(
            "Cargo.lock contains banned C -sys crate(s): {}.",
            manifest.cargo_lock_banned_crates.join(", ")
        ));
    }
    if supply_errs.is_empty() {
        gates.push(pass_gate(
            "REL007",
            "Supply-Chain & Portability Invariants",
            AuditSeverity::Error,
            Some("pyproject.toml".to_string()),
            "Verified unsafe_code=\"forbid\", zero Python runtime dependencies, maturin bin bindings, and 0 banned C -sys crates.",
        ));
    } else {
        gates.push(fail_gate(
            "REL007",
            "Supply-Chain & Portability Invariants",
            Some("pyproject.toml".to_string()),
            Some(1),
            supply_errs.join(" "),
            "Restore zero-dependency maturin packaging, unsafe_code=\"forbid\", and remove banned C -sys crates.",
        ));
    }

    // REL008: Conventional Commit hygiene
    if opts.require_conventional {
        match (&current_version, git_available, history_error) {
            (_, true, Some(err)) => gates.push(fail_gate(
                "REL008",
                "Conventional Commit Hygiene",
                None,
                None,
                err.clone(),
                "Fetch full history and tags (e.g. `git fetch --tags --unshallow`) and re-run.",
            )),
            (Some(cur), true, None) => {
                let bad = non_conventional_subjects(cur, commit_messages);
                if bad.is_empty() {
                    gates.push(pass_gate(
                        "REL008",
                        "Conventional Commit Hygiene",
                        AuditSeverity::Error,
                        None,
                        format!(
                            "All {} commit(s) since {} are Conventional Commits.",
                            commit_messages.len(),
                            history_base.as_deref().unwrap_or("repository start")
                        ),
                    ));
                } else {
                    gates.push(fail_gate(
                        "REL008",
                        "Conventional Commit Hygiene",
                        None,
                        None,
                        format!(
                            "{} non-conventional commit subject(s), e.g. '{}'.",
                            bad.len(),
                            bad[0]
                        ),
                        "Use `type(scope): description` (feat, fix, perf, docs, chore, ...) so release-please can derive the version bump.",
                    ));
                }
            }
            _ => gates.push(fail_gate(
                "REL008",
                "Conventional Commit Hygiene",
                None,
                None,
                "Conventional Commit check requires a git repository and a valid manifest version.",
                "Run inside a git checkout without `--no-git`.",
            )),
        }
    } else {
        gates.push(pass_gate(
            "REL008",
            "Conventional Commit Hygiene",
            AuditSeverity::Info,
            None,
            "Skipped (`--require-conventional` not enabled).",
        ));
    }

    // REL009: Git Worktree & Branch Hygiene
    if opts.no_git {
        gates.push(pass_gate(
            "REL009",
            "Git Worktree & Branch Hygiene",
            AuditSeverity::Info,
            None,
            "Git hygiene checks skipped via `--no-git`.",
        ));
    } else if !git.is_inside_work_tree() {
        gates.push(fail_gate(
            "REL009",
            "Git Worktree & Branch Hygiene",
            None,
            None,
            "Directory is not inside a git work tree.",
            "Initialize git or pass `--no-git` for non-git validation.",
        ));
    } else {
        let mut hygiene_errs = Vec::new();
        if !opts.allow_dirty {
            match git.is_worktree_clean() {
                Ok(true) => {}
                Ok(false) => hygiene_errs.push(
                    "Git working tree has uncommitted changes (commit/stash or pass `--allow-dirty`)."
                        .to_string(),
                ),
                Err(err) => hygiene_errs.push(format!("Failed to inspect git status: {err}")),
            }
        }
        if !opts.allow_branch && mode != ReleaseGateMode::Ci {
            match git.current_branch() {
                Ok(branch) => {
                    let allowed = branch == cfg.base_branch
                        || branch.starts_with("release/")
                        || (mode == ReleaseGateMode::Tag && branch == "HEAD");
                    if !allowed {
                        hygiene_errs.push(format!(
                            "Current branch '{branch}' is not '{}' or 'release/*' (override with `--allow-branch`).",
                            cfg.base_branch
                        ));
                    }
                }
                Err(err) => {
                    hygiene_errs.push(format!("Failed to inspect current git branch: {err}"))
                }
            }
        }
        if hygiene_errs.is_empty() {
            gates.push(pass_gate(
                "REL009",
                "Git Worktree & Branch Hygiene",
                AuditSeverity::Error,
                None,
                "Git worktree and branch hygiene checks passed.",
            ));
        } else {
            gates.push(fail_gate(
                "REL009",
                "Git Worktree & Branch Hygiene",
                None,
                None,
                hygiene_errs.join(" "),
                "Clean uncommitted changes and switch to the release/base branch.",
            ));
        }
    }

    // REL010: Git Tag Integrity & Non-Collision
    match mode {
        ReleaseGateMode::Ci => {
            gates.push(pass_gate(
                "REL010",
                "Git Tag Integrity & Non-Collision",
                AuditSeverity::Info,
                None,
                "Skipped release tag collision check in CI mode.",
            ));
        }
        ReleaseGateMode::VerifyCut => {
            if let Some(ref tag) = opts.verify_tag {
                evaluate_tag_verification(
                    &git,
                    git_available,
                    cfg,
                    tag,
                    current_version.as_ref(),
                    &mut gates,
                );
            } else {
                gates.push(pass_gate(
                    "REL010",
                    "Git Tag Integrity & Non-Collision",
                    AuditSeverity::Info,
                    None,
                    "Release manifests verified cleanly; no tag verification requested.",
                ));
            }
        }
        ReleaseGateMode::PreCut => {
            if !git_available {
                gates.push(pass_gate(
                    "REL010",
                    "Git Tag Integrity & Non-Collision",
                    AuditSeverity::Info,
                    None,
                    "Tag non-collision skipped via `--no-git`.",
                ));
            } else if let Some(ref target) = target_version {
                let tag_name = format!("v{target}");
                match git.tag_commit_sha(&tag_name) {
                    Ok(Some(_)) => gates.push(fail_gate(
                        "REL010",
                        "Git Tag Integrity & Non-Collision",
                        None,
                        None,
                        format!("Git tag '{tag_name}' already exists."),
                        "Choose a higher version or delete the unpushed local tag before cutting.",
                    )),
                    Ok(None) => gates.push(pass_gate(
                        "REL010",
                        "Git Tag Integrity & Non-Collision",
                        AuditSeverity::Error,
                        None,
                        format!("Tag '{tag_name}' does not collide with existing git tags."),
                    )),
                    Err(err) => gates.push(fail_gate(
                        "REL010",
                        "Git Tag Integrity & Non-Collision",
                        None,
                        None,
                        format!("Failed to query git tag '{tag_name}': {err}"),
                        "Ensure tag name is a valid git reference.",
                    )),
                }
            } else {
                gates.push(pass_gate(
                    "REL010",
                    "Git Tag Integrity & Non-Collision",
                    AuditSeverity::Info,
                    None,
                    "No target tag selected for collision check.",
                ));
            }
        }
        ReleaseGateMode::Tag => match opts.verify_tag.as_deref() {
            Some(tag) => evaluate_tag_verification(
                &git,
                git_available,
                cfg,
                tag,
                current_version.as_ref(),
                &mut gates,
            ),
            None => gates.push(fail_gate(
                "REL010",
                "Git Tag Integrity & Non-Collision",
                None,
                None,
                "Tag verification mode requires `--verify-tag vX.Y.Z`.",
                "Pass `--verify-tag v<version>` matching the pushed git release tag.",
            )),
        },
    }

    let latest_tag = match mode {
        ReleaseGateMode::Ci | ReleaseGateMode::PreCut => history_base,
        _ => latest_tag,
    };

    EvaluatedContext {
        mode,
        current_version,
        target_version,
        latest_tag,
        commit_summary,
        recommended_bump,
        gates,
    }
}

fn evaluate_tag_verification(
    git: &GitClient,
    git_available: bool,
    cfg: &ResolvedConfig,
    tag: &str,
    current_version: Option<&SemVer>,
    gates: &mut Vec<GateCheckResult>,
) {
    let parsed_tag = match SemVer::parse_tag(tag) {
        Ok(sv) => sv,
        Err(msg) => {
            gates.push(fail_gate(
                "REL010",
                "Git Tag Integrity & Non-Collision",
                None,
                None,
                msg,
                "Release tags must follow `vX.Y.Z` SemVer format.",
            ));
            return;
        }
    };

    if let Some(cur) = current_version {
        if &parsed_tag != cur {
            gates.push(fail_gate(
                "REL010",
                "Git Tag Integrity & Non-Collision",
                Some("Cargo.toml".to_string()),
                Some(1),
                format!(
                    "Verification tag '{tag}' resolves to '{parsed_tag}', which does not match manifest version '{cur}'."
                ),
                "Merge the release-please release PR so Cargo.toml / pyproject.toml carry the tagged version.",
            ));
            return;
        }
    }

    if !git_available {
        gates.push(fail_gate(
            "REL010",
            "Git Tag Integrity & Non-Collision",
            None,
            None,
            format!("Cannot verify release tag '{tag}' without git: tag existence and HEAD cannot be checked."),
            "Run tag verification inside a git checkout without `--no-git`.",
        ));
        return;
    }

    {
        let head = match git.head_commit_sha() {
            Ok(h) => h,
            Err(err) => {
                gates.push(fail_gate(
                    "REL010",
                    "Git Tag Integrity & Non-Collision",
                    None,
                    None,
                    format!("Failed to resolve HEAD commit SHA: {err}"),
                    "Ensure repository has at least one commit.",
                ));
                return;
            }
        };
        match git.tag_commit_sha(tag) {
            Ok(Some(tag_sha)) if tag_sha != head => {
                gates.push(fail_gate(
                    "REL010",
                    "Git Tag Integrity & Non-Collision",
                    None,
                    None,
                    format!("Tag '{tag}' resolves to commit '{tag_sha}' instead of HEAD '{head}'."),
                    "Checkout the release tag commit before verifying.",
                ));
                return;
            }
            Ok(None) => {
                gates.push(fail_gate(
                    "REL010",
                    "Git Tag Integrity & Non-Collision",
                    None,
                    None,
                    format!("Git tag '{tag}' does not exist in the repository."),
                    "Wait for release-please to create the release tag (merge its release PR) before verifying.",
                ));
                return;
            }
            Ok(Some(_)) => {}
            Err(err) => {
                gates.push(fail_gate(
                    "REL010",
                    "Git Tag Integrity & Non-Collision",
                    None,
                    None,
                    format!("Invalid git tag '{tag}': {err}"),
                    "Provide a valid SemVer release tag.",
                ));
                return;
            }
        }

        let on_release_branch = git
            .current_branch()
            .map(|b| b.starts_with("release/"))
            .unwrap_or(false)
            || git.is_reachable_from_release_branch();
        if !on_release_branch {
            let origin_base = format!("refs/remotes/origin/{}", cfg.base_branch);
            let local_base = format!("refs/heads/{}", cfg.base_branch);
            let base_ref = [origin_base, local_base]
                .into_iter()
                .find(|r| git.rev_exists(r));
            let Some(base_ref) = base_ref else {
                gates.push(fail_gate(
                    "REL010",
                    "Git Tag Integrity & Non-Collision",
                    None,
                    None,
                    format!(
                        "Cannot prove tag '{tag}' is reachable: neither 'origin/{0}' nor local '{0}' exists.",
                        cfg.base_branch
                    ),
                    format!(
                        "Fetch the base branch (`git fetch origin {}`) and re-run.",
                        cfg.base_branch
                    ),
                ));
                return;
            };
            if !git.is_ancestor("HEAD", &base_ref).unwrap_or(false) {
                gates.push(fail_gate(
                    "REL010",
                    "Git Tag Integrity & Non-Collision",
                    None,
                    None,
                    format!(
                        "Tagged commit HEAD is not reachable from '{base_ref}' or a 'release/*' branch."
                    ),
                    "Cut and tag releases from the merged base branch or a release/* branch.",
                ));
                return;
            }
        }
    }

    gates.push(pass_gate(
        "REL010",
        "Git Tag Integrity & Non-Collision",
        AuditSeverity::Error,
        None,
        format!("Verified release tag '{tag}' matches the manifest version and HEAD."),
    ));
}

pub(crate) fn filter_status_gates(gates: Vec<GateCheckResult>) -> Vec<GateCheckResult> {
    gates
        .into_iter()
        .filter(|g| g.gate_id == "REL002" || g.gate_id == "REL008")
        .collect()
}
