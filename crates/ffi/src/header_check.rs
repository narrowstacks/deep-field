//! Checks `include/deepfield_core.h` against the exports it declares. The header is written by
//! hand (it keeps the comments Swift developers read, which a generator would drop or reflow), so
//! nothing else would notice two `double` arguments swapped, a struct's fields reordered or an
//! export added on one side only: both compile.
//!
//! This reads the header and every `#[no_mangle]` function and `#[repr(C)]` struct in `src/` as
//! text and compares function names, argument counts, argument names (which catch swapped
//! arguments of one type) and argument and return types (after mapping C's spellings to Rust's),
//! struct fields in order and the `DFFrameBuffer` selector's order. It also pins the `repr(C)` structs' size, alignment and field offsets, which the C side relies on.

use std::collections::BTreeMap;

const HEADER: &str = include_str!("../include/deepfield_core.h");

/// A type reduced to what the ABI sees: a base name in Rust's spelling and, for each pointer level
/// from the innermost out, whether its pointee is const.
#[derive(Debug, PartialEq, Clone)]
struct Ty {
    base: String,
    pointee_const: Vec<bool>,
}

fn show(t: &Ty) -> String {
    let stars: String = t.pointee_const.iter().map(|&c| if c { "*const" } else { "*mut" }).collect::<Vec<_>>().join(" ");
    format!("{} {}", t.base, stars).trim().to_string()
}

fn plain(base: &str) -> Ty {
    Ty { base: base.to_string(), pointee_const: vec![] }
}

fn fn_ty(args: Vec<String>, ret: String) -> Ty {
    plain(&format!("fn({}) -> {}", args.join(", "), ret))
}

