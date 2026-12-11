// Shared by crates/app/build.rs and crates/customize/build.rs.

use std::path::Path;

/// Embeds the .ico as icon resource 1 in every program the crate builds. Windows shows a
/// program's first icon in Explorer and on the taskbar; GPUI sets resource 1 as the Customize
/// window's icon, and the tray loads it by number.
pub fn embed(ico: &Path) {
    println!("cargo:rerun-if-changed={}", ico.display());
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // forward slashes, since a resource script's strings take C escapes
    let path = ico.display().to_string().replace('\\', "/");
    let rc = Path::new(&std::env::var("OUT_DIR").unwrap()).join("icon.rc");
    std::fs::write(&rc, format!("1 ICON \"{path}\"\n")).unwrap();
    embed_resource::compile(&rc, embed_resource::NONE).manifest_required().unwrap();
}
