use std::env;
use std::process::ExitCode;

const HELP: &str = "skeen-sub — sing-box subscription manager (development build)

Usage: skeen-sub [OPTION]

Options:
  -h, --help       Show this help
  -V, --version    Print the version";

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let option = args.next().unwrap_or_else(|| "--help".into());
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
