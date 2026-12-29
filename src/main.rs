use ideactl::system::linux::linux_ports;
use ideactl::ui::screen::{options, show_panel};
use opentui::prelude::App;
use std::io::{IsTerminal, stdin, stdout};
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn help() -> String {
    format!(
        "ideactl {VERSION}: terminal panel for Lenovo IdeaPad laptops

Usage: ideactl [--help | --version]

DRY_RUN=1 ideactl   show what each change would run, without changing anything"
    )
}

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("--version") => println!("{VERSION}"),
        Some("--help") => println!("{}", help()),
        Some(option) => return refuse(&format!("unknown option {option}\n\n{}", help())),
        None if !stdin().is_terminal() || !stdout().is_terminal() => {
            return refuse("needs a terminal");
        }
        None => {
            if let Err(error) = open_panel() {
                return refuse(&error.to_string());
            }
        }
    }
    ExitCode::SUCCESS
}

fn open_panel() -> opentui::Result<()> {
    let app = App::new(options())?;
    show_panel(&app, linux_ports(|name| std::env::var(name).ok()));
    app.run()
}

fn refuse(reason: &str) -> ExitCode {
    eprintln!("ideactl: {reason}");
    ExitCode::FAILURE
}
