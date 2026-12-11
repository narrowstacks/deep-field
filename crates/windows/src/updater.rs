//! Updates through WinSparkle, Sparkle's Windows counterpart (App/Updater.swift on the Mac). It
//! reads its own appcast, signed with the same EdDSA key as the Mac's, and runs the new installer
//! silently once the wallpaper has quit.
//!
//! WinSparkle.dll ships beside the programs in an installed copy. It's loaded at run time, so a
//! development build (which has no DLL beside it) runs without updates and never touches the
//! network, as dev builds on the Mac skip Sparkle.
//!
//! Once automatic checks are allowed, WinSparkle (0.9.4: `PeriodicUpdateChecker` in its
//! updatechecker.cpp, started by `win_sparkle_init` and by the permission prompt) keeps a thread
//! that checks again each update interval (a day by default) for as long as the process runs, so
//! a wallpaper left running for weeks still finds updates without a check of its own.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows::core::{s, HSTRING, PCSTR};
use windows::Win32::Foundation::{FreeLibrary, HMODULE, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;

/// Every release's appcast is a release asset; `latest` always points at the newest one's.
pub const APPCAST_URL: &str = "https://github.com/narrowstacks/deep-field/releases/latest/download/appcast-windows.xml";
/// The Mac's SUPublicEDKey: one key signs both platforms' updates.
pub const PUBLIC_ED_KEY: &str = "zZlAdBsH5Y6Gn563Ep70h1K1jL8lw43UkvZDo0fV7c8=";

/// The feed to read: `APPCAST_URL`, unless the update rehearsal (a test feed offering a higher
/// version, no special build needed) set `DEEPFIELD_APPCAST_URL` or the registry value
/// `HKCU\Software\DeepField\AppcastURL`, which a copy started at sign-in sees too. Whichever
/// feed is read, WinSparkle still checks its entries against `PUBLIC_ED_KEY`.
fn appcast_url() -> String {
    use deepfield_desktop::appcast::{choose, Source};
    let env = std::env::var("DEEPFIELD_APPCAST_URL").ok();
    let (url, source, rejected) = choose(env.as_deref(), registry_appcast().as_deref(), APPCAST_URL);
    for r in rejected {
        let from = if r.source == Source::Env { "DEEPFIELD_APPCAST_URL" } else { "the AppcastURL registry value" };
        log_warn!("ignoring {from} ({:?}): it is not an http(s) URL", r.value);
    }
    match source {
        Source::Env => log_warn!("update feed overridden by DEEPFIELD_APPCAST_URL: {url}"),
        Source::Registry => log_warn!("update feed overridden by HKCU\\Software\\DeepField\\AppcastURL: {url}"),
        Source::Default => {}
    }
    url
}

/// `AppcastURL` under HKCU\Software\DeepField, when it is set.
fn registry_appcast() -> Option<String> {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let key = HSTRING::from(r"Software\DeepField");
    let mut buf = [0u16; 2048];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &key, &HSTRING::from("AppcastURL"), RRF_RT_REG_SZ, None,
                     Some(buf.as_mut_ptr().cast()), Some(&mut size))
    };
    r.is_ok().then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
}

/// Set from WinSparkle's thread when it's about to run an installer.
static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);
static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);

type VoidFn = unsafe extern "C" fn();
type IntFn = unsafe extern "C" fn() -> i32;

pub struct Updater {
    dll: HMODULE,
    check: VoidFn,
    cleanup: VoidFn,
}

/// The DLL's export `name`, or None with a log line: an old or damaged WinSparkle.dll otherwise
/// shows only as a tray menu without Check for Updates.
unsafe fn proc<T>(dll: HMODULE, name: PCSTR) -> Option<T> {
    let f = GetProcAddress(dll, name).map(|f| std::mem::transmute_copy(&f));
    if f.is_none() {
        log_error!("WinSparkle.dll has no {}; updates are off", name.display());
    }
    f
}

extern "C" fn can_shutdown() -> i32 {
    1
}

/// WinSparkle asks the app to quit before it runs the installer, from a thread of its own.
extern "C" fn shutdown_requested() {
    QUIT_REQUESTED.store(true, Ordering::SeqCst);
    let thread = MAIN_THREAD.load(Ordering::SeqCst);
    unsafe {
        let _ = PostThreadMessageW(thread, crate::control::WM_DEEPFIELD_CONTROL, WPARAM(0), LPARAM(0));
    }
}

impl Updater {
    /// Starts WinSparkle if its DLL is beside this program: it then checks on its own schedule
    /// (asking the first time whether to). `thread` is the wallpaper's loop, woken to quit.
    pub fn start(thread: u32) -> Option<Updater> {
        let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
        let path = dir.join("WinSparkle.dll");
        if !path.exists() {
            return None;
        }
        MAIN_THREAD.store(thread, Ordering::SeqCst);
        unsafe {
            // that file, with its own dependencies from its folder and System32 only, so nothing
            // elsewhere on the search path can stand in
            let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
            let dll = LoadLibraryExW(&HSTRING::from(path.as_os_str()), None, flags)
                .map_err(|e| log_error!("WinSparkle.dll didn't load ({e}); updates are off"))
                .ok()?;
            let loaded = (|| {
                let set_url: unsafe extern "C" fn(*const u8) = proc(dll, s!("win_sparkle_set_appcast_url"))?;
                let set_key: unsafe extern "C" fn(*const u8) -> i32 = proc(dll, s!("win_sparkle_set_eddsa_public_key"))?;
                let set_details: unsafe extern "C" fn(*const u16, *const u16, *const u16) =
                    proc(dll, s!("win_sparkle_set_app_details"))?;
                let set_can_shutdown: unsafe extern "C" fn(IntFn) = proc(dll, s!("win_sparkle_set_can_shutdown_callback"))?;
                let set_shutdown: unsafe extern "C" fn(VoidFn) = proc(dll, s!("win_sparkle_set_shutdown_request_callback"))?;
                let init: VoidFn = proc(dll, s!("win_sparkle_init"))?;
                let check: VoidFn = proc(dll, s!("win_sparkle_check_update_with_ui"))?;
                let cleanup: VoidFn = proc(dll, s!("win_sparkle_cleanup"))?;

                let url = format!("{}\0", appcast_url());
                set_url(url.as_ptr());
                let key = format!("{PUBLIC_ED_KEY}\0");
                if set_key(key.as_ptr()) != 1 {
                    log_error!("WinSparkle refused the update key; updates are off");
                    return None;
                }
                let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
                // its settings go under HKCU\Software\narrowstacks\Deep Field\WinSparkle
                let (company, app, version) = (wide("narrowstacks"), wide("Deep Field"), wide(deepfield_desktop::version()));
                set_details(company.as_ptr(), app.as_ptr(), version.as_ptr());
                set_can_shutdown(can_shutdown);
                set_shutdown(shutdown_requested);
                init();
                Some((check, cleanup))
            })();
            match loaded {
                Some((check, cleanup)) => Some(Updater { dll, check, cleanup }),
                None => {
                    let _ = FreeLibrary(dll);
                    None
                }
            }
        }
    }

    /// The tray's Check for Updates: WinSparkle's own window shows what it finds.
    pub fn check_now(&self) {
        unsafe { (self.check)() }
    }

    /// True once WinSparkle wants the wallpaper to quit so the installer can run.
    pub fn quit_requested() -> bool {
        QUIT_REQUESTED.load(Ordering::SeqCst)
    }
}

impl Drop for Updater {
    fn drop(&mut self) {
        unsafe {
            (self.cleanup)();
            let _ = FreeLibrary(self.dll);
        }
    }
}
