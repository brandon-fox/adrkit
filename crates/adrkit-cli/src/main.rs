#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use adrkit_core::config::ResolvedConfig;
use adrkit_core::models::{
    builtin_command_catalog, builtin_rule_catalog, AdrStatus, AuditSeverity, CapabilitiesReport,
    CliEnvelope, Diagnostic, InvocationPersona,
};
use adrkit_core::parser::{discover_adr_files, parse_adr_file, resolve_adr_target};
use adrkit_core::schemas::SchemaKind;
use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "adr",
    version,
    about = "Fast, portable, agent-native ADR lifecycle and governance CLI (adr / pyadr / git-adr)"
)]
struct Cli {
    /// Repository root path (defaults to current working directory)
    #[arg(long, global = true, default_value = ".")]
    repo_root: PathBuf,

    /// Emit deterministic JSON conforming to schemas/cli-envelope.schema.json
    #[arg(long, global = true)]
    json: bool,

    /// Disable interactive prompts and $EDITOR spawning
    #[arg(long, global = true)]
    non_interactive: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Discover CLI commands, audit rules, and resolved configuration
    Capabilities,

    /// Print embedded Draft 2020-12 JSON Schema (frontmatter|envelope|context|capabilities|record)
    Schema {
        /// Schema target name
        name: String,
    },

    /// Display resolved repository configuration and precedence source
    Config,

    /// Parse and inspect a single ADR record by numeric ID, slug, or file path
    Inspect {
        /// Numeric ID (e.g. 0042 or 42), filename stem, or file path
        target: String,
    },

    /// Discover and list ADR records in the configured records directory
    List {
        /// Optional status filter (proposed|accepted|rejected|deprecated|superseded)
        #[arg(long)]
        status: Option<String>,
    },

    /// Run built-in JSON-RPC 2.0 MCP server over stdio
    Mcp,

    /// Initialize an ADR repository directory (Milestone M2)
    Init,

    /// Propose a new ADR draft (Milestone M2)
    #[command(visible_alias = "new")]
    Propose {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },

    /// Accept a proposed ADR (Milestone M2)
    Accept {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },

    /// Reject a proposed ADR (Milestone M2)
    Reject {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },

    /// Deprecate an accepted ADR (Milestone M2)
    Deprecate {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },

    /// Atomically supersede an accepted ADR with a replacement (Milestone M2)
    Supersede {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },

    /// Regenerate ADR index.md (Milestone M2)
    #[command(visible_alias = "toc")]
    Index,

    /// Synchronize ADR filenames with titles (Milestone M2)
    Sync,

    /// Migrate Format v1 MADR 2.1.2 ADRs to Format v2 YAML frontmatter (Milestone M2)
    Migrate {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },

    /// Audit repository ADRs against ADR001-ADR011 (Milestone M3)
    #[command(visible_alias = "check-adr-repo")]
    Audit {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },

    /// Legacy git-adr pre-merge ADR gate (Milestone M3)
    #[command(name = "pre-merge-checks")]
    PreMergeChecks,

    /// Query active ADRs and do_not_follow guardrails for paths or diff (Milestone M4)
    Context {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },

    /// Legacy git-adr standardized ADR commit helper (Milestone M2)
    Commit {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },

