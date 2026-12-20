use alloc::vec::Vec;

use playdqmj1_core::formats::audio::swar::{Swav, WaveEncoding};

const INDEX_TABLE: [i8; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

const STEP_TABLE: [i16; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

#[derive(Debug, Clone, PartialEq)]
pub struct DecodedWave {
    pub sample_rate: u32,
    pub loops: bool,
    pub loop_start_sample: usize,
    pub samples: Vec<f32>,
}

pub fn decode_swav(swav: &Swav<'_>) -> DecodedWave {
    let sample_rate = u32::from(swav.sample_rate).max(1);
    let raw = swav.samples;
    let (samples, loop_start_sample) = match swav.encoding {
        WaveEncoding::Pcm8 => {
            let pcm: Vec<f32> = raw
                .iter()
                .map(|&b| f32::from(i8::from_le_bytes([b])) / 128.0)
                .collect();
            (pcm, usize::from(swav.loop_start) * 4)
        }
        WaveEncoding::Pcm16 => {
            let pcm: Vec<f32> = raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&pair| f32::from(i16::from_le_bytes(pair)) / 32768.0)
                .collect();
            (pcm, usize::from(swav.loop_start) * 2)
        }
        WaveEncoding::ImaAdpcm => {
            let pcm = decode_ima_adpcm(raw);
            let loop_sample = usize::from(swav.loop_start).saturating_sub(1) * 8;
            (pcm, loop_sample)
        }
        WaveEncoding::Unknown(_) => (Vec::new(), 0),
    };
    let clamped_loop = if samples.is_empty() {
        0
    } else {
        loop_start_sample.min(samples.len() - 1)
    };
    DecodedWave {
        sample_rate,
        loops: swav.loops && !samples.is_empty(),
        loop_start_sample: clamped_loop,
        samples,
    }
}

pub fn decode_ima_adpcm(data: &[u8]) -> Vec<f32> {
    if data.len() < 4 {
        return Vec::new();
    }
    let mut predictor = i32::from(i16::from_le_bytes([data[0], data[1]]));
    let mut step_index = i32::from(data[2]).min(88);
    let payload = &data[4..];
    let mut out = Vec::with_capacity(payload.len() * 2);
    for &byte in payload {
        for shift in [0u8, 4u8] {
            let nibble = (byte >> shift) & 0x0F;
            let step = i32::from(STEP_TABLE[step_index as usize]);
            let mut diff = step >> 3;
            if (nibble & 1) != 0 {
                diff += step >> 2;
            }
            if (nibble & 2) != 0 {
                diff += step >> 1;
            }
            if (nibble & 4) != 0 {
                diff += step;
            }
            if (nibble & 8) != 0 {
                predictor -= diff;
            } else {
                predictor += diff;
            }
            predictor = predictor.clamp(-32768, 32767);
            let next_idx = step_index + i32::from(INDEX_TABLE[usize::from(nibble & 7)]);
            step_index = next_idx.clamp(0, 88);
            out.push((predictor as f32) / 32768.0);
        }
    }
    out
}
