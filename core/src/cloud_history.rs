//! Real clouds for past moments, so a frozen date shows that day's weather and a time-lapse
//! shows the clouds moving. Two free sources:
//!
//! - NASA GIBS geostationary infrared (GOES-West, GOES-East, Himawari), every 10 minutes, kept
//!   for about the last 2.5 months. Used when the visible part of Earth is North America and the
//!   Pacific, which those three satellites cover.
//! - NOAA GridSat-B1, the global geostationary infrared record, every 3 hours since 1980 (up to a
//!   month or two ago), through NCEI's OPeNDAP server.
//!
//! Each frame becomes a cloud cover map (0 clear to 1 thick cloud). Between two frames the
//! clouds don't fade from one to the next: the motion between them is worked out once (block
//! matching) and the shader carries each frame's clouds along it toward the other, so they drift
//! the way they really moved.
//!
//! This is the part with no network, files or GPU: which source a moment uses, where its data
//! is, and turning the downloaded bytes into maps and flows. Each app downloads, caches and
//! uploads them itself (render-wgpu/src/historical_clouds.rs, and the Mac's
//! Rendering/HistoricalClouds.swift through ffi/).

use std::collections::HashMap;

use glam::DVec3;

use crate::astronomy;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Gibs,
    Gridsat,
}

impl Source {
    pub fn step(self) -> f64 {
        if self == Source::Gibs { 600.0 } else { 10800.0 }
    }
    pub fn raw(self) -> &'static str {
        if self == Source::Gibs { "gibs" } else { "gridsat" }
    }
}

/// Where a cached frame's map (`map` true, a gray PNG) or flow (the motion to the next frame)
/// lives, relative to the history folder: one folder per source, files named by the frame's
/// Unix second.
pub fn file_name(source: Source, t: f64, map: bool) -> String {
    format!("{}/{}{}", source.raw(), t as i64, if map { ".png" } else { ".flow" })
}

pub const MAP_WIDTH: usize = 2048;
pub const MAP_HEIGHT: usize = 1024;
pub const FLOW_WIDTH: usize = 512;
pub const FLOW_HEIGHT: usize = 256;

// MARK: choosing a source

/// The source for a moment (Unix seconds) seen from above `home` at `distance` Earth radii, or
/// None when the moment is too recent for either (then the live map stands in).
pub fn source(date: f64, home: DVec3, distance: f64, now: f64) -> Option<Source> {
    let age = now - date;
    if age <= 2.0 * 3600.0 {
        return None;
    }
    if age < 70.0 * 86400.0 && covered_by_pacific_satellites(home, distance) {
        return Some(Source::Gibs);
    }
    if age > 20.0 * 86400.0 { Some(Source::Gridsat) } else { None }
}

/// Subsatellite longitudes, degrees: GOES-West, GOES-East, Himawari.
pub const SATELLITES: [(&str, f64); 3] = [
    ("GOES-West_ABI_Band13_Clean_Infrared", -137.0), ("GOES-East_ABI_Band13_Clean_Infrared", -75.2),
    ("Himawari_AHI_Band13_Clean_Infrared", 140.7),
];

/// Whether what we can see below 65 degrees of latitude (where geostationary satellites see
/// well) is within 72 degrees of one of the three satellites: North America and the Pacific.
/// A few points at the far edge may fall outside (from high over California the view reaches
/// round to Iceland); their clouds fade out there.
pub fn covered_by_pacific_satellites(home: DVec3, distance: f64) -> bool {
    let cap = (1.0 / distance.max(1.01)).acos() * 0.92;
    let z = DVec3::Z;
    let mut e1 = z.cross(home);
    if e1.length() < 1e-6 {
        e1 = DVec3::X;
    }
    e1 = crate::math::normalize(e1);
    let e2 = home.cross(e1);
    let mut points = vec![home];
    for k in 0..24 {
        let a = k as f64 / 24.0 * 2.0 * std::f64::consts::PI;
        for r in [cap * 0.5, cap] {
            points.push(r.cos() * home + r.sin() * (a.cos() * e1 + a.sin() * e2));
        }
    }
    let limit = 72.0 * std::f64::consts::PI / 180.0;
    let outside = points
        .iter()
        .filter(|p| {
            if p.z.abs() > (65.0 * std::f64::consts::PI / 180.0).sin() {
                return false;
            }
            !SATELLITES.iter().any(|(_, lon)| {
                let s = astronomy::point(0.0, *lon);
                p.dot(s).max(-1.0).min(1.0).acos() < limit
            })
        })
        .count();
    outside as f64 <= 0.15 * points.len() as f64
}

