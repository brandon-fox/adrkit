//! CLI handlers for `adr templates` and `adr audit` / `pyadr check-adr-repo` /
//! `git-adr pre-merge-checks`.

use std::process::ExitCode;

use adrkit_core::audit::reporters::{render_audit_github, render_audit_sarif, render_audit_text};
use adrkit_core::audit::{run_audit, AuditOptions};
use adrkit_core::models::{AuditMode, AuditSeverity, CliEnvelope, Diagnostic, InvocationPersona};
use adrkit_core::templates::{list_archetypes, resolve_archetype};

use crate::commands_lifecycle::{emit_diagnostics, print_json_envelope, CmdContext};

pub(crate) fn run_templates_list(ctx: CmdContext<'_>) -> ExitCode {
    let items = list_archetypes(ctx.repo_root, ctx.cfg);
    if ctx.json_mode {
        print_json_envelope(&CliEnvelope::success("templates", items));
    } else {
        for item in items {
            let ttl = item
                .max_ttl_days
                .map(|d| format!(" | max_ttl={}d", d))
                .unwrap_or_default();
            println!(
                "{:16} | {:10}{} | {}",
                item.name, item.tier, ttl, item.summary
            );
        }
    }
    ExitCode::SUCCESS
}

pub(crate) fn run_templates_show(ctx: CmdContext<'_>, name: &str) -> ExitCode {
    match resolve_archetype(ctx.repo_root, ctx.cfg, name) {
        Ok(arch) => {
            let desc = arch.descriptor();
            if ctx.json_mode {
                print_json_envelope(&CliEnvelope::success("templates", desc));
            } else {
                println!(
                    "name: {}\ntier: {}\nformat: {:?}\nsummary: {}\nrequired_frontmatter: {:?}\nrequired_sections: {:?}\n---\n{}",
                    desc.name,
                    desc.tier,
                    arch.format,
                    desc.summary,
                    desc.required_frontmatter_keys,
                    desc.required_sections,
                    arch.template_j2
                );
            }
            ExitCode::SUCCESS
        }
        Err(err) => emit_diagnostics(
            "templates",
            2,
            ctx.json_mode,
            vec![Diagnostic {
                code: "UNKNOWN_ARCHETYPE".to_string(),
                severity: AuditSeverity::Error,
                file_path: None,
                line_start: None,
                line_end: None,
                message: err.to_string(),
                remediation_hint: Some(
                    "Run `adr templates list` to see available archetypes.".to_string(),
                ),
            }],
        ),
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct AuditCliFlags<'a> {
    pub(crate) compat_pyadr: bool,
    pub(crate) pre_merge: bool,
    pub(crate) fix: bool,
    pub(crate) deny_warnings: bool,
    pub(crate) format: &'a str,
}

fn active_diagnostics(findings: &[adrkit_core::models::AuditFinding]) -> Vec<Diagnostic> {
    findings
        .iter()
        .filter(|f| !f.is_grandfathered)
        .map(|f| Diagnostic {
            code: f.rule_id.clone(),
            severity: f.severity,
            file_path: Some(f.file_path.clone()),
            line_start: Some(f.line_start),
            line_end: Some(f.line_end),
            message: f.message.clone(),
            remediation_hint: Some(f.remediation_hint.clone()),
        })
        .collect()
}

pub(crate) fn run_audit_cmd(
    ctx: CmdContext<'_>,
    command_name: &str,
    flags: AuditCliFlags<'_>,
) -> ExitCode {
    // Mode precedence: explicit `--pre-merge` > `--compat-pyadr` / `pyadr` persona > `Full`.
    let mode = if flags.pre_merge {
        AuditMode::PreMerge
    } else if flags.compat_pyadr || ctx.persona == InvocationPersona::Pyadr {
        AuditMode::CompatPyadr
    } else {
        AuditMode::Full
    };

    let format_lower = flags.format.trim().to_ascii_lowercase();
    if !matches!(format_lower.as_str(), "text" | "json" | "sarif" | "github") {
        return emit_diagnostics(
            command_name,
            2,
            ctx.json_mode || format_lower == "json",
            vec![Diagnostic {
                code: "INVALID_FORMAT".to_string(),
                severity: AuditSeverity::Error,
                file_path: None,
                line_start: None,
                line_end: None,
                message: format!("Unsupported audit output format '{}'.", flags.format),
                remediation_hint: Some("Use one of: text, json, sarif, github.".to_string()),
            }],
        );
    }

    let report = match run_audit(
        ctx.repo_root,
        ctx.cfg,
        &AuditOptions {
            mode,
            fix: flags.fix,
            today: None,
        },
    ) {
        Ok(r) => r,
        Err(err) => {
            return emit_diagnostics(
                command_name,
                err.exit_code(),
                ctx.json_mode || format_lower == "json",
                vec![err.to_diagnostic()],
            )
        }
    };

    // Warnings alone pass (exit 0) unless `--deny-warnings` is explicitly enabled.
    let failed = report.error_count > 0 || (flags.deny_warnings && report.warning_count > 0);
    let exit_code = if failed { 1 } else { 0 };

    if format_lower == "sarif" {
        if let Ok(rendered) = serde_json::to_string_pretty(&render_audit_sarif(&report)) {
            println!("{rendered}");
        }
    } else if ctx.json_mode || format_lower == "json" {
        let diags = active_diagnostics(&report.findings);
        let env = CliEnvelope {
            schema_version: "1.0".to_string(),
            ok: !failed,
            command: command_name.to_string(),
            exit_code,
            data: Some(report),
            diagnostics: diags,
        };
        print_json_envelope(&env);
    } else if format_lower == "github" {
        let out = render_audit_github(&report);
        if !out.is_empty() {
            println!("{out}");
        }
    } else {
        println!("{}", render_audit_text(&report));
    }

    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
