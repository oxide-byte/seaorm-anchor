//! The `seaorm-anchor` command line tool. See `seaorm-anchor --help`.
use std::process::ExitCode;

fn main() -> ExitCode {
    let code = seaorm_anchor_cli::run(
        std::env::args_os(),
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    );
    ExitCode::from(code)
}
