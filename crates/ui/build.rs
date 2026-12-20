use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=../../.git/HEAD");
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
