//! This PC's location for Live Earth: the provider is `deepfield_desktop::location`'s, and this
//! module asks Windows' location service for the fix, through WinRT's `Geolocator`.

pub use deepfield_desktop::location::*;


/// One fix from Windows' location service, as (latitude, longitude) in degrees. Blocks for up to
/// half a minute; run it off the main thread.
pub fn locate() -> Result<(f64, f64), String> {
    use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator, PositionAccuracy};
    use windows::Foundation::TimeSpan;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    let failed = |e: windows::core::Error| {
        // E_ACCESSDENIED: location services, or desktop apps' access to them, is off
        let message = e.message();
        let message = message.trim().trim_end_matches('.');
        match e.code().0 as u32 {
            0x8007_0005 => deepfield_core::text::text("host-windows-location-off").to_string(),
            // WinINet's errors: Windows locates a PC by asking a Microsoft service about the
            // networks around it, so no connection (or a DNS blocker) means no fix
            code @ 0x8007_2EE0..=0x8007_2F8F => deepfield_core::tr!("host-windows-location-unreachable", code = &format!("{code:#010x}")),
            _ if message.is_empty() => deepfield_core::tr!("host-windows-location-failed", why = &format!("error {:#010x}", e.code().0 as u32)),
            _ => deepfield_core::tr!("host-windows-location-failed", why = message),
        }
    };
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    // Asks the first time on Windows 11 24H2 and later, which prompt desktop apps too; earlier
    // versions answer from the privacy settings.
    let access = Geolocator::RequestAccessAsync().and_then(|op| op.join()).map_err(failed)?;
    if access == GeolocationAccessStatus::Denied {
        return Err(deepfield_core::text::text("host-windows-location-off").to_string());
    }
    let g = Geolocator::new().map_err(failed)?;
    // Wi-Fi and IP positioning is enough; no need to wake a GPS
    let _ = g.SetDesiredAccuracy(PositionAccuracy::Default);
    // a fix up to ten minutes old will do; give up after 30 seconds (TimeSpan is in 100 ns)
    let pos = g
        .GetGeopositionAsyncWithAgeAndTimeout(TimeSpan { duration: 600 * 10_000_000 }, TimeSpan { duration: 30 * 10_000_000 })
        .and_then(|op| op.join())
        .and_then(|p| p.Coordinate())
        .and_then(|c| c.Point())
        .and_then(|p| p.Position())
        .map_err(failed)?;
    Ok((pos.Latitude, pos.Longitude))
}

#[cfg(test)]
mod tests {
    /// Asks Windows for this PC's location (it may prompt):
    /// `cargo test --lib -- --ignored --nocapture this_pc_location`
    #[test]
    #[ignore]
    fn this_pc_location() {
        println!("{:?}", super::locate());
    }
}
