use std::path::Path;

const TABLES: [&str; 3] = ["package", "dependencies", "lints"];
const CORE: &str = "playdqmj1-core";
const BARRED: [&str; 5] = ["std", "unsafe", "static", "f32", "f64"];
const ROOT: &str = "playdqmj1_core";
const MODULES: [&str; 9] = [
    "formats", "look", "monster", "proto", "scenery", "sim", "staging", "tables", "text",
];
const ADMITTED: [&str; 23] = [
    "ActionKind",
    "BattleLooks",
    "Board",
    "ChangeSource",
    "Effect",
    "EffectTable",
    "Events",
    "LOOK_POSTURES",
    "LogEvent",
    "LossCause",
    "MAX_LOG_EVENTS",
    "MAX_SLOTS",
    "MessageSections",
    "MonsterSpeciesTable",
    "Outline",
    "SCENERY_NAME_LEN",
    "SIDE_SLOTS",
    "ShownEvent",
    "TextCommand",
    "TextToken",
    "TextTokens",
    "WhipEffectTable",
    "item_slot",
];

const PREPARED_BEFORE_A_STEP: [&str; 4] = ["lengths.rs", "lib.rs", "opening.rs", "script.rs"];
const ALLOCATING: [&str; 9] = [
    "alloc", "Box", "String", "Vec", "clone", "collect", "format", "to_owned", "vec",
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

fn is_float(word: &str) -> bool {
    let tail = word.trim_start_matches(|sign: char| sign.is_ascii_digit() || sign == '_');
    let after_point = tail.strip_prefix('.');
    word.starts_with(|sign: char| sign.is_ascii_digit())
        && (tail.starts_with(['e', 'E'])
            || tail.ends_with("f32")
            || tail.ends_with("f64")
            || after_point.is_some_and(|rest| {
                rest.is_empty() || rest.starts_with(|sign: char| sign.is_ascii_digit())
            }))
}

fn barred_words(source: &str) -> Vec<&str> {
    let is_sign = |sign: char| sign.is_alphanumeric() || sign == '_' || sign == '\'';
    let names = source.split(move |sign| !is_sign(sign));
    let numbers = source
        .split(move |sign| !is_sign(sign) && sign != '.')
        .flat_map(|word| word.split(".."));
    names
        .filter(|word| BARRED.contains(word))
        .chain(numbers.filter(|word| is_float(word)))
        .collect()
}

fn allocating_words(source: &str) -> Vec<&str> {
    source
        .split(|sign: char| !(sign.is_alphanumeric() || sign == '_'))
        .filter(|word| ALLOCATING.contains(word))
        .collect()
}

fn unadmitted_paths(source: &str) -> Vec<String> {
    source
        .match_indices(ROOT)
        .filter_map(|(at, _)| {
            let (before, rest) = source.split_at(at);
            let path = rest.split(';').next()?.strip_prefix(ROOT)?;
            let imported = before == "use " || before.ends_with("\nuse ");
            let admitted = imported && path.starts_with("::") && names_are_admitted(path);
            (!admitted).then(|| path.to_owned())
        })
        .collect()
}

fn names_are_admitted(path: &str) -> bool {
    path.split_inclusive(|sign: char| !(sign.is_alphanumeric() || sign == '_'))
        .all(|word| {
            let name = word.trim_end_matches(|sign: char| !sign.is_alphanumeric());
            name.is_empty() && !word.contains('*')
                || ADMITTED.contains(&name)
                || MODULES.contains(&name) && word.ends_with(':')
        })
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
        let found = unadmitted_paths(&text);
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
fn the_sources_of_a_step_allocate_nothing() -> std::io::Result<()> {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut read = Vec::new();
    for entry in std::fs::read_dir(sources)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if PREPARED_BEFORE_A_STEP.contains(&name.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(entry.path())?;
        assert_eq!(allocating_words(&text), Vec::<&str>::new(), "{name}");
        read.push(name);
    }
    assert!(
        ["actors.rs", "play.rs", "stage.rs", "window.rs"]
            .iter()
            .all(|&name| { read.iter().any(|one| one == name) })
    );
    for word in ALLOCATING {
        assert_eq!(
            allocating_words(&format!("let held = {word}::one();")),
            [word]
        );
    }
    Ok(())
}

#[test]
fn a_barred_word_and_a_float_are_seen() {
    for word in BARRED
        .into_iter()
        .chain(["0.5", "1.", "1e3", "2f32", "1_0.0_f64"])
    {
        let source = format!("fn step(one: &'static str) {{ show({word}); }}");
        assert_eq!(barred_words(&source), [word]);
    }
    let whole = "for at in 0..2 { self.0.iter(); 0xE9 + 1usize + 1_024 + 3u16.min(4) }";
    assert_eq!(barred_words(whole), Vec::<&str>::new());
}

#[test]
fn a_name_of_the_core_enters_only_when_admitted() {
    let used = |path: &str| format!("mod one;\nuse {ROOT}{path};\nfn two() {{}}\n");
    for path in [
        "::sim::MAX_SLOTS",
        "::proto::{Board, Events, ShownEvent}",
        "::formats::staging::{BattleLooks, look::LOOK_POSTURES}",
        "::sim::{\n    ActionKind,\n    Outline,\n}",
    ] {
        assert_eq!(
            unadmitted_paths(&used(path)),
            Vec::<String>::new(),
            "{path}"
        );
    }
    for path in [
        "::sim::BattleState",
        "::sim::{MAX_SLOTS, AiMind}",
        "::sim::{Inventory, TeamSpec}",
        "::sim::choose_skill",
        "::sim::cast::LineUp",
        "::sim",
        "::{sim, proto::Board}",
        "::sim::{self, MAX_SLOTS}",
        "::sim::*",
        "::proto::Board as State",
        " as core",
    ] {
        assert_eq!(unadmitted_paths(&used(path)).len(), 1, "{path}");
    }
    for source in [
        format!("\nfn two(one: {ROOT}::proto::Board) {{}}"),
        format!("\npub use {ROOT}::proto::Board;"),
        format!("\nextern crate {ROOT};"),
    ] {
        assert_eq!(unadmitted_paths(&source).len(), 1, "{source}");
    }
}
