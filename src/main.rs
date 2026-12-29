//! Tests the outputs of an LED-Wiz. It sets nothing up and keeps nothing.

mod app;
mod board;
mod cli;
mod engine;
mod run;
mod ui;

use clap::Parser;

use app::{App, SIZE};
use run::Run;

fn main() -> std::process::ExitCode {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("error,ledwiz_tester=info,ledwiz=info"),
    )
    .init();
    let options = cli::Options::parse();
    if let Some(command) = &options.command {
        return match cli::run(command, &options) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    let run = Run::start("ledwiz-tester window");
    let id = run.id.clone();
    let window = iced::application(move || App::new(&options, &id), App::update, App::view)
        .title(App::title)
        .theme(App::theme)
        .scale_factor(App::zoom)
        .subscription(App::subscription)
        .window(ui::window_settings(env!("CARGO_PKG_NAME"), SIZE));
    match window.run() {
        Ok(()) => {
            run.end(Ok("window closed"));
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            run.end(Err(&e.to_string()));
            eprintln!("can't open a window: {e}\nWithout a screen, use the commands: see --help");
            std::process::ExitCode::FAILURE
        }
    }
}
