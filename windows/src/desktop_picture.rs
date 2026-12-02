//! Putting the desktop's own background back once the wallpaper's windows are gone. Explorer
//! keeps the last frame we drew behind the icons until the background is set again, so it has to
//! be set again without changing what the user picked.
//!
//! Setting the picture's path again (`SPI_SETDESKWALLPAPER` with the path from
//! `SPI_GETDESKWALLPAPER`) does that for a single picture, but it puts that picture on every
//! monitor, and with a slideshow or Windows Spotlight the path is the current image, so the
//! background may become that one picture. `IDesktopWallpaper` sets each monitor's own picture,
//! moves a slideshow on to its next picture (repainting it while it keeps running), and repaints
//! a plain color by setting the same color. Spotlight has no `IDesktopWallpaper` call that keeps
//! it running, so it gets `SPI_SETDESKWALLPAPER` with no path: undocumented, but it makes Explorer
//! load the background from the user's settings again, and Lively Wallpaper has refreshed the
//! desktop that way for years (`RefreshDesktop` in its WinDesktopCore.cs).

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
    /// Each monitor's own picture, set again.
    Pictures,
    /// The same plain color, set again.
    Color,
}

fn plan(slideshow: bool, spotlight: bool, any_picture: bool) -> Repaint {
    if spotlight {
        Repaint::Reload
    } else if slideshow {
        Repaint::Slideshow
    } else if any_picture {
        Repaint::Pictures
    } else {
        Repaint::Color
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
    let mut pictures = Vec::new();
    for i in 0..desktop.GetMonitorDevicePathCount()? {
        let monitor = take(desktop.GetMonitorDevicePathAt(i)?);
        let picture = take(desktop.GetWallpaper(&HSTRING::from(&monitor))?);
        pictures.push((monitor, picture));
    }
    let any_picture = pictures.iter().any(|(_, p)| !p.is_empty());
    match plan(slideshow, spotlight_on(), any_picture) {
        Repaint::Slideshow => desktop.AdvanceSlideshow(PCWSTR::null(), DSD_FORWARD),
        Repaint::Reload => {
            SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, None, SPIF_UPDATEINIFILE)
        }
        Repaint::Pictures => {
            for (monitor, picture) in pictures.iter().filter(|(_, p)| !p.is_empty()) {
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
pub fn restore() {
    let done = crate::tray::on_shell_thread(|| unsafe {
        let desktop: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
        repaint(&desktop)
    });
    match done {
        Some(Ok(())) => {}
        failed => {
            if let Some(Err(e)) = failed {
                log_warn!("couldn't set the desktop background again ({e}); setting its picture by path");
            }
            unsafe { set_path_again() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotlight_reloads_whatever_else_is_set() {
        assert_eq!(plan(true, true, true), Repaint::Reload);
        assert_eq!(plan(false, true, false), Repaint::Reload);
    }

    #[test]
    fn a_slideshow_moves_on_rather_than_freezing_on_its_current_picture() {
        assert_eq!(plan(true, false, true), Repaint::Slideshow);
    }

    #[test]
    fn pictures_are_set_again_and_a_plain_color_is_kept() {
        assert_eq!(plan(false, false, true), Repaint::Pictures);
        assert_eq!(plan(false, false, false), Repaint::Color);
    }
}
