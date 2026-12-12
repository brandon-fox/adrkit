#![forbid(unsafe_code)]

//! Multi-call CLI entrypoint (`adr`, `pyadr`, `git-adr`).
//!
//! `adr` parses global flags (`--repo-root`, `--json`, `--non-interactive`),
//! detects the invoked persona (`ADRKEEP_INVOKED_AS` or `argv[0]`), resolves
//! repository config via [`ResolvedConfig::load`], and dispatches to lifecycle,
//! template, audit, context, or stdio MCP handlers.

mod commands_audit;
mod commands_context;
mod commands_lifecycle;
mod commands_release;

use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use adrkeep_core::config::ResolvedConfig;
use adrkeep_core::models::{
    builtin_command_catalog, builtin_rule_catalog, AdrStatus, AuditSeverity, CapabilitiesReport,
    CliEnvelope, Diagnostic, InvocationPersona,
};
use adrkeep_core::parser::{discover_adr_files, parse_adr_file, resolve_adr_target};
use adrkeep_core::schemas::SchemaKind;
use clap::{Parser, Subcommand};

use commands_audit::{run_audit_cmd, run_templates_list, run_templates_show, AuditCliFlags};
use commands_context::run_context;
use commands_lifecycle::{
    emit_config_error, emit_diagnostics, print_json_envelope, run_commit, run_deprecate,
    run_helper, run_index, run_init, run_migrate, run_propose, run_supersede, run_sync,
    run_transition, CmdContext, GitOpts, GitStageCommitArgs, ProposeMetaArgs,
};
use commands_release::{run_release, ReleaseAction};

#[derive(Debug, Parser)]
#[command(
    name = "adrkeep",
    version,
    about = "Fast, portable, agent-native ADR lifecycle and governance CLI (adrkeep / pyadr / git-adr)",
    after_long_help = "Exit codes:\n  0  Success (or audit warnings without --deny-warnings)\n  1  Domain or governance failure: audit errors, invalid state transition, supersession cycle, unparseable ADR, or warnings with --deny-warnings\n  2  Usage, configuration, I/O, or missing/ambiguous target error"
)]
struct Cli {
    /// Repository root path (defaults to current working directory)
    #[arg(long, global = true, default_value = ".")]
    repo_root: PathBuf,

    /// Override ADR records directory (takes precedence over environment and config files)
    #[arg(long, global = true)]
    records_dir: Option<String>,

    /// Emit deterministic JSON conforming to schemas/cli-envelope.schema.json
    #[arg(long, global = true)]
    json: bool,

    /// Disable interactive prompts and $EDITOR spawning (pyadr: -n, --no-interaction)
    #[arg(long, global = true, short = 'n', alias = "no-interaction")]
    non_interactive: bool,

    /// pyadr (cleo) compatibility: accepted, no effect
    #[arg(long, short = 'q', global = true, hide = true)]
    quiet: bool,

    /// pyadr (cleo) compatibility: accepted, no effect (-v, -vv, -vvv)
    #[arg(long, short = 'v', global = true, hide = true, action = clap::ArgAction::Count)]
    verbose: u8,

    /// pyadr (cleo) compatibility: accepted, no effect
    #[arg(long, global = true, hide = true)]
    ansi: bool,

