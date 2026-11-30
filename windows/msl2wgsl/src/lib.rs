//! Deep Field's shaders are written once, in Metal, in `Sources/DeepField/Rendering/Shaders`
//! (Swift strings the Mac app compiles at startup). This crate turns that source into the WGSL
//! the Windows port runs: it reads the strings, runs the preprocessor, parses and type-checks the
//! Metal subset the shaders use, and writes each WGSL module with the functions its entry points
//! reach. Each module is then joined with its hand-written bindings (`windows/shaders`), which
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
        entries: &["bakeBlackHole", "bakeWormhole", "bakeFlat", "skyPass"],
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
        ],
        externals: &["blueNoise64"],
        renames: &[("liveEarthFragment", "lightsTex", "earthLights"), ("liveEarthFragment", "groundTex", "earthGround")],
        kernels: &[],
    },
    ModuleSpec { name: "auroraLUT", entries: &["auroraLUT"], externals: &[], renames: &[], kernels: &[("auroraLUT", (64, 1), None)] },
    ModuleSpec { name: "labels", entries: &["fullscreenVertex", "labelFragment"], externals: &[], renames: &[], kernels: &[] },
    ModuleSpec {
        name: "bloom",
        entries: &["fullscreenVertex", "bloomBright", "bloomDown", "bloomBlur", "imageFragment"],
        externals: &["blueNoise64"],
        renames: &[],
        kernels: &[],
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

/// Reads the Metal source from the Swift files in `dir`, in the order `ShaderSource.full` joins
/// them, as (file name, source, first line).
pub fn read_sources(dir: &Path) -> Result<Vec<(String, String, usize)>, String> {
    let mut by_prop: HashMap<String, (String, String, usize)> = HashMap::new();
    let mut order = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.ends_with(".swift") {
            continue;
        }
        let text = std::fs::read_to_string(e.path()).map_err(|err| format!("{name}: {err}"))?;
        if name == "ShaderSource.swift" {
            // `[blueNoise, common, bake, ...].joined(...)`
            let start = text.find("static var full").ok_or("ShaderSource.swift: no `full`")?;
            let open = text[start..].find('[').ok_or("ShaderSource.swift: no list")? + start;
            let close = text[open..].find(']').ok_or("ShaderSource.swift: no list")? + open;
            order = text[open + 1..close].split(',').map(|s| s.trim().to_string()).collect();
            continue;
        }
        for (prop, src, line) in lex::swift_strings(&text) {
            by_prop.insert(prop, (name.clone(), src, line));
        }
    }
    order
        .iter()
        .map(|p| by_prop.remove(p).ok_or(format!("ShaderSource.full lists {p}, which no Shader*.swift file defines")))
        .collect()
}

/// Parses the joined Metal source.
pub fn parse_program(sources: &[(String, String, usize)]) -> Result<emit::Program, String> {
    let mut macros = HashMap::new();
    let mut toks = Vec::new();
    let file_names: Vec<String> = sources.iter().map(|s| s.0.clone()).collect();
    for (k, (name, src, line)) in sources.iter().enumerate() {
        toks.extend(lex::preprocess(src, k, *line, &mut macros).map_err(|e| format!("{name}: {e}"))?);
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