/// Splits at commas outside any brackets (a `->` is not a closing bracket).
fn split_top(s: &str) -> Vec<String> {
    let (mut parts, mut depth, mut cur, mut prev) = (vec![], 0i32, String::new(), ' ');
    for c in s.chars() {
        match c {
            '(' | '[' | '<' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '>' if prev != '-' => depth -= 1,
            _ => {}
        }
        if c == ',' && depth == 0 {
            parts.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
        prev = c;
    }
    parts.push(cur);
    parts.into_iter().map(|p| p.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|p| !p.is_empty()).collect()
}

/// The index of the `)` closing the `(` at `open`.
fn matching_paren(s: &str, open: usize) -> usize {
    let mut depth = 0;
    for (i, c) in s.char_indices().skip(open) {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced parentheses in {s:?}")
}

// ---- the Rust side ----

type Aliases = BTreeMap<String, String>;

fn rust_base(name: &str) -> String {
    match name {
        "c_char" | "char" => "char",
        "c_void" | "()" => "void",
        "u8" | "u32" | "u64" | "i32" | "i64" | "f32" | "f64" | "usize" | "bool" => name,
        // the opaque handles, which the header names DF* and the Rust names after what they hold
        "WallpaperConfig" => "DFConfig",
        "EventSchedule" => "DFEvents",
        "Bake" => "DFBake",
        "Frame" => "DFFrame",
        "DesktopClock" => "DFClock",
        "CloudStore" => "DFCloudStore",
        "FeedStore" => "DFFeedStore",
        "DFBytes" | "DFBuffer" | "DFCalendar" | "DFCliApp" | "DFFrameInput" | "DFFetch" | "DFCloudFrame" | "DFCloudMoment"
        | "DFMotion" => name,
        other => panic!("header_check doesn't know the Rust type {other}; add it to rust_base"),
    }
    .to_string()
}

/// `name: type` as a parameter or field, without the name (a fn pointer's parameters may have none).
fn strip_name(p: &str) -> &str {
    match p.find(':') {
        Some(i) if !p[i..].starts_with("::") && p[..i].trim().chars().all(|c| c.is_alphanumeric() || c == '_') => &p[i + 1..],
        _ => p,
    }
}

fn rust_ty(s: &str, aliases: &Aliases) -> Ty {
    let s = s.trim();
    if let Some(inner) = s.strip_prefix("Option<").and_then(|r| r.strip_suffix('>')) {
        return rust_ty(inner, aliases);
    }
    for (prefix, is_const) in [("*const ", true), ("*mut ", false)] {
        if let Some(rest) = s.strip_prefix(prefix) {
            let mut t = rust_ty(rest, aliases);
            t.pointee_const.push(is_const);
            return t;
        }
    }
    if let Some(target) = aliases.get(s) {
        return rust_ty(target, aliases);
    }
    if s.starts_with("extern") || s.starts_with("unsafe") {
        let open = s.find("fn(").expect("an extern fn type") + 2;
        let close = matching_paren(s, open);
        let args = split_top(&s[open + 1..close]).iter().map(|p| show(&rust_ty(strip_name(p), aliases))).collect();
        let ret = s[close + 1..].trim().strip_prefix("->").map_or("void".to_string(), |r| show(&rust_ty(r, aliases)));
        return fn_ty(args, ret);
    }
    plain(&rust_base(s.rsplit("::").next().unwrap()))
}

/// Every source file in `src/` but this one, with Unix line ends.
fn sources() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![];
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.extension().is_some_and(|e| e == "rs") && name != "header_check.rs" {
            files.push((name, std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n")));
        }
    }
    files
}

/// `type Name = extern "C" fn(...)` aliases, which exports use for their callbacks.
fn rust_aliases(files: &[(String, String)]) -> Aliases {
    let mut aliases = Aliases::new();
    for (_, text) in files {
        for line in text.lines().map(str::trim) {
            if let Some(rest) = line.strip_prefix("type ").filter(|r| r.contains("extern \"C\" fn")) {
                let (name, target) = rest.split_once('=').unwrap();
                aliases.insert(name.trim().to_string(), target.trim().trim_end_matches(';').to_string());
            }
        }
    }
    aliases
}

struct Sig {
    names: Vec<String>,
    args: Vec<String>,
    ret: String,
}

/// Every `#[no_mangle]` function by name.
fn rust_exports(files: &[(String, String)], aliases: &Aliases) -> BTreeMap<String, Sig> {
    let marker = ["\n#[no", "_mangle]\n"].concat();
    let mut exports = BTreeMap::new();
    let mut attributes = 0;
    for (file, text) in files {
        for (at, _) in text.match_indices(&marker) {
            let rest = &text[at + marker.len()..];
            let fn_at = rest.find("fn df_").unwrap_or_else(|| panic!("{file}: an export without an fn df_")) + 3;
            let open = fn_at + rest[fn_at..].find('(').unwrap();
            let name = rest[fn_at..open].to_string();
            let close = matching_paren(rest, open);
            let params = split_top(&without_line_comments(&rest[open + 1..close]));
            let names = params.iter().map(|p| p.split(':').next().unwrap().trim().to_string()).collect();
            let args = params.iter().map(|p| show(&rust_ty(strip_name(p), aliases))).collect();
            let after = &rest[close + 1..rest.find('{').unwrap()];
            let ret = after.trim().strip_prefix("->").map_or("void".to_string(), |r| show(&rust_ty(r, aliases)));
            assert!(exports.insert(name.clone(), Sig { names, args, ret }).is_none(), "{name} is exported twice");
        }
        // an export written another way (one line, indented, in a mod, #[unsafe(no_mangle)],
        // #[export_name]) would be missed above and so pass unchecked
        attributes += text
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with("#[") && (l.contains("no_mangle") || l.contains("export_name")))
            .count();
    }
    assert_eq!(
        attributes,
        exports.len(),
        "exports must use #[no_mangle] on its own line, so header_check can see them"
    );
    exports
}

/// The body between the braces of the item starting at `from`, which is `{`'s index.
fn braced(s: &str, from: usize) -> &str {
    let mut depth = 0;
    for (i, c) in s.char_indices().skip(from) {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &s[from + 1..i];
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced braces")
}

/// `s` without `//` comments, whole-line or trailing.
fn without_line_comments(s: &str) -> String {
    s.lines().map(|l| l.find("//").map_or(l, |i| &l[..i])).collect::<Vec<_>>().join("\n")
}

/// Every `#[repr(C)]` struct's fields, in order, as (name, type).
fn rust_structs(files: &[(String, String)], aliases: &Aliases) -> BTreeMap<String, Vec<(String, String)>> {
    let mut structs = BTreeMap::new();
    for (_, text) in files {
        for (at, _) in text.match_indices("#[repr(C)]") {
            let rest = &text[at..];
            let s = rest.find("pub struct ").expect("a repr(C) struct") + "pub struct ".len();
            let brace = s + rest[s..].find('{').unwrap();
            let name = rest[s..brace].trim().to_string();
            let fields = split_top(&without_line_comments(braced(rest, brace)))
                .iter()
                .map(|f| {
                    let f = f.trim_start_matches("pub ");
                    let (field, ty) =
                        f.split_once(':').unwrap_or_else(|| panic!("repr(C) struct {name}: no `name: type` in {f:?}"));
                    (field.trim().to_string(), show(&rust_ty(ty, aliases)))
                })
                .collect();
            structs.insert(name, fields);
        }
    }
    structs
}

/// The variants of `enum FrameBuffer` in order.
fn rust_frame_buffer(files: &[(String, String)]) -> Vec<String> {
    let (_, text) = files.iter().find(|(f, _)| f == "frame.rs").unwrap();
    let at = text.find("enum FrameBuffer {").unwrap() + "enum FrameBuffer ".len();
    split_top(&without_line_comments(braced(text, at)))
}

// ---- the C side ----

fn c_base(name: &str) -> String {
    match name {
        "char" | "void" | "bool" => name,
        "uint8_t" => "u8",
        "uint32_t" => "u32",
        "uint64_t" => "u64",
        "int32_t" => "i32",
        "int64_t" => "i64",
        "float" => "f32",
        "double" => "f64",
        "size_t" => "usize",
        n if n.starts_with("DF") => n,
        other => panic!("header_check doesn't know the C type {other}; add it to c_base"),
    }
    .to_string()
}

fn strip_c_comments(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(['/', '#']) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if rest.starts_with("//") || rest.starts_with('#') {
            rest = rest.find('\n').map_or("", |n| &rest[n..]);
        } else if rest.starts_with("/*") {
            rest = &rest[rest.find("*/").expect("an unclosed comment") + 2..];
        } else {
            out.push('/');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

/// Words and `*`s.
fn tokenize(s: &str) -> Vec<String> {
    let (mut tokens, mut cur) = (vec![], String::new());
    for c in s.chars() {
        if c.is_alphanumeric() || c == '_' {
            cur.push(c);
        } else {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            if c == '*' {
                tokens.push("*".into());
            }
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

/// A type from its tokens (no declarator name). `const` binds to what it follows or precedes, so
/// `const uint8_t *const *` is a pointer to a const pointer to const bytes.
fn c_type(tokens: &[String]) -> Ty {
    let (mut consts, mut base) = (vec![false], None);
    for t in tokens {
        match t.as_str() {
            "const" => *consts.last_mut().unwrap() = true,
            "*" => consts.push(false),
            "struct" => {}
            w => {
                assert!(base.replace(w).is_none(), "two type names in {tokens:?}");
            }
        }
    }
    consts.pop(); // the outermost pointer's own constness doesn't matter to a caller
    Ty { base: c_base(base.unwrap_or_else(|| panic!("no type name in {tokens:?}"))), pointee_const: consts }
}

fn c_fn_ty(ret: &str, args: &str) -> Ty {
    let args = if args.trim() == "void" { vec![] } else { split_top(args) };
    fn_ty(args.iter().map(|a| show(&c_declarator(a).1)).collect(), show(&c_type(&tokenize(ret))))
}

/// A parameter or field as (name, type). The name is empty when there is none.
fn c_declarator(text: &str) -> (String, Ty) {
    if let Some(star) = text.find("(*") {
        // a function pointer: `ret (*name)(args)`
        let name_end = star + text[star..].find(')').unwrap();
        let name = text[star + 2..name_end].trim().to_string();
        let args_open = name_end + text[name_end..].find('(').unwrap();
        let args = &text[args_open + 1..matching_paren(text, args_open)];
        return (name, c_fn_ty(&text[..star], args));
    }
    let mut tokens = tokenize(text);
    let words = tokens.iter().filter(|t| !matches!(t.as_str(), "const" | "*" | "struct")).count();
    let name = if words >= 2 { tokens.pop().unwrap() } else { String::new() };
    (name, c_type(&tokens))
}

#[derive(Default)]
struct Header {
    functions: BTreeMap<String, Sig>,
    structs: BTreeMap<String, Vec<(String, String)>>,
    enums: BTreeMap<String, Vec<String>>,
    opaque: Vec<String>,
}

fn parse_header(text: &str) -> Header {
    let mut h = Header::default();
    let (mut stmt, mut depth) = (String::new(), 0);
    for c in strip_c_comments(text).chars() {
        match c {
            '{' if depth == 0 && stmt.trim_start().starts_with("extern") => stmt.clear(), // extern "C" {
            '}' if depth == 0 => {}                                                        // its end
            ';' if depth == 0 => {
                add_statement(&mut h, stmt.trim());
                stmt.clear();
            }
            _ => {
                match c {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
                stmt.push(c);
            }
        }
    }
    assert!(stmt.trim().is_empty(), "header ends inside a statement: {stmt:?}");
    h
}

fn add_statement(h: &mut Header, stmt: &str) {
    if let Some(rest) = stmt.strip_prefix("typedef ") {
        if let Some(open) = rest.find('{') {
            let close = rest.rfind('}').unwrap();
            let name = rest[close + 1..].trim().to_string();
            let body = &rest[open + 1..close];
            if rest.starts_with("enum") {
                h.enums.insert(name, split_top(body));
            } else {
                let fields = body
                    .split(';')
                    .filter(|f| !f.trim().is_empty())
                    .map(|f| {
                        let (field, ty) = c_declarator(f);
                        (field, show(&ty))
                    })
                    .collect();
                h.structs.insert(name, fields);
            }
        } else {
            // typedef struct DFConfig DFConfig
            let words: Vec<&str> = rest.split_whitespace().collect();
            assert!(words.len() == 3 && words[0] == "struct" && words[1] == words[2], "typedef {rest:?}");
            h.opaque.push(words[1].to_string());
        }
        return;
    }
    let open = stmt.find('(').unwrap_or_else(|| panic!("not a declaration: {stmt:?}"));
    let close = matching_paren(stmt, open);
    let mut head = tokenize(&stmt[..open]);
    let name = head.pop().unwrap();
    let params = &stmt[open + 1..close];
    let args = if params.trim() == "void" { vec![] } else { split_top(params) };
    let sig = Sig {
        names: args.iter().map(|a| c_declarator(a).0).collect(),
        args: args.iter().map(|a| show(&c_declarator(a).1)).collect(),
        ret: show(&c_type(&head)),
    };
    assert!(h.functions.insert(name.clone(), sig).is_none(), "{name} is declared twice");
}

// ---- the tests ----

#[test]
fn header_declares_exactly_the_exports_with_the_same_signatures() {
    let files = sources();
    let aliases = rust_aliases(&files);
    let rust = rust_exports(&files, &aliases);
    let header = parse_header(HEADER);
    assert!(!rust.is_empty() && !header.functions.is_empty(), "found no exports or declarations");

    let only_rust: Vec<_> = rust.keys().filter(|n| !header.functions.contains_key(*n)).collect();
    let only_header: Vec<_> = header.functions.keys().filter(|n| !rust.contains_key(*n)).collect();
    assert!(only_rust.is_empty(), "exported but not in the header: {only_rust:?}");
    assert!(only_header.is_empty(), "in the header but not exported: {only_header:?}");

    let mut problems = vec![];
    for (name, c) in &header.functions {
        let r = &rust[name];
        if c.args.len() != r.args.len() {
            problems.push(format!("{name}: the header takes {} arguments, the Rust {}", c.args.len(), r.args.len()));
            continue;
        }
        for (i, (ca, ra)) in c.args.iter().zip(&r.args).enumerate() {
            if ca != ra {
                problems.push(format!("{name}: argument {} is `{ca}` in the header but `{ra}` in the Rust", i + 1));
            }
        }
        // same-typed arguments (two doubles) swapped on one side only differ by name
        for (i, (cn, rn)) in c.names.iter().zip(&r.names).enumerate() {
            // the header says `config_json` where the Rust says `config`: only the suffix differs
            if cn.trim_end_matches("_json") != rn.trim_end_matches("_json") {
                problems.push(format!("{name}: argument {} is `{cn}` in the header but `{rn}` in the Rust", i + 1));
            }
        }
        if c.ret != r.ret {
            problems.push(format!("{name}: returns `{}` in the header but `{}` in the Rust", c.ret, r.ret));
        }
    }
    assert!(problems.is_empty(), "the header and the exports disagree:\n{}", problems.join("\n"));
}

#[test]
fn header_structs_match_the_repr_c_structs_field_for_field() {
    let files = sources();
    let aliases = rust_aliases(&files);
    let rust = rust_structs(&files, &aliases);
    let header = parse_header(HEADER);
    assert_eq!(header.structs, rust, "the header's structs (left) and the repr(C) structs (right)");
    assert!(header.structs.len() >= 3);
}

#[test]
fn every_handle_the_rust_names_is_declared_opaque() {
    let header = parse_header(HEADER);
    let mut handles: Vec<String> =
        ["WallpaperConfig", "EventSchedule", "Bake", "Frame", "DesktopClock", "CloudStore", "FeedStore"].iter().map(|n| rust_base(n)).collect();
    handles.sort();
    let mut declared = header.opaque.clone();
    declared.sort();
    assert_eq!(declared, handles);
}

#[test]
fn the_frame_buffer_selector_keeps_its_order() {
    // df_frame_buffer takes a plain uint32_t, so only this order ties the C enum to the Rust one
    let rust = rust_frame_buffer(&sources());
    let header = parse_header(HEADER);
    let want: Vec<String> =
        rust.iter().map(|v| format!("DFFrame{}", if v == "Frame" { "Params" } else { v.as_str() })).collect();
    assert_eq!(header.enums["DFFrameBuffer"], want);
}

/// The ABI the Swift and C side compile against, on the 64-bit targets the apps run on.
#[cfg(target_pointer_width = "64")]
#[test]
fn repr_c_layouts_are_pinned() {
    use std::mem::{align_of, offset_of, size_of};

    use crate::clouds::{DFBuffer, DFCloudFrame, DFCloudMoment, DFFetch};
    use crate::frame::{DFBytes, DFFrameInput, DFMotion};
    use crate::schedule::DFCalendar;

    assert_eq!((size_of::<DFBytes>(), align_of::<DFBytes>()), (16, 8));
    assert_eq!((offset_of!(DFBytes, data), offset_of!(DFBytes, size)), (0, 8));

    assert_eq!((size_of::<DFFrameInput>(), align_of::<DFFrameInput>()), (96, 8));
    assert_eq!(
        [offset_of!(DFFrameInput, size), offset_of!(DFFrameInput, elapsed), offset_of!(DFFrameInput, clock_base),
         offset_of!(DFFrameInput, width), offset_of!(DFFrameInput, height), offset_of!(DFFrameInput, events),
         offset_of!(DFFrameInput, demo_ids), offset_of!(DFFrameInput, demo_starts), offset_of!(DFFrameInput, demo_count),
         offset_of!(DFFrameInput, orbit_time), offset_of!(DFFrameInput, wall_clock),
         offset_of!(DFFrameInput, earth_time_lapse), offset_of!(DFFrameInput, bloom_on), offset_of!(DFFrameInput, calm)],
        [0, 8, 16, 24, 28, 32, 40, 48, 56, 64, 72, 80, 88, 89]
    );

    assert_eq!((size_of::<DFMotion>(), align_of::<DFMotion>()), (16, 8));
    assert_eq!([offset_of!(DFMotion, rate), offset_of!(DFMotion, calm), offset_of!(DFMotion, still)], [0, 8, 9]);
    assert_eq!((size_of::<DFBuffer>(), align_of::<DFBuffer>()), (16, 8));
    assert_eq!((offset_of!(DFBuffer, data), offset_of!(DFBuffer, size)), (0, 8));

    assert_eq!((size_of::<DFFetch>(), align_of::<DFFetch>()), (24, 8));
    assert_eq!([offset_of!(DFFetch, ctx), offset_of!(DFFetch, get), offset_of!(DFFetch, release)], [0, 8, 16]);

    assert_eq!((size_of::<DFCloudFrame>(), align_of::<DFCloudFrame>()), (16, 8));
    assert_eq!([offset_of!(DFCloudFrame, layer), offset_of!(DFCloudFrame, source), offset_of!(DFCloudFrame, t)], [0, 4, 8]);
    assert_eq!((size_of::<DFCloudMoment>(), align_of::<DFCloudMoment>()), (56, 8));
    assert_eq!(
        [offset_of!(DFCloudMoment, a), offset_of!(DFCloudMoment, b), offset_of!(DFCloudMoment, flow), offset_of!(DFCloudMoment, fraction)],
        [0, 16, 32, 48]
    );

    assert_eq!((size_of::<DFCalendar>(), align_of::<DFCalendar>()), (32, 8));
    assert_eq!(
        [offset_of!(DFCalendar, ctx), offset_of!(DFCalendar, local_day), offset_of!(DFCalendar, start), offset_of!(DFCalendar, describe)],
        [0, 8, 16, 24]
    );
}
