#![forbid(unsafe_code)]

//! Thin stdlib-only `pyadr` compatibility entrypoint (`ADR-0001`).
//!
//! Forwards all CLI arguments to the sibling `adr` binary with
//! `ADRKIT_INVOKED_AS=pyadr`.

fn main() -> std::process::ExitCode {
    adrkit_cli::dispatch_persona("pyadr")
}