// MARK: the frames

/// A frame's cover map as stored: lightly blurred (the source is sampled every few points, which
/// leaves a speckle) and quantized to a gray byte per point, MAP_WIDTH by MAP_HEIGHT.
pub fn finish_map(cover: Vec<f32>) -> Vec<u8> {
    let mut cover = cover;
    for _ in 0..2 {
        cover = blur(&cover, MAP_WIDTH, MAP_HEIGHT, 1);
    }
    cover.iter().map(|&v| (v.max(0.0).min(1.0) * 255.0 + 0.5) as u8).collect()
}

// MARK: brightness temperature to cloud

/// How cloudy a pixel is from its infrared brightness temperature (K). Clouds read colder than
/// the ground under them, and higher, thicker cloud colder still. What "warm ground" means
/// changes with latitude and season (Canada in December is colder than a tropical cloud top),
/// so the threshold follows a rough surface temperature for the place and time of year.
pub fn cover(bt: f32, latitude: f64, day_of_year: f64) -> f32 {
    if !(bt.is_finite() && bt > 150.0) {
        return 0.0;
    }
    let s = (latitude * std::f64::consts::PI / 180.0).sin().abs();
    // +1 in the hemisphere's midwinter, -1 in its midsummer
    let winter = (2.0 * std::f64::consts::PI * (day_of_year - 355.0) / 365.25).cos() * if latitude >= 0.0 { 1.0 } else { -1.0 };
    let surface = 300.0 - 45.0 * s * s - 16.0 * winter * s;
    // a few degrees under the ground starts low cloud; 40 under is thick, high cloud
    let clear = (surface - 6.0) as f32;
    let thick = (surface - 40.0) as f32;
    let x = ((clear - bt) / (clear - thick)).max(0.0).min(1.0);
    // low cloud reads warm but is just as white from above, so thin cover rises quickly
    (x * x * (3.0 - 2.0 * x)).powf(0.7)
}

// MARK: NOAA GridSat-B1

// OPeNDAP's binary form, every other point (0.14 degrees): the packed values as they're stored.
// (The subset service turns this variable into all missing values.)
const GRIDSAT_STRIDE: usize = 2;
const GRIDSAT_ROWS: usize = 2000;
const GRIDSAT_COLS: usize = 5143;

/// Where GridSat's frame at `t` (Unix seconds, on its 3-hour grid) is.
pub fn gridsat_url(t: f64) -> String {
    let (y, m, day, h, ..) = astronomy::civil(t);
    let name = format!("GRIDSAT-B1.{y:04}.{m:02}.{day:02}.{h:02}.v02r01.nc");
    let constraint = format!("irwin_cdr.irwin_cdr%5B0%5D%5B0:{GRIDSAT_STRIDE}:{}%5D%5B0:{GRIDSAT_STRIDE}:{}%5D",
                             GRIDSAT_ROWS - 1, GRIDSAT_COLS - 1);
    format!("https://www.ncei.noaa.gov/thredds/dodsC/cdr/gridsat/{y}/{name}.dods?{constraint}")
}

