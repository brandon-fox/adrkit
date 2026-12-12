#![forbid(unsafe_code)]

//! Multi-call persona launcher helpers for `adrkeep-cli` (`ADR-0001`).
//!
//! `maturin` `bindings = "bin"` installs all Cargo `[[bin]]` targets directly
//! into `.data/scripts/`. To avoid shipping three full copies of `clap`,
//! `adrkeep-core`, and `adrkeep-mcp`, `pyadr` and `git-adr` are tiny stdlib-only
//! launchers that invoke [`dispatch_persona`] to forward directly to the sibling `adr` binary.

use std::env;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

fn locate_adr_sibling() -> PathBuf {
    let bin_name = if cfg!(windows) {
        "adrkeep.exe"
    } else {
        "adrkeep"
    };
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(bin_name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from(bin_name)
}

/// Dispatch a companion CLI persona (`pyadr`, `git-adr`) to the sibling `adrkeep` binary.
/// Dispatches a companion CLI persona (`pyadr`, `git-adr`) to the sibling `adr` binary.
///
/// Sets `ADRKEEP_INVOKED_AS` rather than overriding `argv[0]` directly because Unix
/// `exec()` replacement preserves `ADRKEEP_INVOKED_AS` cleanly across launchers,
/// symlinks, and `cargo run --bin`.
pub fn dispatch_persona(persona: &str) -> ExitCode {
    let target = locate_adr_sibling();
    let mut cmd = Command::new(&target);
    cmd.args(env::args_os().skip(1));

    // On Unix, replace the launcher process image in-place (`exec`) for zero extra PID/wait overhead.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.arg0(persona);
        let err = cmd.exec();
        eprintln!(
            "failed to exec '{}' as '{}': {err}",
            target.display(),
            persona
        );
        ExitCode::from(127)
    }

    // Windows lacks POSIX `exec`, so spawn the sibling binary and propagate its exit code.
    #[cfg(not(unix))]
    {
        cmd.env("ADRKEEP_INVOKED_AS", persona);
        match cmd.status() {
            Ok(status) => match status.code() {
                Some(0) => ExitCode::SUCCESS,
                Some(code) if (1..=255).contains(&code) => ExitCode::from(code as u8),
                _ => ExitCode::from(1),
            },
            Err(err) => {
                eprintln!(
                    "failed to run '{}' as '{}': {err}",
                    target.display(),
                    persona
                );
                ExitCode::from(127)
            }
        }
    }
}
