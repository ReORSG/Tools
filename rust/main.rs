use std::process::ExitCode;

mod authoring;
mod cli;
mod documents;
mod geometry;
mod motion;
mod presentation;
mod resources;

fn main() -> ExitCode {
    match cli::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
