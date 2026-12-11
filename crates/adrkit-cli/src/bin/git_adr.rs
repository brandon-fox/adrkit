#![forbid(unsafe_code)]

fn main() -> std::process::ExitCode {
    adrkit_cli::dispatch_persona("git-adr")
}
