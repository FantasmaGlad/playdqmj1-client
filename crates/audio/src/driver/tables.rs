use core::f64::consts::{LN_2, LN_10, PI};

use crate::series::{exp, ln, round, sin};

pub const SILENCE_DB: i32 = -723;
pub const PITCH_PER_OCTAVE: i32 = 768;
const LEVELS: usize = 1 + SILENCE_DB.unsigned_abs() as usize;
const TENTHS_PER_DECADE: f64 = 200.0;

pub static SQUARE_DB: [i16; 128] = decibels(2.0 * TENTHS_PER_DECADE, SILENCE_DB + 1);
pub static LINEAR_DB: [i16; 128] = decibels(TENTHS_PER_DECADE, i16::MIN as i32);
pub static SINE: [i8; 128] = sine();
pub static PITCH: [u16; PITCH_PER_OCTAVE as usize] = pitch();
pub static VOLUME: [u8; LEVELS] = volume();
pub static FINE_ATTACK: [u8; 19] = [
    0, 1, 5, 14, 26, 38, 51, 63, 73, 84, 92, 100, 109, 116, 123, 127, 132, 137, 143,
];

const fn decibels(per_decade: f64, lowest: i32) -> [i16; 128] {
    let mut table = [i16::MIN; 128];
    let mut step = 1;
    while step < table.len() {
        let value = round(per_decade * ln(step as f64 / 127.0) / LN_10);
        table[step] = if value < lowest { lowest } else { value } as i16;
        step += 1;
    }
    table
}

const fn sine() -> [i8; 128] {
    let mut table = [0; 128];
    let mut step = 0;
    while step < table.len() {
        table[step] = round(127.0 * sin(PI * step as f64 / 64.0)) as i8;
        step += 1;
    }
    table
}

const fn pitch() -> [u16; PITCH_PER_OCTAVE as usize] {
    let mut table = [0; PITCH_PER_OCTAVE as usize];
    let mut step = 0;
    while step < table.len() {
        let ratio = exp(step as f64 * LN_2 / PITCH_PER_OCTAVE as f64);
        table[step] = round(65_536.0 * (ratio - 1.0)) as u16;
        step += 1;
    }
    table
}

const fn volume() -> [u8; LEVELS] {
    let mut table = [0; LEVELS];
    let mut decibels = SILENCE_DB;
    while decibels <= 0 {
        let gain = exp(decibels as f64 * LN_10 / TENTHS_PER_DECADE);
        let factor = (128u32 << DIVIDER_SHIFTS[divider(decibels) as usize]) as f64;
        let value = round(factor * gain);
        let index = (decibels - SILENCE_DB) as usize;
        table[index] = if value >= 127 { value - 1 } else { value } as u8;
        decibels += 1;
    }
    table
}

pub const DIVIDER_SHIFTS: [u32; 4] = [0, 1, 2, 4];

const fn divider(decibels: i32) -> u8 {
    match decibels {
        -60.. => 0,
        -120.. => 1,
        -240.. => 2,
        _ => 3,
    }
}

pub fn level(decibels: i32) -> u16 {
    let bounded = decibels.clamp(SILENCE_DB, 0);
    let volume = VOLUME[(bounded - SILENCE_DB) as usize];
    u16::from_le_bytes([volume, divider(bounded)])
}
