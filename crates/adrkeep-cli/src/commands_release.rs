use std::process::ExitCode;

use adrkeep_core::models::{AuditSeverity, CliEnvelope, Diagnostic};
use adrkeep_core::release::changelog::ChangeCategory;
use adrkeep_core::release::gates::{GateOptions, ReleaseGateMode};
use adrkeep_core::release::semver::BumpLevel;
use adrkeep_core::release::{
    add_changelog_entry, changelog_notes, changelog_status, check_release_gates, cut_release,
    CutOptions, ReleaseReport,
};
use clap::{Args, Subcommand};

use crate::commands_lifecycle::{emit_diagnostics, print_json_envelope, CmdContext};

#[derive(Debug, Clone, Subcommand)]
pub(crate) enum ChangelogAction {
    /// Add a change fragment under .changes/
    Add {
        /// Category (added|changed|deprecated|removed|fixed|security)
        #[arg(long)]
        category: String,
        /// One-line summary
        #[arg(long)]
        summary: String,
        /// Bump level (major|minor|patch|none); defaults from category
        #[arg(long)]
        bump: Option<String>,
        /// Related ADR id (repeatable)
        #[arg(long = "adr")]
        adrs: Vec<String>,
        /// Fragment filename slug
        #[arg(long)]
        slug: Option<String>,
    },
    /// Show changelog / fragment status
    Status {
        /// Fail if the diff against --diff has no changelog entry
        #[arg(long)]
        require_entry: bool,
        /// Base ref to diff against
        #[arg(long)]
        diff: Option<String>,
        /// Analyze commits since this tag
        #[arg(long)]
        since_tag: Option<String>,
        /// Skip git inspection
        #[arg(long)]
        no_git: bool,
    },
    /// Print release notes for a version
    Notes {
        /// Version (default: newest released)
        #[arg(long)]
        version: Option<String>,
    },
}

#[derive(Debug, Clone, Args)]
pub(crate) struct GateArgs {
    /// Gate mode (ci|pre-cut|verify-cut|tag)
    #[arg(long, default_value = "ci")]
    pub(crate) mode: String,
    /// Target version
    #[arg(long)]
    pub(crate) target: Option<String>,
    /// Tag that must match the manifest version
    #[arg(long)]
    pub(crate) verify_tag: Option<String>,
    #[arg(long)]
    pub(crate) from_commits: bool,
    #[arg(long)]
    pub(crate) allow_empty: bool,
    #[arg(long)]
    pub(crate) allow_dirty: bool,
    #[arg(long)]
    pub(crate) allow_branch: bool,
    #[arg(long)]
    pub(crate) no_git: bool,
    /// Output format (text|json|github)
    #[arg(long, default_value = "text")]
    pub(crate) format: String,
}

#[derive(Debug, Clone, Subcommand)]
pub(crate) enum ReleaseAction {
    /// Evaluate release gates REL001-REL010
    Gates(GateArgs),
    /// Cut a release (bump|X.Y.Z)
    Cut {
        /// major|minor|patch|X.Y.Z
        target: String,
        #[arg(long)]
        date: Option<String>,
        #[arg(long)]
        from_commits: bool,
        #[arg(long)]
        allow_empty: bool,
        #[arg(long)]
        allow_dirty: bool,
        #[arg(long)]
        allow_branch: bool,
        #[arg(long)]
        no_git: bool,
        #[arg(long)]
        dry_run: bool,
        /// Create a release commit
        #[arg(long)]
        commit: bool,
        /// Create an annotated tag (implies --commit)
        #[arg(long)]
        tag: bool,
    },
}

fn failure_diagnostics(report: &ReleaseReport) -> Vec<Diagnostic> {
    report
        .gates
        .iter()
        .filter(|g| !g.passed)
        .map(|g| Diagnostic {
            code: g.gate_id.clone(),
            severity: g.severity,
            file_path: g.file_path.clone(),
            line_start: g.line_start,
            line_end: None,
            message: g.message.clone(),
            remediation_hint: g.remediation_hint.clone(),
        })
        .collect()
}