/// GridSat's frame at `t`, downloaded from `gridsat_url`, as a cover map (before `finish_map`).
pub fn gridsat_cover(data: &[u8], t: f64) -> Option<Vec<f32>> {
    let stride = GRIDSAT_STRIDE;
    let nlat = (GRIDSAT_ROWS - 1) / stride + 1;
    let nlon = (GRIDSAT_COLS - 1) / stride + 1;
    let bt = dods_int16(data, nlat * nlon, 0.01, 200.0, -31999)?;
    let lat: Vec<f32> = (0..nlat).map(|k| (-70.0 + 0.07 * (k * stride) as f64) as f32).collect();
    let lon: Vec<f32> = (0..nlon).map(|k| (-180.0 + 0.07 * (k * stride) as f64) as f32).collect();
    let doy = astronomy::day_of_year(t);
    let (w, hh) = (MAP_WIDTH, MAP_HEIGHT);
    let lat0 = lat[0] as f64;
    let dlat = (lat[1] - lat[0]) as f64;
    let lon0 = lon[0] as f64;
    let dlon = (lon[1] - lon[0]) as f64;
    let mut out = vec![0f32; w * hh];
    for j in 0..hh {
        let la = 90.0 - (j as f64 + 0.5) / hh as f64 * 180.0;
        let row = ((la - lat0) / dlat).round() as i64;
        // the record stops near 70 degrees; fade out toward its edge instead of cutting off
        let edge = ((70.0 - la.abs()) / 4.0).max(0.0).min(1.0) as f32;
        if row < 0 || row >= lat.len() as i64 || edge <= 0.0 {
            continue;
        }
        for i in 0..w {
            let lo = -180.0 + (i as f64 + 0.5) / w as f64 * 360.0;
            let mut col = ((lo - lon0) / dlon).round() as i64 % lon.len() as i64;
            if col < 0 {
                col += lon.len() as i64;
            }
            out[j * w + i] = cover(bt[row as usize * lon.len() + col as usize], la, doy) * edge;
        }
    }
    Some(out)
}

/// The values of a DAP2 binary (.dods) response holding one 16-bit array: after the text
/// header and "Data:", the element count twice, then each value as a 32-bit big-endian integer.
pub fn dods_int16(data: &[u8], count: usize, scale: f32, offset: f32, fill: i32) -> Option<Vec<f32>> {
    let marker = b"\nData:\n";
    let at = data.windows(marker.len()).position(|w| w == marker)?;
    let start = at + marker.len() + 8;
    if data.len() < start + count * 4 {
        return None;
    }
    Some((0..count)
        .map(|k| {
            let o = start + 4 * k;
            let v = i32::from_be_bytes(data[o..o + 4].try_into().unwrap());
            if v != fill { v as f32 * scale + offset } else { f32::NAN }
        })
        .collect())
}

// MARK: NASA GIBS geostationary

