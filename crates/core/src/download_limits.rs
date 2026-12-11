//! How much a download may send and how big a decoded map may be, so a wrong or hostile answer
//! from a feed host can't make either app allocate until it dies. Each body limit is a few times
//! the real size, so a normal answer never nears it.

/// Live Earth's cloud map, a 2048x1024 JPEG (about 0.5 MB).
pub const CLOUDS_MAX_BYTES: usize = 8 << 20;
/// NOAA's OVATION aurora grid as JSON, 65k points of `[lon, lat, value]` (about 1 MB).
pub const AURORA_MAX_BYTES: usize = 8 << 20;
/// GridSat's OPeNDAP reply: 1000 x 2572 values of 4 bytes, so 10.3 MB, plus a small text header.
pub const GRIDSAT_MAX_BYTES: usize = 32 << 20;
/// One GIBS snapshot, a 2048x1024 palette PNG (a few MB at most; 8 MB raw as RGBA).
pub const GIBS_FRAME_MAX_BYTES: usize = 16 << 20;
/// GIBS's colormap XML, a few hundred entries (under 100 KB).
pub const COLORMAP_MAX_BYTES: usize = 2 << 20;

/// The widest or tallest a decoded map may be. The biggest bundled map is 8192 x 4096.
pub const MAX_IMAGE_SIDE: u32 = 8192;
/// The most pixels a decoded map may have (8192 x 4096), so 32 MB as gray and 128 MB as RGBA.
pub const MAX_IMAGE_PIXELS: u64 = 8192 * 4096;

/// Whether a decoder may allocate for an image of this size; checked from the header, before any
/// pixels are decoded.
pub fn image_size_ok(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && width <= MAX_IMAGE_SIDE && height <= MAX_IMAGE_SIDE
        && width as u64 * height as u64 <= MAX_IMAGE_PIXELS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_sizes() {
        assert!(image_size_ok(8192, 4096));
        assert!(image_size_ok(2880, 1440));
        assert!(!image_size_ok(0, 10));
        assert!(!image_size_ok(8193, 1));
        assert!(!image_size_ok(8192, 8192));
        assert!(!image_size_ok(u32::MAX, u32::MAX));
    }

    #[test]
    fn real_bodies_fit_with_margin() {
        const _: () = assert!(GRIDSAT_MAX_BYTES > 3 * 1000 * 2572 * 4);
        const _: () = assert!(CLOUDS_MAX_BYTES > 8 * 500_000 && AURORA_MAX_BYTES > 8 * 1_000_000);
    }
}