fn emit_report(ctx: CmdContext<'_>, command: &str, report: ReleaseReport) -> ExitCode {
    let diagnostics = failure_diagnostics(&report);
    let ok = report.ready;
    if ctx.json_mode {
        let mut env = CliEnvelope::success(command, report);
        env.ok = ok;
        env.exit_code = if ok { 0 } else { 1 };
        env.diagnostics = diagnostics;
        print_json_envelope(&env);
    } else {
        print_text(&report);
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn print_text(report: &ReleaseReport) {
    println!(
        "{:?}: ready={} current={} target={} bump={:?}",
        report.action,
        report.ready,
        report.current_version.as_deref().unwrap_or("-"),
        report.target_version.as_deref().unwrap_or("-"),
        report.recommended_bump
    );
    for f in &report.pending_fragments {
        println!("  fragment: {f:?}");
    }
    for g in &report.gates {
        println!(
            "  [{}] {} {}: {}",
            if g.passed { "PASS" } else { "FAIL" },
            g.gate_id,
            g.name,
            g.message
        );
        if !g.passed {
            if let Some(h) = &g.remediation_hint {
                println!("        hint: {h}");
            }
        }
    }
    for p in &report.affected_files {
        println!("  wrote: {p}");
    }
    for p in &report.removed_files {
        println!("  removed: {p}");
    }
    if let Some(n) = &report.release_notes {
        println!("{n}");
    }
}

fn print_github(report: &ReleaseReport) {
    for g in &report.gates {
        if g.passed {
            continue;
        }
        let level = if g.severity == AuditSeverity::Error {
            "error"
        } else {
            "warning"
        };
        let msg = g.message.replace('\n', " ");
        match (&g.file_path, g.line_start) {
            (Some(f), Some(l)) => {
                println!("::{level} file={f},line={l},title={}::{msg}", g.gate_id)
            }
            (Some(f), None) => println!("::{level} file={f},title={}::{msg}", g.gate_id),
            _ => println!("::{level} title={}::{msg}", g.gate_id),
        }
    }
}

fn simple_error(ctx: CmdContext<'_>, command: &str, code: &str, message: String) -> ExitCode {
    emit_diagnostics(
        command,
        2,
        ctx.json_mode,
        vec![Diagnostic {
            code: code.to_string(),
            severity: AuditSeverity::Error,
            file_path: None,
            line_start: None,
            line_end: None,
            message,
            remediation_hint: None,
        }],
    )
}

pub(crate) fn run_changelog(ctx: CmdContext<'_>, action: ChangelogAction) -> ExitCode {
    match action {
        ChangelogAction::Add {
            category,
            summary,
            bump,
            adrs,
            slug,
        } => {
            let Some(cat) = ChangeCategory::parse(&category) else {
                return simple_error(
                    ctx,
                    "changelog",
                    "INVALID_CATEGORY",
                    format!("Unknown changelog category '{category}'."),
                );
            };
            let bump = match bump.as_deref() {
                None => None,
                Some(raw) => match BumpLevel::parse_cut_bump(raw).or(if raw == "none" {
                    Some(BumpLevel::None)
                } else {
                    None
                }) {
                    Some(b) => Some(b),
                    None => {
                        return simple_error(
                            ctx,
                            "changelog",
                            "INVALID_BUMP",
                            format!("Unknown bump level '{raw}'."),
                        )
                    }
                },
            };
            match add_changelog_entry(ctx.repo_root, cat, bump, &adrs, &summary, slug.as_deref()) {
                Ok(r) => emit_report(ctx, "changelog", r),
                Err(e) => simple_error(ctx, "changelog", "CHANGELOG_ADD_FAILED", e),
            }
        }
        ChangelogAction::Status {
            require_entry,
            diff,
            since_tag,
            no_git,
        } => {
            let r = changelog_status(
                ctx.repo_root,
                ctx.cfg,
                diff.as_deref(),
                require_entry,
                since_tag.as_deref(),
                no_git,
            );
            emit_report(ctx, "changelog", r)
        }
        ChangelogAction::Notes { version } => {
            match changelog_notes(ctx.repo_root, version.as_deref()) {
                Ok(r) => emit_report(ctx, "changelog", r),
                Err(e) => simple_error(ctx, "changelog", "CHANGELOG_NOTES_FAILED", e),
            }
        }
    }
}

pub(crate) fn run_release(ctx: CmdContext<'_>, action: ReleaseAction) -> ExitCode {
    match action {
        ReleaseAction::Gates(a) => {
            let Some(mode) = ReleaseGateMode::parse(&a.mode) else {
                return simple_error(
                    ctx,
                    "release",
                    "INVALID_MODE",
                    format!("Unknown gate mode '{}'.", a.mode),
                );
            };
            let format = a.format.trim().to_ascii_lowercase();
            if !matches!(format.as_str(), "text" | "json" | "github") {
                return simple_error(
                    ctx,
                    "release",
                    "INVALID_FORMAT",
                    format!(
                        "Unsupported format '{}'. Use text, json or github.",
                        a.format
                    ),
                );
            }
            let report = check_release_gates(
                ctx.repo_root,
                ctx.cfg,
                &GateOptions {
                    mode: Some(mode),
                    target_version: a.target,
                    verify_tag: a.verify_tag,
                    from_commits: a.from_commits,
                    allow_empty: a.allow_empty,
                    allow_dirty: a.allow_dirty,
                    allow_branch: a.allow_branch,
                    no_git: a.no_git,
                    require_change_entry: false,
                    diff_base: None,
                },
            );
            if format == "github" && !ctx.json_mode {
                print_github(&report);
                return if report.ready {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::from(1)
                };
            }
            let ctx = CmdContext {
                json_mode: ctx.json_mode || format == "json",
                ..ctx
            };
            emit_report(ctx, "release", report)
        }
        ReleaseAction::Cut {
            target,
            date,
            from_commits,
            allow_empty,
            allow_dirty,
            allow_branch,
            no_git,
            dry_run,
            commit,
            tag,
        } => {
            let opts = CutOptions {
                target_spec: target,
                release_date: date,
                from_commits,
                allow_empty,
                allow_dirty,
                allow_branch,
                no_git,
                dry_run,
                commit,
                tag,
            };
            match cut_release(ctx.repo_root, ctx.cfg, &opts) {
                Ok(r) => emit_report(ctx, "release", r),
                Err(e) => simple_error(ctx, "release", "RELEASE_CUT_FAILED", e),
            }
        }
    }
}
