//! The app's version, for `deepfield version` and the updater: the repo's VERSION file, shared
//! with the Mac app. On Windows, also embeds the app icon (see `assets/icon.rs`).

#[path = "assets/icon.rs"]
mod icon;

use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let version_file = root.join("../VERSION");
    println!("cargo:rerun-if-changed={}", version_file.display());
    let version = std::fs::read_to_string(&version_file).map(|v| v.trim().to_string()).unwrap_or_else(|_| "dev".into());
    println!("cargo:rustc-env=DEEPFIELD_VERSION={version}");
    icon::embed(&root.join("assets/DeepField.ico"));
}
