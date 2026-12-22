use std::ffi::OsString;

pub type SoundNodes = Vec<OsString>;

#[cfg(target_os = "linux")]
pub fn sound_nodes() -> Option<SoundNodes> {
    let mut nodes: SoundNodes = match std::fs::read_dir("/dev/snd") {
        Ok(entries) => entries.flatten().map(|entry| entry.file_name()).collect(),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => SoundNodes::new(),
        Err(_) => return None,
    };
    nodes.sort_unstable();
    Some(nodes)
}

#[cfg(not(target_os = "linux"))]
pub const fn sound_nodes() -> Option<SoundNodes> {
    None
}
