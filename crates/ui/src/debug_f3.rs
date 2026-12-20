use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write as _;

use crate::mode::{DisplayMode, QualityPreset, VsyncMode};

pub const FRAME_RING_LEN: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum F3Shortcut {
    ToggleOverlay,
    ToggleGraphs,
    ToggleGrid,
    ToggleHitboxes,
    ToggleReplay,
    CopySnapshotJson,
    ClearLog,
}

impl F3Shortcut {
    pub fn from_combo(combo: &str) -> Option<Self> {
        match combo.to_ascii_uppercase().as_str() {
            "F3" => Some(Self::ToggleOverlay),
            "F3+P" => Some(Self::ToggleGraphs),
            "F3+G" => Some(Self::ToggleGrid),
            "F3+B" => Some(Self::ToggleHitboxes),
            "F3+R" => Some(Self::ToggleReplay),
            "F3+C" => Some(Self::CopySnapshotJson),
            "F3+D" => Some(Self::ClearLog),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum F3Action {
    StateChanged,
    CopyJson,
    ClearedLog,
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DebugFlags {
    pub visible: bool,
    pub show_graphs: bool,
    pub show_grid: bool,
    pub show_hitboxes: bool,
    pub show_replay: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameTimeRing {
    samples_ms: [f32; FRAME_RING_LEN],
    cursor: usize,
    filled: usize,
}

impl FrameTimeRing {
    pub const fn new() -> Self {
        Self {
            samples_ms: [0.0; FRAME_RING_LEN],
            cursor: 0,
            filled: 0,
        }
    }

    pub fn push(&mut self, frame_ms: f32) {
        self.samples_ms[self.cursor] = frame_ms.max(0.001);
        self.cursor = (self.cursor + 1) % FRAME_RING_LEN;
        if self.filled < FRAME_RING_LEN {
            self.filled += 1;
        }
    }

    pub fn fps_stats(&self) -> (f32, f32, f32) {
        if self.filled == 0 {
            return (0.0, 0.0, 0.0);
        }
        let last_idx = (self.cursor + FRAME_RING_LEN - 1) % FRAME_RING_LEN;
        let instant = 1000.0 / self.samples_ms[last_idx];
        let mut sorted = [0.0f32; FRAME_RING_LEN];
        sorted[..self.filled].copy_from_slice(&self.samples_ms[..self.filled]);
        sorted[..self.filled].sort_by(f32::total_cmp);
        let max_ms = sorted[self.filled - 1];
        let p99_idx = ((self.filled * 99) / 100).min(self.filled - 1);
        let p99_ms = sorted[p99_idx];
        (instant, 1000.0 / max_ms, 1000.0 / p99_ms)
    }
}

impl Default for FrameTimeRing {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebugSnapshot {
    pub version: String,
    pub target: &'static str,
    pub rom_region: String,
    pub rom_sha256_prefix: String,
    pub instance_id: u8,
    pub logic_tick: u64,
    pub rng_seed: u64,
    pub rng_calls: u64,
    pub gpu_backend: String,
    pub gpu_adapter: String,
    pub fps_instant: f32,
    pub fps_min: f32,
    pub fps_one_percent_low: f32,
    pub cpu_ms: f32,
    pub gpu_ms: f32,
    pub draw_calls: u32,
    pub triangles: u32,
    pub active_textures: u32,
    pub vram_kb: u32,
    pub width: u32,
    pub height: u32,
    pub dpi_scale: f32,
    pub display_mode: DisplayMode,
    pub quality_preset: QualityPreset,
    pub vsync_mode: VsyncMode,
    pub audio_sseq_id: Option<u16>,
    pub audio_sbnk_id: Option<u16>,
    pub audio_active_channels: usize,
    pub audio_sample_rate: u32,
    pub audio_underruns: u32,
    pub map_name: String,
    pub world_pos: [f32; 3],
    pub battle_turn: u32,
    pub heap_mib: f32,
    pub opfs_cached_assets: u32,
    pub net_rtt_ms: Option<u32>,
    pub league: &'static str,
    pub replay_active: bool,
    pub control_bridge: &'static str,
}

impl DebugSnapshot {
    pub fn to_json(&self) -> String {
        let mut out = String::with_capacity(768);
        let sseq = self
            .audio_sseq_id
            .map_or_else(|| String::from("null"), |v| format!("{v}"));
        let sbnk = self
            .audio_sbnk_id
            .map_or_else(|| String::from("null"), |v| format!("{v}"));
        let rtt = self
            .net_rtt_ms
            .map_or_else(|| String::from("null"), |v| format!("{v}"));
        let _ = write!(
            out,
            concat!(
                "{{",
                "\"version\":\"{}\",\"target\":\"{}\",\"rom_region\":\"{}\",\"rom_sha256_prefix\":\"{}\",",
                "\"instance_id\":{},\"logic_tick\":{},\"rng_seed\":{},\"rng_calls\":{},",
                "\"gpu_backend\":\"{}\",\"gpu_adapter\":\"{}\",",
                "\"fps_instant\":{:.2},\"fps_min\":{:.2},\"fps_one_percent_low\":{:.2},",
                "\"cpu_ms\":{:.3},\"gpu_ms\":{:.3},\"draw_calls\":{},\"triangles\":{},",
                "\"active_textures\":{},\"vram_kb\":{},\"width\":{},\"height\":{},\"dpi_scale\":{:.2},",
                "\"display_mode\":\"{}\",\"quality_preset\":\"{}\",\"vsync_mode\":\"{}\",\"audio_sseq_id\":{},\"audio_sbnk_id\":{},",
                "\"audio_active_channels\":{},\"audio_sample_rate\":{},\"audio_underruns\":{},",
                "\"map_name\":\"{}\",\"world_pos\":[{:.3},{:.3},{:.3}],\"battle_turn\":{},",
                "\"heap_mib\":{:.2},\"opfs_cached_assets\":{},\"net_rtt_ms\":{},",
                "\"league\":\"{}\",\"replay_active\":{},\"control_bridge\":\"{}\"",
                "}}"
            ),
            escape_json(&self.version),
            self.target,
            escape_json(&self.rom_region),
            escape_json(&self.rom_sha256_prefix),
            self.instance_id,
            self.logic_tick,
            self.rng_seed,
            self.rng_calls,
            escape_json(&self.gpu_backend),
            escape_json(&self.gpu_adapter),
            self.fps_instant,
            self.fps_min,
            self.fps_one_percent_low,
            self.cpu_ms,
            self.gpu_ms,
            self.draw_calls,
            self.triangles,
            self.active_textures,
            self.vram_kb,
            self.width,
            self.height,
            self.dpi_scale,
            self.display_mode.as_str(),
            self.quality_preset.as_str(),
            self.vsync_mode.as_str(),
            sseq,
            sbnk,
            self.audio_active_channels,
            self.audio_sample_rate,
            self.audio_underruns,
            escape_json(&self.map_name),
            self.world_pos[0],
            self.world_pos[1],
            self.world_pos[2],
            self.battle_turn,
            self.heap_mib,
            self.opfs_cached_assets,
            rtt,
            self.league,
            self.replay_active,
            self.control_bridge,
        );
        out
    }
}

#[derive(Debug, Clone)]
pub struct DebugOverlay {
    pub flags: DebugFlags,
    pub ring: FrameTimeRing,
    pub log_lines: Vec<String>,
}

impl DebugOverlay {
    pub fn new() -> Self {
        Self {
            flags: DebugFlags::default(),
            ring: FrameTimeRing::new(),
            log_lines: Vec::new(),
        }
    }

    pub fn handle_shortcut(&mut self, shortcut: F3Shortcut) -> F3Action {
        match shortcut {
            F3Shortcut::ToggleOverlay => {
                self.flags.visible = !self.flags.visible;
                F3Action::StateChanged
            }
            F3Shortcut::ToggleGraphs => {
                self.flags.show_graphs = !self.flags.show_graphs;
                F3Action::StateChanged
            }
            F3Shortcut::ToggleGrid => {
                self.flags.show_grid = !self.flags.show_grid;
                F3Action::StateChanged
            }
            F3Shortcut::ToggleHitboxes => {
                self.flags.show_hitboxes = !self.flags.show_hitboxes;
                F3Action::StateChanged
            }
            F3Shortcut::ToggleReplay => {
                self.flags.show_replay = !self.flags.show_replay;
                F3Action::StateChanged
            }
            F3Shortcut::CopySnapshotJson => F3Action::CopyJson,
            F3Shortcut::ClearLog => {
                self.log_lines.clear();
                F3Action::ClearedLog
            }
        }
    }

    pub fn push_log(&mut self, line: String) {
        if self.log_lines.len() >= 64 {
            self.log_lines.remove(0);
        }
        self.log_lines.push(line);
    }
}

impl Default for DebugOverlay {
    fn default() -> Self {
        Self::new()
    }
}

fn escape_json(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}
