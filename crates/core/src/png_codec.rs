//! PNG files as 8-bit pixels, for the caches the core reads and writes (the past clouds' maps)
//! and the images the apps download. Gray or RGBA, rows top down, no padding.

/// A PNG as (width, height, pixels): 8-bit gray (`color` false, the luma of a color image) or
/// RGBA. Refuses an image larger than download_limits allows before sizing its pixel buffer.
pub fn decode(bytes: &[u8], color: bool) -> Option<(u32, u32, Vec<u8>)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let header = reader.info();
    if !crate::download_limits::image_size_ok(header.width, header.height) {
        return None;
    }
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let bpp = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return None, // EXPAND turns palettes into RGB(A)
    };
    // rows may carry padding past width * bpp
    let px = |x: usize, y: usize| &buf[y * info.line_size + x * bpp..][..bpp];
    let mut out = Vec::with_capacity(w * h * if color { 4 } else { 1 });
    for y in 0..h {
        for x in 0..w {
            let p = px(x, y);
            let (r, g, b, a) = match bpp {
                1 => (p[0], p[0], p[0], 255),
                2 => (p[0], p[0], p[0], p[1]),
                3 => (p[0], p[1], p[2], 255),
                _ => (p[0], p[1], p[2], p[3]),
            };
            if color {
                out.extend_from_slice(&[r, g, b, a]);
            } else if bpp <= 2 {
                out.push(r);
            } else {
                out.push(luma(r, g, b));
            }
        }
    }
    Some((w as u32, h as u32, out))
}

/// Gray from RGB, with the Rec. 601 weights a gray color space conversion uses.
pub fn luma(r: u8, g: u8, b: u8) -> u8 {
    (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32 + 0.5).min(255.0) as u8
}

/// 8-bit gray pixels as a PNG file's bytes.
pub fn encode_gray(w: u32, h: u32, px: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().ok()?;
    writer.write_image_data(px).ok()?;
    writer.finish().ok()?;
    Some(out)
}
