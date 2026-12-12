use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::audit::{run_audit, AuditOptions};
use crate::config::ResolvedConfig;
use crate::git::GitClient;
use crate::lifecycle::render_index_preview;
use crate::models::{AuditMode, AuditSeverity};

use super::changelog::{parse_changelog, ChangelogDoc};
use super::changes::{
    analyze_commits, check_pr_change_entry, load_change_fragments, ChangeFragment,
    CommitAnalysisSummary, FragmentParseError,
};
use super::manifests::ManifestSnapshot;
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
    pub from_commits: bool,
    pub allow_empty: bool,
    pub allow_dirty: bool,
    pub allow_branch: bool,
    pub no_git: bool,
    pub require_change_entry: bool,
    pub diff_base: Option<String>,
}

pub(crate) struct EvaluatedContext {
    pub mode: ReleaseGateMode,
    pub manifest: ManifestSnapshot,
    pub changelog: Option<ChangelogDoc>,
    pub fragments: Vec<ChangeFragment>,
    #[allow(dead_code)]
    pub fragment_errors: Vec<FragmentParseError>,
    pub current_version: Option<SemVer>,
    pub target_version: Option<SemVer>,
    pub latest_tag: Option<String>,
    #[allow(dead_code)]
    pub parsed_tags: Vec<(SemVer, String)>,
    pub commit_messages: Vec<String>,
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

    let changelog_path = repo_root.join("CHANGELOG.md");
    let changelog = if changelog_path.is_file() {
        fs::read_to_string(&changelog_path)
            .ok()
            .map(|raw| parse_changelog(&raw))
    } else {
        None
    };

    let (fragments, fragment_errors) = load_change_fragments(repo_root);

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

