#![forbid(unsafe_code)]

//! Thin stdlib-only `git-adr` workflow entrypoint (`ADR-0001`).
//!
//! Invoked directly as `git-adr` or automatically via `git adr ...` subcommand
//! discovery, forwarding to the sibling `adr` binary with `ADRKEEP_INVOKED_AS=git-adr`.

fn main() -> std::process::ExitCode {
    adrkeep_cli::dispatch_persona("git-adr")
}