/// The UTC time as ISO 8601 (ISO8601DateFormatter's default form).
fn iso8601(t: f64) -> String {
    let (y, m, d, h, mi, s) = astronomy::civil(t);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// Where each satellite's frame at `t` is, with its subsatellite longitude.
pub fn gibs_urls(t: f64) -> Vec<(String, f64)> {
    let stamp = iso8601(t);
    let (w, h) = (MAP_WIDTH, MAP_HEIGHT);
    SATELLITES
        .iter()
        .map(|(layer, lon)| {
            (format!("https://wvs.earthdata.nasa.gov/api/v1/snapshot?REQUEST=GetSnapshot&TIME={stamp}&BBOX=-90,-180,90,180&CRS=EPSG:4326&LAYERS={layer}&FORMAT=image/png&WIDTH={w}&HEIGHT={h}"), *lon)
        })
        .collect()
}

/// GIBS paints its infrared frames with a color scale; its colormap (`parse_colormap`) gives the
/// temperature behind each color, so the frames turn back into temperatures exactly.
pub const GIBS_COLORMAP_URL: &str = "https://gibs.earthdata.nasa.gov/colormaps/v1.3/Clean_Longwave_Infrared_Window_Band.xml";

/// The satellites' frames at `t` (each as RGBA, MAP_WIDTH by MAP_HEIGHT, with its subsatellite
/// longitude; the ones that downloaded) as one cover map, before `finish_map`. None for none.
pub fn gibs_cover(frames: &[(f64, &[u8])], cmap: &HashMap<u32, f32>, t: f64) -> Option<Vec<f32>> {
    if frames.is_empty() {
        return None;
    }
    let (w, h) = (MAP_WIDTH, MAP_HEIGHT);
    let mut sum = vec![0f32; w * h];
    let mut weight = vec![0f32; w * h];
    // exact colors normally; the nearest colormap color if decoding shifted one slightly
    let mut resolved: HashMap<u32, f32> = HashMap::new();
    let mut celsius = |key: u32| -> f32 {
        if let Some(v) = cmap.get(&key).or_else(|| resolved.get(&key)) {
            return *v;
        }
        let (r, g, b) = ((key >> 16) as i32, (key >> 8 & 255) as i32, (key & 255) as i32);
        let d = |k: u32| {
            let (dr, dg, db) = ((k >> 16) as i32 - r, (k >> 8 & 255) as i32 - g, (k & 255) as i32 - b);
            dr * dr + dg * dg + db * db
        };
        // ties go to the lower color, so a frame always gives the same map (a hash map's order
        // changes from run to run)
        let best = cmap.iter().min_by_key(|(k, _)| (d(**k), **k)).map(|(_, v)| *v).unwrap_or(f32::NAN);
        resolved.insert(key, best);
        best
    };
    let doy = astronomy::day_of_year(t);
    for &(sat_lon, rgba) in frames {
        if rgba.len() < w * h * 4 {
            continue;
        }
        let sub = astronomy::point(0.0, sat_lon);
        for j in 0..h {
            let la = 90.0 - (j as f64 + 0.5) / h as f64 * 180.0;
            for i in 0..w {
                let o = (j * w + i) * 4;
                if rgba[o + 3] == 0 {
                    continue;
                }
                let key = (rgba[o] as u32) << 16 | (rgba[o + 1] as u32) << 8 | rgba[o + 2] as u32;
                let c = celsius(key);
                if !c.is_finite() {
                    continue;
                }
                let lo = -180.0 + (i as f64 + 0.5) / w as f64 * 360.0;
                // where satellites overlap, favor the one looking more nearly straight down,
                // and fade each out toward the edge of its view
                let view = astronomy::point(la, lo).dot(sub).max(-1.0).min(1.0).acos() * 180.0 / std::f64::consts::PI;
                let wt = ((76.0 - view) / 14.0).max(0.0).min(1.0) as f32;
                if wt <= 0.0 {
                    continue;
                }
                sum[j * w + i] += wt * cover(c + 273.15, la, doy);
                weight[j * w + i] += wt;
            }
        }
    }
    Some(sum.iter().zip(&weight).map(|(&s, &wt)| if wt > 0.0 { s / wt.max(1.0) } else { 0.0 }).collect())
}

/// The entries `rgb="R,G,B" ... value="[lo,hi)"` of a GIBS colormap, each color mapped to the
/// middle of its interval (an open end parses as infinity, so that entry's value is infinite and
/// the caller skips it). Matches the Swift regex
/// `rgb="(\d+),(\d+),(\d+)"[^>]*?value="[\(\[]([-+0-9.INF]+),([-+0-9.INF]+)[\)\]]"`.
pub fn parse_colormap(xml: &str) -> HashMap<u32, f32> {
    let mut map = HashMap::new();
    let mut rest = xml;
    while let Some(at) = rest.find("rgb=\"") {
        rest = &rest[at + 5..];
        let entry = (|| -> Option<(u32, f32)> {
            let end = rest.find('"')?;
            let parts: Vec<&str> = rest[..end].split(',').collect();
            if parts.len() != 3 || !parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) {
                return None;
            }
            let (r, g, b): (u32, u32, u32) = (parts[0].parse().ok()?, parts[1].parse().ok()?, parts[2].parse().ok()?);
            // the value attribute must come before the tag closes
            let after = &rest[end + 1..];
            let tag = &after[..after.find('>').unwrap_or(after.len())];
            let v = tag.find("value=\"")?;
            let val = &tag[v + 7..];
            let open = val.chars().next()?;
            if open != '(' && open != '[' {
                return None;
            }
            // `get` rather than indexing: `value="("` or a multibyte character before the closing
            // quote must be a skipped entry, not a panic (the text comes from the network)
            let close = val.find('"')?;
            let body = val.get(..close)?;
            let last = body.chars().last()?;
            if body.len() < 2 || (last != ')' && last != ']') {
                return None;
            }
            let inner = body.get(1..body.len() - 1)?;
            let (lo_s, hi_s) = inner.split_once(',')?;
            let ok = |s: &str| !s.is_empty() && s.chars().all(|c| "-+0123456789.INF".contains(c));
            if !ok(lo_s) || !ok(hi_s) {
                return None;
            }
            let (lo, hi) = (lo_s.parse::<f32>().ok(), hi_s.parse::<f32>().ok());
            let value = match (lo, hi) {
                (Some(l), Some(h)) => (l + h) / 2.0,
                (l, h) => l.or(h).unwrap_or(f32::NAN),
            };
            Some((r << 16 | g << 8 | b, value))
        })();
        if let Some((k, v)) = entry {
            map.insert(k, v);
        }
    }
    map
}

