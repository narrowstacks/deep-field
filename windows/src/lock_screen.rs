//! The lock screen still (`deepfield_desktop::lock_screen` decides when and keeps the picture it
//! replaces), set as Windows' own lock screen picture through WinRT.

pub use deepfield_desktop::lock_screen::*;

/// Windows' lock screen picture, through WinRT's LockScreen.
#[cfg(windows)]
pub struct WinRtLockScreen;

#[cfg(windows)]
impl LockScreenImage for WinRtLockScreen {
    fn init(&self) {
        winrt::init();
    }

    fn current_image(&self) -> Result<Vec<u8>, String> {
        winrt::current_image()
    }

    fn set_image(&self, path: &std::path::Path) -> Result<(), String> {
        winrt::set_image(path)
    }

    fn local_time(&self, t: f64) -> String {
        crate::schedule::local_time_string(t)
    }
}

#[cfg(windows)]
mod winrt {
    use windows::core::HSTRING;
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::DataReader;
    use windows::System::UserProfile::LockScreen;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    /// WinRT on this thread, which the blocking calls below need.
    pub fn init() {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
    }

    /// The lock screen picture's bytes as Windows keeps them.
    pub fn current_image() -> Result<Vec<u8>, String> {
        let read = || -> windows::core::Result<Vec<u8>> {
            let stream = LockScreen::GetImageStream()?;
            let size = stream.Size()? as u32;
            let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
            reader.LoadAsync(size)?.get()?;
            let mut buf = vec![0u8; size as usize];
            reader.ReadBytes(&mut buf)?;
            Ok(buf)
        };
        read().map_err(|e| e.message().to_string())
    }

    pub fn set_image(path: &std::path::Path) -> Result<(), String> {
        let set = || -> windows::core::Result<()> {
            let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.get()?;
            LockScreen::SetImageFileAsync(&file)?.get()
        };
        set().map_err(|e| e.message().to_string())
    }
}

#[cfg(all(test, windows))]
mod system_tests {
    /// Reads (never sets) this machine's lock screen picture through WinRT. Ignored by default
    /// since it depends on the machine: `cargo test --lib -- --ignored lock_screen`.
    #[test]
    #[ignore]
    fn reads_the_lock_screen_picture() {
        super::winrt::init();
        let bytes = super::winrt::current_image().expect("lock screen picture");
        assert!(bytes.len() > 1000, "only {} bytes", bytes.len());
        println!("{} bytes", bytes.len());
    }
}