    let commit_messages = if git_available {
        git.commit_messages_since(latest_tag.as_deref())
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let commit_summary = current_version
        .as_ref()
        .map(|cur| analyze_commits(cur, &commit_messages, latest_tag.clone()));

    let mut frag_bump = BumpLevel::None;
    for f in &fragments {
        frag_bump = frag_bump.max(f.bump);
    }
    let commit_bump = if latest_tag.is_some() || opts.from_commits {
        commit_summary
            .as_ref()
            .map(|c| c.recommended_bump)
            .unwrap_or(BumpLevel::None)
    } else {
        BumpLevel::None
    };
    let recommended_bump = frag_bump.max(commit_bump);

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
                } else if changelog
                    .as_ref()
                    .is_some_and(|c| !c.unreleased_entries.is_empty())
                {
                    cur.next_for_bump(BumpLevel::Patch).map(Some)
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

    // REL002: Changelog & Fragment Integrity
    match &changelog {
        None => {
            gates.push(fail_gate(
                "REL002",
                "Changelog & Fragment Integrity",
                Some("CHANGELOG.md".to_string()),
                Some(1),
                "Missing CHANGELOG.md at repository root.",
                "Create CHANGELOG.md following Keep a Changelog 1.1.0 (`# Changelog`, `## [Unreleased]`).",
            ));
        }
        Some(doc) => {
            if !doc.errors.is_empty() {
                let (line, msg) = &doc.errors[0];
                gates.push(fail_gate(
                    "REL002",
                    "Changelog & Fragment Integrity",
                    Some("CHANGELOG.md".to_string()),
                    Some(*line),
                    msg.clone(),
                    "Fix CHANGELOG.md Keep a Changelog heading, category, or calendar date structure.",
                ));
            } else if let Some(ph) = doc.placeholders.first() {
                gates.push(fail_gate(
                    "REL002",
                    "Changelog & Fragment Integrity",
                    Some("CHANGELOG.md".to_string()),
                    Some(ph.line_number),
                    format!("Unfilled placeholder '{}' found in CHANGELOG.md.", ph.token),
                    "Replace placeholder tokens before staging or cutting a release.",
                ));
            } else if let Some(ferr) = fragment_errors.first() {
                gates.push(fail_gate(
                    "REL002",
                    "Changelog & Fragment Integrity",
                    Some(ferr.file_path.clone()),
                    Some(ferr.line_start),
                    ferr.message.clone(),
                    "Fix fragment frontmatter (`category`, `bump`, `adrs`) and ensure summary is non-empty.",
                ));
            } else {
                gates.push(pass_gate(
                    "REL002",
                    "Changelog & Fragment Integrity",
                    AuditSeverity::Error,
                    Some("CHANGELOG.md".to_string()),
                    format!(
                        "CHANGELOG.md and {} pending .changes fragment(s) validated cleanly.",
                        fragments.len()
                    ),
                ));
            }
        }
    }

    // REL003: Releasable Change Delta
    match mode {
        ReleaseGateMode::Ci => {
            gates.push(pass_gate(
                "REL003",
                "Releasable Change Delta",
                AuditSeverity::Info,
                Some("CHANGELOG.md".to_string()),
                "Skipped empty-cut delta check in CI mode; enforced during pre-cut and tag gates.",
            ));
        }
        ReleaseGateMode::PreCut => {
            let has_unreleased = changelog
                .as_ref()
                .is_some_and(|c| !c.unreleased_entries.is_empty());
            let has_releasable_commits = opts.from_commits
                && commit_summary
                    .as_ref()
                    .is_some_and(|c| c.releasable_commits > 0);
            if opts.allow_empty || !fragments.is_empty() || has_unreleased || has_releasable_commits
            {
                gates.push(pass_gate(
                    "REL003",
                    "Releasable Change Delta",
                    AuditSeverity::Error,
                    Some("CHANGELOG.md".to_string()),
                    format!(
                        "Releasable delta ready ({} fragment(s), {} unreleased item(s){}).",
                        fragments.len(),
                        changelog
                            .as_ref()
                            .map(|c| c.unreleased_entries.len())
                            .unwrap_or(0),
                        if has_releasable_commits {
                            ", plus conventional commits"
                        } else {
                            ""
                        }
                    ),
                ));
            } else {
                gates.push(fail_gate(
                    "REL003",
                    "Releasable Change Delta",
                    Some("CHANGELOG.md".to_string()),
                    Some(1),
                    "No releasable change delta found (0 .changes fragments, 0 [Unreleased] entries, and no qualifying --from-commits delta).",
                    "Add a fragment via `adrkeep changelog add`, populate `## [Unreleased]`, pass `--from-commits`, or explicitly override with `--allow-empty`.",
                ));
            }
        }
        ReleaseGateMode::VerifyCut | ReleaseGateMode::Tag => {
            if !fragments.is_empty() {
                gates.push(fail_gate(
                    "REL003",
                    "Releasable Change Delta",
                    Some(fragments[0].file_path.clone()),
                    Some(fragments[0].line_start),
                    format!(
                        "{} uncollected .changes/*.md fragment(s) still present after version cut.",
                        fragments.len()
                    ),
                    "Run `adrkeep release cut` to promote and remove pending .changes fragments before tagging.",
                ));
            } else if let (Some(ref cur), Some(ref doc)) = (&current_version, &changelog) {
                match doc.find_release(cur) {
                    None => gates.push(fail_gate(
                        "REL003",
                        "Releasable Change Delta",
                        Some("CHANGELOG.md".to_string()),
                        Some(1),
                        format!(
                            "CHANGELOG.md has no release section for active manifest version '## [{cur}] - ...'."
                        ),
                        "Cut the release via `adrkeep release cut` or document the cut version in CHANGELOG.md.",
                    )),
                    Some(rel) if rel.entries.is_empty() => gates.push(fail_gate(
                        "REL003",
                        "Releasable Change Delta",
                        Some("CHANGELOG.md".to_string()),
                        Some(rel.heading_line),
                        format!("CHANGELOG.md section '[{cur}]' contains zero release note items."),
                        "Document at least one change bullet under `### Added`/`Fixed`/etc. for this release.",
                    )),
                    Some(rel) => gates.push(pass_gate(
                        "REL003",
                        "Releasable Change Delta",
                        AuditSeverity::Error,
                        Some("CHANGELOG.md".to_string()),
                        format!(
                            "CHANGELOG.md release '[{cur}]' ({}) contains {} entry/entries and 0 leftover fragments.",
                            rel.date,
                            rel.entries.len()
                        ),
                    )),
                }
            } else {
                gates.push(fail_gate(
                    "REL003",
                    "Releasable Change Delta",
                    Some("CHANGELOG.md".to_string()),
                    Some(1),
                    "Cannot verify cut changelog entry without valid manifest version and CHANGELOG.md.",
                    "Ensure Cargo.toml and CHANGELOG.md exist and parse cleanly.",
                ));
            }
        }
    }

    // REL004: SemVer Monotonicity & Bump Alignment
    match mode {
        ReleaseGateMode::Ci => {
            gates.push(pass_gate(
                "REL004",
                "SemVer Monotonicity & Bump Alignment",
                AuditSeverity::Info,
                Some("Cargo.toml".to_string()),
                "Skipped target bump monotonicity check in CI mode.",
            ));
        }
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
                let mut rel004_err: Option<(String, String)> = None;
                if target <= cur {
                    rel004_err = Some((
                        format!("Target version '{target}' must be strictly greater than current version '{cur}'."),
                        "Choose a higher SemVer bump or version.".to_string(),
                    ));
                } else if let Some(max_cl) =
                    changelog.as_ref().and_then(ChangelogDoc::latest_version)
                {
                    if target <= max_cl {
                        rel004_err = Some((
                            format!("Target version '{target}' must exceed latest CHANGELOG.md release '{max_cl}'."),
                            "Select a strictly newer SemVer version.".to_string(),
                        ));
                    }
                }
                if rel004_err.is_none() {
                    if let Some((max_tag, _)) = parsed_tags.last() {
                        if target <= max_tag {
                            rel004_err = Some((
                                format!("Target version '{target}' must exceed latest git tag 'v{max_tag}'."),
                                "Select a version greater than all existing release tags.".to_string(),
                            ));
                        }
                    }
                }
                if rel004_err.is_none() && recommended_bump > BumpLevel::None {
                    let actual_bump = bump_between(cur, target).unwrap_or(BumpLevel::None);
                    if actual_bump < recommended_bump {
                        rel004_err = Some((
                            format!(
                                "Requested cut '{cur}' -> '{target}' ({}) is smaller than required '{}' bump from pending fragments/commits.",
                                actual_bump.as_str(),
                                recommended_bump.as_str()
                            ),
                            format!(
                                "Cut at least a '{}' bump (`adrkeep release cut {}`).",
                                recommended_bump.as_str(),
                                recommended_bump.as_str()
                            ),
                        ));
                    }
                }

                if let Some((msg, hint)) = rel004_err {
                    gates.push(fail_gate(
                        "REL004",
                        "SemVer Monotonicity & Bump Alignment",
                        Some("Cargo.toml".to_string()),
                        Some(1),
                        msg,
                        hint,
                    ));
                } else {
                    gates.push(pass_gate(
                        "REL004",
                        "SemVer Monotonicity & Bump Alignment",
                        AuditSeverity::Error,
                        Some("Cargo.toml".to_string()),
                        format!("Target '{target}' satisfies SemVer monotonicity and bump requirements from '{cur}'."),
                    ));
                }
            } else {
                gates.push(pass_gate(
                    "REL004",
                    "SemVer Monotonicity & Bump Alignment",
                    AuditSeverity::Info,
                    Some("Cargo.toml".to_string()),
                    "No explicit target bump specified and no pending bump-requiring changes.",
                ));
            }
        }
        ReleaseGateMode::VerifyCut | ReleaseGateMode::Tag => {
            if let Some(ref cur) = current_version {
                let mut err_msg = None;
                if let Some(ref doc) = changelog {
                    if let Some(max_cl) = doc.latest_version() {
                        if cur < max_cl {
                            err_msg = Some(format!(
                                "Manifest version '{cur}' is older than CHANGELOG.md release '{max_cl}'."
                            ));
                        }
                    }
                }
                if err_msg.is_none() {
                    let cur_tag = format!("v{cur}");
                    for (tv, tname) in &parsed_tags {
                        if tname != &cur_tag && tv >= cur {
                            err_msg = Some(format!(
                                "Manifest version '{cur}' does not strictly exceed existing tag '{tname}'."
                            ));
                            break;
                        }
                    }
                }
                if let Some(msg) = err_msg {
                    gates.push(fail_gate(
                        "REL004",
                        "SemVer Monotonicity & Bump Alignment",
                        Some("Cargo.toml".to_string()),
                        Some(1),
                        msg,
                        "Ensure the active version strictly exceeds all prior releases and git tags.",
                    ));
                } else {
                    gates.push(pass_gate(
                        "REL004",
                        "SemVer Monotonicity & Bump Alignment",
                        AuditSeverity::Error,
                        Some("Cargo.toml".to_string()),
                        format!(
                            "Version '{cur}' is monotonic across CHANGELOG.md and release tags."
                        ),
                    ));
                }
            } else {
                gates.push(fail_gate(
                    "REL004",
                    "SemVer Monotonicity & Bump Alignment",
                    Some("Cargo.toml".to_string()),
                    Some(1),
                    "Missing Cargo.toml version for monotonicity check.",
                    "Restore valid SemVer version in Cargo.toml.",
                ));
            }
        }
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

