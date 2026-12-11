//! On Windows, embeds the app icon in both programs (see `crates/windows/assets/icon.rs`) and
//! delay-loads Media Foundation in the command line (see `crates/windows/assets/media_foundation.rs`).
//! Each does nothing elsewhere.

#[path = "../windows/assets/icon.rs"]
mod icon;
#[path = "../windows/assets/media_foundation.rs"]
mod media_foundation;

use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    icon::embed(&root.join("../windows/assets/DeepField.ico"));
    // `render video` and `--mobile-export` write movies; the wallpaper never does, and CI checks
    // it doesn't import Media Foundation at all
    media_foundation::delay_load(&["deepfield"]);
}
