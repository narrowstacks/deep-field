//! Embeds the app icon, shared with the wallpaper's programs.

#[path = "../assets/icon.rs"]
mod icon;

fn main() {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    icon::embed(&root.join("../assets/DeepField.ico"));
}
