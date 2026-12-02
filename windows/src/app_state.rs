//! The app's own state (`deepfield_core::app_state`), plus the named mutex that keeps one copy of
//! the wallpaper running.

pub use deepfield_core::app_state::*;

#[cfg(windows)]
const WALLPAPER_MUTEX: &str = r"Local\DeepFieldWallpaper";

/// The mutex `claim_wallpaper` holds, as an address so it can sit in a static; 0 when none.
#[cfg(windows)]
static CLAIMED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Holds a named mutex for the life of the wallpaper process, false when another copy has it:
/// two copies would draw over each other behind the icons.
#[cfg(windows)]
pub fn claim_wallpaper() -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    unsafe {
        let handle = CreateMutexW(None, true, &HSTRING::from(WALLPAPER_MUTEX));
        if let Ok(h) = handle {
            if GetLastError() != ERROR_ALREADY_EXISTS {
                // kept until the process exits, or `release_wallpaper`
                CLAIMED.store(h.0 as usize, std::sync::atomic::Ordering::Release);
                return true;
            }
        }
        false
    }
}

/// Lets another copy start, before this one shows a message about stopping: while the message
/// is up, starting Deep Field again would otherwise only open Customize. Closing the only handle
/// ends the mutex, whichever thread owned it.
#[cfg(windows)]
pub fn release_wallpaper() {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    let h = CLAIMED.swap(0, std::sync::atomic::Ordering::AcqRel);
    if h != 0 {
        unsafe {
            let _ = CloseHandle(HANDLE(h as _));
        }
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
