use std::env;
use std::fs;
use std::process::ExitCode;
use std::time::Instant;

use playdqmj1_core::nds::digest::sha256;
use playdqmj1_engine::{DisplayMode, PlatformReport, QualityPreset, Session, SettingChange};
use playdqmj1_gfx::{AdapterSummary, GpuContext};

const USAGE: &str = "usage: playdqmj1-native --rom <rom.nds> [--classic] | --probe-gpu";
const PROBE_SAMPLE_RATE: u32 = 48_000;
const PROBE_FRAMES: usize = 1_024;
const NO_ADAPTER: &str = "none";

fn probe_adapter() -> Option<AdapterSummary> {
    pollster::block_on(GpuContext::request(GpuContext::new_instance(), None))
        .ok()
        .map(|ctx| ctx.summary)
}

fn probe_rom(path: &str, classic: bool) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|err| format!("read error: {err}"))?;
    let digest = sha256(&bytes);
    let start = Instant::now();
    let mut session = Session::new(PROBE_SAMPLE_RATE, 0);
    if classic {
        session.apply(SettingChange::Display(DisplayMode::ClassicDs));
        session.apply(SettingChange::Quality(QualityPreset::Classic));
    }
    session.load_rom(bytes).map_err(|err| err.to_string())?;
    session.set_rom_digest(&digest);
    let mut pcm = vec![0.0f32; PROBE_FRAMES * 2];
    session.render_audio(&mut pcm);
    session.last_cpu_ms = start.elapsed().as_secs_f32() * 1000.0;
    let report = PlatformReport {
        target: "native",
        cpu_scope: "rom_probe",
        gpu: None,
        surface: None,
        memory_bytes: None,
    };
    Ok(session.snapshot(report).to_json())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--probe-gpu") {
        let adapter = probe_adapter();
        let (backend, name) = adapter.map_or((NO_ADAPTER.to_owned(), NO_ADAPTER.to_owned()), |a| {
            (a.backend, a.name)
        });
        println!("gpu_backend={backend}\ngpu_adapter={name}");
        return Ok(());
    }
    let rom_path = args
        .iter()
        .position(|a| a == "--rom")
        .and_then(|idx| args.get(idx + 1))
        .ok_or_else(|| USAGE.to_owned())?;
    let classic = args.iter().any(|a| a == "--classic");
    println!("{}", probe_rom(rom_path, classic)?);
    Ok(())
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
