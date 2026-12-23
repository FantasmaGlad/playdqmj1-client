#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod audio_out;
mod changes;
mod cli;
mod clipboard;
mod config_dir;
mod keys;
mod message;
mod pacer;
mod preferences;
mod probe;
mod rom_file;
mod saver;
#[cfg(test)]
mod scratch;
mod screen_watch;
mod window;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use playdqmj1_engine::BUILD_VERSION;
use winit::event_loop::EventLoop;

use crate::app::{AppEvent, NativeApp};
use crate::cli::Command;
use crate::message::{fail, print};

const USAGE_FAILURE: u8 = 2;

fn run_window(rom: Option<PathBuf>, fullscreen: bool) -> Result<(), String> {
    let event_loop = EventLoop::<AppEvent>::with_user_event()
        .build()
        .map_err(|err| format!("event loop failed: {err}"))?;
    let mut app = NativeApp::new(rom, fullscreen, event_loop.create_proxy());
    event_loop
        .run_app(&mut app)
        .map_err(|err| format!("event loop stopped: {err}"))?;
    app.into_failure().map_or(Ok(()), Err)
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
            fail(&format!("{err}\n\n{}", cli::HELP), false);
            return ExitCode::from(USAGE_FAILURE);
        }
    };
    let windowed = matches!(command, Command::Play { .. });
    match run(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            fail(&message, windowed);
            ExitCode::FAILURE
        }
    }
}
