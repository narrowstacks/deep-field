//! The desktop portal's file dialogs (`org.freedesktop.portal.FileChooser`), which GNOME, KDE and
//! the other desktops draw in their own style and which take a file type filter, as GPUI's own
//! portal dialog does not. zenity and kdialog stand in where no portal answers.

use std::collections::HashMap;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedValue, Value};

const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const DESKTOP_PATH: &str = "/org/freedesktop/portal/desktop";
const FILE_CHOOSER: &str = "org.freedesktop.portal.FileChooser";

/// What a dialog asks for.
pub enum Ask<'a> {
    Open { multiple: bool },
    Save { suggested: &'a str },
}

/// Shows the portal's dialog: Ok(None) when the user cancels, Err when no portal answers.
pub fn file_dialog(title: &str, dir: &Path, label: &str, exts: &[&str], ask: Ask) -> Result<Option<Vec<PathBuf>>, String> {
    let conn = Connection::session().map_err(|e| e.to_string())?;
    // The answer comes as a Response signal on a request object whose path the token decides.
    // Listening before the call means an answer can't arrive first and be missed.
    let token = format!("deepfield{}", std::process::id());
    let sender = conn.unique_name().ok_or("no D-Bus name")?.trim_start_matches(':').replace('.', "_");
    let request = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let proxy = Proxy::new(&conn, DESKTOP, request, "org.freedesktop.portal.Request").map_err(|e| e.to_string())?;
    let mut responses = proxy.receive_signal("Response").map_err(|e| e.to_string())?;

    let filter: Vec<(u32, String)> = exts.iter().map(|e| (0u32, format!("*.{e}"))).collect();
    let filters = vec![(label.to_string(), filter)];
    let mut options: HashMap<&str, Value> = HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    options.insert("filters", Value::from(filters.clone()));
    options.insert("current_filter", Value::from(filters[0].clone()));
    // a byte string ending in NUL, as the portal takes paths
    let mut folder = dir.as_os_str().as_bytes().to_vec();
    folder.push(0);
    options.insert("current_folder", Value::from(folder));
    let method = match ask {
        Ask::Open { multiple } => {
            options.insert("multiple", Value::from(multiple));
            "OpenFile"
        }
        Ask::Save { suggested } => {
            options.insert("current_name", Value::from(suggested));
            "SaveFile"
        }
    };
    conn.call_method(Some(DESKTOP), DESKTOP_PATH, Some(FILE_CHOOSER), method, &("", title, options))
        .map_err(|e| e.to_string())?;
    let message = responses.next().ok_or("the portal closed without an answer")?;
    let (response, results): (u32, HashMap<String, OwnedValue>) = message.body().deserialize().map_err(|e| e.to_string())?;
    // 1 is cancelled, 2 ended some other way
    if response != 0 {
        return Ok(None);
    }
    let uris: Vec<String> = results.get("uris").and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok()).unwrap_or_default();
    let paths: Vec<PathBuf> = uris.iter().filter_map(|u| file_path(u)).collect();
    Ok((!paths.is_empty()).then_some(paths))
}

/// The path of a `file://` URI, its %XX escapes decoded; None for any other URI.
fn file_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // a host part (file://localhost/...) is this machine
    let path = &rest[rest.find('/')?..];
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(&out)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_uri_becomes_its_path() {
        assert_eq!(file_path("file:///home/a/My%20Presets/x%231.deepfield"), Some(PathBuf::from("/home/a/My Presets/x#1.deepfield")));
        assert_eq!(file_path("file://localhost/tmp/a.json"), Some(PathBuf::from("/tmp/a.json")));
        assert_eq!(file_path("file:///tmp/100%"), Some(PathBuf::from("/tmp/100%")));
        assert_eq!(file_path("https://example.com/a"), None);
        let round = crate::file_uri(Path::new("/home/a/Ünïcode & co.deepfield"));
        assert_eq!(file_path(&round), Some(PathBuf::from("/home/a/Ünïcode & co.deepfield")));
    }
}
