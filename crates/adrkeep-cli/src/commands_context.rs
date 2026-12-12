//! Handler for the `adr context` scoped ADR and guardrail query subcommand.

use std::process::ExitCode;

use adrkeep_core::context::{resolve_context, ContextQuery};
use adrkeep_core::models::{CliEnvelope, ContextBundle};

use crate::commands_lifecycle::{emit_diagnostics, print_json_envelope, CmdContext};

/// Executes `adr context`, rendering either a schema-validated JSON envelope or concise Markdown.
pub(crate) fn run_context(
    ctx: CmdContext<'_>,
    paths: Vec<String>,
    diff: Option<String>,
    token_budget: usize,
) -> ExitCode {
    let query = ContextQuery {
        paths,
        diff_base: diff,
        token_budget,
    };
    match resolve_context(ctx.repo_root, ctx.cfg, &query) {
        Ok(bundle) => {
            if ctx.json_mode {
                print_json_envelope(&CliEnvelope::success("context", bundle));
            } else {
                print_context_markdown(&bundle);
            }
            ExitCode::SUCCESS
        }
        Err(err) => emit_diagnostics(
            "context",
            err.exit_code(),
            ctx.json_mode,
            vec![err.to_diagnostic()],
        ),
    }
}

/// Prints active decisions and `do_not_follow` guardrails in human- and agent-readable Markdown.
fn print_context_markdown(bundle: &ContextBundle) {
    let trunc_label = if bundle.truncated { " [truncated]" } else { "" };
    println!(
        "# ADR Context (~{}/{} tokens){}",
        bundle.token_estimate, bundle.token_budget, trunc_label
    );
    if !bundle.queried_paths.is_empty() {
        println!("\nQueried paths: {}", bundle.queried_paths.join(", "));
    }
    if let Some(ref base) = bundle.diff_base {
        println!("Diff base: {base}");
    }

    println!("\n## Active Decisions ({})", bundle.active_decisions.len());
    if bundle.active_decisions.is_empty() {
        println!("- _None matched._");
    } else {
        for dec in &bundle.active_decisions {
            println!(
                "- **{}** ({}) — {} [{}]",
                dec.id, dec.title, dec.decision_summary, dec.path
            );
            for c in &dec.key_consequences {
                println!("  - {c}");
            }
        }
    }

    if !bundle.do_not_follow.is_empty() {
        println!(
            "\n## Do Not Follow Guardrails ({})",
            bundle.do_not_follow.len()
        );
        for notice in &bundle.do_not_follow {
            println!(
                "- **{}** [{}]: {} ({}) [{}]",
                notice.id,
                notice.status.as_str(),
                notice.notice,
                notice.title,
                notice.path
            );
        }
    }
}
