mod app;
mod audio_out;
mod keys;
mod probe;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use winit::event_loop::{ControlFlow, EventLoop};

use crate::app::NativeApp;

const USAGE: &str =
    "usage: playdqmj1-native [--rom <rom.nds>] | --probe --rom <rom.nds> [--classic] | --probe-gpu";

fn rom_argument(args: &[String]) -> Option<&String> {
    args.iter()
        .position(|a| a == "--rom")
        .and_then(|idx| args.get(idx + 1))
}

fn run_window(rom: Option<PathBuf>) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|err| format!("event loop failed: {err}"))?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = NativeApp::new(rom);
    event_loop
        .run_app(&mut app)
        .map_err(|err| format!("event loop stopped: {err}"))?;
    app.into_failure().map_or(Ok(()), Err)
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    if args.first().map(String::as_str) == Some("--probe-gpu") {
        println!("{}", probe::probe_gpu());
        return Ok(());
    }
    if args.iter().any(|a| a == "--probe") {
        let rom = rom_argument(&args).ok_or_else(|| USAGE.to_owned())?;
        let classic = args.iter().any(|a| a == "--classic");
        println!("{}", probe::probe_rom(rom, classic)?);
        return Ok(());
    }
    run_window(rom_argument(&args).map(PathBuf::from))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}
