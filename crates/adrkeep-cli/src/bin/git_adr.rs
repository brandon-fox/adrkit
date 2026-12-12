#![forbid(unsafe_code)]

fn main() -> std::process::ExitCode {
    adrkeep_cli::dispatch_persona("git-adr")
}
