// Shared by crates/app/build.rs and crates/customize/build.rs.

/// The Media Foundation libraries the MP4 writer imports (crates/windows/src/mobile_export.rs keeps the
/// same list, and crates/windows/scripts/check-imports.ps1 checks the result).
const DLLS: [&str; 2] = ["mfplat.dll", "mfreadwrite.dll"];

/// Delay-loads Media Foundation in the programs named. Windows' N editions leave it out until the
/// Media Feature Pack is added, and a program that imports it the usual way doesn't start at all
/// there; delay-loaded, only saving a movie needs it, and the writer checks for it first.
pub fn delay_load(bins: &[&str]) {
    let target = |key: &str| std::env::var(key).unwrap_or_default();
    // /DELAYLOAD and delayimp.lib are the MSVC linker's
    if target("CARGO_CFG_TARGET_OS") != "windows" || target("CARGO_CFG_TARGET_ENV") != "msvc" {
        return;
    }
    for bin in bins {
        for dll in DLLS {
            println!("cargo:rustc-link-arg-bin={bin}=/DELAYLOAD:{dll}");
        }
        // the delayed loads search System32 only (LOAD_LIBRARY_SEARCH_SYSTEM32), as the
        // writer's check does, so a stray copy on the search path can't stand in
        println!("cargo:rustc-link-arg-bin={bin}=/DEPENDENTLOADFLAG:0x800");
        // the delay-load helper the linker's stubs call
        println!("cargo:rustc-link-arg-bin={bin}=delayimp.lib");
    }
}
