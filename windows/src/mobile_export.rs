//! The phone export (`deepfield_render::mobile_export` plans and renders it), plus its loop as an
//! MP4, written through Windows' Media Foundation.

pub use deepfield_render::mobile_export::*;

use std::path::Path;

use crate::renderer::Renderer;

/// Writes the loop as an H.264 MP4 at the output size, `repeats` times over (one loop to use as
/// a video wallpaper, more for a preview to share). `progress` gets the fraction done.
pub fn write_movie(r: &Renderer, plan: &Plan, path: &Path, repeats: u32, mut progress: impl FnMut(f64))
                   -> Result<(), String> {
    let _ = std::fs::remove_file(path);
    // 4:2:0 video needs even sizes; an odd last column or row is left out (iPhone 16: 1179)
    let (w, h) = (plan.width & !1, plan.height & !1);
    let fps = plan.loop_.fps;
    let mut movie = mp4::Writer::new(path, w, h, fps, (w as f64 * h as f64 * fps as f64 * 0.25) as u32, mp4::Codec::H264)?;
    let frames = plan.loop_.frames();
    let total = frames * repeats.max(1);
    // repeats reuse the shaded frames (small) instead of rendering them again
    let mut cached: Vec<Vec<u8>> = Vec::new();
    let mut index = 0u32;
    let mut append = |shaded: &[u8], movie: &mut mp4::Writer| -> Result<(), String> {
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

/// Off Windows there's no MP4 writer yet: the dev flags that make movies say so.
#[cfg(not(windows))]
pub mod mp4 {
    use std::path::Path;

    #[derive(Clone, Copy, PartialEq)]
    pub enum Codec {
        H264,
        Hevc,
    }

    pub struct Writer;

    impl Writer {
        pub fn new(_path: &Path, _width: u32, _height: u32, _fps: u32, _bit_rate: u32, _codec: Codec) -> Result<Writer, String> {
            Err("writing MP4 needs Windows' Media Foundation".into())
        }

        pub fn write_frame(&mut self, _rgba: &[u8], _stride: u32, _index: u32) -> Result<(), String> {
            unreachable!()
        }

        pub fn finish(self) -> Result<(), String> {
            unreachable!()
        }
    }
}

#[cfg(windows)]
pub mod mp4 {
    //! Media Foundation's sink writer: BGRA frames in, H.264 or HEVC in an MP4 out. The sink
    //! writer puts in the color conversion the encoder needs, and uses the GPU's encoder when it
    //! has one.

    use std::path::Path;

    use windows::core::HSTRING;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    #[derive(Clone, Copy, PartialEq)]
    pub enum Codec {
        H264,
        /// needs an HEVC encoder: the GPU's, or Windows' HEVC Video Extensions
        Hevc,
    }

    pub struct Writer {
        sink: IMFSinkWriter,
        stream: u32,
        width: u32,
        height: u32,
        fps: u32,
    }

    fn err(e: windows::core::Error) -> String {
        e.message().to_string()
    }

    impl Writer {
        pub fn new(path: &Path, width: u32, height: u32, fps: u32, bit_rate: u32, codec: Codec) -> Result<Writer, String> {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(err)?;
                let mut attrs: Option<IMFAttributes> = None;
                MFCreateAttributes(&mut attrs, 2).map_err(err)?;
                let attrs = attrs.ok_or("no attributes")?;
                attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1).map_err(err)?;
                let sink = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, &attrs).map_err(err)?;

                let size = ((width as u64) << 32) | height as u64;
                let rate = ((fps as u64) << 32) | 1;
                let square = (1u64 << 32) | 1;
                let out = MFCreateMediaType().map_err(err)?;
                out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(err)?;
                let subtype = if codec == Codec::Hevc { MFVideoFormat_HEVC } else { MFVideoFormat_H264 };
                out.SetGUID(&MF_MT_SUBTYPE, &subtype).map_err(err)?;
                out.SetUINT32(&MF_MT_AVG_BITRATE, bit_rate).map_err(err)?;
                out.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).map_err(err)?;
                if codec == Codec::H264 {
                    // Main profile: what every phone plays
                    out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32).map_err(err)?;
                }
                out.SetUINT64(&MF_MT_FRAME_SIZE, size).map_err(err)?;
                out.SetUINT64(&MF_MT_FRAME_RATE, rate).map_err(err)?;
                out.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, square).map_err(err)?;
                // tagged as the Mac's movies are: BT.709 primaries, transfer and matrix
                out.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32).map_err(err)?;
                out.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32).map_err(err)?;
                out.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32).map_err(err)?;
                let stream = sink.AddStream(&out).map_err(|e| match codec {
                    Codec::Hevc => format!("no HEVC encoder ({}); install the HEVC Video Extensions or use h264", e.message()),
                    Codec::H264 => err(e),
                })?;

                let input = MFCreateMediaType().map_err(err)?;
                input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(err)?;
                input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(err)?;
                input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).map_err(err)?;
                input.SetUINT64(&MF_MT_FRAME_SIZE, size).map_err(err)?;
                input.SetUINT64(&MF_MT_FRAME_RATE, rate).map_err(err)?;
                input.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, square).map_err(err)?;
                // a positive stride: rows top first (RGB in Media Foundation is otherwise bottom up)
                input.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4).map_err(err)?;
                sink.SetInputMediaType(stream, &input, None).map_err(err)?;
                sink.BeginWriting().map_err(err)?;
                Ok(Writer { sink, stream, width, height, fps })
            }
        }

        /// One frame from RGBA rows `stride` pixels wide (at least the movie's width).
        pub fn write_frame(&mut self, rgba: &[u8], stride: u32, index: u32) -> Result<(), String> {
            let (w, h) = (self.width as usize, self.height as usize);
            let len = (w * h * 4) as u32;
            unsafe {
                let buffer = MFCreateMemoryBuffer(len).map_err(err)?;
                let mut data: *mut u8 = std::ptr::null_mut();
                buffer.Lock(&mut data, None, None).map_err(err)?;
                let out = std::slice::from_raw_parts_mut(data, len as usize);
                for y in 0..h {
                    let src = &rgba[y * stride as usize * 4..][..w * 4];
                    let dst = &mut out[y * w * 4..][..w * 4];
                    // RGB32 is B, G, R, X in memory
                    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                        d[0] = s[2];
                        d[1] = s[1];
                        d[2] = s[0];
                        d[3] = 255;
                    }
                }
                buffer.Unlock().map_err(err)?;
                buffer.SetCurrentLength(len).map_err(err)?;
                let sample = MFCreateSample().map_err(err)?;
                sample.AddBuffer(&buffer).map_err(err)?;
                // in 100 ns units
                let tick = 10_000_000i64 / self.fps as i64;
                sample.SetSampleTime(index as i64 * 10_000_000 / self.fps as i64).map_err(err)?;
                sample.SetSampleDuration(tick).map_err(err)?;
                self.sink.WriteSample(self.stream, &sample).map_err(err)
            }
        }

        pub fn finish(self) -> Result<(), String> {
            unsafe {
                let done = self.sink.Finalize().map_err(err);
                let _ = MFShutdown();
                done
            }
        }
    }
}

