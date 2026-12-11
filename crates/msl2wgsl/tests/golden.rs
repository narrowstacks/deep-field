//! Every module translated from the real shaders (shaders/metal), against the expected WGSL in
//! `tests/golden/`, so a translator change that alters the output shows up as a diff to review
//! (naga accepts WGSL that type-checks but means something else). Each module is also validated
//! with its bindings, as `--check` does.
//!
//! After a deliberate change to the translator or to a `.metal` file, rewrite the expected files
//! with `DEEPFIELD_BLESS=1 cargo test --test golden` (from crates/msl2wgsl) and read the diff.

use std::path::{Path, PathBuf};

fn here() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn validate(name: &str, src: &str) -> Result<(), String> {
    let module = naga::front::wgsl::parse_str(src).map_err(|e| e.emit_to_string_with_path(src, name))?;
    let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all());
    v.validate(&module).map_err(|e| e.emit_to_string_with_path(src, name))?;
    Ok(())
}

#[test]
fn golden_wgsl() {
    let dir = here().join("tests/golden");
    let bless = std::env::var_os("DEEPFIELD_BLESS").is_some();
    let modules = msl2wgsl::translate(&here().join("../../shaders")).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(modules.len(), msl2wgsl::MODULES.len());
    let mut stale = Vec::new();
    for (name, generated) in &modules {
        let path = dir.join(format!("{name}.wgsl"));
        if bless {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, generated).unwrap();
        }
        let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("no {}", path.display()));
        if *generated != expected {
            stale.push(name.to_string());
        }
    }
    assert!(
        stale.is_empty(),
        "the WGSL for {} differs from tests/golden; if the change is deliberate, run \
         `DEEPFIELD_BLESS=1 cargo test --test golden` in crates/msl2wgsl and review the diff",
        stale.join(", ")
    );
    // no expected file for a module that's gone
    let names: Vec<String> = modules.iter().map(|(n, _)| format!("{n}.wgsl")).collect();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let file = entry.unwrap().file_name().into_string().unwrap();
        if file.starts_with('.') {
            continue; // .DS_Store and the like
        }
        assert!(names.contains(&file), "tests/golden/{file} matches no module");
    }
}

#[test]
fn every_module_validates_with_its_bindings() {
    let bindings = here().join("../render-wgpu/wgsl");
    let modules = msl2wgsl::translate(&here().join("../../shaders")).unwrap_or_else(|e| panic!("{e}"));
    let mut failed = Vec::new();
    for (name, generated) in modules {
        let file = msl2wgsl::BINDINGS.iter().find(|b| b.0 == name).unwrap_or_else(|| panic!("no bindings file for {name}")).1;
        let glue = std::fs::read_to_string(Path::new(&bindings).join(file)).unwrap();
        if let Err(e) = validate(name, &format!("{glue}\n{generated}")) {
            failed.push(format!("{name}:\n{e}"));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
