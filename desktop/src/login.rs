//! Finding the app's other programs. The login item and the PATH entry themselves are the
//! platform's (the registry on Windows); `path_list` edits a PATH string.

use std::path::PathBuf;

/// One of the app's programs (on Windows deepfield.exe, deepfield-wallpaper.exe and
/// deepfield-settings.exe). An installed copy keeps them side by side; while developing the
/// settings crate builds to its own target folder, windows/settings/target/<profile>, and the rest
/// to the workspace's, target/<profile> at the repo root.
pub fn sibling_exe(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let beside = dir.join(name);
    if beside.exists() {
        return Some(beside);
    }
    let profile = dir.file_name()?.to_owned();
    let target = dir.parent()?;
    // the folder holding `target`: windows/settings for the Customize window, else the repo root
    let base = target.parent()?;
    // the same profile only: a debug build must not pick up a release one
    let candidate = if base.file_name().is_some_and(|n| n == "settings") {
        let repo = base.parent()?.parent()?;
        repo.join("target").join(&profile).join(name)
    } else {
        base.join("windows").join("settings").join("target").join(&profile).join(name)
    };
    candidate.exists().then_some(candidate)
}
