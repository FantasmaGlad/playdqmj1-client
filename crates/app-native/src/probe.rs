use std::fs;
use std::path::Path;
use std::time::Instant;

use playdqmj1_audio::AudioPlayer;
use playdqmj1_core::nds::digest::sha256;
use playdqmj1_engine::{PlatformReport, Session};

const PROBE_SAMPLE_RATE: u32 = 48_000;
const PROBE_FRAMES: usize = 1_024;

pub fn probe_rom(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?;
    let digest = sha256(&bytes);
    let start = Instant::now();
    let mut session = Session::new(0);
    session
        .load_rom(Box::new(bytes))
        .map_err(|err| err.to_string())?;
    session.finish_loading();
    session.set_rom_digest(&digest);
    let mut player = AudioPlayer::new(PROBE_SAMPLE_RATE);
    for command in session.drain_audio_commands() {
        player.apply(command);
    }
    let mut pcm = vec![0.0f32; PROBE_FRAMES * 2];
    player.render(&mut pcm);
    session.report_audio(player.report(), None);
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
