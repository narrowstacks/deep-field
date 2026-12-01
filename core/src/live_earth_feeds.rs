//! Live Earth's live feeds, the parts with no network, files or GPU (each app fetches and
//! caches them itself).

/// Live Earth's two live layers: the latest global cloud map and NOAA's aurora forecast.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Feed {
    Clouds = 0,
    Aurora = 1,
}

pub const FEEDS: [Feed; 2] = [Feed::Clouds, Feed::Aurora];

impl Feed {
    pub fn from_index(i: i32) -> Option<Feed> {
        FEEDS.get(usize::try_from(i).ok()?).copied()
    }
    pub fn url(self) -> &'static str {
        match self {
            Feed::Clouds => "https://clouds.matteason.co.uk/images/2048x1024/clouds.jpg",
            Feed::Aurora => "https://services.swpc.noaa.gov/json/ovation_aurora_latest.json",
        }
    }
    /// The image kept on disk (the aurora's JSON is turned into an image first).
    pub fn file_name(self) -> &'static str {
        if self == Feed::Clouds { "clouds.jpg" } else { "aurora.png" }
    }
    /// The copy bundled in Resources/Earth that stands in before the first fetch succeeds.
    pub fn fallback_name(self) -> &'static str {
        if self == Feed::Clouds { "clouds-fallback.jpg" } else { "aurora-fallback.png" }
    }
    /// The most bytes the feed's answer may have (see `download_limits`).
    pub fn max_bytes(self) -> usize {
        if self == Feed::Clouds { crate::download_limits::CLOUDS_MAX_BYTES } else { crate::download_limits::AURORA_MAX_BYTES }
    }
    /// How often the source changes, so how often it's worth asking, in seconds.
    pub fn refresh_seconds(self) -> u64 {
        if self == Feed::Clouds { 3 * 3600 } else { 20 * 60 }
    }
    pub fn name(self) -> &'static str {
        if self == Feed::Clouds { "clouds" } else { "aurora" }
    }
}

/// NOAA's OVATION JSON as a 360x181 grid: column i is longitude i degrees east, row j latitude
/// 90 - j, value the percent chance of aurora overhead scaled to 0...255 (as in
/// make_earth_maps.py's aurora_fallback).
pub fn aurora_grid(data: &[u8]) -> Option<Vec<u8>> {
    let json: serde_json::Value = serde_json::from_slice(data).ok()?;
    let coords = json.get("coordinates")?.as_array()?;
    if coords.len() <= 1000 {
        return None;
    }
    let mut grid = vec![0u8; 360 * 181];
    for c in coords {
        let Some(c) = c.as_array() else { continue };
        if c.len() < 3 {
            continue;
        }
        let (Some(lon), Some(lat), Some(v)) = (c[0].as_f64(), c[1].as_f64(), c[2].as_f64()) else { continue };
        // Swift's rounded() rounds half away from zero, like Rust's round()
        let lon = ((lon.round() as i64) % 360 + 360) % 360;
        let lat = lat.round() as i64;
        if !(-90..=90).contains(&lat) {
            continue;
        }
        grid[((90 - lat) * 360 + lon) as usize] = (v * 2.55 + 0.5).max(0.0).min(255.0) as u8;
    }
    Some(grid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_sources_and_files() {
        assert_eq!(Feed::from_index(0), Some(Feed::Clouds));
        assert_eq!(Feed::from_index(1), Some(Feed::Aurora));
        assert_eq!(Feed::from_index(2), None);
        assert_eq!(Feed::from_index(-1), None);
        assert_eq!(Feed::Clouds.url(), "https://clouds.matteason.co.uk/images/2048x1024/clouds.jpg");
        assert_eq!(Feed::Aurora.url(), "https://services.swpc.noaa.gov/json/ovation_aurora_latest.json");
        assert_eq!((Feed::Clouds.file_name(), Feed::Clouds.fallback_name()), ("clouds.jpg", "clouds-fallback.jpg"));
        assert_eq!((Feed::Aurora.file_name(), Feed::Aurora.fallback_name()), ("aurora.png", "aurora-fallback.png"));
        assert_eq!(Feed::Clouds.refresh_seconds(), 3 * 3600);
        assert_eq!(Feed::Aurora.refresh_seconds(), 20 * 60);
    }

    #[test]
    fn ovation_json_to_grid() {
        let mut coords = Vec::new();
        for lon in 0..360 {
            for lat in -90..=90 {
                let v = if lon == 10 && lat == 65 { 50.0 } else { 0.0 };
                coords.push(serde_json::json!([lon, lat, v]));
            }
        }
        let json = serde_json::json!({ "coordinates": coords }).to_string();
        let g = aurora_grid(json.as_bytes()).unwrap();
        // 50 * 2.55 + 0.5 is a hair under 128 in floating point, and truncates (as in Swift)
        assert_eq!(g[(90 - 65) * 360 + 10], 127);
        assert_eq!(g.iter().filter(|&&v| v > 0).count(), 1);
    }
}
