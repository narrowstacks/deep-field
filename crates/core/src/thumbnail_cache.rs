//! The scene gallery's stills, kept on disk between runs of the Customize window. Rendering every
//! scene's still takes seconds on a slow GPU (each one bakes its scene first), so the window shows
//! the saved stills at once and renders again only the scenes whose settings changed since. A
//! saved still that no longer matches is still shown until its new one is ready, which is better
//! than an empty cell.
//!
//! One PNG per scene and size, at one pixel per dither cell, with the hash of what it depends on
//! (`key`) in its Description text chunk. The Mac keeps its stills the same way
//! (ThumbnailCache.swift).

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::config::SceneKind;

/// The cache's subfolder.
pub const FOLDER: &str = "Thumbnails";

/// The PNG text chunk that holds the key.
const KEYWORD: &str = "Description";

/// Enough for a few screen sizes of every scene; a still is tens of kilobytes.
const MAX_BYTES: u64 = 16 << 20;

/// The folder under `cache` (config_store::cache_dir).
pub fn dir(cache: &Path) -> PathBuf {
    cache.join(FOLDER)
}

/// The file for `kind`'s still at `cells` (one pixel per cell).
pub fn path(dir: &Path, kind: SceneKind, cells: (u32, u32)) -> PathBuf {
    dir.join(format!("{}-{}x{}.png", kind.raw(), cells.0, cells.1))
}

/// What a still depends on, as one hash: the app's version (a release can change any scene's
/// look), the still's settings (customization::still_keys, with the minute for scenes that draw the
/// real sky) and its size. serde_json keeps object keys sorted, so equal settings hash the same.
pub fn key(version: &str, settings: &Value, cells: (u32, u32)) -> String {
    // FNV-1a: stable across runs and builds, unlike std's hasher, which is seeded per process
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let text = format!("{version}\n{}x{}\n{settings}", cells.0, cells.1);
    for b in text.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// A saved still: its key and its RGBA pixels at `cells`. None when there's no file, it doesn't
/// read, or its size isn't `cells`.
pub fn load(dir: &Path, kind: SceneKind, cells: (u32, u32)) -> Option<(String, Vec<u8>)> {
    let path = path(dir, kind, cells);
    let bytes = std::fs::read(&path).ok()?;
    let found = decode(&bytes, cells)?;
    crate::store::touch(&path);
    Some(found)
}

fn decode(bytes: &[u8], cells: (u32, u32)) -> Option<(String, Vec<u8>)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let info = reader.info();
    if (info.width, info.height) != cells {
        return None;
    }
    let key = info.uncompressed_latin1_text.iter().find(|t| t.keyword == KEYWORD)?.text.clone();
    let mut buf = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut buf).ok()?;
    if frame.color_type != png::ColorType::Rgba || frame.line_size != cells.0 as usize * 4 {
        return None;
    }
    buf.truncate(frame.buffer_size());
    Some((key, buf))
}

/// Saves `kind`'s still (RGBA at `cells`) with its key. A failure only costs a render next time,
/// so it is logged and nothing more.
pub fn save(dir: &Path, kind: SceneKind, cells: (u32, u32), key: &str, rgba: &[u8]) {
    let Some(bytes) = encode(cells, key, rgba) else { return };
    let path = path(dir, kind, cells);
    let result = std::fs::create_dir_all(dir).and_then(|_| crate::store::write_atomic_bytes(&path, &bytes));
    if let Err(e) = result {
        crate::log_warn!("couldn't save the gallery still {}: {e}", path.display());
        return;
    }
    crate::store::trim_cache(dir, MAX_BYTES, |p| p.extension().is_some_and(|e| e == "png"));
}

fn encode(cells: (u32, u32), key: &str, rgba: &[u8]) -> Option<Vec<u8>> {
    if rgba.len() != cells.0 as usize * cells.1 as usize * 4 {
        return None;
    }
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, cells.0, cells.1);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.add_text_chunk(KEYWORD.into(), key.into()).ok()?;
    let mut writer = enc.write_header().ok()?;
    writer.write_image_data(rgba).ok()?;
    writer.finish().ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_still_reads_back_with_its_key() {
        let dir = std::env::temp_dir().join(format!("deepfield-thumbs-{}", std::process::id()));
        let cells = (3, 2);
        let rgba: Vec<u8> = (0..24).collect();
        save(&dir, SceneKind::GasGiant, cells, "abc", &rgba);
        assert_eq!(load(&dir, SceneKind::GasGiant, cells), Some(("abc".into(), rgba)));
        // another size or scene is another file
        assert_eq!(load(&dir, SceneKind::GasGiant, (2, 3)), None);
        assert_eq!(load(&dir, SceneKind::Pulsar, cells), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_key_follows_the_version_settings_and_size() {
        let a = serde_json::json!({ "b": 1, "a": [1, 2] });
        let k = key("0.5.2", &a, (10, 10));
        assert_eq!(k, key("0.5.2", &a.clone(), (10, 10)));
        assert_ne!(k, key("0.5.3", &a, (10, 10)));
        assert_ne!(k, key("0.5.2", &a, (10, 11)));
        assert_ne!(k, key("0.5.2", &serde_json::json!({ "b": 2, "a": [1, 2] }), (10, 10)));
    }
}
