//! Embeds the app icon, shared with the wallpaper's programs, and delay-loads Media Foundation,
//! which only the Phone section's Save Loop needs.

#[path = "../assets/icon.rs"]
mod icon;
#[path = "../assets/media_foundation.rs"]
mod media_foundation;

fn main() {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    icon::embed(&root.join("../assets/DeepField.ico"));
    media_foundation::delay_load(&["deepfield-settings"]);
}
