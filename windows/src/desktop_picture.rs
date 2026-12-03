//! Putting the desktop's own background back once the wallpaper's windows are gone. Explorer
//! keeps the last frame we drew behind the icons until the background is set again, so it has to
//! be set again without changing what the user picked.
//!
//! Setting the picture's path again (`SPI_SETDESKWALLPAPER` with the path from
//! `SPI_GETDESKWALLPAPER`) does that for a single picture, but it puts that picture on every
//! monitor, and with a slideshow or Windows Spotlight the path is the current image, so the
//! background may become that one picture. `IDesktopWallpaper` sets one picture for all monitors
//! or each monitor's own, moves a slideshow on to its next picture (repainting it while it keeps
//! running), and repaints a plain color by setting the same color. Spotlight has no
//! `IDesktopWallpaper` call that keeps it running, so it gets `SPI_SETDESKWALLPAPER` with no path:
//! undocumented, but it makes Explorer load the background from the user's settings again, and
//! Lively Wallpaper has refreshed the desktop that way for years (`RefreshDesktop` in its
//! WinDesktopCore.cs).

use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper, DSD_FORWARD, DSS_SLIDESHOW};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_GETDESKWALLPAPER, SPI_SETDESKWALLPAPER,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

/// How the background is set again, from what it is.
#[derive(Debug, PartialEq, Eq)]
enum Repaint {
    /// The next picture of the slideshow.
    Slideshow,
    /// Reloaded from the user's settings, which Spotlight keeps running.
    Reload,
    /// One picture on every monitor, set again as one, so "the same on all" and Span stay so.
    OnePicture(String),
    /// Each monitor's own picture, set again.
    Pictures,
    /// The same plain color, set again.
    Color,
}

/// `monitors`: how many monitors are attached. `pictures`: the picture each monitor reports,
/// empty for none; monitors that couldn't be read are left out, so with one missing the pictures
/// are set one by one and the unread monitor keeps its own.
fn plan(slideshow: bool, spotlight: bool, monitors: usize, pictures: &[String]) -> Repaint {
    let set: Vec<&String> = pictures.iter().filter(|p| !p.is_empty()).collect();
    if spotlight {
        Repaint::Reload
    } else if slideshow {
        // Moving on is deliberate: setting the current picture again would turn the slideshow
        // into that one fixed picture, and nothing else repaints it while it keeps running. The
        // cost is that quitting shows the next picture a little early.
        Repaint::Slideshow
    } else if set.is_empty() {
        Repaint::Color
    } else if set.len() == monitors && set.iter().all(|p| *p == set[0]) {
        Repaint::OnePicture(set[0].clone())
    } else {
        Repaint::Pictures
    }
}

/// Windows Spotlight is the desktop background (Settings > Personalization > Background).
fn spotlight_on() -> bool {
    let key = HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\DesktopSpotlight\Settings");
    let mut value = 0u32;
    let mut size = 4u32;
    let read = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &key, &HSTRING::from("EnabledState"), RRF_RT_REG_DWORD, None,
                     Some(&mut value as *mut u32 as *mut _), Some(&mut size))
    };
    read.is_ok() && value == 1
}

/// `IDesktopWallpaper::GetStatus` says a slideshow is set. DSS_SLIDESHOW alone counts: one may be
/// reported without DSS_ENABLED, and setting its current picture would stop it.
fn is_slideshow(status: i32) -> bool {
    status & DSS_SLIDESHOW.0 != 0
}

/// The background is a slideshow or Spotlight by the user's settings (`BackgroundType` 2 or 3),
/// for when `IDesktopWallpaper` can't be asked.
fn slideshow_in_settings() -> bool {
    let key = HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers");
    let mut value = 0u32;
    let mut size = 4u32;
    let read = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &key, &HSTRING::from("BackgroundType"), RRF_RT_REG_DWORD, None,
                     Some(&mut value as *mut u32 as *mut _), Some(&mut size))
    };
    read.is_ok() && matches!(value, 2 | 3)
}

