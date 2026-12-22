const BYTES_PER_MEBIBYTE: f32 = 1_048_576.0;
const BITS_PER_KILOBIT: f32 = 1_000.0;

pub fn mebibytes(bytes: u64) -> f32 {
    bytes as f32 / BYTES_PER_MEBIBYTE
}

pub fn kilobits(bits: u64) -> f32 {
    bits as f32 / BITS_PER_KILOBIT
}
