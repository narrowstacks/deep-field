//! The phone export (`deepfield_render::mobile_export` plans and renders it, and
//! `deepfield_desktop::mp4` makes its loop a movie, through the host's MP4 writer).

pub use deepfield_render::mobile_export::*;

use std::path::Path;

use deepfield_desktop::mp4::{Codec, Mp4Writer};

use crate::renderer::Renderer;

/// Writes the loop as an H.264 MP4 at the output size, `repeats` times over (one loop to use as
/// a video wallpaper, more for a preview to share). `progress` gets the fraction done.
pub fn write_movie(r: &Renderer, plan: &Plan, path: &Path, repeats: u32, progress: impl FnMut(f64)) -> Result<(), String> {
    deepfield_desktop::mp4::write_movie(open_mp4, r, plan, path, repeats, progress)
}

fn open_mp4(path: &Path, width: u32, height: u32, fps: u32, bit_rate: u32, codec: Codec) -> Result<Box<dyn Mp4Writer>, String> {
    crate::host().open_mp4(path, width, height, fps, bit_rate, codec)
}
