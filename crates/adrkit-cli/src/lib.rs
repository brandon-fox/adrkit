#![forbid(unsafe_code)]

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

/// Dispatch a companion CLI persona (`pyadr`, `git-adr`) to the sibling `adr` binary.
pub fn dispatch_persona(persona: &str) -> ExitCode {
    let target = locate_adr_sibling();
    let mut cmd = Command::new(&target);
    cmd.env("ADRKIT_INVOKED_AS", persona);
    cmd.args(env::args_os().skip(1));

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
