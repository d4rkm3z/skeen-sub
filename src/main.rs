mod generate;
#[cfg(unix)]
mod source;
#[cfg(unix)]
mod state;

use std::env;
use std::process::ExitCode;

const HELP: &str = "skeen-sub — sing-box subscription manager (development build)

Usage: skeen-sub [OPTION]
       skeen-sub generate TEMPLATE GROUP OUTPUT SOURCE FILE [SOURCE FILE ...]
                          [--bind GROUP SOURCE ...]
       skeen-sub update STATE SING_BOX TEMPLATE GROUP [SOURCE FILE ...]
                        [--https SOURCE URL_FILE ...] [--ca-file CA_FILE]
                        [--bind GROUP SOURCE ...]
       skeen-sub status STATE
       skeen-sub rollback STATE SING_BOX

Options:
  -h, --help       Show this help
  -V, --version    Print the version";

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let option = args.next().unwrap_or_else(|| "--help".into());
    if option == "generate" {
        return match generate::run(&args.collect::<Vec<_>>()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        };
    }
    #[cfg(unix)]
    if matches!(option.to_str(), Some("update" | "status" | "rollback")) {
        let args = args.collect::<Vec<_>>();
        let result = match option.to_str() {
            Some("update") => state::update(&args),
            Some("rollback") => state::rollback(&args),
            _ => state::status(&args),
        };
        return match result {
            Ok(value) => {
                println!("{value}");
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        };
    }
    match (option.to_str(), args.next()) {
        (Some("-h" | "--help"), None) => println!("{HELP}"),
        (Some("-V" | "--version"), None) => {
            println!("skeen-sub {}", env!("CARGO_PKG_VERSION"));
        }
        _ => {
            eprintln!("Invalid arguments. Run 'skeen-sub --help' for usage.");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}