/// A string the shell allocated, as a Rust string, freed.
unsafe fn take(p: PWSTR) -> String {
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

/// How a repaint failed, with the error's code and text.
enum Failure {
    /// Before anything was set, so setting the picture's path again can stand in, unless a
    /// slideshow was seen by then (`slideshow`).
    Before { slideshow: bool, code: windows::core::HRESULT, message: String },
    /// In setting it, logged where it happened.
    Setting,
}

impl Failure {
    fn before(slideshow: bool) -> impl Fn(windows::core::Error) -> Failure {
        move |e| Failure::Before { slideshow, code: e.code(), message: e.message().to_string() }
    }
}

/// Sets the background again as the user has it. Needs COM on the calling thread.
unsafe fn repaint(desktop: &IDesktopWallpaper) -> Result<(), Failure> {
    let status = desktop.GetStatus().map_err(Failure::before(false))?;
    let slideshow = is_slideshow(status.0);
    let mut attached = 0;
    let mut monitors = Vec::new();
    let mut pictures = Vec::new();
    // A monitor that can't be read is skipped rather than costing the others their repaint, but
    // still counted, so the rest aren't set as one picture over it.
    for i in 0..desktop.GetMonitorDevicePathCount().map_err(Failure::before(slideshow))? {
        let monitor = match desktop.GetMonitorDevicePathAt(i) {
            Ok(p) => take(p),
            Err(e) => {
                attached += 1;
                log_warn!("couldn't read display {i} for the desktop background: {}", e.message());
                continue;
            }
        };
        let id = HSTRING::from(&monitor);
        // the count includes monitors that were attached once, which have no rectangle
        if desktop.GetMonitorRECT(&id).is_err() {
            continue;
        }
        attached += 1;
        match desktop.GetWallpaper(&id) {
            Ok(p) => {
                monitors.push(monitor);
                pictures.push(take(p));
            }
            Err(e) => log_warn!("couldn't read the desktop background of {monitor}: {}", e.message()),
        }
    }
    match plan(slideshow, spotlight_on(), attached, &pictures) {
        Repaint::Slideshow => desktop.AdvanceSlideshow(PCWSTR::null(), DSD_FORWARD).map_err(|e| {
            // it can't move on while the slideshow is paused (as in a remote session), and setting
            // its current picture would stop it, so our last frame stays until it moves on
            log_warn!("couldn't move the desktop slideshow on to repaint it ({}, {:?}, status {:#x}); our last frame may \
                       stay behind the icons until its next picture", e.message(), e.code(), status.0);
            Failure::Setting
        }),
        Repaint::Reload => SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, None, SPIF_UPDATEINIFILE).map_err(|e| {
            log_warn!("couldn't reload the desktop background for Spotlight ({}, {:?})", e.message(), e.code());
            Failure::Setting
        }),
        Repaint::OnePicture(picture) => desktop.SetWallpaper(PCWSTR::null(), &HSTRING::from(picture)).map_err(|e| {
            log_warn!("couldn't set the desktop picture again ({}, {:?})", e.message(), e.code());
            Failure::Setting
        }),
        Repaint::Pictures => {
            for (monitor, picture) in monitors.iter().zip(&pictures).filter(|(_, p)| !p.is_empty()) {
                if let Err(e) = desktop.SetWallpaper(&HSTRING::from(monitor), &HSTRING::from(picture)) {
                    log_warn!("couldn't set the desktop background of {monitor} again: {}", e.message());
                }
            }
            Ok(())
        }
        Repaint::Color => desktop.GetBackgroundColor().and_then(|c| desktop.SetBackgroundColor(c)).map_err(|e| {
            log_warn!("couldn't set the desktop color again ({}, {:?})", e.message(), e.code());
            Failure::Setting
        }),
    }
}

