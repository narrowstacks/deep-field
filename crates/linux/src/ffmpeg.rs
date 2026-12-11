//! Video and the still formats other than PNG, through the system's `ffmpeg`: raw RGBA frames go
//! in on its standard input and it encodes them. Linux has no encoder every system carries, as
//! Windows has Media Foundation, and ffmpeg is the one most have (or one package away), with the
//! H.264 and HEVC encoders (libx264, libx265) the distributions build it with.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread::JoinHandle;

use deepfield_desktop::mp4::{Codec, Mp4Writer};

const MISSING: &str = "this needs ffmpeg, which wasn't found: install it with your package manager";

/// ffmpeg's encoder for `codec`.
fn encoder(codec: Codec) -> &'static str {
    match codec {
        Codec::H264 => "libx264",
        Codec::Hevc => "libx265",
    }
}

/// Whether ffmpeg is installed and has `name` among its encoders.
fn has_encoder(name: &str) -> Result<bool, String> {
    let out = Command::new("ffmpeg").args(["-hide_banner", "-encoders"]).stdin(Stdio::null()).output()
        .map_err(|_| MISSING.to_string())?;
    let list = String::from_utf8_lossy(&out.stdout);
    Ok(list.lines().any(|l| l.split_whitespace().nth(1) == Some(name)))
}

/// ffmpeg reading `width` by `height` RGBA frames from its input, at `fps`, and writing them to
/// `path` with `output` (the codec's arguments), replacing what is there.
fn spawn(path: &Path, width: u32, height: u32, fps: u32, output: &[String]) -> Result<Running, String> {
    let mut child = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{width}x{height}"), "-r", &fps.to_string(), "-i", "pipe:0"])
        .args(output)
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| MISSING.to_string())?;
    let input = child.stdin.take();
    // read as it comes, so a chatty encoder never fills the pipe and stops
    let mut errors = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(e) = errors.as_mut() {
            let _ = e.read_to_string(&mut text);
        }
        text
    });
    Ok(Running { child, input, reader: Some(reader) })
}

struct Running {
    child: Child,
    input: Option<ChildStdin>,
    reader: Option<JoinHandle<String>>,
}

impl Running {
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let input = self.input.as_mut().ok_or("ffmpeg's input is closed")?;
        if input.write_all(bytes).is_err() {
            return Err(self.failure().unwrap_or_else(|| "ffmpeg stopped taking frames".into()));
        }
        Ok(())
    }

    /// Closes the input and waits for ffmpeg to finish the file.
    fn finish(mut self) -> Result<(), String> {
        drop(self.input.take());
        let status = self.child.wait().map_err(|e| format!("ffmpeg: {e}"))?;
        if status.success() {
            return Ok(());
        }
        Err(self.failure().unwrap_or_else(|| format!("ffmpeg failed ({status})")))
    }

    /// ffmpeg's own words once it has stopped, its last line, which names the problem.
    fn failure(&mut self) -> Option<String> {
        drop(self.input.take());
        let _ = self.child.wait();
        let text = self.reader.take()?.join().ok()?;
        text.lines().rev().find(|l| !l.trim().is_empty()).map(|l| format!("ffmpeg: {}", l.trim()))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if self.input.is_some() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// A movie ffmpeg encodes.
pub struct Movie {
    run: Running,
    width: u32,
    height: u32,
    row: Vec<u8>,
}

/// Starts a movie, after checking ffmpeg has the encoder, so a missing one leaves a file already
/// at `path` alone.
pub fn open_mp4(path: &Path, width: u32, height: u32, fps: u32, bit_rate: u32, codec: Codec)
                -> Result<Box<dyn Mp4Writer>, String> {
    let name = encoder(codec);
    if !has_encoder(name)? {
        return Err(format!("this ffmpeg has no {name} encoder; install a build that does"));
    }
    // 4:2:0, which every player takes, and the index at the front, so a browser can start it
    // before the whole file has loaded
    let output: Vec<String> = ["-c:v", name, "-b:v", &bit_rate.to_string(), "-pix_fmt", "yuv420p", "-movflags", "+faststart"]
        .iter()
        .map(|s| s.to_string())
        .chain(matches!(codec, Codec::Hevc).then(|| ["-tag:v".to_string(), "hvc1".to_string()]).into_iter().flatten())
        .collect();
    let run = spawn(path, width, height, fps, &output)?;
    Ok(Box::new(Movie { run, width, height, row: Vec::new() }))
}

impl Mp4Writer for Movie {
    /// Frames arrive in order, so `index` isn't needed: ffmpeg times them by the frame rate.
    fn write_frame(&mut self, rgba: &[u8], stride: u32, _index: u32) -> Result<(), String> {
        let (w, h, stride) = (self.width as usize * 4, self.height as usize, stride as usize * 4);
        if stride == w {
            return self.run.write(&rgba[..w * h]);
        }
        self.row.clear();
        for y in 0..h {
            self.row.extend_from_slice(&rgba[y * stride..][..w]);
        }
        let frame = std::mem::take(&mut self.row);
        let written = self.run.write(&frame);
        self.row = frame;
        written
    }

    fn finish(self: Box<Self>) -> Result<(), String> {
        self.run.finish()
    }
}

/// A JPEG, TIFF or BMP still.
pub fn write_image(path: &Path, ext: &str, size: (u32, u32), rgba: &[u8]) -> Result<(), String> {
    let quality: &[&str] = match ext {
        // ffmpeg's best JPEG quality short of its largest files
        "jpg" | "jpeg" => &["-q:v", "2"],
        "tif" | "tiff" | "bmp" => &[],
        _ => return Err(format!("can't write .{ext} here")),
    };
    let mut output: Vec<String> = quality.iter().map(|s| s.to_string()).collect();
    output.extend(["-frames:v", "1", "-update", "1"].map(String::from));
    let mut run = spawn(path, size.0, size.1, 1, &output)?;
    run.write(&rgba[..(size.0 * size.1 * 4) as usize])?;
    run.finish()
}
