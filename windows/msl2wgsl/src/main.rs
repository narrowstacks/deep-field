//! `msl2wgsl [--check] [--out DIR]`: translates the Metal shaders and joins each module with its
//! bindings from windows/shaders, as the Windows build does. `--check` validates every module with
//! naga (what CI runs after a shader change); `--out DIR` writes them as DIR/<module>.wgsl, to
//! read or diff. `--metal DIR` and `--bindings DIR` point at other copies of the two folders.

use std::path::PathBuf;

/// Each module's bindings file in windows/shaders (src/shader.rs joins the same ones).
const BINDINGS: &[(&str, &str)] = &[
    ("bake", "bake.bindings.wgsl"),
    ("frame", "frame.bindings.wgsl"),
    ("auroraLUT", "aurora_lut.bindings.wgsl"),
    ("labels", "labels.bindings.wgsl"),
    ("bloom", "bloom.bindings.wgsl"),
    ("transition", "transition.bindings.wgsl"),
    ("present", "present.wgsl"),
];

fn main() {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut metal = here.join("../../Sources/DeepField/Rendering/Shaders");
    let mut bindings = here.join("../shaders");
    let mut out = None;
    let mut check = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--check" => check = true,
            "--out" => out = args.next().map(PathBuf::from),
            "--metal" => metal = args.next().map(PathBuf::from).unwrap_or(metal),
            "--bindings" => bindings = args.next().map(PathBuf::from).unwrap_or(bindings),
            _ => {
                eprintln!("usage: msl2wgsl [--check] [--out DIR] [--metal DIR] [--bindings DIR]");
                std::process::exit(2);
            }
        }
    }
    let modules = match msl2wgsl::translate(&metal) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("msl2wgsl: {e}");
            std::process::exit(1);
        }
    };
    let mut ok = true;
    for (name, generated) in modules {
        let file = BINDINGS.iter().find(|b| b.0 == name).expect("a bindings file for every module").1;
        let glue = std::fs::read_to_string(bindings.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        let src = format!("{glue}\n{generated}");
        if let Some(dir) = &out {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(format!("{name}.wgsl")), &src).unwrap();
        }
        if check {
            match validate(name, &src, glue.lines().count() + 1) {
                Ok(()) => println!("{name}: ok"),
                Err(e) => {
                    ok = false;
                    println!("{name}: FAILED\n{e}");
                }
            }
        }
    }
    if !ok {
        std::process::exit(1);
    }
}

#[cfg(feature = "check")]
fn validate(name: &str, src: &str, glue_lines: usize) -> Result<(), String> {
    // which Metal function a line of the module came from
    let from = |line: usize| -> String {
        if line <= glue_lines {
            return format!("in its bindings, line {line}");
        }
        let f = src.lines().take(line).filter(|s| s.starts_with("// ") && s.contains(".swift:")).last();
        f.map_or(String::new(), |f| format!("in the function from {}", &f[3..]))
    };
    let module = naga::front::wgsl::parse_str(src).map_err(|e| {
        let at = e.location(src).map_or(String::new(), |l| from(l.line_number as usize));
        format!("{}\n  -> {at}", e.emit_to_string_with_path(src, name))
    })?;
    let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all());
    v.validate(&module).map_err(|e| {
        let at = e.spans().next().map_or(String::new(), |(s, _)| from(s.location(src).line_number as usize));
        format!("{}\n  -> {at}", e.emit_to_string_with_path(src, name))
    })?;
    Ok(())
}

#[cfg(not(feature = "check"))]
fn validate(_: &str, _: &str, _: usize) -> Result<(), String> {
    Err("built without the `check` feature (cargo run --features check)".into())
}
