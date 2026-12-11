//! WGSL source, compiled when the app starts (like the macOS app's Metal source). Each module is
//! its bindings (`crates/render-wgpu/wgsl/<module>.bindings.wgsl`, where every resource lives on
//! Windows) joined with the code build.rs generates from the Metal shaders in shaders/metal, the
//! one source both apps share. `check` validates every module with naga and prints readable
//! errors, pointing at the Metal function an error came from.

macro_rules! wgsl {
    ($name:literal) => {
        ($name, include_str!(concat!("../wgsl/", $name)))
    };
}

/// A module's code generated from the Metal, by module name.
macro_rules! generated {
    ($name:literal) => {
        (concat!("generated ", $name), include_str!(concat!(env!("OUT_DIR"), "/", $name, ".wgsl")))
    };
}

pub type Part = (&'static str, &'static str);

/// The bake kernels and the sky pass.
pub const BAKE: &[Part] = &[wgsl!("bake.bindings.wgsl"), generated!("bake")];

/// Every scene's fragment shader, reading the frame bindings.
pub const FRAME: &[Part] = &[wgsl!("frame.bindings.wgsl"), generated!("frame")];

/// Aurora from Orbit's per-frame table of its curtains, filled before the scene pass.
pub const AURORA_LUT: &[Part] = &[wgsl!("aurora_lut.bindings.wgsl"), generated!("auroraLUT")];

/// Labels (planet names) blended over a finished frame.
pub const LABELS: &[Part] = &[wgsl!("labels.bindings.wgsl"), generated!("labels")];

/// Bloom's bright pass, downsample and blur, and the composite that tone maps after it.
pub const BLOOM: &[Part] = &[wgsl!("bloom.bindings.wgsl"), generated!("bloom")];

/// The schedule's transitions, mixing two finished frames.
pub const TRANSITION: &[Part] = &[wgsl!("transition.bindings.wgsl"), generated!("transition")];

/// The nearest-neighbor upscale onto a screen (Windows only: the macOS compositor does this).
pub const PRESENT: &[Part] = &[wgsl!("present.wgsl"), generated!("present")];

/// Every module, by the label the renderer and `check` know it by.
pub const MODULES: [(&str, &[Part]); 7] = [("bake", BAKE), ("frame", FRAME), ("auroraLUT", AURORA_LUT), ("labels", LABELS),
                                           ("bloom", BLOOM), ("transition", TRANSITION), ("present", PRESENT)];

/// Each part's source: the copy built into the binary, or with the `dev-shaders` feature, fresh
/// copies so a shader edit shows up without a rebuild. DEEPFIELD_SHADERS names a folder of
/// bindings files (usually `crates/render-wgpu/wgsl`); DEEPFIELD_METAL names the repo's `shaders` folder,
/// translated on the spot. Release builds leave the feature off: they carry no translator and
/// ignore both variables.
#[cfg(not(feature = "dev-shaders"))]
fn load(parts: &[Part]) -> Vec<(&'static str, String)> {
    parts.iter().map(|(name, built_in)| (*name, built_in.to_string())).collect()
}

#[cfg(feature = "dev-shaders")]
fn load(parts: &[Part]) -> Vec<(&'static str, String)> {
    let dir = std::env::var_os("DEEPFIELD_SHADERS").map(std::path::PathBuf::from);
    parts
        .iter()
        .map(|(name, built_in)| {
            let src = match name.strip_prefix("generated ") {
                Some(module) => fresh_generated(module),
                None => dir.as_ref().and_then(|d| std::fs::read_to_string(d.join(name)).ok()),
            };
            (*name, src.unwrap_or_else(|| built_in.to_string()))
        })
        .collect()
}

/// With DEEPFIELD_METAL set, `module` translated from that folder's Metal (once per run).
#[cfg(feature = "dev-shaders")]
fn fresh_generated(module: &str) -> Option<String> {
    static CACHE: std::sync::OnceLock<Option<Vec<(&'static str, String)>>> = std::sync::OnceLock::new();
    let mods = CACHE.get_or_init(|| {
        let dir = std::env::var_os("DEEPFIELD_METAL")?;
        match msl2wgsl::translate(std::path::Path::new(&dir)) {
            Ok(m) => Some(m),
            Err(e) => {
                eprintln!("deepfield: DEEPFIELD_METAL: {e}");
                None
            }
        }
    });
    mods.as_ref()?.iter().find(|(n, _)| *n == module).map(|(_, s)| s.clone())
}

/// Where this run's generated shaders come from, for `--benchmark --bench-out`: scripts/bench/ab.py
/// checks it, so a build without `dev-shaders` can't quietly time its built-in shaders twice.
pub fn source() -> String {
    #[cfg(feature = "dev-shaders")]
    if let Some(dir) = std::env::var_os("DEEPFIELD_METAL") {
        if fresh_generated("frame").is_some() {
            return format!("DEEPFIELD_METAL={}", std::path::Path::new(&dir).display());
        }
    }
    "built-in".into()
}

pub fn join(parts: &[Part]) -> String {
    let mut s = String::new();
    for (name, src) in load(parts) {
        s.push_str(&format!("// ===== {name} =====\n"));
        s.push_str(&src);
        s.push('\n');
    }
    s
}

/// Where a line of the joined source came from: the file and line, and for generated code, the
/// Metal function it was translated from (each one starts with a `// file.metal:line` comment).
fn locate(parts: &[Part], line: usize) -> String {
    let mut start = 1;
    for (name, src) in load(parts) {
        let n = src.lines().count() + 2; // header + trailing newline
        if line < start + n {
            let l = line.saturating_sub(start);
            if name.starts_with("generated ") {
                let from = src.lines().take(l).filter(|s| s.starts_with("// ") && s.contains(".metal:")).last();
                return match from {
                    Some(f) => format!("{name}, line {l}, in the function from {}", &f[3..]),
                    None => format!("{name}, line {l}"),
                };
            }
            return format!("{name}, line {l}");
        }
        start += n;
    }
    format!("line {line}")
}

fn parse_source(label: &str, parts: &[Part], src: &str) -> Result<naga::Module, String> {
    naga::front::wgsl::parse_str(src).map_err(|e| {
        let mut msg = e.emit_to_string_with_path(src, label);
        if let Some(loc) = e.location(src) {
            msg.push_str(&format!("\n  -> in {}\n", locate(parts, loc.line_number as usize)));
        }
        msg
    })
}

/// Parses and validates a module; Err holds a readable report with file names and lines.
pub fn validate(label: &str, parts: &[Part]) -> Result<(), String> {
    let src = join(parts);
    let module = parse_source(label, parts, &src)?;
    let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all());
    v.validate(&module).map_err(|e| {
        let mut msg = e.emit_to_string_with_path(&src, label);
        if let Some((span, _)) = e.spans().next() {
            let loc = span.location(&src);
            msg.push_str(&format!("\n  -> in {}\n", locate(parts, loc.line_number as usize)));
        }
        msg
    })?;
    Ok(())
}

/// `--check-shaders`: validates every module, printing each error.
pub fn check() -> bool {
    let mut ok = true;
    for (label, parts) in MODULES {
        match validate(label, parts) {
            Ok(()) => println!("{label}: ok"),
            Err(e) => {
                ok = false;
                println!("{label}: FAILED\n{e}");
            }
        }
    }
    ok
}
