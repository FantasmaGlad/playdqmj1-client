use alloc::string::String;
use core::fmt::{Display, Write};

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

#[derive(Debug)]
pub struct JsonObject {
    out: String,
}

impl JsonObject {
    pub fn new() -> Self {
        Self {
            out: String::from("{"),
        }
    }

    fn key(&mut self, key: &str) {
        if self.out.len() > 1 {
            self.out.push(',');
        }
        self.out.push('"');
        self.out.push_str(&escape_json(key));
        self.out.push_str("\":");
    }

    #[must_use]
    pub fn string(mut self, key: &str, value: &str) -> Self {
        self.key(key);
        self.out.push('"');
        self.out.push_str(&escape_json(value));
        self.out.push('"');
        self
    }

    #[must_use]
    pub fn number(mut self, key: &str, value: impl Display) -> Self {
        self.key(key);
        let _ = write!(self.out, "{value}");
        self
    }

    #[must_use]
    pub fn boolean(self, key: &str, value: bool) -> Self {
        self.number(key, value)
    }

    #[must_use]
    pub fn fixed(mut self, key: &str, value: f32, digits: usize) -> Self {
        self.key(key);
        if value.is_finite() {
            let _ = write!(self.out, "{value:.digits$}");
        } else {
            self.out.push_str("null");
        }
        self
    }

    #[must_use]
    pub fn opt_number(self, key: &str, value: Option<impl Display>) -> Self {
        match value {
            Some(v) => self.number(key, v),
            None => self.null(key),
        }
    }

    #[must_use]
    pub fn opt_fixed(self, key: &str, value: Option<f32>, digits: usize) -> Self {
        match value {
            Some(v) => self.fixed(key, v, digits),
            None => self.null(key),
        }
    }

    #[must_use]
    pub fn fixed_array(mut self, key: &str, values: &[f32], digits: usize) -> Self {
        self.key(key);
        self.out.push('[');
        for (i, value) in values.iter().enumerate() {
            if i > 0 {
                self.out.push(',');
            }
            if value.is_finite() {
                let _ = write!(self.out, "{value:.digits$}");
            } else {
                self.out.push_str("null");
            }
        }
        self.out.push(']');
        self
    }

    #[must_use]
    pub fn opt_fixed_array(self, key: &str, values: Option<&[f32; 3]>, digits: usize) -> Self {
        match values {
            Some(v) => self.fixed_array(key, v, digits),
            None => self.null(key),
        }
    }

    #[must_use]
    pub fn null(mut self, key: &str) -> Self {
        self.key(key);
        self.out.push_str("null");
        self
    }

    pub fn finish(mut self) -> String {
        self.out.push('}');
        self.out
    }
}

impl Default for JsonObject {
    fn default() -> Self {
        Self::new()
    }
}

pub fn rom_summary_json(region: &str, game_code: &str, models: usize, sequences: usize) -> String {
    JsonObject::new()
        .string("region", region)
        .string("game_code", game_code)
        .number("models", models)
        .number("sequences", sequences)
        .finish()
}

pub fn model_json(path: &str, triangles: u32, textures: u32) -> String {
    JsonObject::new()
        .string("model", path)
        .number("triangles", triangles)
        .number("textures", textures)
        .finish()
}

pub fn gpu_json(backend: &str, adapter: &str) -> String {
    JsonObject::new()
        .string("backend", backend)
        .string("adapter", adapter)
        .finish()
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
