//! Live Earth's star map: the bundled star catalog (Resources/Earth/stars.bin) as the RGBA
//! texture its sky shader reads. Each app reads the file and uploads the pixels itself.

/// The map's width in texels; it covers the whole sky in an equirectangular grid half as tall.
pub const STAR_MAP_WIDTH: usize = 4096;

/// The catalog (little-endian float32 records: right ascension, declination, V magnitude, B-V)
/// as RGBA pixels, row 0 at declination +90 and column 0 at right ascension 0, increasing east:
/// each star in the texel holding its position (the brighter one where two share a texel), rgb
/// its color from the B-V index, a its magnitude as (7 - V) / 9. The shader spreads each star
/// over the pixels round it, so stars glide smoothly as the sky turns.
pub fn star_pixels(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 16 {
        return None;
    }
    let (w, h) = (STAR_MAP_WIDTH, STAR_MAP_WIDTH / 2);
    let mut pixels = vec![0u8; w * h * 4];
    let f = |k: usize| f32::from_le_bytes(data[4 * k..4 * k + 4].try_into().unwrap()) as f64;
    for i in 0..data.len() / 16 {
        let (ra, dec, v, bv) = (f(4 * i), f(4 * i + 1), f(4 * i + 2), f(4 * i + 3));
        let x = ((ra / (2.0 * std::f64::consts::PI) * w as f64) as i64).min(w as i64 - 1).max(0) as usize;
        let y = (((0.5 - dec / std::f64::consts::PI) * h as f64) as i64).max(0).min(h as i64 - 1) as usize;
        let a = (((7.0 - v) / 9.0).max(0.0).min(1.0) * 255.0) as u8;
        let o = (y * w + x) * 4;
        if a <= pixels[o + 3] {
            continue;
        }
        let c = star_color(bv);
        pixels[o] = (c[0] * 255.0) as u8;
        pixels[o + 1] = (c[1] * 255.0) as u8;
        pixels[o + 2] = (c[2] * 255.0) as u8;
        pixels[o + 3] = a;
    }
    Some(pixels)
}

/// A star's color from its B-V index: the temperature by Ballesteros' formula, then a
/// blackbody's color, normalized so the brightest channel is 1 and pushed a little toward
/// saturation so the colors read at a pixel's size.
pub fn star_color(bv: f64) -> [f64; 3] {
    let b = bv.max(-0.4).min(2.0);
    let t = 4600.0 * (1.0 / (0.92 * b + 1.7) + 1.0 / (0.92 * b + 0.62));
    // Planck's law at 610, 550 and 465 nm, relative
    let planck = |nm: f64| 1.0 / ((nm * 1e-9).powi(5) * ((1.4388e-2 / (nm * 1e-9 * t)).exp() - 1.0));
    let mut c = [planck(610.0), planck(550.0), planck(465.0)];
    let mx = c[0].max(c[1]).max(c[2]);
    c = c.map(|v| v / mx);
    let mean = (c[0] + c[1] + c[2]) / 3.0;
    c = c.map(|v| (mean + (v - mean) * 1.6).max(0.05).min(1.0));
    let mx = c[0].max(c[1]).max(c[2]);
    c.map(|v| v / mx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hot_stars_are_blue() {
        let c = star_color(-0.3);
        assert!(c[2] >= c[0]);
        let c = star_color(1.6);
        assert!(c[0] >= c[2]);
    }

    #[test]
    fn brighter_star_wins_a_shared_texel() {
        let rec = |v: f32| [0.0f32, 0.0, v, 0.6].iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
        let mut data = rec(5.0);
        data.extend(rec(1.0));
        data.extend(rec(3.0));
        let p = star_pixels(&data).unwrap();
        // declination 0 is the middle row, h / 2 = w / 4
        let o = (STAR_MAP_WIDTH / 4 * STAR_MAP_WIDTH) * 4;
        assert_eq!(p[o + 3], ((7.0 - 1.0) / 9.0 * 255.0) as u8);
        assert_eq!(p.chunks(4).filter(|p| p[3] > 0).count(), 1);
    }
}
