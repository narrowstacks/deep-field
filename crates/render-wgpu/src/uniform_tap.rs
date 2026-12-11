//! Dev: records every uniform and storage buffer the renderer binds for one snapshot
//! (`--snapshot out.png --uniforms out.json`), as plain floats per element (Dev/UniformTap.swift
//! writes the same file on the Mac). `scripts/parity/compare.py` diffs the two, so a change to the
//! scene physics made on one side only shows up.

use std::collections::BTreeMap;
use std::sync::Mutex;

static TAP: Mutex<Option<BTreeMap<String, Vec<Vec<f32>>>>> = Mutex::new(None);

/// Starts recording; until then `record` does nothing.
pub fn start() {
    *TAP.lock().unwrap() = Some(BTreeMap::new());
}

pub fn record<T: bytemuck::Pod>(key: &str, items: &[T]) {
    let mut tap = TAP.lock().unwrap();
    let Some(map) = tap.as_mut() else { return };
    let rows = items.iter().map(|i| bytemuck::cast_slice::<T, f32>(std::slice::from_ref(i)).to_vec()).collect();
    map.insert(key.to_string(), rows);
}

pub fn write(path: &str) -> Result<(), String> {
    let tap = TAP.lock().unwrap();
    let json = serde_json::json!({ "buffers": tap.as_ref().cloned().unwrap_or_default() });
    std::fs::write(path, json.to_string()).map_err(|e| format!("couldn't write {path}: {e}"))
}
