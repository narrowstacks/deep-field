//! The app's own state (`deepfield_core::app_state`), plus the named mutex that keeps one copy of
//! the wallpaper running.

pub use deepfield_core::app_state::*;

#[cfg(windows)]
const WALLPAPER_MUTEX: &str = r"Local\DeepFieldWallpaper";

/// Holds a named mutex for the life of the wallpaper process, false when another copy has it:
/// two copies would draw over each other behind the icons.
#[cfg(windows)]
pub fn claim_wallpaper() -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    unsafe {
        let handle = CreateMutexW(None, true, &HSTRING::from(WALLPAPER_MUTEX));
        if handle.is_ok() && GetLastError() != ERROR_ALREADY_EXISTS {
            // leaked on purpose: the mutex lives until the process exits
            std::mem::forget(handle);
            return true;
        }
        false
    }
}

/// Whether the wallpaper process is running, even with nothing on the desktop.
#[cfg(windows)]
pub fn wallpaper_running() -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &HSTRING::from(WALLPAPER_MUTEX)) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => false,
        }
    }
}
