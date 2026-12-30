#![forbid(unsafe_code)]

//! ListenLog command-line interface (`listenlog`).

use std::process::ExitCode;

fn main() -> ExitCode {
    let _ = listenlog_core::VERSION;
    ExitCode::SUCCESS
}
