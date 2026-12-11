//! The lock screen still (`deepfield_desktop::lock_screen` decides when and keeps the picture it
//! replaces), set as GNOME's lock screen picture: the `picture-uri` of
//! `org.gnome.desktop.screensaver`, which GNOME Shell's lock screen shows (blurred) behind the
//! clock. Other desktops have no setting for it that a program can write, so there the still is
//! made but not shown.

pub use deepfield_desktop::lock_screen::*;

use std::path::{Path, PathBuf};
use std::process::Command;

const SCHEMA: &str = "org.gnome.desktop.screensaver";
const KEY: &str = "picture-uri";

pub struct GnomeLockScreen;

impl LockScreenImage for GnomeLockScreen {
    fn current_image(&self) -> Result<Vec<u8>, String> {
        let path = current_path()?;
        std::fs::read(&path).map_err(|e| format!("couldn't read the lock screen picture {}: {e}", path.display()))
    }

    fn set_image(&self, path: &Path) -> Result<(), String> {
        let uri = super::file_uri(path);
        let out = Command::new("gsettings").args(["set", SCHEMA, KEY, &uri]).output()
            .map_err(|e| format!("couldn't run gsettings: {e}"))?;
        if !out.status.success() {
            return Err(deepfield_core::tr!("host-linux-lock-screen-not-set", why = String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(())
    }

    fn local_time(&self, t: f64) -> String {
        crate::schedule::local_time_string(t)
    }
}

/// The file the setting points to now.
fn current_path() -> Result<PathBuf, String> {
    let out = Command::new("gsettings").args(["get", SCHEMA, KEY]).output()
        .map_err(|e| format!("couldn't run gsettings: {e}"))?;
    if !out.status.success() {
        return Err(deepfield_core::tr!("host-linux-no-lock-screen-setting", why = String::from_utf8_lossy(&out.stderr).trim()));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    path_from_setting(&text).ok_or_else(|| deepfield_core::tr!("host-linux-lock-screen-not-local", setting = text.trim()))
}

/// The path in a `gsettings get` answer such as `'file:///usr/share/backgrounds/a%20b.jpg'`.
fn path_from_setting(text: &str) -> Option<PathBuf> {
    let uri = text.trim().trim_matches('\'');
    let encoded = uri.strip_prefix("file://")?;
    let bytes = encoded.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_vec(out)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_reads_back_as_the_path_it_holds() {
        assert_eq!(path_from_setting("'file:///usr/share/backgrounds/a%20b.jpg'\n"),
                   Some(PathBuf::from("/usr/share/backgrounds/a b.jpg")));
        assert_eq!(path_from_setting("''"), None);
        assert_eq!(super::super::file_uri(Path::new("/tmp/x y.png")), "file:///tmp/x%20y.png");
    }
}
