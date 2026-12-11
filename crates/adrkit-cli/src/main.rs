#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use adrkit_core::config::ResolvedConfig;
use adrkit_core::models::{
    builtin_command_catalog, builtin_rule_catalog, AuditSeverity, CapabilitiesReport, CliEnvelope,
    Diagnostic, InvocationPersona,
};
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

    /// Print embedded Draft 2020-12 JSON Schema (frontmatter|envelope|context|capabilities)
    Schema {
        /// Schema target name
        name: String,
    },

    /// Display resolved repository configuration and precedence source
    Config,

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

fn emit_config_error(
    command: &str,
    json_mode: bool,
    err: &adrkit_core::config::ConfigError,
) -> ExitCode {
    let diag = Diagnostic {
        code: "CONFIG_ERROR".to_string(),
        severity: AuditSeverity::Error,
        file_path: None,
        line_start: None,
        line_end: None,
        message: err.to_string(),
        remediation_hint: Some(
            "Check .adr.toml, pyproject.toml [tool.adr], or .adr INI syntax.".to_string(),
        ),
    };
    if json_mode {
        let env: CliEnvelope<serde_json::Value> = CliEnvelope::failure(command, 2, vec![diag]);
        print_json_envelope(&env);
    } else {
        eprintln!("error [CONFIG_ERROR]: {err}");
    }
    ExitCode::from(2)
}

fn emit_planned_stub(command: &str, milestone: &str, json_mode: bool) -> ExitCode {
    let msg = format!("Command '{command}' is scheduled for Milestone {milestone} and is not yet implemented in M0.");
    let hint = format!("Run `adr capabilities --json` to inspect ready Milestone M0 commands; implement {milestone} next.");
    let diag = Diagnostic {
        code: "NOT_IMPLEMENTED_YET".to_string(),
        severity: AuditSeverity::Error,
        file_path: None,
        line_start: None,
        line_end: None,
        message: msg.clone(),
        remediation_hint: Some(hint),
    };
    if json_mode {
        let env: CliEnvelope<serde_json::Value> = CliEnvelope::failure(command, 2, vec![diag]);
        print_json_envelope(&env);
    } else {
        eprintln!("error [NOT_IMPLEMENTED_YET]: {msg}");
    }
    ExitCode::from(2)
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
                let env = CliEnvelope::success("capabilities", report);
                print_json_envelope(&env);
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
                let diag = Diagnostic {
                    code: "UNKNOWN_SCHEMA".to_string(),
                    severity: AuditSeverity::Error,
                    file_path: None,
                    line_start: None,
                    line_end: None,
                    message: format!("Unknown schema '{name}'."),
                    remediation_hint: Some(
                        "Use one of: frontmatter, envelope, context, capabilities.".to_string(),
                    ),
                };
                if cli.json {
                    let env: CliEnvelope<serde_json::Value> =
                        CliEnvelope::failure("schema", 2, vec![diag]);
                    print_json_envelope(&env);
                } else {
                    eprintln!("error [UNKNOWN_SCHEMA]: Unknown schema '{name}'. Valid options: frontmatter, envelope, context, capabilities.");
                }
                return ExitCode::from(2);
            };
            if cli.json {
                match kind.to_value() {
                    Ok(val) => {
                        let env = CliEnvelope::success("schema", val);
                        print_json_envelope(&env);
                    }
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
                let env = CliEnvelope::success("config", summary);
                print_json_envelope(&env);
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
