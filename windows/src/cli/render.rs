//! `deepfield render` (`deepfield_desktop::render` renders and encodes it), with Windows' side:
//! the main display's size, JPEG, TIFF and BMP through WIC, and MP4 through Media Foundation.

use std::path::{Path, PathBuf};

use deepfield_core::cli::Platform;
use deepfield_desktop::mp4::{Codec, Mp4Writer};

use crate::config::WallpaperConfig;

struct Windows;

impl deepfield_desktop::render::Host for Windows {
    fn platform(&self) -> Platform {
        Platform::Windows
    }

    fn home(&self) -> PathBuf {
        super::keys::home()
    }

    /// The main display's size in pixels: its display mode, which DPI scaling doesn't touch.
    fn display_size(&self) -> (u32, u32) {
        use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
        let mut mode = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
        let ok = unsafe { EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut mode).as_bool() };
        if ok && mode.dmPelsWidth > 0 && mode.dmPelsHeight > 0 { (mode.dmPelsWidth, mode.dmPelsHeight) } else { (3840, 2160) }
    }

    fn live_config(&self) -> Option<WallpaperConfig> {
        crate::control::live_config()
    }

    fn open_mp4(&self, path: &Path, width: u32, height: u32, fps: u32, bit_rate: u32, codec: Codec)
                -> Result<Box<dyn Mp4Writer>, String> {
        crate::mobile_export::mp4::open(path, width, height, fps, bit_rate, codec)
    }

    fn write_image(&self, path: &Path, ext: &str, size: (u32, u32), rgba: &[u8]) -> Result<(), String> {
        use windows::Win32::Graphics::Imaging::{GUID_ContainerFormatBmp, GUID_ContainerFormatJpeg, GUID_ContainerFormatTiff};
        let container = match ext {
            "jpg" | "jpeg" => GUID_ContainerFormatJpeg,
            "tif" | "tiff" => GUID_ContainerFormatTiff,
            "bmp" => GUID_ContainerFormatBmp,
            _ => return Err(format!("can't write .{ext} here")),
        };
        wic::write(path, container, size, rgba)
    }

    fn open(&self, path: &Path) {
        crate::tray::open(path.as_os_str());
    }
}

pub fn run(argv: &[String]) -> Result<(), String> {
    deepfield_desktop::render::run(argv, &Windows)
}

mod wic {
    //! JPEG, TIFF and BMP through the Windows Imaging Component, which every Windows has.

    use std::path::Path;

    use windows::core::{GUID, HSTRING};
    use windows::Win32::Foundation::GENERIC_WRITE;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

    pub fn write(path: &Path, container: GUID, size: (u32, u32), rgba: &[u8]) -> Result<(), String> {
        let err = |e: windows::core::Error| format!("can't write {}: {}", path.display(), e.message());
        let (w, h) = size;
        // B, G, R rows, as WIC's 24-bit format holds them
        let stride = w * 3;
        let mut bgr = vec![0u8; (stride * h) as usize];
        for (d, s) in bgr.chunks_exact_mut(3).zip(rgba.chunks_exact(4)) {
            d.copy_from_slice(&[s[2], s[1], s[0]]);
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(err)?;
            let stream = factory.CreateStream().map_err(err)?;
            stream.InitializeFromFilename(&HSTRING::from(path.as_os_str()), GENERIC_WRITE.0).map_err(err)?;
            let encoder = factory.CreateEncoder(&container, std::ptr::null()).map_err(err)?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache).map_err(err)?;
            let mut frame = None;
            let mut props = None;
            encoder.CreateNewFrame(&mut frame, &mut props).map_err(err)?;
            let frame = frame.ok_or("no frame")?;
            frame.Initialize(props.as_ref()).map_err(err)?;
            frame.SetSize(w, h).map_err(err)?;
            let mut format = GUID_WICPixelFormat24bppBGR;
            frame.SetPixelFormat(&mut format).map_err(err)?;
            if format != GUID_WICPixelFormat24bppBGR {
                return Err(format!("can't write {}: the format doesn't take 24-bit color", path.display()));
            }
            frame.WritePixels(h, stride, &bgr).map_err(err)?;
            frame.Commit().map_err(err)?;
            encoder.Commit().map_err(err)?;
        }
        Ok(())
    }
}
