use std::process::ExitCode;

use clap::Parser;
use gitid::cli::Cli;
use gitid::commands;
use gitid::error::UsageError;
use gitid::paths::Paths;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let paths = match Paths::discover() {
        Ok(paths) => paths,
        Err(err) => {
            eprintln!("错误: {err:#}");
            return ExitCode::from(1);
        }
    };

    match commands::run(cli, &paths) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let code = if err.is::<UsageError>() { 2 } else { 1 };
            eprintln!("错误: {err:#}");
            ExitCode::from(code)
        }
    }
}
