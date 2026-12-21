use alloc::format;
use alloc::string::String;
use core::fmt::Write;

const DIGEST_HEX_LEN: usize = 64;
const PREFIX_BYTES: usize = 4;

pub fn escape_json(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out
}

pub fn rom_summary_json(region: &str, game_code: &str, models: usize, sequences: usize) -> String {
    format!(
        "{{\"region\":\"{}\",\"game_code\":\"{}\",\"models\":{models},\"sequences\":{sequences}}}",
        escape_json(region),
        escape_json(game_code),
    )
}

pub fn model_json(path: &str, triangles: u32, textures: u32) -> String {
    format!(
        "{{\"model\":\"{}\",\"triangles\":{triangles},\"textures\":{textures}}}",
        escape_json(path)
    )
}

pub fn gpu_json(backend: &str, adapter: &str) -> String {
    format!(
        "{{\"backend\":\"{}\",\"adapter\":\"{}\"}}",
        escape_json(backend),
        escape_json(adapter)
    )
}

pub fn sha256_prefix(digest: &[u8; 32]) -> String {
    let mut out = String::with_capacity(PREFIX_BYTES * 2);
    for byte in &digest[..PREFIX_BYTES] {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub fn sha256_prefix_from_hex(hex: &str) -> Option<String> {
    if hex.len() != DIGEST_HEX_LEN || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(hex[..PREFIX_BYTES * 2].to_ascii_lowercase())
}
