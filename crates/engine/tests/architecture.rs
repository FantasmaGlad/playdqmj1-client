use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

type Fault = Box<dyn std::error::Error>;
type Layer = (&'static str, &'static [&'static str]);

const TABLES: [(&str, &str); 3] = [
    ("dependencies", ""),
    ("dev-dependencies", "dev:"),
    ("build-dependencies", "build:"),
];

const LAYERS: [Layer; 8] = [
    (
        "crates/app-native",
        &[
            "arboard",
            "cpal",
            "playdqmj1-audio",
            "playdqmj1-core",
            "playdqmj1-engine",
            "playdqmj1-gfx",
            "playdqmj1-ui",
            "pollster",
            "rfd",
            "winit",
        ],
    ),
    (
        "crates/app-wasm",
        &[
            "js-sys",
            "playdqmj1-audio",
            "playdqmj1-engine",
            "playdqmj1-gfx",
            "playdqmj1-ui",
            "wasm-bindgen",
            "wasm-bindgen-futures",
            "web-sys",
        ],
    ),
    ("crates/app-worklet", &["playdqmj1-audio", "wasm-bindgen"]),
    ("crates/audio", &["playdqmj1-core"]),
    (
        "crates/engine",
        &[
            "dev:serde_json",
            "playdqmj1-audio",
            "playdqmj1-core",
            "playdqmj1-gfx",
        ],
    ),
    ("crates/gfx", &["bytemuck", "playdqmj1-core", "wgpu"]),
    ("crates/stage", &["playdqmj1-core"]),
    (
        "crates/ui",
        &["font8x8", "playdqmj1-engine", "playdqmj1-gfx"],
    ),
];

const BATTLE: [&str; 1] = ["crates/stage"];
const BATTLE_WORDS: [&str; 4] = ["sim", "playdqmj1_sim", "OrderList", "SubmitOrders"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn dependencies(manifest: &str) -> Result<BTreeSet<String>, String> {
    let bare = |part: &str| part.trim().trim_matches(['"', '\'']).to_owned();
    let prefix = |table: &str| TABLES.iter().find(|row| row.0 == table).map(|row| row.1);
    let mut found = BTreeSet::new();
    let mut section = String::new();
    for line in manifest.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let refused = || format!("unreadable line {line:?}");
        if line.contains('\\') {
            return Err(refused());
        }
        if let Some(header) = line.strip_prefix('[') {
            let header = header.strip_suffix(']').ok_or_else(refused)?;
            let mut parts = header.rsplit('.').map(bare);
            section = parts.next().unwrap_or_default();
            if let Some(kind) = parts.next().and_then(|table| prefix(&table)) {
                found.insert(format!("{kind}{section}"));
                section.clear();
            }
            continue;
        }
        let key = bare(line.split(['=', '.']).next().unwrap_or_default());
        if let Some(kind) = prefix(&section) {
            if key.is_empty() || line.contains("package") {
                return Err(refused());
            }
            found.insert(format!("{kind}{key}"));
        } else if key == "package" || line.contains("dependencies") {
            return Err(refused());
        }
    }
    Ok(found)
}

fn declared(folder: &str) -> Result<BTreeSet<String>, Fault> {
    let manifest = root().join(folder).join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)
        .map_err(|error| format!("{}: {error}", manifest.display()))?;
    Ok(dependencies(&text).map_err(|error| format!("{folder}: {error}"))?)
}

#[test]
fn a_dependency_is_seen_in_every_form() {
    for (manifest, name) in [
        ("[dependencies]\na = \"1\"\n", "a"),
        ("[dependencies]\na.workspace = true\n", "a"),
        ("[dependencies.a]\npath = \"../a\"\n", "a"),
        ("[ dependencies . \"a\" ]\nversion = \"1\"\n", "a"),
        ("[target.'cfg(unix)'.dependencies]\na = \"1\"\n", "a"),
        ("[target.'cfg(unix)'.dependencies.a]\npath = \"a\"\n", "a"),
        ("[dev-dependencies]\na = \"1\"\n", "dev:a"),
        ("[build-dependencies.a]\nversion = \"1\"\n", "build:a"),
    ] {
        let expected = BTreeSet::from([name.to_owned()]);
        assert_eq!(dependencies(manifest), Ok(expected), "{manifest}");
    }
    for manifest in [
        "dependencies.a = \"1\"\n",
        "[dependencies] # shared\na = \"1\"\n",
        "[target]\n'cfg(unix)' = { dependencies = { a = \"1\" } }\n",
        "[\"depend\\u0065ncies\".a]\nversion = \"1\"\n",
        "[dependencies]\nb = { package = \"a\", version = \"1\" }\n",
        "[dependencies.b]\npackage = \"a\"\n",
    ] {
        assert!(dependencies(manifest).is_err(), "{manifest}");
    }
}

#[test]
fn each_crate_declares_the_dependencies_of_its_layer() -> Result<(), Fault> {
    for (folder, expected) in LAYERS {
        let expected = expected.iter().map(|&name| name.to_owned()).collect();
        assert_eq!(declared(folder)?, expected, "{folder}");
    }
    Ok(())
}

#[test]
fn every_crate_has_a_layer() -> Result<(), Fault> {
    let mut found = BTreeSet::new();
    for entry in std::fs::read_dir(root().join("crates"))? {
        let entry = entry?;
        if entry.path().join("Cargo.toml").is_file() {
            found.insert(format!("crates/{}", entry.file_name().to_string_lossy()));
        }
    }
    let layers = LAYERS.map(|(folder, _)| folder.to_owned());
    let listed = layers
        .into_iter()
        .filter(|folder| folder.starts_with("crates/"));
    assert_eq!(found, listed.collect());
    declared(".")?;
    Ok(())
}

fn imports_the_whole_core(source: &str) -> bool {
    let dense: String = source.split_whitespace().collect();
    dense.split("playdqmj1_core::").skip(1).any(|path| {
        let Some(group) = path.strip_prefix('{') else {
            return path.starts_with('*');
        };
        let (mut depth, mut before) = (0, ',');
        for sign in group.chars() {
            match sign {
                '*' if depth == 0 && before == ',' => return true,
                '{' => depth += 1,
                '}' if depth == 0 => return false,
                '}' => depth -= 1,
                _ => {}
            }
            before = sign;
        }
        false
    })
}

fn names_the_battle(source: &str) -> bool {
    let mut words = source.split(|sign: char| !(sign.is_alphanumeric() || sign == '_'));
    words.any(|word| BATTLE_WORDS.contains(&word)) || imports_the_whole_core(source)
}

fn battle_files(folder: &Path, found: &mut Vec<PathBuf>) -> Result<usize, Fault> {
    let mut read = 0;
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            read += battle_files(&path, found)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            read += 1;
            if names_the_battle(&std::fs::read_to_string(&path)?) {
                found.push(path);
            }
        }
    }
    Ok(read)
}

#[test]
fn the_stage_alone_names_the_battle() -> Result<(), Fault> {
    for source in [
        "use playdqmj1_core::sim::BattleState;",
        "use playdqmj1_core::{nds, sim};",
        "use playdqmj1_core as core;\nfn f(state: core::sim::BattleState) {}",
        "use playdqmj1_core::proto::OrderList;",
        "use playdqmj1_core::proto::{ClientMessage, SubmitOrders};",
        "use playdqmj1_core::*;",
        "use playdqmj1_core::{\n    nds::{self, region},\n    *,\n};",
    ] {
        assert!(names_the_battle(source), "{source}");
    }
    for source in [
        "let simple = similar(simulated);",
        "use playdqmj1_core::nds::*;",
        "use playdqmj1_core::{formats::{self, *}, nds::*};\nlet area = 2 * 3;",
    ] {
        assert!(!names_the_battle(source), "{source}");
    }
    for (folder, _) in LAYERS {
        let mut found = Vec::new();
        let read = battle_files(&root().join(folder).join("src"), &mut found)?;
        assert!(read > 0, "{folder}");
        assert_eq!(!found.is_empty(), BATTLE.contains(&folder), "{found:?}");
    }
    Ok(())
}
