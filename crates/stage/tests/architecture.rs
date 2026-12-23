use std::path::Path;

const TABLES: [&str; 3] = ["package", "dependencies", "lints"];
const CORE: &str = "playdqmj1-core";
const BARRED: [&str; 12] = [
    "std",
    "unsafe",
    "static",
    "f32",
    "f64",
    "BattleState",
    "BattleRules",
    "BattlePrng",
    "BattleCast",
    "LineUp",
    "Opponent",
    "resolve_turn",
];

fn foreign_lines(manifest: &str) -> Vec<&str> {
    let mut table = "";
    let mut foreign = Vec::new();
    for line in manifest.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            table = header.strip_suffix(']').unwrap_or_default();
            if !TABLES.contains(&table) {
                foreign.push(line);
            }
            continue;
        }
        let key = line.split(['=', '.']).next().unwrap_or_default().trim();
        let allowed = match table {
            "dependencies" => key == CORE && !line.contains("package"),
            _ => TABLES.contains(&table) && key != "build",
        };
        if !line.is_empty() && !allowed {
            foreign.push(line);
        }
    }
    foreign
}

fn barred_words(source: &str) -> Vec<&str> {
    source
        .split(|sign: char| !(sign.is_alphanumeric() || sign == '_' || sign == '\''))
        .filter(|word| BARRED.contains(word))
        .collect()
}

#[test]
fn the_stage_depends_on_the_core_alone() -> std::io::Result<()> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let text = std::fs::read_to_string(manifest)?;
    assert!(text.contains(CORE));
    assert_eq!(foreign_lines(&text), Vec::<&str>::new());
    Ok(())
}

#[test]
fn a_foreign_dependency_is_seen_in_every_form() {
    for name in [
        "playdqmj1-engine",
        "playdqmj1-gfx",
        "playdqmj1-audio",
        "playdqmj1-ui",
        "winit",
        "wgpu",
        "web-sys",
    ] {
        for manifest in [
            format!("[dependencies]\n{name} = \"1\"\n"),
            format!("[dependencies]\n{name}.workspace = true\n"),
            format!("[dependencies]\n{CORE} = {{ package = \"{name}\", version = \"1\" }}\n"),
            format!("[dependencies.{name}]\nversion = \"1\"\n"),
            format!("[ dependencies ]\n{name} = \"1\"\n"),
            format!("[dev-dependencies]\n{name} = \"1\"\n"),
            format!("[build-dependencies]\n{name} = \"1\"\n"),
            format!("[target.'cfg(unix)'.dependencies]\n{name} = \"1\"\n"),
            format!("dependencies.{name} = \"1\"\n"),
        ] {
            assert!(!foreign_lines(&manifest).is_empty(), "{manifest}");
        }
    }
}

#[test]
fn the_sources_hold_no_clock_no_file_no_global_no_float_and_no_rule() -> std::io::Result<()> {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut read = 0;
    for entry in std::fs::read_dir(sources)? {
        let path = entry?.path();
        assert!(path.is_file(), "{}", path.display());
        let text = std::fs::read_to_string(&path)?;
        let found = barred_words(&text);
        assert!(found.is_empty(), "{}: {found:?}", path.display());
        if path.ends_with("lib.rs") {
            assert!(text.starts_with("#![no_std]\n"));
        }
        read += 1;
    }
    assert!(read > 1);
    Ok(())
}

#[test]
fn a_barred_word_is_seen() {
    for word in BARRED {
        let source = format!("fn step(one: &'static str) -> {word}::Name {{}}");
        assert_eq!(barred_words(&source), [word]);
    }
}
