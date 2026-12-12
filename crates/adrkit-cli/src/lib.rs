#![forbid(unsafe_code)]

//! Multi-call persona launcher helpers for `adrkit-cli` (`ADR-0001`).
//!
//! `maturin` `bindings = "bin"` installs all Cargo `[[bin]]` targets directly
//! into `.data/scripts/`. To avoid shipping three full copies of `clap`,
//! `adrkit-core`, and `adrkit-mcp`, `pyadr` and `git-adr` are tiny stdlib-only
//! launchers that invoke [`dispatch_persona`] to forward directly to the sibling `adr` binary.

use std::env;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

fn locate_adr_sibling() -> PathBuf {
    let bin_name = if cfg!(windows) { "adr.exe" } else { "adr" };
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

/// Dispatches a companion CLI persona (`pyadr`, `git-adr`) to the sibling `adr` binary.
///
/// Sets `ADRKIT_INVOKED_AS` rather than overriding `argv[0]` directly because Unix
/// `exec()` replacement preserves `ADRKIT_INVOKED_AS` cleanly across launchers,
/// symlinks, and `cargo run --bin`.
pub fn dispatch_persona(persona: &str) -> ExitCode {
    let target = locate_adr_sibling();
    let mut cmd = Command::new(&target);
    cmd.env("ADRKIT_INVOKED_AS", persona);
    cmd.args(env::args_os().skip(1));

    // On Unix, replace the launcher process image in-place (`exec`) for zero extra PID/wait overhead.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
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
        match cmd.status() {
            Ok(status) => ExitCode::from(status.code().unwrap_or(1) as u8),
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
