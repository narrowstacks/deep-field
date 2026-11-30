//! Translates the Metal shaders the macOS app compiles (Sources/DeepField/Rendering/Shaders) into
//! this port's WGSL modules, written to OUT_DIR as `<module>.wgsl` for src/shader.rs to include.
//! The Metal is the one source of truth: change a shader there and both apps get it.

use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let metal = root.join("../Sources/DeepField/Rendering/Shaders");
    println!("cargo:rerun-if-changed={}", metal.display());
    // the app's version is the repo's VERSION file, shared with the Mac app
    let version_file = root.join("../VERSION");
    println!("cargo:rerun-if-changed={}", version_file.display());
    let version = std::fs::read_to_string(&version_file).map(|v| v.trim().to_string()).unwrap_or_else(|_| "dev".into());
    println!("cargo:rustc-env=DEEPFIELD_VERSION={version}");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    match msl2wgsl::translate(&metal) {
        Ok(modules) => {
            for (name, src) in modules {
                std::fs::write(out.join(format!("{name}.wgsl")), src).unwrap();
            }
        }
        Err(e) => panic!("translating the Metal shaders to WGSL failed:\n{e}"),
    }
}