    // REL008: PR Change-Entry Gate
    if opts.require_change_entry {
        let base_ref = opts
            .diff_base
            .as_deref()
            .unwrap_or(cfg.base_branch.as_str());
        if !git_available {
            gates.push(fail_gate(
                "REL008",
                "PR Change-Entry Gate",
                Some(".changes".to_string()),
                None,
                "PR change-entry check requires an active git repository.",
                "Run inside git checkout without `--no-git`.",
            ));
        } else {
            match git.diff_changed_paths(base_ref) {
                Ok(changed) => match check_pr_change_entry(&changed) {
                    Ok(has_entry) => {
                        let msg = if has_entry {
                            "Release-impacting changes are accompanied by a changelog/fragment entry."
                                .to_string()
                        } else {
                            format!(
                                "No release-impacting files changed relative to '{base_ref}'."
                            )
                        };
                        gates.push(pass_gate(
                            "REL008",
                            "PR Change-Entry Gate",
                            AuditSeverity::Error,
                            Some(".changes".to_string()),
                            msg,
                        ));
                    }
                    Err(msg) => gates.push(fail_gate(
                        "REL008",
                        "PR Change-Entry Gate",
                        Some(".changes".to_string()),
                        None,
                        msg,
                        "Run `adrkeep changelog add --category ... --summary \"...\"` or update CHANGELOG.md.",
                    )),
                },
                Err(err) => gates.push(fail_gate(
                    "REL008",
                    "PR Change-Entry Gate",
                    Some(".changes".to_string()),
                    None,
                    format!("Failed to diff against '{base_ref}': {err}"),
                    "Ensure the diff base ref exists locally (e.g. `git fetch origin main`).",
                )),
            }
        }
    } else {
        gates.push(pass_gate(
            "REL008",
            "PR Change-Entry Gate",
            AuditSeverity::Info,
            Some(".changes".to_string()),
            "Skipped PR diff entry enforcement (`--require-entry` not enabled).",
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
                    changelog.as_ref(),
                    &mut gates,
                );
            } else {
                gates.push(pass_gate(
                    "REL010",
                    "Git Tag Integrity & Non-Collision",
                    AuditSeverity::Info,
                    None,
                    "Post-cut manifest and changelog verified cleanly before tagging.",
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
                changelog.as_ref(),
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

    EvaluatedContext {
        mode,
        manifest,
        changelog,
        fragments,
        fragment_errors,
        current_version,
        target_version,
        latest_tag,
        parsed_tags,
        commit_messages,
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
    changelog: Option<&ChangelogDoc>,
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
                "Cut the matching version in Cargo.toml / pyproject.toml / CHANGELOG.md before tagging.",
            ));
            return;
        }
    }

    if let Some(doc) = changelog {
        if doc.find_release(&parsed_tag).is_none() {
            gates.push(fail_gate(
                "REL010",
                "Git Tag Integrity & Non-Collision",
                Some("CHANGELOG.md".to_string()),
                Some(1),
                format!("Tag '{tag}' has no matching release entry in CHANGELOG.md."),
                "Promote release notes via `adrkeep release cut` before pushing tag.",
            ));
            return;
        }
    }

    if git_available {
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
                    "Create the annotated release tag first (`adrkeep release cut ... --tag`).",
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

        let origin_base = format!("refs/remotes/origin/{}", cfg.base_branch);
        if git.rev_exists(&origin_base) {
            let on_base = git.is_ancestor("HEAD", &origin_base).unwrap_or(false);
            let on_release_branch = git
                .current_branch()
                .map(|b| b.starts_with("release/"))
                .unwrap_or(false)
                || git.is_reachable_from_release_branch();
            if !on_base && !on_release_branch {
                gates.push(fail_gate(
                    "REL010",
                    "Git Tag Integrity & Non-Collision",
                    None,
                    None,
                    format!(
                        "Tagged commit HEAD is not reachable from '{}' or a 'release/*' branch.",
                        origin_base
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
        format!("Verified release tag '{tag}' matches manifest version, CHANGELOG.md, and HEAD."),
    ));
}

pub(crate) fn filter_changelog_status_gates(gates: Vec<GateCheckResult>) -> Vec<GateCheckResult> {
    gates
        .into_iter()
        .filter(|g| g.gate_id == "REL002" || g.gate_id == "REL008")
        .collect()
}
