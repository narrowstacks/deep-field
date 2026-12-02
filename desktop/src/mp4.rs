//! Writing MP4 video, as the `render` command and the phone export need it, apart from the
//! encoder: the platform supplies an `Mp4Writer` (Media Foundation on Windows) through an
//! `OpenMp4` function, and the frames are this module's.

use std::path::Path;

use deepfield_render::mobile_export::{render_loop, upscale, Plan};
use deepfield_render::renderer::Renderer;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Codec {
    H264,
    /// needs an HEVC encoder (on Windows: the GPU's, or the HEVC Video Extensions)
    Hevc,
}

/// One movie being written: RGBA frames in, an MP4 file out.
pub trait Mp4Writer {
    /// One frame from RGBA rows `stride` pixels wide (at least the movie's width); `index` counts
    /// from 0 and sets the frame's time.
    fn write_frame(&mut self, rgba: &[u8], stride: u32, index: u32) -> Result<(), String>;
    /// Ends the movie and closes its file.
    fn finish(self: Box<Self>) -> Result<(), String>;
}

/// Starts a movie at `path`: `width` by `height` pixels (both even), `fps` frames a second,
/// about `bit_rate` bits a second in `codec`. It replaces a file already at `path`, after checking
/// the platform's encoder is there, so a missing one leaves that file alone.
pub type OpenMp4 = fn(path: &Path, width: u32, height: u32, fps: u32, bit_rate: u32, codec: Codec)
                      -> Result<Box<dyn Mp4Writer>, String>;

/// Writes the phone export's loop as an H.264 MP4 at the output size, `repeats` times over (one
/// loop to use as a video wallpaper, more for a preview to share). `progress` gets the fraction
/// done.
pub fn write_movie(open: OpenMp4, r: &Renderer, plan: &Plan, path: &Path, repeats: u32, mut progress: impl FnMut(f64))
                   -> Result<(), String> {
    // 4:2:0 video needs even sizes; an odd last column or row is left out (iPhone 16: 1179)
    let (w, h) = (plan.width & !1, plan.height & !1);
    let fps = plan.loop_.fps;
    let mut movie = open(path, w, h, fps, (w as f64 * h as f64 * fps as f64 * 0.25) as u32, Codec::H264)?;
    let frames = plan.loop_.frames();
    let total = frames * repeats.max(1);
    // repeats reuse the shaded frames (small) instead of rendering them again
    let mut cached: Vec<Vec<u8>> = Vec::new();
    let mut index = 0u32;
    let mut append = |shaded: &[u8], movie: &mut Box<dyn Mp4Writer>| -> Result<(), String> {
        let full = upscale(shaded, plan);
        movie.write_frame(&full, plan.width, index)?;
        index += 1;
        progress(index as f64 / total as f64);
        Ok(())
    };
    render_loop(r, plan, |_, frame| {
        append(&frame, &mut movie)?;
        if repeats > 1 {
            cached.push(frame);
        }
        Ok(())
    })?;
    for _ in 1..repeats.max(1) {
        for frame in &cached {
            append(frame, &mut movie)?;
        }
    }
    movie.finish()
}
