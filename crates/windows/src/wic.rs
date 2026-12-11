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
