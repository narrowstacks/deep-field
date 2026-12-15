//! `.deepfield` presets as a file type of their own, so a double-click in the file manager opens
//! one in Customize (`deepfield-settings FILE`), which shows it before adding it. There is no
//! installer on Linux, so the wallpaper registers the type for this user each time it starts:
//! a shared-mime-info package and a hidden desktop entry under `$XDG_DATA_HOME`, written only
//! where they differ, then the two caches the desktops read.

use std::path::{Path, PathBuf};

pub const MIME_TYPE: &str = "application/x-deepfield-preset";
/// The desktop entry's file name, which `xdg-mime default` names.
const DESKTOP_FILE: &str = "deepfield-settings.desktop";

/// `$XDG_DATA_HOME`, else `~/.local/share`.
fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

/// The shared-mime-info package: the type, a JSON file underneath, matched by its extension.
fn mime_package(comment: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <mime-info xmlns=\"http://www.freedesktop.org/standards/shared-mime-info\">\n  \
         <mime-type type=\"{MIME_TYPE}\">\n    \
         <comment>{}</comment>\n    \
         <sub-class-of type=\"application/json\"/>\n    \
         <glob pattern=\"*.deepfield\"/>\n  \
         </mime-type>\n\
         </mime-info>\n",
        xml_escaped(comment)
    )
}

/// The desktop entry that opens the type in Customize. Hidden from the app menus, since the
/// wallpaper's tray menu is how Customize opens otherwise.
fn desktop_entry(settings: &Path) -> String {
    // the Exec key quotes a path with spaces; backslashes, quotes and $ inside are escaped
    let quoted = format!(
        "\"{}\"",
        settings.display().to_string().replace('\\', "\\\\\\\\").replace('"', "\\\"").replace('$', "\\$").replace('`', "\\`")
    );
    format!(
        "[Desktop Entry]\nType=Application\nName=Deep Field\nExec={quoted} %f\n\
         MimeType={MIME_TYPE};\nNoDisplay=true\nTerminal=false\n"
    )
}

fn xml_escaped(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Writes `contents` to `path` unless it holds them already; true when it wrote.
fn write_if_changed(path: &Path, contents: &str) -> std::io::Result<bool> {
    if std::fs::read_to_string(path).is_ok_and(|now| now == contents) {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, contents)?;
    Ok(true)
}

/// Registers the type for this user. Quick when nothing changed: it reads two small files.
pub fn register() {
    if let Err(e) = try_register() {
        log_warn!("couldn't register the .deepfield file type: {e}");
    }
}

fn try_register() -> Result<(), String> {
    let data = data_home().ok_or("HOME is not set")?;
    let settings = crate::program("deepfield-settings").ok_or("deepfield-settings is missing")?;
    // a Homebrew copy's own folder goes with the next upgrade; its link in Homebrew's bin stays
    let settings = crate::homebrew::lasting_path(&settings);
    let comment = deepfield_core::text::text("preset-file-type");
    let mime = data.join("mime");
    let apps = data.join("applications");
    let entry = apps.join(DESKTOP_FILE);
    let new_entry = !entry.exists();
    let io = |e: std::io::Error| e.to_string();
    if write_if_changed(&mime.join("packages/deepfield.xml"), &mime_package(comment)).map_err(io)? {
        run("update-mime-database", &[mime.as_os_str()]);
    }
    if write_if_changed(&entry, &desktop_entry(&settings)).map_err(io)? {
        run("update-desktop-database", &[apps.as_os_str()]);
        // the first time only, so a choice made since in the file manager stays
        if new_entry {
            run("xdg-mime", &["default".as_ref(), DESKTOP_FILE.as_ref(), MIME_TYPE.as_ref()]);
        }
    }
    Ok(())
}

/// Runs a desktop tool that may not be installed; a desktop without it reads the files anyway
/// at its next login.
fn run(program: &str, args: &[&std::ffi::OsStr]) {
    match std::process::Command::new(program).args(args).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status() {
        Ok(s) if !s.success() => log_info!("{program} exited with {s}"),
        Err(e) => log_info!("{program} didn't run: {e}"),
        Ok(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_entry_quotes_its_program() {
        let e = desktop_entry(Path::new("/home/a/Deep Field/deepfield-settings"));
        assert!(e.contains("Exec=\"/home/a/Deep Field/deepfield-settings\" %f\n"), "{e}");
        assert!(e.contains("MimeType=application/x-deepfield-preset;\n"));
        assert!(e.contains("NoDisplay=true\n"));
        let odd = desktop_entry(Path::new("/opt/$x/\"q\""));
        assert!(odd.contains(r#"Exec="/opt/\$x/\"q\"" %f"#), "{odd}");
    }

    #[test]
    fn the_mime_package_names_the_extension() {
        let m = mime_package("Deep Field preset & more");
        assert!(m.contains("<glob pattern=\"*.deepfield\"/>"));
        assert!(m.contains("<comment>Deep Field preset &amp; more</comment>"));
        assert!(m.contains("<sub-class-of type=\"application/json\"/>"));
    }
}
