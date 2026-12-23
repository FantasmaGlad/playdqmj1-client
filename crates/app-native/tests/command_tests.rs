use std::path::Path;
use std::process::{Command, Output};
use std::{env, fs, io, process};

use playdqmj1_core::nds::digest::sha256;
use playdqmj1_engine::diagnostics::sha256_prefix;

fn run(arguments: &[&str]) -> io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_playdqmj1"))
        .args(arguments)
        .output()
}

fn cartridge() -> Vec<u8> {
    let mut rom = vec![0; 0x209];
    for (offset, bytes) in [
        (0x00C, &b"AJRP"[..]),
        (0x040, &[0x00, 0x02, 0x00, 0x00, 0x09]),
        (0x15C, &[0x55, 0xE1, 0xD8, 0xDC]),
        (0x200, &[0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01]),
    ] {
        rom[offset..offset + bytes.len()].copy_from_slice(bytes);
    }
    rom
}

fn probe(path: &Path) -> io::Result<Output> {
    run(&["--probe", &path.display().to_string()])
}

#[test]
fn a_wrong_command_and_a_failure_have_their_own_codes() -> io::Result<()> {
    let version = run(&["--version"])?;
    assert_eq!(version.status.code(), Some(0));
    assert!(version.stdout.starts_with(b"playdqmj1 "));
    let wrong = run(&["--no-such-option"])?;
    assert_eq!(wrong.status.code(), Some(2));
    assert!(wrong.stdout.is_empty() && !wrong.stderr.is_empty());
    let missing = probe(Path::new("/no/such/file.nds"))?;
    assert_eq!(missing.status.code(), Some(1));
    Ok(())
}

#[test]
fn a_probe_prints_the_digest_of_the_rom() -> io::Result<()> {
    let name = format!("playdqmj1-probe-{}.nds", process::id());
    let path = env::temp_dir().join(name);
    fs::write(&path, cartridge())?;
    let printed = probe(&path);
    fs::remove_file(&path)?;
    let printed = printed?;
    assert_eq!(printed.status.code(), Some(0), "{printed:?}");
    let json = String::from_utf8_lossy(&printed.stdout);
    let digest = json.split("sha256_prefix").nth(1).unwrap_or_default();
    let digest = digest.trim_start_matches(['"', ':', ' ']);
    let digest: String = digest.chars().take(8).collect();
    assert_eq!(digest, sha256_prefix(&sha256(&cartridge())), "{json}");
    Ok(())
}