    /// Legacy pyadr/git-adr helper utilities (Milestone M2)
    Helper {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
}

fn detect_persona() -> InvocationPersona {
    if let Ok(env_persona) = std::env::var("ADRKIT_INVOKED_AS") {
        if !env_persona.trim().is_empty() {
            return InvocationPersona::from_name(&env_persona);
        }
    }
    if let Some(arg0) = std::env::args_os().next() {
        if let Some(stem) = Path::new(&arg0).file_stem().and_then(|s| s.to_str()) {
            return InvocationPersona::from_name(stem);
        }
    }
    InvocationPersona::Adr
}

fn is_truthy_env(key: &str) -> bool {
    std::env::var(key)
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

fn detect_non_interactive(flag: bool) -> bool {
    flag || !std::io::stdin().is_terminal() || is_truthy_env("CI") || is_truthy_env("ADR_AGENT")
}

fn print_json_envelope<T: serde::Serialize>(envelope: &CliEnvelope<T>) {
    match serde_json::to_string_pretty(envelope) {
        Ok(rendered) => println!("{rendered}"),
        Err(err) => eprintln!("failed to serialize JSON output: {err}"),
    }
}

fn emit_diagnostics(
    command: &str,
    exit_code: i32,
    json_mode: bool,
    diagnostics: Vec<Diagnostic>,
) -> ExitCode {
    if json_mode {
        let env: CliEnvelope<serde_json::Value> =
            CliEnvelope::failure(command, exit_code, diagnostics);
        print_json_envelope(&env);
    } else {
        for diag in diagnostics {
            match (diag.file_path, diag.line_start) {
                (Some(path), Some(line)) => {
                    eprintln!("error [{}] {path}:{line}: {}", diag.code, diag.message);
                }
                (Some(path), None) => {
                    eprintln!("error [{}] {path}: {}", diag.code, diag.message);
                }
                _ => eprintln!("error [{}]: {}", diag.code, diag.message),
            }
        }
    }
    ExitCode::from(exit_code.clamp(1, 255) as u8)
}

fn emit_config_error(
    command: &str,
    json_mode: bool,
    err: &adrkit_core::config::ConfigError,
) -> ExitCode {
    emit_diagnostics(
        command,
        2,
        json_mode,
        vec![Diagnostic {
            code: "CONFIG_ERROR".to_string(),
            severity: AuditSeverity::Error,
            file_path: None,
            line_start: None,
            line_end: None,
            message: err.to_string(),
            remediation_hint: Some(
                "Check .adr.toml, pyproject.toml [tool.adr], or .adr INI syntax.".to_string(),
            ),
        }],
    )
}

fn emit_planned_stub(command: &str, milestone: &str, json_mode: bool) -> ExitCode {
    let msg = format!(
        "Command '{command}' is scheduled for Milestone {milestone} and is not yet implemented."
    );
    let hint = format!(
        "Run `adr capabilities --json` to inspect ready commands; implement {milestone} next."
    );
    emit_diagnostics(
        command,
        2,
        json_mode,
        vec![Diagnostic {
            code: "NOT_IMPLEMENTED_YET".to_string(),
            severity: AuditSeverity::Error,
            file_path: None,
            line_start: None,
            line_end: None,
            message: msg,
            remediation_hint: Some(hint),
        }],
    )
}

fn run_inspect(repo_root: &Path, cfg: &ResolvedConfig, target: &str, json_mode: bool) -> ExitCode {
    let records_dir = repo_root.join(&cfg.records_dir);
    let path = match resolve_adr_target(repo_root, &records_dir, target) {
        Ok(p) => p,
        Err(err) => {
            return emit_diagnostics(
                "inspect",
                err.exit_code(),
                json_mode,
                vec![err.to_diagnostic()],
            )
        }
    };

    match parse_adr_file(repo_root, &path) {
        Ok(record) => {
            if json_mode {
                let env = CliEnvelope::success("inspect", record);
                print_json_envelope(&env);
            } else {
                let id_display = record.numeric_id.as_deref().unwrap_or("XXXX");
                println!(
                    "{id_display} | {} | {} | {:?} | {}",
                    record.frontmatter.status.as_str(),
                    record.frontmatter.date,
                    record.format_version,
                    record.title
                );
            }
            ExitCode::SUCCESS
        }
        Err(err) => emit_diagnostics(
            "inspect",
            err.exit_code(),
            json_mode,
            vec![err.to_diagnostic()],
        ),
    }
}

fn run_list(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    status_filter: Option<&str>,
    json_mode: bool,
) -> ExitCode {
    let filter = match status_filter {
        Some(raw) => match AdrStatus::parse_token(raw) {
            Some(s) => Some(s),
            None => {
                return emit_diagnostics(
                    "list",
                    2,
                    json_mode,
                    vec![Diagnostic {
                        code: "INVALID_STATUS".to_string(),
                        severity: AuditSeverity::Error,
                        file_path: None,
                        line_start: None,
                        line_end: None,
                        message: format!("Invalid ADR status filter '{raw}'."),
                        remediation_hint: Some(
                            "Use one of: proposed, accepted, rejected, deprecated, superseded."
                                .to_string(),
                        ),
                    }],
                );
            }
        },
        None => None,
    };

    let records_dir = repo_root.join(&cfg.records_dir);
    let paths = match discover_adr_files(&records_dir) {
        Ok(p) => p,
        Err(err) => {
            return emit_diagnostics(
                "list",
                2,
                json_mode,
                vec![Diagnostic {
                    code: "IO_ERROR".to_string(),
                    severity: AuditSeverity::Error,
                    file_path: Some(records_dir.display().to_string()),
                    line_start: None,
                    line_end: None,
                    message: format!("Failed to scan records directory: {err}"),
                    remediation_hint: Some(
                        "Verify records_dir exists and is readable.".to_string(),
                    ),
                }],
            );
        }
    };

    let mut records = Vec::new();
    let mut diagnostics = Vec::new();
    for path in paths {
        match parse_adr_file(repo_root, &path) {
            Ok(rec) => {
                if filter.is_none() || filter == Some(rec.frontmatter.status) {
                    records.push(rec);
                }
            }
            Err(err) => diagnostics.push(err.to_diagnostic()),
        }
    }

    if !diagnostics.is_empty() {
        return emit_diagnostics("list", 1, json_mode, diagnostics);
    }

    if json_mode {
        let env = CliEnvelope::success("list", records);
        print_json_envelope(&env);
    } else if records.is_empty() {
        println!("No matching ADR records found in '{}'.", cfg.records_dir);
    } else {
        for rec in &records {
            let id_display = rec.numeric_id.as_deref().unwrap_or("XXXX");
            println!(
                "{id_display} | {:10} | {} | {}",
                rec.frontmatter.status.as_str(),
                rec.frontmatter.date,
                rec.title
            );
        }
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let persona = detect_persona();
    let non_interactive = detect_non_interactive(cli.non_interactive);
    let env_map: BTreeMap<String, String> = std::env::vars().collect();

    match cli.command {
        Commands::Capabilities => {
            let cfg = match ResolvedConfig::load(&cli.repo_root, &env_map) {
                Ok(c) => c,
                Err(err) => return emit_config_error("capabilities", cli.json, &err),
            };
            let report = CapabilitiesReport {
                binary_name: "adrkit".to_string(),
                invoked_as: persona,
                version: env!("CARGO_PKG_VERSION").to_string(),
                non_interactive,
                supported_personas: vec![
                    InvocationPersona::Adr,
                    InvocationPersona::Pyadr,
                    InvocationPersona::GitAdr,
                ],
                supported_formats: vec![
                    "text".to_string(),
                    "json".to_string(),
                    "sarif".to_string(),
                    "github".to_string(),
                ],
                commands: builtin_command_catalog(),
                audit_rules: builtin_rule_catalog(),
                resolved_config: cfg.to_summary(),
            };
            if cli.json {
                print_json_envelope(&CliEnvelope::success("capabilities", report));
            } else {
                println!(
                    "adrkit {} (invoked as '{}', records_dir='{}', source={:?})",
                    report.version,
                    report.invoked_as.as_str(),
                    report.resolved_config.records_dir,
                    report.resolved_config.config_source
                );
            }
            ExitCode::SUCCESS
        }
        Commands::Schema { name } => {
            let Some(kind) = SchemaKind::parse(&name) else {
                return emit_diagnostics(
                    "schema",
                    2,
                    cli.json,
                    vec![Diagnostic {
                        code: "UNKNOWN_SCHEMA".to_string(),
                        severity: AuditSeverity::Error,
                        file_path: None,
                        line_start: None,
                        line_end: None,
                        message: format!("Unknown schema '{name}'."),
                        remediation_hint: Some(
                            "Use one of: frontmatter, envelope, context, capabilities, record."
                                .to_string(),
                        ),
                    }],
                );
            };
            if cli.json {
                match kind.to_value() {
                    Ok(val) => print_json_envelope(&CliEnvelope::success("schema", val)),
                    Err(err) => {
                        eprintln!("internal schema error: {err}");
                        return ExitCode::from(2);
                    }
                }
            } else {
                print!("{}", kind.raw_json());
            }
            ExitCode::SUCCESS
        }
        Commands::Config => {
            let cfg = match ResolvedConfig::load(&cli.repo_root, &env_map) {
                Ok(c) => c,
                Err(err) => return emit_config_error("config", cli.json, &err),
            };
            let summary = cfg.to_summary();
            if cli.json {
                print_json_envelope(&CliEnvelope::success("config", summary));
            } else {
                println!(
                    "repo_root = {}\nrecords_dir = {}\nconfig_source = {:?}\nid_strategy = {:?}\ndefault_archetype = {}\nbase_branch = {}",
                    summary.repo_root,
                    summary.records_dir,
                    summary.config_source,
                    summary.id_strategy,
                    summary.default_archetype,
                    summary.base_branch
                );
            }
            ExitCode::SUCCESS
        }
        Commands::Inspect { target } => {
            let cfg = match ResolvedConfig::load(&cli.repo_root, &env_map) {
                Ok(c) => c,
                Err(err) => return emit_config_error("inspect", cli.json, &err),
            };
            run_inspect(&cli.repo_root, &cfg, &target, cli.json)
        }
        Commands::List { status } => {
            let cfg = match ResolvedConfig::load(&cli.repo_root, &env_map) {
                Ok(c) => c,
                Err(err) => return emit_config_error("list", cli.json, &err),
            };
            run_list(&cli.repo_root, &cfg, status.as_deref(), cli.json)
        }
        Commands::Mcp => match adrkit_mcp::run_stdio(cli.repo_root) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("mcp server error: {err}");
                ExitCode::from(2)
            }
        },
        Commands::Init => emit_planned_stub("init", "M2", cli.json),
        Commands::Propose { .. } => emit_planned_stub("propose", "M2", cli.json),
        Commands::Accept { .. } => emit_planned_stub("accept", "M2", cli.json),
        Commands::Reject { .. } => emit_planned_stub("reject", "M2", cli.json),
        Commands::Deprecate { .. } => emit_planned_stub("deprecate", "M2", cli.json),
        Commands::Supersede { .. } => emit_planned_stub("supersede", "M2", cli.json),
        Commands::Index => emit_planned_stub("index", "M2", cli.json),
        Commands::Sync => emit_planned_stub("sync", "M2", cli.json),
        Commands::Migrate { .. } => emit_planned_stub("migrate", "M2", cli.json),
        Commands::Audit { .. } => emit_planned_stub("audit", "M3", cli.json),
        Commands::PreMergeChecks => emit_planned_stub("pre-merge-checks", "M3", cli.json),
        Commands::Context { .. } => emit_planned_stub("context", "M4", cli.json),
        Commands::Commit { .. } => emit_planned_stub("commit", "M2", cli.json),
        Commands::Helper { .. } => emit_planned_stub("helper", "M2", cli.json),
    }
}
