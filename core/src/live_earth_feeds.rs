//! Live Earth's live feeds, the parts with no network, files or GPU (each app fetches and
//! caches them itself).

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
