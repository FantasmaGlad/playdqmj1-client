use alloc::vec::Vec;

pub const MAX_TRACKS: usize = 16;
const MAX_TRACK_EVENTS: usize = 256;
pub const MAX_TICK_EVENTS: usize = MAX_TRACKS * MAX_TRACK_EVENTS;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackControl {
    pub track: u8,
    pub volume: u8,
    pub expression: u8,
    pub pan: u8,
    pub pitch_bend_semitones: f32,
    pub mod_depth_semitones: f32,
    pub mod_speed_hz: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SeqEvent {
    NoteOn {
        track: u8,
        note: u8,
        velocity: u8,
        duration_ticks: u32,
        program: u16,
        control: TrackControl,
    },
    ControlUpdate(TrackControl),
    Tempo(u16),
}

#[derive(Debug, Clone)]
struct TrackState {
    active: bool,
    pc: usize,
    wait_ticks: u32,
    program: u16,
    volume: u8,
    expression: u8,
    pan: u8,
    pitch_bend: i8,
    pitch_bend_range: u8,
    mod_depth: u8,
    mod_speed: u8,
    mod_range: u8,
    call_stack: [usize; 4],
    call_depth: usize,
    loop_count: u8,
    loop_pc: usize,
}

impl TrackState {
    fn inactive() -> Self {
        Self {
            active: false,
            pc: 0,
            wait_ticks: 0,
            program: 0,
            volume: 100,
            expression: 127,
            pan: 64,
            pitch_bend: 0,
            pitch_bend_range: 2,
            mod_depth: 0,
            mod_speed: 16,
            mod_range: 1,
            call_stack: [0; 4],
            call_depth: 0,
            loop_count: 0,
            loop_pc: 0,
        }
    }

    fn control(&self, track_id: u8) -> TrackControl {
        let pitch_bend_semitones =
            (f32::from(self.pitch_bend) / 127.0) * f32::from(self.pitch_bend_range);
        let mod_depth_semitones = (f32::from(self.mod_depth) / 127.0) * f32::from(self.mod_range);
        let mod_speed_hz = (f32::from(self.mod_speed) * 0.35).clamp(1.0, 20.0);
        TrackControl {
            track: track_id,
            volume: self.volume,
            expression: self.expression,
            pan: self.pan,
            pitch_bend_semitones,
            mod_depth_semitones,
            mod_speed_hz,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SseqPlayer<B> {
    bytecode: B,
    tracks: [TrackState; MAX_TRACKS],
    tempo_bpm: u16,
}

impl<B: AsRef<[u8]>> SseqPlayer<B> {
    pub fn new(bytecode: B) -> Self {
        let mut tracks = core::array::from_fn(|_| TrackState::inactive());
        if !bytecode.as_ref().is_empty() {
            tracks[0].active = true;
        }
        Self {
            bytecode,
            tracks,
            tempo_bpm: 120,
        }
    }

    pub fn tempo_bpm(&self) -> u16 {
        self.tempo_bpm
    }

    pub fn active_track_count(&self) -> usize {
        self.tracks.iter().filter(|t| t.active).count()
    }

    pub fn tick(&mut self, out: &mut Vec<SeqEvent>) {
        out.clear();
        for track_idx in 0..MAX_TRACKS {
            if !self.tracks[track_idx].active {
                continue;
            }
            if self.tracks[track_idx].wait_ticks > 0 {
                self.tracks[track_idx].wait_ticks -= 1;
                if self.tracks[track_idx].wait_ticks > 0 {
                    continue;
                }
            }
            self.step_track(track_idx, out);
        }
    }

    fn step_track(&mut self, track_idx: usize, out: &mut Vec<SeqEvent>) {
        let mut steps = 0usize;
        while self.tracks[track_idx].active
            && self.tracks[track_idx].wait_ticks == 0
            && steps < MAX_TRACK_EVENTS
        {
            steps += 1;
            let pc = self.tracks[track_idx].pc;
            let Some(&cmd) = self.bytecode.as_ref().get(pc) else {
                self.tracks[track_idx].active = false;
                break;
            };
            self.tracks[track_idx].pc += 1;
            if cmd < 0x80 {
                let vel = self.read_u8(track_idx).unwrap_or(100);
                let dur = self.read_vlq(track_idx).unwrap_or(1);
                let tr = &self.tracks[track_idx];
                out.push(SeqEvent::NoteOn {
                    track: track_idx as u8,
                    note: cmd,
                    velocity: vel,
                    duration_ticks: dur.max(1),
                    program: tr.program,
                    control: tr.control(track_idx as u8),
                });
                continue;
            }
            self.dispatch_command(track_idx, cmd, out);
        }
    }

    fn dispatch_command(&mut self, track_idx: usize, cmd: u8, out: &mut Vec<SeqEvent>) {
        match cmd {
            0x80 => {
                let wait = self.read_vlq(track_idx).unwrap_or(0);
                self.tracks[track_idx].wait_ticks = wait;
            }
            0x81 => {
                let prog = self.read_vlq(track_idx).unwrap_or(0);
                self.tracks[track_idx].program = prog as u16;
            }
            0x93 => {
                let child = usize::from(self.read_u8(track_idx).unwrap_or(0));
                let target = self.read_u24(track_idx).unwrap_or(0);
                if child < MAX_TRACKS && target < self.bytecode.as_ref().len() {
                    self.tracks[child].active = true;
                    self.tracks[child].pc = target;
                    self.tracks[child].wait_ticks = 0;
                }
            }
            0x94 => {
                let target = self.read_u24(track_idx).unwrap_or(0);
                if target < self.bytecode.as_ref().len() {
                    self.tracks[track_idx].pc = target;
                }
            }
            0x95 => {
                let target = self.read_u24(track_idx).unwrap_or(0);
                let depth = self.tracks[track_idx].call_depth;
                if depth < 4 && target < self.bytecode.as_ref().len() {
                    self.tracks[track_idx].call_stack[depth] = self.tracks[track_idx].pc;
                    self.tracks[track_idx].call_depth = depth + 1;
                    self.tracks[track_idx].pc = target;
                }
            }
            0xC0 | 0xC1 | 0xC4 | 0xC5 | 0xCA | 0xCB | 0xCD | 0xD5 => {
                self.apply_controller(track_idx, cmd, out);
            }
            0xD4 => {
                let count = self.read_u8(track_idx).unwrap_or(0);
                self.tracks[track_idx].loop_count = count;
                self.tracks[track_idx].loop_pc = self.tracks[track_idx].pc;
            }
            0xE1 => {
                let bpm = self.read_u16(track_idx).unwrap_or(120).clamp(30, 300);
                self.tempo_bpm = bpm;
                out.push(SeqEvent::Tempo(bpm));
            }
            0xFC => {
                if self.tracks[track_idx].loop_count > 1 {
                    self.tracks[track_idx].loop_count -= 1;
                    self.tracks[track_idx].pc = self.tracks[track_idx].loop_pc;
                }
            }
            0xFD => {
                let depth = self.tracks[track_idx].call_depth;
                if depth > 0 {
                    self.tracks[track_idx].call_depth = depth - 1;
                    self.tracks[track_idx].pc = self.tracks[track_idx].call_stack[depth - 1];
                } else {
                    self.tracks[track_idx].active = false;
                }
            }
            0xFF => self.tracks[track_idx].active = false,
            0xA0..=0xBD => {
                let _ = self.read_u8(track_idx);
                let _ = self.read_u16(track_idx);
            }
            0xC2 | 0xC3 | 0xC6..=0xC9 | 0xCC | 0xCE..=0xD3 | 0xD6..=0xDF => {
                let _ = self.read_u8(track_idx);
            }
            0xE0 | 0xE2..=0xEF | 0xFE => {
                let _ = self.read_u16(track_idx);
            }
            _ => {}
        }
    }

    fn apply_controller(&mut self, track_idx: usize, cmd: u8, out: &mut Vec<SeqEvent>) {
        let val = self.read_u8(track_idx).unwrap_or(0);
        let tr = &mut self.tracks[track_idx];
        match cmd {
            0xC0 => tr.pan = val.min(127),
            0xC1 => tr.volume = val.min(127),
            0xC4 => tr.pitch_bend = i8::from_le_bytes([val]),
            0xC5 => tr.pitch_bend_range = val.clamp(1, 24),
            0xCA => tr.mod_depth = val.min(127),
            0xCB => tr.mod_speed = val.max(1),
            0xCD => tr.mod_range = val.clamp(1, 12),
            0xD5 => tr.expression = val.min(127),
            _ => {}
        }
        out.push(SeqEvent::ControlUpdate(tr.control(track_idx as u8)));
    }

    fn read_u8(&mut self, track_idx: usize) -> Option<u8> {
        let pc = self.tracks[track_idx].pc;
        let byte = *self.bytecode.as_ref().get(pc)?;
        self.tracks[track_idx].pc = pc + 1;
        Some(byte)
    }

    fn read_u16(&mut self, track_idx: usize) -> Option<u16> {
        let lo = self.read_u8(track_idx)?;
        let hi = self.read_u8(track_idx)?;
        Some(u16::from_le_bytes([lo, hi]))
    }

    fn read_u24(&mut self, track_idx: usize) -> Option<usize> {
        let b0 = usize::from(self.read_u8(track_idx)?);
        let b1 = usize::from(self.read_u8(track_idx)?);
        let b2 = usize::from(self.read_u8(track_idx)?);
        Some(b0 | (b1 << 8) | (b2 << 16))
    }

    fn read_vlq(&mut self, track_idx: usize) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..4 {
            let byte = self.read_u8(track_idx)?;
            value = (value << 7) | u32::from(byte & 0x7F);
            if (byte & 0x80) == 0 {
                return Some(value);
            }
        }
        Some(value)
    }
}