// MARK: optical flow

/// The motion from map a to map b, in texture coordinates per frame step, at flow size. Block
/// matching: for each point, the shift (up to about 3.5 degrees) that best lines up the
/// cloud round it in a with b, then smoothed so neighboring clouds move together and glide
/// instead of jittering. (This finds about what winds aloft carry clouds in a few hours.)
pub fn optical_flow(a: &[u8], b: &[u8]) -> Vec<f32> {
    let (w, h) = (FLOW_WIDTH, FLOW_HEIGHT);
    let (sx, sy) = (MAP_WIDTH / w, MAP_HEIGHT / h);
    let shrink = |m: &[u8]| -> Vec<f32> {
        let mut out = vec![0f32; w * h];
        for j in 0..h {
            for i in 0..w {
                let mut s = 0usize;
                for y in 0..sy {
                    for x in 0..sx {
                        s += m[(j * sy + y) * MAP_WIDTH + i * sx + x] as usize;
                    }
                }
                out[j * w + i] = s as f32 / (sx * sy * 255) as f32;
            }
        }
        out
    };
    let (am, bm) = (shrink(a), shrink(b));
    let (radius, window) = (5i64, 4usize);
    let mut best = vec![f32::MAX; w * h];
    let mut fx = vec![0f32; w * h];
    let mut fy = vec![0f32; w * h];
    let mut diff = vec![0f32; w * h];
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            // how badly b, shifted back by (dx, dy), fails to match a round each point
            for j in 0..h {
                let y = (j as i64 + dy).max(0).min(h as i64 - 1) as usize;
                for i in 0..w {
                    let x = ((i as i64 + dx) % w as i64 + w as i64) as usize % w;
                    let d = am[j * w + i] - bm[y * w + x];
                    diff[j * w + i] = d * d;
                }
            }
            let err = blur(&diff, w, h, window);
            for k in 0..w * h {
                if err[k] < best[k] - 1e-7 {
                    best[k] = err[k];
                    fx[k] = dx as f32;
                    fy[k] = dy as f32;
                }
            }
        }
    }
    for _ in 0..3 {
        fx = blur(&fx, w, h, 3);
        fy = blur(&fy, w, h, 3);
    }
    let mut out = vec![0f32; w * h * 2];
    for k in 0..w * h {
        out[2 * k] = fx[k] / w as f32;
        out[2 * k + 1] = fy[k] / h as f32;
    }
    out
}