    /// pyadr (cleo) compatibility: accepted, no effect
    #[arg(long, global = true, hide = true)]
    no_ansi: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum TemplatesSubcommand {
    /// List available archetypes across repo-local, org-pack, and built-in tiers
    List,
    /// Show template source and schema constraints for a single archetype
    Show {
        /// Archetype name (e.g. default, security-waiver, data-contract)
        name: String,
    },
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Discover CLI commands, audit rules, and resolved configuration
    Capabilities,

    /// Print embedded Draft 2020-12 JSON Schema (frontmatter|envelope|context|capabilities|record|lifecycle|audit)
    Schema {
        /// Schema target name
        name: String,
    },

    /// Inspect or mutate repository configuration (list | get KEY | set KEY VALUE)
    Config {
        /// Optional subcommand (list|get|set) or legacy pyadr `<key> [<value>]`
        args: Vec<String>,
    },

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

    /// List and inspect 3-tier sandboxed ADR archetypes and schemas
    Templates {
        #[command(subcommand)]
        action: TemplatesSubcommand,
    },

    /// Run built-in JSON-RPC 2.0 MCP server over stdio
    Mcp,

    /// Initialize an ADR repository directory (Format v2 by default; v1 for pyadr/git-adr unless .adr.toml exists)
    Init {
        /// Initial ADR format (v2 or v1)
        #[arg(long)]
        format: Option<String>,
        /// Bootstrap .agents/skills/adr/SKILL.md, idempotent AGENTS.md section, and .mcp.json
        #[arg(long)]
        agents: bool,
        /// Merge adrkeep stdio MCP entry into .mcp.json without overwriting other servers
        #[arg(long)]
        mcp: bool,
    },

    /// Propose a new ADR draft (XXXX-slug.md or sequential NNNN-slug.md)
    #[command(visible_alias = "new")]
    Propose {
        /// ADR title words (or supply `title` via --from-json)
        title: Vec<String>,
        /// Optional JSON draft payload containing title/context/decision/owners/affects
        #[arg(long)]
        from_json: Option<PathBuf>,
        /// Create a new git branch `adr/propose-<slug>`
        #[arg(long)]
        branch: bool,
        /// Skip automatic branch creation (for git-adr persona)
        #[arg(long)]
        no_branch: bool,
        #[command(flatten)]
        meta: ProposeMetaArgs,
        #[command(flatten)]
        git: GitStageCommitArgs,
    },

    /// Accept a proposed ADR and assign its sequential numeric ID
    Accept {
        /// Numeric ID, stem, or path (auto-resolves sole proposed ADR if omitted)
        target: Option<String>,
        #[command(flatten)]
        git: GitStageCommitArgs,
    },

    /// Reject a proposed ADR and assign its sequential numeric ID
    Reject {
        /// Numeric ID, stem, or path (auto-resolves sole proposed ADR if omitted)
        target: Option<String>,
        #[command(flatten)]
        git: GitStageCommitArgs,
    },

    /// Deprecate an accepted ADR with date and optional reason
    Deprecate {
        /// Target ADR ID, stem, or path
        target: String,
        /// Deprecation reason recorded in metadata
        #[arg(long)]
        reason: Option<String>,
        #[command(flatten)]
        git: GitStageCommitArgs,
    },

    /// Atomically supersede an accepted ADR with bidirectional DAG validation
    Supersede {
        /// Existing accepted ADR ID or path to supersede
        old_target: String,
        /// Replacement ADR ID or path (accepted, or proposed with --accept)
        new_target: String,
        /// Promote a proposed replacement ADR to accepted in the same transaction
        #[arg(long)]
        accept: bool,
        #[command(flatten)]
        git: GitStageCommitArgs,
    },

    /// Regenerate ADR index.md across all statuses
    #[command(visible_alias = "toc")]
    Index {
        /// Include a Mermaid flowchart lineage graph
        #[arg(long)]
        mermaid: bool,
    },

    /// Synchronize ADR filenames with their # Title heading slug
    Sync,

    /// Migrate legacy Format v1 MADR 2.1.2 ADRs to Format v2 YAML frontmatter
    Migrate {
        /// Target ADR ID, stem, or path
        target: Option<String>,
        /// Migrate all Format v1 ADRs in records_dir
        #[arg(long)]
        all: bool,
        /// Convert records to Format v2 YAML frontmatter (default)
        #[arg(long)]
        to_v2: bool,
        /// Preview migration targets without modifying files on disk
        #[arg(long)]
        dry_run: bool,
    },

    /// Read-only release readiness gates and bump recommendation (release-please owns the release)
    Release {
        #[command(subcommand)]
        action: ReleaseAction,
    },

    /// Audit repository ADRs against ADR001-ADR011
    #[command(visible_alias = "check-adr-repo")]
    Audit {
        /// Run in pyadr check-adr-repo compatibility mode (permits XXXX- drafts)
        #[arg(long)]
        compat_pyadr: bool,
        /// Fail on proposed / XXXX- draft ADRs (ADR006)
        #[arg(long)]
        pre_merge: bool,
        /// Auto-fix ADR002 filename-slug drift before auditing
        #[arg(long)]
        fix: bool,
        /// Fail with exit code 1 if any non-grandfathered warnings exist
        #[arg(long)]
        deny_warnings: bool,
        /// Output format (text|json|sarif|github)
        #[arg(long, default_value = "text")]
        format: String,
    },

    /// Legacy git-adr pre-merge ADR gate (blocks proposed / XXXX- drafts with ADR006)
    #[command(name = "pre-merge-checks")]
    PreMergeChecks,

    /// Query active ADRs and do_not_follow guardrails for paths or git diff
    Context {
        /// Repository-relative file paths or prefixes to scope ADRs
        paths: Vec<String>,
        /// Collect changed paths since git base ref (combined with working tree changes)
        #[arg(long)]
        diff: Option<String>,
        /// Maximum output token budget (minimum 100, default 2000)
        #[arg(long, default_value_t = adrkeep_core::context::DEFAULT_TOKEN_BUDGET)]
        token_budget: usize,
    },

    /// Stage and commit ADR files with a standardized git-adr commit message
    Commit {
        /// ADR action label (e.g. propose, accept, supersede)
        action: String,
        /// ADR file paths to stage and commit
        paths: Vec<PathBuf>,
        /// Override generated commit message
        #[arg(long)]
        message: Option<String>,
    },

    /// Legacy pyadr/git-adr helper utilities (title-slug, title-lowercase, sync-filename)
    Helper {
        /// Helper name and its words; global options anywhere are parsed as options
        /// (put a leading-hyphen word after `--`)
        args: Vec<String>,
    },
}

impl Commands {
    fn name_for_errors(&self) -> &'static str {
        match self {
            Self::Capabilities => "capabilities",
            Self::Schema { .. } => "schema",
            Self::Config { .. } => "config",
            Self::Inspect { .. } => "inspect",
            Self::List { .. } => "list",
            Self::Templates { .. } => "templates",
            Self::Mcp => "mcp",
            Self::Init { .. } => "init",
            Self::Propose { .. } => "propose",
            Self::Accept { .. } => "accept",
            Self::Reject { .. } => "reject",
            Self::Deprecate { .. } => "deprecate",
            Self::Supersede { .. } => "supersede",
            Self::Index { .. } => "index",
            Self::Sync => "sync",
            Self::Migrate { .. } => "migrate",
            Self::Audit { .. } => "audit",
            Self::Release { .. } => "release",
            Self::PreMergeChecks => "pre-merge-checks",
            Self::Context { .. } => "context",
            Self::Commit { .. } => "commit",
            Self::Helper { .. } => "helper",
        }
    }
}

