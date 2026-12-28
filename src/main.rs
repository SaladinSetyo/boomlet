mod cli;
mod i18n;
mod ui;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    i18n::start();
    let mut args = std::env::args();
    let called = args.next().unwrap_or_default();
    let mut words: Vec<String> = args.collect();
    // `speaker-bass`, the command Boomlet replaces, showed its status when called alone.
    if words.is_empty() && Path::new(&called).file_name().is_some_and(|name| name == "speaker-bass") {
        words.push("status".to_owned());
    }
    if words.is_empty() {
        return if ui::run() == gtk::glib::ExitCode::SUCCESS { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    cli::run(&words)
}
