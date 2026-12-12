use std::process::ExitCode;

use adrkeep_core::models::{AuditSeverity, CliEnvelope, Diagnostic};
use adrkeep_core::release::gates::{GateOptions, ReleaseGateMode};
use adrkeep_core::release::{check_release_gates, release_status, ReleaseReport};
use clap::{Args, Subcommand};

use crate::commands_lifecycle::{emit_diagnostics, print_json_envelope, CmdContext};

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
    pub(crate) allow_empty: bool,
    #[arg(long)]
    pub(crate) allow_dirty: bool,
    #[arg(long)]
    pub(crate) allow_branch: bool,
    #[arg(long)]
    pub(crate) no_git: bool,
    /// Require every commit since the latest tag to be a Conventional Commit (REL008)
    #[arg(long)]
    pub(crate) require_conventional: bool,
    /// Output format (text|json|github)
    #[arg(long, default_value = "text")]
    pub(crate) format: String,
}

#[derive(Debug, Clone, Subcommand)]
pub(crate) enum ReleaseAction {
    /// Evaluate read-only release readiness gates REL001-REL010
    Gates(GateArgs),
    /// Summarize Conventional Commits since the latest tag and the recommended bump
    Status {
        /// Analyze commits since this tag instead of the latest v* tag
        #[arg(long)]
        since_tag: Option<String>,
        /// Fail if any commit since the tag is not a Conventional Commit
        #[arg(long)]
        require_conventional: bool,
        /// Skip git inspection
        #[arg(long)]
        no_git: bool,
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
    if let Some(c) = &report.commit_summary {
        println!(
            "  commits: {} total, {} releasable since {}",
            c.total_commits,
            c.releasable_commits,
            c.since_ref.as_deref().unwrap_or("repository start")
        );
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

pub(crate) fn run_release(ctx: CmdContext<'_>, action: ReleaseAction) -> ExitCode {
    match action {
        ReleaseAction::Status {
            since_tag,
            require_conventional,
            no_git,
        } => emit_report(
            ctx,
            "release",
            release_status(
                ctx.repo_root,
                ctx.cfg,
                since_tag.as_deref(),
                require_conventional,
                no_git,
            ),
        ),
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
                    allow_empty: a.allow_empty,
                    allow_dirty: a.allow_dirty,
                    allow_branch: a.allow_branch,
                    no_git: a.no_git,
                    require_conventional: a.require_conventional,
                    since_tag: None,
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
    }
}
