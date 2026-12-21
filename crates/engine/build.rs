use std::path::Path;
use std::process::Command;

fn watch_git_head() {
    let git = Path::new("../../.git");
    let head = git.join("HEAD");
    println!("cargo:rerun-if-changed={}", head.display());
    println!(
        "cargo:rerun-if-changed={}",
        git.join("packed-refs").display()
    );
    if let Ok(text) = std::fs::read_to_string(&head)
        && let Some(reference) = text.trim().strip_prefix("ref: ")
    {
        println!("cargo:rerun-if-changed={}", git.join(reference).display());
    }
}

fn main() {
    watch_git_head();
    let commit = Command::new("git")
        .args(["rev-parse", "--short=7", "HEAD"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map_or_else(|| String::from("dev"), |s| s.trim().to_owned());
    let pkg_version = env!("CARGO_PKG_VERSION");
    println!("cargo:rustc-env=PLAYDQMJ1_BUILD_VERSION={pkg_version}+{commit}");
}
