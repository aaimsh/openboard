//! `ob`: read and change OpenBoard Online work items from a shell or an agent. Run `ob help`.
use std::process::ExitCode;

fn main() -> ExitCode {
    let args = std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned()).collect();
    let status = ob_cli::cli::run(args);
    ExitCode::from(u8::try_from(status).unwrap_or(1))
}
