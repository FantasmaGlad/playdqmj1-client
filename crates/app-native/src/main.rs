mod app;
mod audio_out;
mod cli;
mod clipboard;
mod config_dir;
mod keys;
mod preferences;
mod probe;
mod rom_file;
mod saver;
#[cfg(test)]
mod scratch;
mod window;

use std::env;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use playdqmj1_engine::BUILD_VERSION;
use winit::event_loop::{ControlFlow, EventLoop};

use crate::app::{AppEvent, NativeApp};
use crate::cli::Command;

const USAGE_FAILURE: u8 = 2;

fn run_window(rom: Option<PathBuf>, fullscreen: bool) -> Result<(), String> {
    let event_loop = EventLoop::<AppEvent>::with_user_event()
        .build()
        .map_err(|err| format!("event loop failed: {err}"))?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = NativeApp::new(rom, fullscreen, event_loop.create_proxy());
    event_loop
        .run_app(&mut app)
        .map_err(|err| format!("event loop stopped: {err}"))?;
    app.into_failure().map_or(Ok(()), Err)
}

fn print(text: &str) -> Result<(), String> {
    writeln!(io::stdout(), "{text}").map_err(|err| format!("output failed: {err}"))
}

fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Help => print(cli::HELP),
        Command::Version => print(&format!("playdqmj1 {BUILD_VERSION}")),
        Command::Probe(rom) => print(&probe::probe_rom(&rom)?),
        Command::Play { rom, fullscreen } => run_window(rom, fullscreen),
    }
}

fn main() -> ExitCode {
    let command = match cli::parse(env::args_os().skip(1)) {
        Ok(command) => command,
        Err(err) => {
            eprintln!("error: {err}\n\n{}", cli::HELP);
            return ExitCode::from(USAGE_FAILURE);
        }
    };
    match run(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}