/// A box blur of radius r: wrapping east-west, clamped (averaging only what's there) at the poles.
pub fn blur(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut tmp = vec![0f32; v.len()];
    let mut out = vec![0f32; v.len()];
    let r = r as i64;
    for j in 0..h {
        for i in 0..w {
            let mut s = 0f32;
            for d in -r..=r {
                s += v[j * w + ((i as i64 + d) % w as i64 + w as i64) as usize % w];
            }
            tmp[j * w + i] = s / (2 * r + 1) as f32;
        }
    }
    for j in 0..h {
        for i in 0..w {
            let (mut s, mut n) = (0f32, 0f32);
            for d in -r..=r {
                let y = j as i64 + d;
                if y >= 0 && y < h as i64 {
                    s += tmp[y as usize * w + i];
                    n += 1.0;
                }
            }
            out[j * w + i] = s / n;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_file_names() {
        assert_eq!(file_name(Source::Gibs, 1_790_000_400.0, true), "gibs/1790000400.png");
        assert_eq!(file_name(Source::Gridsat, 1_789_999_200.7, false), "gridsat/1789999200.flow");
    }

    #[test]
    fn colormap_entries() {
        let xml = r#"<ColorMapEntry rgb="10,20,30" transparent="false" sourceValue="[0,1)" value="[-90.5,-89.5)" label="x"/>
<ColorMapEntry rgb="1,2,3" transparent="false" value="(-INF,-110)" label="y"/>"#;
        let m = parse_colormap(xml);
        assert_eq!(m[&(10 << 16 | 20 << 8 | 30)], -90.0);
        // an open end parses as infinite, so the middle is infinite and is skipped later
        assert!(!m[&(1 << 16 | 2 << 8 | 3)].is_finite());
    }

    #[test]
    fn colormap_malformed_never_panics() {
        for xml in [
            "rgb=\"1,2,3\" value=\"(\"", "rgb=\"1,2,3\" value=\"(", "rgb=\"1,2,3\" value=\"", "rgb=\"1,2,3\" value=\"()\"",
            "rgb=\"1,2,3\" value=\"[,)\"", "rgb=\"1,2,3\" value=\"(1,\u{e9}\"", "rgb=\"1,2,3\" value=\"(1,2\u{e9}\"",
            "rgb=\"1,2,3\" value=\"\u{e9}1,2)\"", "rgb=\"1,2,3", "rgb=\"", "rgb=\"\u{e9},2,3\" value=\"(1,2)\"", "",
        ] {
            let _ = parse_colormap(xml);
        }
        assert!(parse_colormap("rgb=\"1,2,3\" value=\"(\"").is_empty());
        assert_eq!(parse_colormap("rgb=\"1,2,3\" value=\"[1,3]\"")[&(1 << 16 | 2 << 8 | 3)], 2.0);
    }

    #[test]
    fn colormap_fuzz_never_panics() {
        // random edits and cuts of valid entries, seeded so a failure reproduces
        let seed = "<E rgb=\"10,20,30\" value=\"[-90.5,-89.5)\" label=\"\u{e9}\u{4e2d}\"/>rgb=\"1,2,3\" value=\"(-INF,5]\"";
        let junk = b"\"(),[]rgb=value\xc3\xa9";
        let mut r = crate::math::Rng::new(7);
        for _ in 0..20000 {
            let mut bytes = seed.as_bytes().to_vec();
            for _ in 0..1 + (r.next() * 6.0) as usize {
                if bytes.is_empty() {
                    break;
                }
                let i = (r.next() * bytes.len() as f64) as usize % bytes.len();
                match (r.next() * 3.0) as u32 {
                    0 => bytes[i] = (r.next() * 256.0) as u8,
                    1 => bytes.truncate(i),
                    _ => bytes.insert(i, junk[(r.next() * junk.len() as f64) as usize % junk.len()]),
                }
            }
            let _ = parse_colormap(&String::from_utf8_lossy(&bytes));
        }
    }

    #[test]
    fn dods_values() {
        let mut d = b"Dataset { Int16 irwin_cdr[time = 1]; } x;\n\nData:\n".to_vec();
        d.extend_from_slice(&2i32.to_be_bytes());
        d.extend_from_slice(&2i32.to_be_bytes());
        d.extend_from_slice(&1000i32.to_be_bytes());
        d.extend_from_slice(&(-31999i32).to_be_bytes());
        let v = dods_int16(&d, 2, 0.01, 200.0, -31999).unwrap();
        assert_eq!(v[0], 210.0);
        assert!(v[1].is_nan());
    }

    #[test]
    fn choosing_a_source() {
        let now = 1_800_000_000.0;
        let california = astronomy::point(37.0, -120.0);
        let europe = astronomy::point(50.0, 10.0);
        assert_eq!(source(now - 3600.0, california, 4.2, now), None);
        assert_eq!(source(now - 5.0 * 86400.0, california, 4.2, now), Some(Source::Gibs));
        assert_eq!(source(now - 5.0 * 86400.0, europe, 4.2, now), None);
        assert_eq!(source(now - 30.0 * 86400.0, europe, 4.2, now), Some(Source::Gridsat));
    }

    #[test]
    fn flow_finds_a_shift() {
        // a patch of mottled cloud (texture, so the match is unambiguous) moved 3 flow texels east
        let mut a = vec![0u8; MAP_WIDTH * MAP_HEIGHT];
        let mut b = a.clone();
        let cell = |x: usize, y: usize| {
            let mut r = crate::math::Rng::new((x / 4 * 4096 + y / 4) as u64);
            (r.next() > 0.5) as u8 * 255
        };
        for y in 360..520 {
            for x in 760..920 {
                a[y * MAP_WIDTH + x] = cell(x, y);
                b[y * MAP_WIDTH + x + 12] = cell(x, y);
            }
        }
        let f = optical_flow(&a, &b);
        let k = (440 / 4) * FLOW_WIDTH + 840 / 4;
        assert!((f[2 * k] * FLOW_WIDTH as f32 - 3.0).abs() < 0.6, "{}", f[2 * k] * FLOW_WIDTH as f32);
    }
}
