use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use playdqmj1_audio::AudioPlayer;
use playdqmj1_engine::diagnostics::measured_ms;
use playdqmj1_engine::{PlatformReport, Session};

use crate::rom_file::{describe, digest, read_rom};

const PROBE_SAMPLE_RATE: u32 = 48_000;
const PROBE_FRAMES: usize = 1_024;

pub fn probe_rom(path: &Path) -> Result<String, String> {
    let rom = read_rom(path, |_, _| true).map_err(|err| describe(path, &err))?;
    let start = Instant::now();
    let mut session = Session::new(0);
    session
        .load_rom(Box::new(Arc::clone(&rom.bytes)))
        .map_err(|err| err.to_string())?;
    session.finish_loading();
    if let Some(digest) = digest(&rom.bytes, || true) {
        session.set_rom_digest(&digest);
    }
    let mut player = AudioPlayer::new(PROBE_SAMPLE_RATE);
    for command in session.drain_audio_commands() {
        player.apply(command);
    }
    let mut pcm = vec![0.0f32; PROBE_FRAMES * 2];
    player.render(&mut pcm);
    session.report_audio(player.report(), None);
    session.cpu_ms = measured_ms(start.elapsed().as_secs_f32() * 1000.0);
    let report = PlatformReport::new("native", "rom_probe");
    Ok(session.snapshot(report).to_json())
}
