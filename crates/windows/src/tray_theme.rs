//! Dark and light tray menus. tray-icon's menu is a classic Win32 popup menu, which stays light
//! unless the process opts in to dark menus through uxtheme functions Windows exports only by
//! ordinal (what Explorer, Notepad++ and most Electron and Rust apps use; Windows 10 1903 and
//! later). The menu follows Settings > Personalization > Colors' app mode, read from the
//! registry, and changes with it while Deep Field runs.

use std::sync::OnceLock;

use windows::core::{w, HSTRING, PCSTR, PCWSTR};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, EnumThreadWindows, RegisterClassW, WM_SETTINGCHANGE,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

use deepfield_desktop::tray_menu::{menu_theme, MenuTheme};

type Proc = unsafe extern "system" fn() -> isize;
type SetMode = unsafe extern "system" fn(i32) -> i32;
type AllowWindow = unsafe extern "system" fn(HWND, bool) -> bool;
type Call = unsafe extern "system" fn();

/// uxtheme's undocumented exports, by ordinal.
struct UxTheme {
    /// 135: SetPreferredAppMode, process-wide
    set_preferred_app_mode: SetMode,
    /// 133: AllowDarkModeForWindow, for the window that owns the menu
    allow_dark_mode_for_window: AllowWindow,
    /// 104: RefreshImmersiveColorPolicyState, which rereads the app mode
    refresh_immersive_color_policy_state: Call,
    /// 136: FlushMenuThemes, so the next menu opens with the new theme
    flush_menu_themes: Call,
}

/// The functions, or None on a build that hasn't them all (then the menu stays as Windows draws it).
fn uxtheme() -> Option<&'static UxTheme> {
    static UX: OnceLock<Option<UxTheme>> = OnceLock::new();
    UX.get_or_init(|| unsafe {
        // the library stays loaded for the life of the process
        let dll = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let f = |ordinal: u16| GetProcAddress(dll, PCSTR(ordinal as usize as *const u8));
        Some(UxTheme {
            set_preferred_app_mode: std::mem::transmute::<Proc, SetMode>(f(135)?),
            allow_dark_mode_for_window: std::mem::transmute::<Proc, AllowWindow>(f(133)?),
            refresh_immersive_color_policy_state: std::mem::transmute::<Proc, Call>(f(104)?),
            flush_menu_themes: std::mem::transmute::<Proc, Call>(f(136)?),
        })
    })
    .as_ref()
}

/// AppsUseLightTheme from the Personalize key: 0 in dark mode, None when it isn't there.
fn apps_use_light_theme() -> Option<u32> {
    let key = HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let mut value = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &key, &HSTRING::from("AppsUseLightTheme"), RRF_RT_REG_DWORD, None,
                     Some((&mut value as *mut u32).cast()), Some(&mut size))
    };
    r.is_ok().then_some(value)
}

/// The theme Windows' app mode asks for now, with the functions to set it.
fn wanted() -> Option<(MenuTheme, &'static UxTheme)> {
    let theme = menu_theme(crate::troubleshooting::windows_build(), apps_use_light_theme())?;
    Some((theme, uxtheme()?))
}

/// Sets the menu theme to the app mode's. A menu open at the time keeps its look; the next one
/// opens in the new theme.
fn apply() {
    let Some((theme, ux)) = wanted() else { return };
    unsafe {
        (ux.set_preferred_app_mode)(theme as i32);
        (ux.refresh_immersive_color_policy_state)();
        (ux.flush_menu_themes)();
    }
}

/// Lets dark mode reach each window on this thread, tray-icon's hidden menu owner among them
/// (it offers no handle of its own).
fn allow_thread_windows(ux: &UxTheme) {
    unsafe extern "system" fn allow(hwnd: HWND, ux: LPARAM) -> BOOL {
        let ux = &*(ux.0 as *const UxTheme);
        (ux.allow_dark_mode_for_window)(hwnd, true);
        true.into()
    }
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(allow), LPARAM(ux as *const UxTheme as isize));
    }
}

/// Whether a WM_SETTINGCHANGE's `lparam` names the light/dark app mode setting.
unsafe fn is_color_set(lparam: LPARAM) -> bool {
    let p = lparam.0 as *const u16;
    !p.is_null() && PCWSTR(p).as_wide() == w!("ImmersiveColorSet").as_wide()
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_SETTINGCHANGE && is_color_set(lparam) {
        apply();
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Keeps the tray menu in step with the app mode for as long as it lives: a hidden top-level
/// window on the tray's thread hears the change (Windows broadcasts it only to top-level windows,
/// not message-only ones, and tray-icon's window procedure can't be reached). Made on the tray's
/// thread after the icon, and dropped there.
pub struct Follower(Option<HWND>);

impl Follower {
    pub fn start() -> Follower {
        let Some((_, ux)) = wanted() else { return Follower(None) };
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None).unwrap_or_default();
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                lpszClassName: w!("DeepFieldTrayTheme"),
                ..Default::default()
            };
            // a second tray (Explorer was slow to start) finds the class already there
            RegisterClassW(&class);
            CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("DeepFieldTrayTheme"), w!("Deep Field"), WS_POPUP,
                            0, 0, 0, 0, None, None, Some(instance.into()), None)
        };
        let hwnd = hwnd.map_err(|e| log_warn!("the tray menu won't follow dark mode changes: {e}")).ok();
        allow_thread_windows(ux);
        apply();
        Follower(hwnd)
    }
}

impl Drop for Follower {
    fn drop(&mut self) {
        if let Some(hwnd) = self.0 {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}