/// The old way, for when `IDesktopWallpaper` can't be had: the picture's path set again. Only for
/// a picture: a slideshow's or Spotlight's path is their current image, which this would fix as
/// the background for good.
unsafe fn set_path_again() {
    // SPI_GETDESKWALLPAPER's path is at most MAX_PATH characters
    let mut path = [0u16; 261];
    if SystemParametersInfoW(SPI_GETDESKWALLPAPER, path.len() as u32, Some(path.as_mut_ptr() as *mut _),
                             SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).is_ok()
    {
        let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(path.as_mut_ptr() as *mut _), SPIF_SENDCHANGE);
    }
}

/// Sets the desktop background again as the user has it, which repaints over our last frame.
/// Waits for it, so a quit doesn't end the process partway.
pub fn restore() {
    // The error is taken as a code and its text while COM is still set up on that thread. The
    // path is set again only when nothing was set yet: after a failure partway, setting it could
    // undo what was already set.
    let done = crate::tray::on_shell_thread(|| unsafe {
        match CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL) {
            Ok(desktop) => repaint(&desktop),
            Err(e) => Err(Failure::before(false)(e)),
        }
    });
    let why = match done {
        Some(Ok(())) | Some(Err(Failure::Setting)) => return,
        Some(Err(Failure::Before { slideshow: true, code, message })) => {
            log_warn!("couldn't read the desktop background ({message}, {code:?}); left as it is, as setting its \
                       picture by path would stop the slideshow");
            return;
        }
        Some(Err(Failure::Before { code, message, .. })) => format!("{message}, {code:?}"),
        None => "the shell thread stopped".to_string(),
    };
    if spotlight_on() || slideshow_in_settings() {
        log_warn!("couldn't reach the desktop background ({why}); left as it is, as setting its picture by path would \
                   stop the slideshow or Spotlight");
    } else {
        log_warn!("couldn't reach the desktop background ({why}); setting its picture by path");
        unsafe { set_path_again() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|p| p.to_string()).collect()
    }

    #[test]
    fn spotlight_reloads_whatever_else_is_set() {
        assert_eq!(plan(true, true, 1, &s(&["a"])), Repaint::Reload);
        assert_eq!(plan(false, true, 0, &[]), Repaint::Reload);
    }

    #[test]
    fn a_slideshow_moves_on_rather_than_freezing_on_its_current_picture() {
        assert_eq!(plan(true, false, 2, &s(&["a", "b"])), Repaint::Slideshow);
    }

    #[test]
    fn a_slideshow_counts_without_the_enabled_flag() {
        use windows::Win32::UI::Shell::DSS_ENABLED;
        assert!(is_slideshow(DSS_SLIDESHOW.0));
        assert!(is_slideshow(DSS_SLIDESHOW.0 | DSS_ENABLED.0));
        assert!(!is_slideshow(DSS_ENABLED.0));
    }

    #[test]
    fn one_picture_everywhere_is_set_as_one_and_different_ones_per_monitor() {
        assert_eq!(plan(false, false, 2, &s(&["a", "a"])), Repaint::OnePicture("a".into()));
        assert_eq!(plan(false, false, 1, &s(&["a"])), Repaint::OnePicture("a".into()));
        assert_eq!(plan(false, false, 2, &s(&["a", "b"])), Repaint::Pictures);
        // a monitor with none and one with a picture can't be set as one
        assert_eq!(plan(false, false, 2, &s(&["a", ""])), Repaint::Pictures);
    }

    #[test]
    fn a_monitor_that_couldnt_be_read_keeps_the_rest_from_being_set_as_one() {
        assert_eq!(plan(false, false, 3, &s(&["a", "a"])), Repaint::Pictures);
    }

    #[test]
    fn a_plain_color_is_kept() {
        assert_eq!(plan(false, false, 2, &s(&["", ""])), Repaint::Color);
        assert_eq!(plan(false, false, 0, &[]), Repaint::Color);
    }
}