#[cfg(all(test, windows))]
mod movie_tests {
    use super::*;
    use crate::config::{SceneKind, WallpaperConfig};
    use windows::core::HSTRING;
    use windows::Win32::Media::MediaFoundation::*;

    /// Decodes every frame of `path` through Media Foundation: the count, the size, and the
    /// frame at `keep` as top-first RGBA rows.
    fn decode(path: &Path, keep: u32) -> (u32, (u32, u32), Vec<u8>) {
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 1).unwrap();
            let attrs = attrs.unwrap();
            attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).unwrap();
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &attrs).unwrap();
            let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
            let t = MFCreateMediaType().unwrap();
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).unwrap();
            reader.SetCurrentMediaType(stream, None, &t).unwrap();
            let current = reader.GetCurrentMediaType(stream).unwrap();
            let size = current.GetUINT64(&MF_MT_FRAME_SIZE).unwrap();
            let (w, h) = ((size >> 32) as u32, size as u32);

            let (mut count, mut kept) = (0u32, Vec::new());
            loop {
                let mut flags = 0u32;
                let mut sample: Option<IMFSample> = None;
                reader.ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample)).unwrap();
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    break;
                }
                let Some(sample) = sample else { continue };
                if count == keep {
                    // The decoder pads its frames to whole 16-pixel blocks, which the media type
                    // doesn't say; the buffer's length over the padded height gives the row pitch.
                    let buf = sample.ConvertToContiguousBuffer().unwrap();
                    let mut data: *mut u8 = std::ptr::null_mut();
                    let mut len = 0u32;
                    buf.Lock(&mut data, None, Some(&mut len)).unwrap();
                    let bytes = std::slice::from_raw_parts(data, len as usize);
                    let padded = h.div_ceil(16) * 16;
                    let rows = if len % padded == 0 && len / padded >= w * 4 { padded } else { h };
                    let pitch = (len / rows) as usize;
                    kept = vec![0u8; (w * h * 4) as usize];
                    for y in 0..h as usize {
                        let src = &bytes[y * pitch..][..w as usize * 4];
                        for (d, s) in kept[y * w as usize * 4..][..w as usize * 4].chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                            d.copy_from_slice(&[s[2], s[1], s[0], 255]);
                        }
                    }
                    buf.Unlock().unwrap();
                }
                count += 1;
            }
            let _ = MFShutdown();
            (count, (w, h), kept)
        }
    }

    /// Writes a small loop and reads it back: every frame there, the right size, and the middle
    /// frame (the still's moment) the right way up and close to the still. Ignored by default
    /// since it needs the GPU and a video encoder: `cargo test --lib -- --ignored movie`.
    #[test]
    #[ignore]
    fn movie_round_trip() {
        let r = Renderer::new().unwrap();
        let mut c = WallpaperConfig::default();
        c.set_scene(SceneKind::RingedPlanet);
        let p = plan(&c, &MobileOptions { width: 360, height: 780, ..Default::default() });
        let path = std::env::temp_dir().join("deepfield-movie-test.mp4");
        write_movie(&r, &p, &path, 1, |_| {}).unwrap();
        let mid = p.loop_.frames() / 2;
        let (count, size, frame) = decode(&path, mid);
        assert_eq!(count, p.loop_.frames());
        assert_eq!(size, (360, 780));
        let still = render_still(&r, &p);
        let diff: f64 = frame.iter().zip(&still).map(|(a, b)| (*a as f64 - *b as f64).abs()).sum::<f64>()
            / frame.len() as f64;
        if let Ok(dir) = std::env::var("DEEPFIELD_MOVIE_DUMP") {
            crate::capture::write_png(&format!("{dir}/decoded.png"), 360, 780, &frame).unwrap();
            crate::capture::write_png(&format!("{dir}/still.png"), 360, 780, &still).unwrap();
        }
        // compression blurs the dither a little; upside down or wrong channels would be far off
        assert!(diff < 12.0, "mean difference {diff}");
        let flipped: f64 = (0..780usize)
            .flat_map(|y| (0..360usize).map(move |x| (x, y)))
            .map(|(x, y)| (frame[(y * 360 + x) * 4] as f64 - still[((779 - y) * 360 + x) * 4] as f64).abs())
            .sum::<f64>()
            / (360.0 * 780.0);
        assert!(flipped > diff, "the movie matches the still upside down better ({flipped} vs {diff})");
        let _ = std::fs::remove_file(path);
    }
}
