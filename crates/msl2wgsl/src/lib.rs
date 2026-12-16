//! Deep Field's shaders are written once, in Metal, in the repo's `shaders/metal` (which the Mac
//! app compiles at startup). This crate turns that source into the WGSL the Windows
//! port runs: it reads the files, runs the preprocessor, parses and type-checks the
//! Metal subset the shaders use, and writes each WGSL module with the functions its entry points
//! reach. Each module is then joined with its hand-written bindings (`crates/render-wgpu/wgsl`), which
//! say where every resource lives on Windows.

pub mod ast;
pub mod emit;
pub mod lex;
pub mod parse;

use emit::ModuleSpec;
use std::collections::HashMap;
use std::path::Path;

/// The Windows port's modules. Entry point resource parameters keep their Metal names as WGSL
/// globals unless renamed here.
pub const MODULES: &[ModuleSpec] = &[
    ModuleSpec {
        name: "bake",
        entries: &["bakeBlackHole", "bakeWormhole", "bakeFlat", "bakeNebula", "skyPass"],
        externals: &[],
        renames: &[
            ("skyPass", "dirTex", "skyDirIn"),
            ("skyPass", "infoTex", "skyInfoIn"),
            ("skyPass", "skyTex", "skyOut"),
            ("skyPass", "idTex", "idOut"),
        ],
        kernels: &[
            ("bakeBlackHole", (8, 8), Some("gid.x >= u32(P.width) || gid.y >= u32(P.height)")),
            ("bakeWormhole", (8, 8), Some("gid.x >= u32(P.width) || gid.y >= u32(P.height)")),
            ("bakeFlat", (8, 8), Some("gid.x >= u32(P.width) || gid.y >= u32(P.height)")),
            ("bakeNebula", (8, 8), Some("gid.x >= u32(P.width) || gid.y >= u32(P.height)")),
            ("skyPass", (8, 8), None),
        ],
    },
    ModuleSpec {
        name: "frame",
        entries: &[
            "fullscreenVertex",
            "lensedFragment",
            "tdeFragment",
            "systemFragment",
            "stellarFragment",
            "galaxyFragment",
            "pulsarFragment",
            "nebulaFragment",
            "cometFragment",
            "planetaryFragment",
            "ringedFragment",
            "auroraFragment",
            "liveEarthFragment",
            "gasGiantFragment",
            "protoDiskFragment",
            "neutronMergerFragment",
            "blackHoleMergerFragment",
            "dysonFragment",
            "rogueFragment",
            "eclipseFragment",
            "quasarFragment",
            "earthFromMoonFragment",
            "liveMoonFragment",
        ],
        externals: &["blueNoise64"],
        renames: &[
            ("liveEarthFragment", "lightsTex", "earthLights"),
            ("liveEarthFragment", "groundTex", "earthGround"),
            ("earthFromMoonFragment", "lightsTex", "earthLights"),
            ("earthFromMoonFragment", "groundTex", "earthGround"),
            ("earthFromMoonFragment", "terrainTex", "auLut"),
            ("liveMoonFragment", "reliefTex", "cloudTex"),
        ],
        kernels: &[],
    },
    ModuleSpec {
        name: "auroraLUT",
        entries: &["auroraLUT", "earthFromMoonTerrain"],
        externals: &[],
        renames: &[],
        kernels: &[("auroraLUT", (64, 1), None), ("earthFromMoonTerrain", (8, 8), None)],
    },
    ModuleSpec { name: "labels", entries: &["fullscreenVertex", "labelFragment"], externals: &[], renames: &[], kernels: &[] },
    ModuleSpec {
        name: "bloom",
        entries: &["fullscreenVertex", "bloomBright", "bloomDown", "bloomBlur", "imageFragment"],
        externals: &["blueNoise64"],
        renames: &[],
        // each checks its own bounds against the destination's size
        kernels: &[("bloomBright", (8, 8), None), ("bloomDown", (8, 8), None), ("bloomBlur", (8, 8), None)],
    },
    ModuleSpec {
        name: "transition",
        entries: &["fullscreenVertex", "transitionFragment"],
        externals: &["blueNoise64"],
        renames: &[("transitionFragment", "from", "fromTex"), ("transitionFragment", "to", "toTex")],
        kernels: &[],
    },
    ModuleSpec { name: "present", entries: &["fullscreenVertex"], externals: &[], renames: &[], kernels: &[] },
];

/// Each module's bindings file in crates/render-wgpu/wgsl (crates/render-wgpu/src/shader.rs joins the same ones).
pub const BINDINGS: &[(&str, &str)] = &[
    ("bake", "bake.bindings.wgsl"),
    ("frame", "frame.bindings.wgsl"),
    ("auroraLUT", "aurora_lut.bindings.wgsl"),
    ("labels", "labels.bindings.wgsl"),
    ("bloom", "bloom.bindings.wgsl"),
    ("transition", "transition.bindings.wgsl"),
    ("present", "present.wgsl"),
];

/// Reads the Metal source from `dir` (the repo's `shaders` folder): the files in `metal/`, in the
/// order `metal/order.txt` lists them (the order the Mac app joins them in), as (file name,
/// source, first line).
pub fn read_sources(dir: &Path) -> Result<Vec<(String, String, usize)>, String> {
    let metal = dir.join("metal");
    let list = metal.join("order.txt");
    let order = std::fs::read_to_string(&list).map_err(|e| format!("{}: {e}", list.display()))?;
    let files: Vec<&str> = order.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    if files.is_empty() {
        return Err(format!("{} lists no shader files", list.display()));
    }
    files
        .iter()
        .map(|file| {
            let path = metal.join(file);
            let src = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok((file.to_string(), src, 1))
        })
        .collect()
}

/// Parses the joined Metal source.
pub fn parse_program(sources: &[(String, String, usize)]) -> Result<emit::Program, String> {
    let mut macros = HashMap::new();
    let mut toks = Vec::new();
    let file_names: Vec<String> = sources.iter().map(|s| s.0.clone()).collect();
    for (k, (name, src, line)) in sources.iter().enumerate() {
        toks.extend(lex::preprocess(src, k, *line, &mut macros).map_err(|e| format!("{name}:{e}"))?);
    }
    let mut p = parse::Parser::new(&toks, &file_names);
    let items = p.items()?;
    let mut prog = emit::Program { structs: vec![], funcs: vec![], globals: vec![], file_names };
    for it in items {
        match it {
            ast::Item::Struct(s) => prog.structs.push(s),
            ast::Item::Func(f) => prog.funcs.push(f),
            ast::Item::Global(g) => prog.globals.push(g),
        }
    }
    Ok(prog)
}

/// Every module's generated WGSL (without its bindings), by module name.
pub fn translate(dir: &Path) -> Result<Vec<(&'static str, String)>, String> {
    let prog = parse_program(&read_sources(dir)?)?;
    MODULES.iter().map(|m| Ok((m.name, emit::generate(&prog, m)?))).collect()
}
