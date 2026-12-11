//! `deepfield render` (`deepfield_desktop::render` renders and encodes it), with the platform's
//! side through the host: the main display's size, the still formats past PNG, and MP4.

use std::path::{Path, PathBuf};

use deepfield_core::cli::Platform;
use deepfield_desktop::host::Host;
use deepfield_desktop::mp4::{Codec, Mp4Writer};

use crate::config::WallpaperConfig;

struct Render(&'static dyn Host);

impl deepfield_desktop::render::Host for Render {
    fn platform(&self) -> Platform {
        self.0.platform()
    }

    fn home(&self) -> PathBuf {
        self.0.home()
    }

    fn display_size(&self) -> (u32, u32) {
        self.0.display_size().unwrap_or((3840, 2160))
    }

    fn live_config(&self) -> Option<WallpaperConfig> {
        self.0.live_config()
    }

    fn open_mp4(&self, path: &Path, width: u32, height: u32, fps: u32, bit_rate: u32, codec: Codec)
                -> Result<Box<dyn Mp4Writer>, String> {
        self.0.open_mp4(path, width, height, fps, bit_rate, codec)
    }

    fn write_image(&self, path: &Path, ext: &str, size: (u32, u32), rgba: &[u8]) -> Result<(), String> {
        self.0.write_image(path, ext, size, rgba)
    }

    fn open(&self, path: &Path) {
        self.0.open(path);
    }
}

pub fn run(argv: &[String]) -> Result<(), String> {
    deepfield_desktop::render::run(argv, &Render(crate::host()))
}
