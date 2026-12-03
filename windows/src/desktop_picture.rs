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
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper, DSD_FORWARD, DSS_ENABLED, DSS_SLIDESHOW};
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

/// `pictures`: the picture each monitor reports, empty for none; monitors that couldn't be read
/// are left out.
fn plan(slideshow: bool, spotlight: bool, pictures: &[String]) -> Repaint {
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
    } else if set.len() == pictures.len() && set.iter().all(|p| *p == set[0]) {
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

/// A string the shell allocated, as a Rust string, freed.
unsafe fn take(p: PWSTR) -> String {
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

/// Sets the background again as the user has it. Needs COM on the calling thread.
unsafe fn repaint(desktop: &IDesktopWallpaper) -> windows::core::Result<()> {
    let status = desktop.GetStatus()?;
    let slideshow = status.0 & DSS_ENABLED.0 != 0 && status.0 & DSS_SLIDESHOW.0 != 0;
    let mut monitors = Vec::new();
    let mut pictures = Vec::new();
    for i in 0..desktop.GetMonitorDevicePathCount()? {
        // a monitor that can't be read is skipped rather than costing the others their repaint
        let Ok(monitor) = desktop.GetMonitorDevicePathAt(i).map(|p| take(p)) else { continue };
        let Ok(picture) = desktop.GetWallpaper(&HSTRING::from(&monitor)).map(|p| take(p)) else { continue };
        monitors.push(monitor);
        pictures.push(picture);
    }
    match plan(slideshow, spotlight_on(), &pictures) {
        Repaint::Slideshow => desktop.AdvanceSlideshow(PCWSTR::null(), DSD_FORWARD),
        Repaint::Reload => SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, None, SPIF_UPDATEINIFILE),
        Repaint::OnePicture(picture) => desktop.SetWallpaper(PCWSTR::null(), &HSTRING::from(picture)),
        Repaint::Pictures => {
            for (monitor, picture) in monitors.iter().zip(&pictures).filter(|(_, p)| !p.is_empty()) {
                desktop.SetWallpaper(&HSTRING::from(monitor), &HSTRING::from(picture))?;
            }
            Ok(())
        }
        Repaint::Color => desktop.SetBackgroundColor(desktop.GetBackgroundColor()?),
    }
}

/// The old way, for when `IDesktopWallpaper` can't be had: the picture's path set again.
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
    // the error as a code and its text, taken while COM is still set up on that thread
    let done = crate::tray::on_shell_thread(|| unsafe {
        let r = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL).and_then(|d: IDesktopWallpaper| repaint(&d));
        r.map_err(|e| (e.code(), e.message()))
    });
    match done {
        Some(Ok(())) => {}
        failed => {
            if let Some(Err((code, message))) = failed {
                log_warn!("couldn't set the desktop background again ({message}, {code:?}); setting its picture by path");
            }
            unsafe { set_path_again() }
        }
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
        assert_eq!(plan(true, true, &s(&["a"])), Repaint::Reload);
        assert_eq!(plan(false, true, &[]), Repaint::Reload);
    }

    #[test]
    fn a_slideshow_moves_on_rather_than_freezing_on_its_current_picture() {
        assert_eq!(plan(true, false, &s(&["a", "b"])), Repaint::Slideshow);
    }

    #[test]
    fn one_picture_everywhere_is_set_as_one_and_different_ones_per_monitor() {
        assert_eq!(plan(false, false, &s(&["a", "a"])), Repaint::OnePicture("a".into()));
        assert_eq!(plan(false, false, &s(&["a"])), Repaint::OnePicture("a".into()));
        assert_eq!(plan(false, false, &s(&["a", "b"])), Repaint::Pictures);
        // a monitor with none and one with a picture can't be set as one
        assert_eq!(plan(false, false, &s(&["a", ""])), Repaint::Pictures);
    }

    #[test]
    fn a_plain_color_is_kept() {
        assert_eq!(plan(false, false, &s(&["", ""])), Repaint::Color);
        assert_eq!(plan(false, false, &[]), Repaint::Color);
    }
}