// `ADRKEEP_INVOKED_AS` takes precedence over `argv[0]` so sibling launchers (`pyadr`,
// `git-adr`) preserve persona identity cleanly across Unix `exec` and Windows `Command`.
fn detect_persona() -> InvocationPersona {
    if let Some(arg0) = std::env::args_os().next() {
        if let Some(stem) = Path::new(&arg0).file_stem().and_then(|s| s.to_str()) {
            let from_arg0 = InvocationPersona::from_name(stem);
            if matches!(
                from_arg0,
                InvocationPersona::Pyadr | InvocationPersona::GitAdr
            ) {
                return from_arg0;
            }
        }
    }
    if let Ok(env_persona) = std::env::var("ADRKEEP_INVOKED_AS") {
        if !env_persona.trim().is_empty() {
            return InvocationPersona::from_name(&env_persona);
        }
    }
    InvocationPersona::Adrkeep
}

fn is_truthy_env(key: &str) -> bool {
    std::env::var(key)
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

// Never hang headless agents or CI runners on interactive prompts or `$EDITOR` (`ADR-0003`).
fn detect_non_interactive(flag: bool) -> bool {
    flag || !std::io::stdin().is_terminal() || is_truthy_env("CI") || is_truthy_env("ADR_AGENT")
}

fn run_capabilities(
    cfg: &ResolvedConfig,
    persona: InvocationPersona,
    non_interactive: bool,
    json_mode: bool,
) -> ExitCode {
    let report = CapabilitiesReport {
        binary_name: "adrkeep".to_string(),
        invoked_as: persona,
        version: env!("CARGO_PKG_VERSION").to_string(),
        non_interactive,
        supported_personas: vec![
            InvocationPersona::Adrkeep,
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
    if json_mode {
        print_json_envelope(&CliEnvelope::success("capabilities", report));
    } else {
        println!(
            "adrkeep {} (invoked as '{}', records_dir='{}', source={:?})",
            report.version,
            report.invoked_as.as_str(),
            report.resolved_config.records_dir,
            report.resolved_config.config_source
        );
    }
    ExitCode::SUCCESS
}

fn run_schema(name: &str, json_mode: bool) -> ExitCode {
    let Some(kind) = SchemaKind::parse(name) else {
        return emit_diagnostics(
            "schema",
            2,
            json_mode,
            vec![Diagnostic {
                code: "UNKNOWN_SCHEMA".to_string(),
                severity: AuditSeverity::Error,
                file_path: None,
                line_start: None,
                line_end: None,
                message: format!("Unknown schema '{name}'."),
                remediation_hint: Some(
                    "Use one of: frontmatter, envelope, context, capabilities, record, lifecycle, audit, release."
                        .to_string(),
                ),
            }],
        );
    };
    if json_mode {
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

fn print_config_summary(cfg: &ResolvedConfig, json_mode: bool) -> ExitCode {
    let summary = cfg.to_summary();
    if json_mode {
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

fn emit_config_get(cfg: &ResolvedConfig, key: &str, json_mode: bool) -> ExitCode {
    match cfg.get_value(key) {
        Ok(val) => {
            if json_mode {
                print_json_envelope(&CliEnvelope::success(
                    "config",
                    serde_json::json!({ "key": key, "value": val }),
                ));
            } else {
                println!("{}", val.unwrap_or_default());
            }
            ExitCode::SUCCESS
        }
        Err(err) => emit_config_error("config", json_mode, &err),
    }
}

fn emit_config_usage(message: &str, json_mode: bool) -> ExitCode {
    emit_diagnostics(
        "config",
        2,
        json_mode,
        vec![Diagnostic {
            code: "INVALID_INPUT".to_string(),
            severity: AuditSeverity::Error,
            file_path: None,
            line_start: None,
            line_end: None,
            message: message.to_string(),
            remediation_hint: Some(
                "Use `adrkeep config [list | get <key> | set <key> <value>]` or `pyadr config [<key> [<value>]]`."
                    .to_string(),
            ),
        }],
    )
}

fn run_config_cmd(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    records_dir_cli: Option<&str>,
    persona: InvocationPersona,
    args: &[String],
    json_mode: bool,
) -> ExitCode {
    if args.is_empty() || (args.len() == 1 && args[0] == "list") {
        return print_config_summary(cfg, json_mode);
    }

    match args[0].as_str() {
        "get" => {
            if args.len() != 2 {
                return emit_config_usage("Usage: `adrkeep config get <key>`.", json_mode);
            }
            return emit_config_get(cfg, &args[1], json_mode);
        }
        "set" => {
            if args.len() != 3 {
                return emit_config_usage("Usage: `adrkeep config set <key> <value>`.", json_mode);
            }
            match ResolvedConfig::set_config_value(repo_root, &args[1], &args[2], false) {
                Ok(mut updated) => {
                    if let Err(err) = updated.apply_cli_overrides(records_dir_cli) {
                        return emit_config_error("config", json_mode, &err);
                    }
                    return print_config_summary(&updated, json_mode);
                }
                Err(err) => return emit_config_error("config", json_mode, &err),
            }
        }
        "list" => {
            return emit_config_usage("Usage: `adrkeep config list`.", json_mode);
        }
        _ => {}
    }

    if persona == InvocationPersona::Pyadr {
        if args.len() == 1 {
            return emit_config_get(cfg, &args[0], json_mode);
        }
        if args.len() == 2 {
            match ResolvedConfig::set_config_value(repo_root, &args[0], &args[1], true) {
                Ok(mut updated) => {
                    if let Err(err) = updated.apply_cli_overrides(records_dir_cli) {
                        return emit_config_error("config", json_mode, &err);
                    }
                    return print_config_summary(&updated, json_mode);
                }
                Err(err) => return emit_config_error("config", json_mode, &err),
            }
        }
    }

    emit_config_usage(
        &format!(
            "Unknown config subcommand or arguments: '{}'.",
            args.join(" ")
        ),
        json_mode,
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
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            if matches!(
                err.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) {
                let _ = err.print();
                return ExitCode::SUCCESS;
            }
            let json_requested = std::env::args_os()
                .skip(1)
                .take_while(|a| a != "--")
                .any(|a| a == "--json");
            if json_requested {
                return emit_diagnostics(
                    "cli",
                    2,
                    true,
                    vec![Diagnostic {
                        code: "CLI_USAGE_ERROR".to_string(),
                        severity: AuditSeverity::Error,
                        file_path: None,
                        line_start: None,
                        line_end: None,
                        message: err.to_string().trim().to_string(),
                        remediation_hint: Some(
                            "Run `adrkeep --help` or `adrkeep capabilities --json` to inspect valid commands and flags."
                                .to_string(),
                        ),
                    }],
                );
            }
            let _ = err.print();
            return ExitCode::from(err.exit_code().clamp(1, 255) as u8);
        }
    };

    let persona = detect_persona();
    let non_interactive = detect_non_interactive(cli.non_interactive);
    let env_map: BTreeMap<String, String> = std::env::vars().collect();
    let repo_root = cli.repo_root.canonicalize().unwrap_or(cli.repo_root);

    // `schema` and `mcp` bypass initial repo config loading so offline schema queries work
    // anywhere and `adr mcp` reloads `.adr.toml` dynamically per JSON-RPC request.
    if let Commands::Schema { ref name } = cli.command {
        return run_schema(name, cli.json);
    }
    if let Commands::Mcp = cli.command {
        return match adrkeep_mcp::run_stdio(repo_root) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("mcp server error: {err}");
                ExitCode::from(2)
            }
        };
    }

    let cmd_name = cli.command.name_for_errors();
    // Validate the effective records_dir only after CLI overrides, so `--records-dir`
    // can rescue a bad stored value; `config` skips it so `config set` can repair one.
    let mut cfg = match ResolvedConfig::load_unchecked(&repo_root, &env_map) {
        Ok(c) => c,
        Err(err) => return emit_config_error(cmd_name, cli.json, &err),
    };
    if let Err(err) = cfg.apply_cli_overrides(cli.records_dir.as_deref()) {
        return emit_config_error(cmd_name, cli.json, &err);
    }
    if !matches!(cli.command, Commands::Config { .. }) {
        if let Err(err) = cfg.validate() {
            return emit_config_error(cmd_name, cli.json, &err);
        }
    }

    let ctx = CmdContext {
        repo_root: &repo_root,
        cfg: &cfg,
        persona,
        json_mode: cli.json,
    };

    match cli.command {
        Commands::Capabilities => run_capabilities(&cfg, persona, non_interactive, cli.json),
        Commands::Config { args } => run_config_cmd(
            &repo_root,
            &cfg,
            cli.records_dir.as_deref(),
            persona,
            &args,
            cli.json,
        ),
        Commands::Inspect { target } => run_inspect(&repo_root, &cfg, &target, cli.json),
        Commands::List { status } => run_list(&repo_root, &cfg, status.as_deref(), cli.json),
        Commands::Templates { action } => match action {
            TemplatesSubcommand::List => run_templates_list(ctx),
            TemplatesSubcommand::Show { name } => run_templates_show(ctx, &name),
        },
        Commands::Init {
            format,
            agents,
            mcp,
        } => run_init(ctx, format.as_deref(), agents, mcp),
        Commands::Propose {
            title,
            from_json,
            branch,
            no_branch,
            meta,
            git,
        } => {
            let opts = GitOpts {
                branch,
                no_branch,
                ..git.into()
            };
            run_propose(ctx, &title, from_json.as_deref(), meta, opts)
        }
        Commands::Accept { target, git } => {
            run_transition(ctx, target.as_deref(), AdrStatus::Accepted, git.into())
        }
        Commands::Reject { target, git } => {
            run_transition(ctx, target.as_deref(), AdrStatus::Rejected, git.into())
        }
        Commands::Deprecate {
            target,
            reason,
            git,
        } => run_deprecate(ctx, &target, reason.as_deref(), git.into()),
        Commands::Supersede {
            old_target,
            new_target,
            accept,
            git,
        } => run_supersede(ctx, &old_target, &new_target, accept, git.into()),
        Commands::Index { mermaid } => run_index(ctx, mermaid),
        Commands::Sync => run_sync(ctx),
        Commands::Migrate {
            target,
            all,
            dry_run,
            ..
        } => run_migrate(ctx, target.as_deref(), all, dry_run),
        Commands::Release { action } => run_release(ctx, action),
        Commands::Audit {
            compat_pyadr,
            pre_merge,
            fix,
            deny_warnings,
            format,
        } => run_audit_cmd(
            ctx,
            "audit",
            AuditCliFlags {
                compat_pyadr,
                pre_merge,
                fix,
                deny_warnings,
                format: &format,
            },
        ),
        Commands::PreMergeChecks => run_audit_cmd(
            ctx,
            "pre-merge-checks",
            AuditCliFlags {
                compat_pyadr: false,
                pre_merge: true,
                fix: false,
                deny_warnings: false,
                format: "text",
            },
        ),
        Commands::Context {
            paths,
            diff,
            token_budget,
        } => run_context(ctx, paths, diff, token_budget),
        Commands::Commit {
            action,
            paths,
            message,
        } => run_commit(ctx, &action, &paths, message.as_deref()),
        Commands::Helper { args } => run_helper(ctx, &args),
        Commands::Schema { .. } | Commands::Mcp => unreachable!(),
    }
}
