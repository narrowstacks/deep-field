//! Where the three programs are, starting the wallpaper at login (an HKCU Run entry, the Mac's
//! SMAppService), and the user's PATH for `deepfield install`.

use std::path::PathBuf;

use windows::core::HSTRING;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    KEY_SET_VALUE, REG_EXPAND_SZ, REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE,
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Deep Field";

/// One of deepfield.exe, deepfield-wallpaper.exe and deepfield-settings.exe. An installed copy
/// keeps them side by side; while developing the settings crate builds to its own target folder,
/// windows\settings\target\<profile>, and the rest to the workspace's, target\<profile> at the
/// repo root.
pub fn sibling_exe(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let beside = dir.join(name);
    if beside.exists() {
        return Some(beside);
    }
    let profile = dir.file_name()?.to_owned();
    let target = dir.parent()?;
    // the folder holding `target`: windows\settings for the Customize window, else the repo root
    let base = target.parent()?;
    let candidates = if base.file_name().is_some_and(|n| n == "settings") {
        let repo = base.parent()?.parent()?;
        vec![repo.join("target").join(&profile).join(name)]
    } else {
        let settings = base.join("windows").join("settings").join("target");
        vec![settings.join(&profile).join(name), settings.join("release").join(name)]
    };
    candidates.into_iter().find(|p| p.exists())
}

pub fn wallpaper_exe() -> Option<PathBuf> {
    sibling_exe("deepfield-wallpaper.exe")
}

/// Starts a long-lived program without passing it this one's console handles. Windows hands a
/// child every inheritable handle, and a shell reading `deepfield`'s output through a pipe would
/// wait until the wallpaper exits to see the pipe close, so the standard handles stop being
/// inheritable first (this process only writes to them, which that doesn't change).
pub fn spawn_detached(exe: &std::path::Path, args: &[&str]) -> std::io::Result<()> {
    use std::process::Stdio;
    use windows::Win32::Foundation::{SetHandleInformation, HANDLE_FLAGS, HANDLE_FLAG_INHERIT};
    use windows::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        unsafe {
            if let Ok(h) = GetStdHandle(which) {
                if !h.is_invalid() {
                    let _ = SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
                }
            }
        }
    }
    std::process::Command::new(exe).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().map(|_| ())
}

fn open_key(path: &str, access: REG_SAM_FLAGS) -> Option<HKEY> {
    let mut key = HKEY::default();
    let ok = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), 0, access, &mut key) };
    ok.is_ok().then_some(key)
}

fn read_string(path: &str, value: &str) -> Option<(String, REG_VALUE_TYPE)> {
    let key = open_key(path, KEY_READ)?;
    let name = HSTRING::from(value);
    let mut size = 0u32;
    let mut kind = REG_VALUE_TYPE::default();
    let mut out = None;
    unsafe {
        if RegQueryValueExW(key, &name, None, Some(&mut kind), None, Some(&mut size)).is_ok() && size > 0 {
            let mut buf = vec![0u8; size as usize];
            if RegQueryValueExW(key, &name, None, None, Some(buf.as_mut_ptr()), Some(&mut size)).is_ok() {
                let wide: Vec<u16> = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                out = Some((String::from_utf16_lossy(&wide).trim_end_matches('\0').to_string(), kind));
            }
        }
        let _ = RegCloseKey(key);
    }
    out
}

fn write_string(path: &str, value: &str, text: &str, kind: REG_VALUE_TYPE) -> Result<(), String> {
    let key = open_key(path, KEY_SET_VALUE).ok_or(format!("could not open HKCU\\{path}"))?;
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let result = unsafe {
        let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
        RegSetValueExW(key, &HSTRING::from(value), 0, kind, Some(bytes)).ok().map_err(|e| e.to_string())
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    result
}

/// The command the Run entry holds, if there is one.
pub fn login_item() -> Option<String> {
    read_string(RUN_KEY, RUN_VALUE).map(|(s, _)| s)
}

/// Adds or removes the HKCU Run entry that starts the wallpaper at login.
pub fn set_login_item(on: bool) -> Result<(), String> {
    if on {
        let exe = wallpaper_exe().ok_or("deepfield-wallpaper.exe wasn't found next to this program")?;
        return write_string(RUN_KEY, RUN_VALUE, &format!("\"{}\"", exe.display()), REG_SZ);
    }
    let key = open_key(RUN_KEY, KEY_SET_VALUE).ok_or("could not open the Run key")?;
    let r = unsafe { RegDeleteValueW(key, &HSTRING::from(RUN_VALUE)) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    // nothing to delete is fine
    if r.is_ok() || r == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(format!("{r:?}")) }
}

// MARK: PATH

fn same_dir(a: &str, b: &str) -> bool {
    let n = |s: &str| s.trim().trim_end_matches(['\\', '/']).to_lowercase();
    n(a) == n(b)
}

/// The user's own PATH (HKCU\Environment), which Windows adds to the system's for new programs.
pub fn user_path() -> Vec<String> {
    read_string("Environment", "Path").map(|(s, _)| s.split(';').filter(|p| !p.is_empty()).map(String::from).collect())
        .unwrap_or_default()
}

pub fn on_user_path(dir: &str) -> bool {
    user_path().iter().any(|p| same_dir(p, dir))
}

/// Adds `dir` to the user's PATH, or takes it off, and tells running programs (Explorer, so new
/// terminals get it). Kept as REG_EXPAND_SZ, as Windows stores it, so `%USERPROFILE%` entries
/// keep working.
pub fn set_on_user_path(dir: &str, on: bool) -> Result<bool, String> {
    let (raw, kind) = read_string("Environment", "Path").unwrap_or((String::new(), REG_EXPAND_SZ));
    let had = raw.split(';').any(|p| same_dir(p, dir));
    if had == on {
        return Ok(false);
    }
    // only our entry changes: the rest is written back exactly as it was
    let new = if on {
        // a list kept with a trailing `;` keeps it, so taking ours off again gives back the original
        if raw.is_empty() {
            dir.to_string()
        } else if raw.ends_with(';') {
            format!("{raw}{dir};")
        } else {
            format!("{raw};{dir}")
        }
    } else {
        raw.split(';').filter(|p| !same_dir(p, dir) || p.is_empty()).collect::<Vec<_>>().join(";")
    };
    let kind = if kind == REG_SZ { REG_SZ } else { REG_EXPAND_SZ };
    write_string("Environment", "Path", &new, kind)?;
    broadcast_environment();
    Ok(true)
}

fn broadcast_environment() {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};
    let what: Vec<u16> = "Environment".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.as_ptr() as isize),
                                    SMTO_ABORTIFHUNG, 2000, None);
    }
}
