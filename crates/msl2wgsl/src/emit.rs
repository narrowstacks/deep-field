//! Type-checks the Metal tree and writes WGSL, one module at a time: each module holds the
//! functions its entry points reach, with every implicit conversion and scalar splat Metal does
//! for us written out, resource parameters turned into the module's globals, `thread` references
//! into pointers, and the statements WGSL lacks (ternaries with side effects, swizzle assignment,
//! `x++` inside an expression) rewritten into ones it has.

use crate::ast::*;
use std::collections::{BTreeMap, HashMap, HashSet};

pub struct Program {
    pub structs: Vec<StructDef>,
    pub funcs: Vec<Func>,
    pub globals: Vec<Global>,
    pub file_names: Vec<String>,
}

/// One WGSL module: its entry points, the hand-written bindings it's joined with, and how the
/// entry points' Metal resource parameters map onto those bindings.
pub struct ModuleSpec {
    pub name: &'static str,
    pub entries: &'static [&'static str],
    /// Metal globals the bindings declare (blueNoise64, a storage buffer on Windows)
    pub externals: &'static [&'static str],
    /// (entry point, Metal parameter, WGSL global) where the names differ
    pub renames: &'static [(&'static str, &'static str, &'static str)],
    /// (kernel, workgroup size, early-return condition added before the body). A kernel's grid
    /// is rounded up to whole workgroups, where Metal dispatches exact threads.
    pub kernels: &'static [(&'static str, (u32, u32), Option<&'static str>)],
}

type R<T> = Result<T, String>;

// ---------- types ----------

fn sc_name(s: Sc) -> &'static str {
    match s {
        Sc::Bool => "bool",
        Sc::I32 => "i32",
        Sc::U32 => "u32",
        Sc::F32 => "f32",
    }
}

pub fn ty_name(t: &Type) -> String {
    match t {
        Type::Void => "void".into(),
        Type::Scalar(s) => sc_name(*s).into(),
        Type::Vector(s, n) => format!("vec{n}<{}>", sc_name(*s)),
        Type::Struct(n) => wname(n),
        Type::Array(e, Some(n)) => format!("array<{}, {n}>", ty_name(e)),
        Type::Array(e, None) => format!("array<{}>", ty_name(e)),
        Type::Texture { .. } => "texture".into(),
        Type::Sampler => "sampler".into(),
    }
}

fn array_type(base: &Type, dims: &[Option<usize>], init: Option<&Expr>) -> R<Type> {
    let mut t = base.clone();
    // innermost dimension last
    let mut lens = Vec::new();
    let mut cur = init;
    for d in dims {
        let n = match (d, cur) {
            (Some(n), _) => *n,
            (None, Some(Expr::List(items))) => items.len(),
            _ => return Err("an array without a size needs an initializer".into()),
        };
        lens.push(n);
        cur = match cur {
            Some(Expr::List(items)) => items.first(),
            _ => None,
        };
    }
    for n in lens.iter().rev() {
        t = Type::Array(Box::new(t), Some(*n));
    }
    Ok(t)
}

const RESERVED: &[&str] = &[
    "alias", "break", "case", "const", "const_assert", "continue", "continuing", "default", "diagnostic", "discard", "else", "enable", "false",
    "fn", "for", "if", "let", "loop", "override", "requires", "return", "struct", "switch", "true", "var", "while", "NULL", "Self", "abstract",
    "active", "alignas", "alignof", "as", "asm", "asm_fragment", "async", "attribute", "auto", "await", "become", "binding_array", "cast",
    "catch", "class", "co_await", "co_return", "co_yield", "coherent", "column_major", "common", "compile", "compile_fragment", "concept",
    "const_cast", "consteval", "constexpr", "constinit", "crate", "debugger", "decltype", "delete", "demote", "demote_to_helper", "do",
    "dynamic_cast", "enum", "explicit", "export", "extends", "extern", "external", "fallthrough", "filter", "final", "finally", "friend",
    "from", "fxgroup", "get", "goto", "groupshared", "highp", "impl", "implements", "import", "inline", "instanceof", "interface", "layout",
    "lowp", "macro", "macro_rules", "match", "mediump", "meta", "mod", "module", "move", "mut", "mutable", "namespace", "new", "nil",
    "noexcept", "noinline", "nointerpolation", "noperspective", "null", "nullptr", "of", "operator", "package", "packoffset", "partition",
    "pass", "patch", "pixelfragment", "precise", "precision", "premerge", "priv", "protected", "pub", "public", "readonly", "ref",
    "regardless", "register", "reinterpret_cast", "require", "resource", "restrict", "self", "set", "shared", "sizeof", "smooth", "snorm",
    "static", "static_assert", "static_cast", "std", "subroutine", "super", "target", "template", "this", "thread_local", "throw", "trait",
    "try", "type", "typedef", "typeid", "typename", "typeof", "union", "unless", "unorm", "unsafe", "unsized", "use", "using", "varying",
    "virtual", "volatile", "wgsl", "where", "with", "writeonly", "yield", "sample", "array", "ptr", "bitcast", "f32", "i32", "u32", "f16",
    "vec2", "vec3", "vec4", "mat2x2", "mat3x3", "mat4x4", "atomic", "sampler", "texture_2d", "uniform", "storage", "private", "function",
    "workgroup", "read", "write", "read_write", "out", "inout", "in_",
];

/// A Metal name as a WGSL identifier: words WGSL reserves get a trailing underscore.
pub fn wname(n: &str) -> String {
    if RESERVED.contains(&n) {
        format!("{n}_")
    } else {
        n.to_string()
    }
}

// ---------- values ----------

/// A translated expression: its WGSL text, Metal type, and how tightly it binds (for parentheses).
#[derive(Clone, Debug)]
struct V {
    s: String,
    ty: Type,
    prec: u8,
    /// an integer literal without a suffix, which can be written as any number type
    lit_int: bool,
    /// a float literal, which can be written as an f32 without a conversion
    lit_float: bool,
}

const P_PRIMARY: u8 = 12;
const P_UNARY: u8 = 11;

impl V {
    fn new(s: String, ty: Type, prec: u8) -> V {
        V { s, ty, prec, lit_int: false, lit_float: false }
    }
    fn wrapped(&self) -> String {
        if self.prec >= P_UNARY {
            self.s.clone()
        } else {
            format!("({})", self.s)
        }
    }
}

fn bin_prec(op: &str) -> u8 {
    match op {
        "||" => 1,
        "&&" => 2,
        "|" => 3,
        "^" => 4,
        "&" => 5,
        "==" | "!=" => 6,
        "<" | ">" | "<=" | ">=" => 7,
        "<<" | ">>" => 8,
        "+" | "-" => 9,
        "*" | "/" | "%" => 10,
        _ => 0,
    }
}

/// Whether a child of a binary operator needs parentheses in WGSL, which (unlike C) won't mix
/// bitwise, shift, logical or comparison operators without them.
fn needs_parens(parent: &str, child: &V, right: bool, child_op: Option<&str>) -> bool {
    let l = bin_prec(parent);
    let c = child.prec;
    if c >= P_UNARY {
        return false;
    }
    if c < l || (c == l && right) {
        return true;
    }
    let same_op = child_op == Some(parent);
    match l {
        3 | 4 | 5 => !(same_op && !right),
        8 => true,
        1 | 2 => !same_op,
        6 | 7 => true,
        _ => false,
    }
}

fn float_text(n: &str) -> String {
    let mut s = n.trim_end_matches(['f', 'F', 'h']).to_string();
    if s.starts_with('.') {
        s.insert(0, '0');
    }
    if s.ends_with('.') {
        s.push('0');
    }
    if !s.contains('.') && !s.contains('e') && !s.contains('E') {
        s.push_str(".0");
    }
    s
}

fn literal(n: &str) -> V {
    let lower = n.to_ascii_lowercase();
    if lower.starts_with("0x") {
        let u = lower.ends_with('u');
        let digits = lower.trim_end_matches('u');
        let s = if u { format!("{digits}u") } else { digits.to_string() };
        let mut v = V::new(s, Type::Scalar(if u { Sc::U32 } else { Sc::I32 }), P_PRIMARY);
        v.lit_int = !u;
        return v;
    }
    let is_float = lower.contains('.') || lower.contains('e') || lower.ends_with('f') || lower.ends_with('h');
    if is_float {
        let mut v = V::new(float_text(n), Type::Scalar(Sc::F32), P_PRIMARY);
        v.lit_float = true;
        return v;
    }
    if lower.ends_with('u') {
        return V::new(format!("{}u", lower.trim_end_matches('u')), Type::Scalar(Sc::U32), P_PRIMARY);
    }
    let mut v = V::new(lower, Type::Scalar(Sc::I32), P_PRIMARY);
    v.lit_int = true;
    v
}

/// The value converted to type `t`: literals rewritten, scalars converted or splatted.
fn conv(v: &V, t: &Type) -> R<V> {
    if &v.ty == t {
        return Ok(v.clone());
    }
    match (&v.ty, t) {
        (Type::Scalar(_), Type::Scalar(to)) => {
            if v.lit_int {
                let body = v.s.trim_start_matches('-');
                let neg = v.s.starts_with('-');
                let text = match to {
                    Sc::F32 => format!("{body}.0"),
                    Sc::U32 if !neg => format!("{body}u"),
                    Sc::I32 => body.to_string(),
                    _ => return Ok(V::new(format!("{}({})", sc_name(*to), v.s), t.clone(), P_PRIMARY)),
                };
                let mut out = V::new(if neg { format!("-{text}") } else { text }, t.clone(), if neg { P_UNARY } else { P_PRIMARY });
                out.lit_float = *to == Sc::F32;
                return Ok(out);
            }
            if *to == Sc::Bool {
                let zero = conv(&literal("0"), &v.ty)?;
                return Ok(V::new(format!("{} != {}", v.s_for_cmp(), zero.s), t.clone(), 6));
            }
            Ok(V::new(format!("{}({})", sc_name(*to), v.s), t.clone(), P_PRIMARY))
        }
        (Type::Scalar(_), Type::Vector(to, n)) => {
            let e = conv(v, &Type::Scalar(*to))?;
            Ok(V::new(format!("vec{n}<{}>({})", sc_name(*to), e.s), t.clone(), P_PRIMARY))
        }
        (Type::Vector(_, a), Type::Vector(to, b)) if a == b => Ok(V::new(format!("vec{b}<{}>({})", sc_name(*to), v.s), t.clone(), P_PRIMARY)),
        _ => Err(format!("can't convert {} ({}) to {}", v.s, ty_name(&v.ty), ty_name(t))),
    }
}

impl V {
    fn s_for_cmp(&self) -> String {
        if self.prec > 6 {
            self.s.clone()
        } else {
            format!("({})", self.s)
        }
    }
}

fn rank(s: Sc) -> u8 {
    match s {
        Sc::Bool => 0,
        Sc::I32 => 1,
        Sc::U32 => 2,
        Sc::F32 => 3,
    }
}

/// C's usual arithmetic conversions on element types; an unsuffixed integer literal takes the
/// other side's type.
fn common_sc(a: &V, b: &V) -> Sc {
    let (sa, sb) = (a.ty.sc().unwrap_or(Sc::F32), b.ty.sc().unwrap_or(Sc::F32));
    if a.lit_int && !b.lit_int {
        return if sb == Sc::Bool { Sc::I32 } else { sb };
    }
    if b.lit_int && !a.lit_int {
        return if sa == Sc::Bool { Sc::I32 } else { sa };
    }
    let s = if rank(sa) >= rank(sb) { sa } else { sb };
    if s == Sc::Bool {
        Sc::I32
    } else {
        s
    }
}

fn swizzle_index(c: char) -> Option<usize> {
    match c {
        'x' | 'r' => Some(0),
        'y' | 'g' => Some(1),
        'z' | 'b' => Some(2),
        'w' | 'a' => Some(3),
        _ => None,
    }
}

// ---------- samplers ----------

/// What a `constexpr sampler` becomes: one of the samplers the bindings declare.
#[derive(Clone, Debug)]
struct SamplerUse {
    /// the WGSL sampler global
    global: &'static str,
    /// a mip filter, so `sample` without `level()` picks the level itself
    mip: bool,
    /// `coord::pixel`: coordinates in texels
    pixel: bool,
}

/// Maps a `constexpr sampler`'s properties onto one of the three samplers the bindings declare
/// (crates/render-wgpu/src/renderer.rs). Anything those can't reproduce is an error, so a new kind of
/// sampler can't quietly read with the wrong filtering or addressing on Windows.
fn sampler_use(args: &[String]) -> R<SamplerUse> {
    let mut filter = None;
    let mut mip = false;
    // Metal's defaults: clamp to edge on both axes
    let (mut s, mut t) = ("clamp_to_edge", "clamp_to_edge");
    let mut pixel = false;
    for a in args {
        let (key, value) = a.split_once("::").ok_or(format!("sampler property {a} isn't one the translator knows"))?;
        match (key, value) {
            ("filter", v) => filter = Some(v.to_string()),
            ("mip_filter", "linear") => mip = true,
            ("mip_filter", "none") => mip = false,
            ("address", v @ ("clamp_to_edge" | "repeat" | "mirrored_repeat")) => (s, t) = (v, v),
            ("s_address", v @ ("clamp_to_edge" | "repeat" | "mirrored_repeat")) => s = v,
            ("t_address", v @ ("clamp_to_edge" | "repeat" | "mirrored_repeat")) => t = v,
            ("coord", "pixel") => pixel = true,
            ("coord", "normalized") => pixel = false,
            _ => return Err(format!("sampler property {a} has no matching sampler in the bindings")),
        }
    }
    if filter.as_deref() != Some("linear") {
        // Metal's default filter is nearest; every sampler the bindings declare is linear
        return Err("a sampler needs filter::linear (the bindings have no nearest sampler)".into());
    }
    let global = match (s, t, mip) {
        ("clamp_to_edge", "clamp_to_edge", false) => "linearClamp",
        ("repeat", "clamp_to_edge", _) => "mipRepeat",
        ("mirrored_repeat", "mirrored_repeat", false) => "mirrored",
        _ => {
            let m = if mip { ", mip_filter::linear" } else { "" };
            return Err(format!("no sampler in the bindings has s_address::{s}, t_address::{t}{m}"));
        }
    };
    Ok(SamplerUse { global, mip, pixel })
}

/// How many arguments a Metal builtin takes; a call with any other count is an error rather than
/// extra arguments silently dropped.
fn builtin_arity(n: &str) -> Option<usize> {
    Some(match n {
        "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sinh" | "cosh" | "tanh" | "exp" | "exp2" | "log" | "log2" | "sqrt" | "rsqrt"
        | "floor" | "ceil" | "fract" | "trunc" | "round" | "rint" | "saturate" | "radians" | "degrees" | "dfdx" | "dfdy" | "fwidth" | "abs"
        | "sign" | "length" | "length_squared" | "normalize" | "all" | "any" => 1,
        "dot" | "distance" | "cross" | "reflect" | "pow" | "atan2" | "min" | "max" | "step" | "fmod" => 2,
        "clamp" | "fma" | "smoothstep" | "mix" | "select" => 3,
        _ => return None,
    })
}

// ---------- the generator ----------

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct InstKey {
    func: usize,
    /// resource parameter index -> global name
    res: Vec<(usize, String)>,
    /// pointer parameter index -> pointee type (for `thread const T*`, the caller's array)
    ptrs: Vec<(usize, String)>,
}

#[derive(Clone, Debug)]
enum Kind {
    Value,
    /// a `ptr<function, T>` parameter: read and written through `*`
    Ptr,
    /// a resource: the WGSL global it stands for
    Global(String),
}

#[derive(Clone, Debug)]
struct Var {
    ty: Type,
    kind: Kind,
    w: String,
}

struct Ctx {
    scopes: Vec<HashMap<String, Var>>,
    samplers: HashMap<String, SamplerUse>,
    ret: Type,
    assigned: HashSet<String>,
    /// statements an expression needs run before the statement it's in
    pre: Vec<String>,
    /// whether `pre` may be used here (not in loop conditions or short-circuited operands)
    can_hoist: bool,
    indent: usize,
    fragment: bool,
}

impl Ctx {
    fn lookup(&self, n: &str) -> Option<&Var> {
        self.scopes.iter().rev().find_map(|s| s.get(n))
    }
    fn declare(&mut self, n: &str, v: Var) {
        self.scopes.last_mut().unwrap().insert(n.to_string(), v);
    }
}

pub struct Gen<'p> {
    prog: &'p Program,
    spec: &'p ModuleSpec,
    by_name: HashMap<String, Vec<usize>>,
    struct_idx: HashMap<String, usize>,
    globals: HashMap<String, usize>,
    instances: BTreeMap<InstKey, String>,
    queue: Vec<InstKey>,
    out: Vec<((usize, usize), String)>,
    used_globals: HashSet<String>,
    tmp: usize,
    /// the function being written, for error messages
    current: String,
    refs: Refs,
    /// the Metal line of the statement being written, for error messages
    line: usize,
    /// helper functions the module needs (Metal builtins WGSL lacks), by name
    helpers: BTreeMap<String, String>,
}

pub fn generate(prog: &Program, spec: &ModuleSpec) -> R<String> {
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, f) in prog.funcs.iter().enumerate() {
        by_name.entry(f.name.clone()).or_default().push(i);
    }
    let mut g = Gen {
        prog,
        spec,
        by_name,
        struct_idx: prog.structs.iter().enumerate().map(|(i, s)| (s.name.clone(), i)).collect(),
        globals: prog.globals.iter().enumerate().map(|(i, s)| (s.name.clone(), i)).collect(),
        instances: BTreeMap::new(),
        queue: Vec::new(),
        out: Vec::new(),
        used_globals: HashSet::new(),
        tmp: 0,
        current: String::new(),
        line: 0,
        helpers: BTreeMap::new(),
        refs: prog
            .funcs
            .iter()
            .fold(Refs::new(), |mut m, f| {
                let e = m.entry(f.name.clone()).or_default();
                e.extend(f.params.iter().enumerate().filter(|(_, p)| p.pass == Pass::Thread).map(|(k, _)| k));
                m
            }),
    };
    for (e, p, _) in spec.renames {
        let f = spec.entries.contains(e).then(|| g.by_name.get(*e)).flatten().map(|v| &prog.funcs[v[0]]);
        if !f.is_some_and(|f| f.params.iter().any(|q| q.name == *p && q.pass == Pass::Resource)) {
            return Err(format!("{}: the rename of {e}'s {p} matches no resource parameter of an entry point", spec.name));
        }
    }
    for e in spec.entries {
        let fi = *g.by_name.get(*e).and_then(|v| v.first()).ok_or(format!("{}: no entry point {e}", spec.name))?;
        let f = &prog.funcs[fi];
        let mut res = Vec::new();
        for (k, p) in f.params.iter().enumerate() {
            if p.pass == Pass::Resource {
                let global = spec.renames.iter().find(|(en, pn, _)| en == e && *pn == p.name).map_or(p.name.as_str(), |r| r.2);
                res.push((k, global.to_string()));
            }
        }
        let key = InstKey { func: fi, res, ptrs: vec![] };
        g.instances.insert(key.clone(), e.to_string());
        g.queue.push(key);
    }
    while let Some(k) = g.queue.pop() {
        let name = g.instances[&k].clone();
        let f = &prog.funcs[k.func];
        g.current = format!("{}:{} {}", prog.file_names.get(f.file).map_or("?", |s| s.as_str()), f.line, f.name);
        g.line = f.line;
        let text = g.function(&k, &name).map_err(|e| {
            let file = prog.file_names.get(f.file).map_or("?", |s| s.as_str());
            format!("{file}:{} (in {}, module {}): {e}", g.line, f.name, spec.name)
        })?;
        g.out.push(((f.file, f.line), text));
    }
    g.out.sort_by(|a, b| a.0.cmp(&b.0));

    let mut s = String::new();
    for st in &prog.structs {
        s.push_str(&format!("struct {} {{\n", wname(&st.name)));
        for f in &st.fields {
            let attr = if f.attr.as_deref() == Some("position") { "@builtin(position) " } else { "" };
            s.push_str(&format!("    {attr}{}: {},\n", wname(&f.name), ty_name(&f.ty)));
        }
        s.push_str("}\n\n");
    }
    let mut used: Vec<usize> = g.used_globals.iter().map(|n| g.globals[n]).collect();
    used.sort();
    for gi in used {
        s.push_str(&g.global_text(&prog.globals[gi])?);
        s.push('\n');
    }
    s.push('\n');
    for h in g.helpers.values() {
        s.push_str(h);
        s.push('\n');
    }
    for (_, f) in &g.out {
        s.push_str(f);
        s.push('\n');
    }
    Ok(s)
}

impl<'p> Gen<'p> {
    fn tmp(&mut self) -> String {
        self.tmp += 1;
        format!("_t{}", self.tmp)
    }

    fn global_text(&mut self, g: &Global) -> R<String> {
        let ty = array_type(&g.ty, &g.dims, Some(&g.init))?;
        let mut ctx = self.empty_ctx();
        let v = self.init_value(&mut ctx, &g.init, &ty)?;
        if g.dims.is_empty() {
            Ok(format!("const {}: {} = {};", wname(&g.name), ty_name(&ty), v))
        } else {
            // private, not const: these tables are indexed with values known only at run time
            Ok(format!("var<private> {}: {} = {};", wname(&g.name), ty_name(&ty), v))
        }
    }

    fn empty_ctx(&self) -> Ctx {
        Ctx {
            scopes: vec![HashMap::new()],
            samplers: HashMap::new(),
            ret: Type::Void,
            assigned: HashSet::new(),
            pre: vec![],
            can_hoist: false,
            indent: 1,
            fragment: false,
        }
    }

    fn function(&mut self, key: &InstKey, name: &str) -> R<String> {
        let f = &self.prog.funcs[key.func];
        let mut ctx = self.empty_ctx();
        ctx.ret = f.ret.clone();
        ctx.fragment = matches!(f.stage, Stage::Fragment);
        collect_assigned_stmts(&f.body, &mut ctx.assigned, &self.refs);
        let mut params = Vec::new();
        let mut prologue = Vec::new();
        let mut builtin_gid = None;
        for (k, p) in f.params.iter().enumerate() {
            if let Some((_, g)) = key.res.iter().find(|(i, _)| *i == k) {
                let ty = if p.pointer { Type::Array(Box::new(p.ty.clone()), None) } else { p.ty.clone() };
                ctx.declare(&p.name, Var { ty, kind: Kind::Global(g.clone()), w: g.clone() });
                continue;
            }
            match p.attr.as_deref() {
                Some("stage_in") => {
                    params.push(format!("{}: {}", wname(&p.name), ty_name(&p.ty)));
                    ctx.declare(&p.name, Var { ty: p.ty.clone(), kind: Kind::Value, w: wname(&p.name) });
                    continue;
                }
                Some("thread_position_in_grid") => {
                    builtin_gid = Some(p.name.clone());
                    ctx.declare(&p.name, Var { ty: p.ty.clone(), kind: Kind::Value, w: wname(&p.name) });
                    continue;
                }
                Some("vertex_id") => {
                    params.push(format!("@builtin(vertex_index) {}: u32", wname(&p.name)));
                    ctx.declare(&p.name, Var { ty: p.ty.clone(), kind: Kind::Value, w: wname(&p.name) });
                    continue;
                }
                Some(a) if !a.starts_with("texture") && !a.starts_with("buffer") => return Err(format!("unsupported parameter attribute {a}")),
                _ => {}
            }
            match p.pass {
                Pass::Thread => {
                    let pointee = match key.ptrs.iter().find(|(i, _)| *i == k) {
                        Some((_, t)) => t.clone(),
                        None => ty_name(&p.ty),
                    };
                    let ty = if p.pointer { parse_array_name(&pointee, &p.ty) } else { p.ty.clone() };
                    params.push(format!("{}: ptr<function, {}>", wname(&p.name), pointee));
                    ctx.declare(&p.name, Var { ty, kind: Kind::Ptr, w: wname(&p.name) });
                }
                Pass::Value => {
                    let w = wname(&p.name);
                    if ctx.assigned.contains(&p.name) {
                        params.push(format!("{w}_in: {}", ty_name(&p.ty)));
                        prologue.push(format!("    var {w} = {w}_in;"));
                    } else {
                        params.push(format!("{w}: {}", ty_name(&p.ty)));
                    }
                    ctx.declare(&p.name, Var { ty: p.ty.clone(), kind: Kind::Value, w });
                }
                Pass::Resource => return Err(format!("resource parameter {} has no binding", p.name)),
            }
        }
        let mut head = String::new();
        let src = format!("// {}:{}\n", self.prog.file_names.get(f.file).map_or("?", |s| s.as_str()), f.line);
        head.push_str(&src);
        match f.stage {
            Stage::Fragment => head.push_str(&format!("@fragment\nfn {name}({}) -> @location(0) vec4<f32> {{\n", params.join(", "))),
            Stage::Vertex => head.push_str(&format!("@vertex\nfn {name}({}) -> {} {{\n", params.join(", "), ty_name(&f.ret))),
            Stage::Kernel => {
                // no default: the grid is rounded up to whole workgroups, so each kernel states its
                // size and whether it needs a bounds check in MODULES
                let (wg, bounds) = self
                    .spec
                    .kernels
                    .iter()
                    .find(|k| k.0 == f.name)
                    .map(|k| (k.1, k.2))
                    .ok_or(format!("kernel {} has no workgroup size in MODULES", f.name))?;
                let gid = builtin_gid.clone().ok_or("a kernel needs thread_position_in_grid")?;
                head.push_str(&format!(
                    "@compute @workgroup_size({}, {})\nfn {name}(@builtin(global_invocation_id) {gid}3: vec3<u32>) {{\n    let {gid} = {gid}3.xy;\n",
                    wg.0, wg.1
                ));
                if let Some(b) = bounds {
                    head.push_str(&format!("    if ({b}) {{ return; }}\n"));
                }
            }
            Stage::Plain => {
                let ret = if f.ret == Type::Void { String::new() } else { format!(" -> {}", ty_name(&f.ret)) };
                head.push_str(&format!("fn {name}({}){ret} {{\n", params.join(", ")));
            }
        }
        for l in prologue {
            head.push_str(&l);
            head.push('\n');
        }
        let mut lines = Vec::new();
        ctx.scopes.push(HashMap::new());
        for st in &f.body {
            self.stmt(&mut ctx, st, &mut lines)?;
        }
        for l in lines {
            head.push_str(&l);
            head.push('\n');
        }
        head.push_str("}\n");
        Ok(head)
    }

    // ---------- statements ----------

    fn line(ctx: &Ctx, s: &str) -> String {
        format!("{}{}", "    ".repeat(ctx.indent), s)
    }

    fn flush(ctx: &mut Ctx, out: &mut Vec<String>) {
        let pre = std::mem::take(&mut ctx.pre);
        for p in pre {
            out.push(Self::line(ctx, &p));
        }
    }

    fn body(&mut self, ctx: &mut Ctx, s: &Stmt, out: &mut Vec<String>) -> R<()> {
        ctx.indent += 1;
        ctx.scopes.push(HashMap::new());
        match s {
            Stmt::Block(v) => {
                for st in v {
                    self.stmt(ctx, st, out)?;
                }
            }
            other => self.stmt(ctx, other, out)?,
        }
        ctx.scopes.pop();
        ctx.indent -= 1;
        Ok(())
    }

    fn stmt(&mut self, ctx: &mut Ctx, s: &Stmt, out: &mut Vec<String>) -> R<()> {
        ctx.can_hoist = true;
        match s {
            Stmt::Decl { line, .. } | Stmt::Expr(_, line) | Stmt::If(.., line) | Stmt::For { line, .. } | Stmt::While(.., line)
            | Stmt::DoWhile(.., line) | Stmt::Switch(.., line) | Stmt::Return(_, line) | Stmt::Sampler { line, .. } => self.line = *line,
            _ => {}
        }
        match s {
            Stmt::Empty => {}
            Stmt::Block(v) => {
                out.push(Self::line(ctx, "{"));
                self.body(ctx, &Stmt::Block(v.clone()), out)?;
                out.push(Self::line(ctx, "}"));
            }
            Stmt::Sampler { name, args, .. } => {
                let u = sampler_use(args)?;
                ctx.samplers.insert(name.clone(), u);
            }
            Stmt::Decl { ty, konst, vars, .. } => {
                for d in vars {
                    let t = if d.dims.is_empty() { ty.clone() } else { array_type(ty, &d.dims, d.init.as_ref())? };
                    let w = self.local_name(ctx, &d.name);
                    let is_var = !konst && (ctx.assigned.contains(&d.name) || d.init.is_none() || !d.dims.is_empty());
                    let text = match &d.init {
                        Some(init) => {
                            let v = self.init_value(ctx, init, &t)?;
                            format!("{} {w} = {v};", if is_var { "var" } else { "let" })
                        }
                        None => match self.struct_defaults(&t)? {
                            Some(v) => format!("var {w} = {v};"),
                            None => format!("var {w}: {};", ty_name(&t)),
                        },
                    };
                    Self::flush(ctx, out);
                    out.push(Self::line(ctx, &text));
                    ctx.declare(&d.name, Var { ty: t, kind: Kind::Value, w });
                }
            }
            Stmt::Expr(e, _) => {
                let text = self.expr_stmt(ctx, e)?;
                Self::flush(ctx, out);
                if !text.is_empty() {
                    out.push(Self::line(ctx, &text));
                }
            }
            Stmt::If(c, then, els, _) => {
                let cv = self.expr(ctx, c)?;
                let cs = conv(&cv, &Type::Scalar(Sc::Bool))?.s;
                Self::flush(ctx, out);
                out.push(Self::line(ctx, &format!("if ({cs}) {{")));
                self.body(ctx, then, out)?;
                let mut tail = els.as_deref();
                while let Some(e) = tail {
                    match e {
                        Stmt::If(c2, then2, els2, _) => {
                            ctx.can_hoist = true;
                            let cv = self.expr(ctx, c2)?;
                            if !ctx.pre.is_empty() {
                                // the condition needs statements first: nest it
                                ctx.pre.clear();
                                out.push(Self::line(ctx, "} else {"));
                                self.body(ctx, e, out)?;
                                tail = None;
                                continue;
                            }
                            let cs = conv(&cv, &Type::Scalar(Sc::Bool))?.s;
                            out.push(Self::line(ctx, &format!("}} else if ({cs}) {{")));
                            self.body(ctx, then2, out)?;
                            tail = els2.as_deref();
                        }
                        other => {
                            out.push(Self::line(ctx, "} else {"));
                            self.body(ctx, other, out)?;
                            tail = None;
                        }
                    }
                }
                out.push(Self::line(ctx, "}"));
            }
            Stmt::For { init, cond, step, body, .. } => {
                ctx.scopes.push(HashMap::new());
                let mut extra_block = false;
                let init_text = match init.as_deref() {
                    None => String::new(),
                    Some(Stmt::Decl { ty, vars, konst, line }) if vars.len() > 1 => {
                        // several variables: all but the last before the loop, in a block
                        extra_block = true;
                        out.push(Self::line(ctx, "{"));
                        ctx.indent += 1;
                        let (last, rest) = vars.split_last().unwrap();
                        self.stmt(ctx, &Stmt::Decl { ty: ty.clone(), konst: *konst, vars: rest.to_vec(), line: *line }, out)?;
                        let mut v = Vec::new();
                        self.stmt(ctx, &Stmt::Decl { ty: ty.clone(), konst: *konst, vars: vec![last.clone()], line: *line }, &mut v)?;
                        v.last().unwrap().trim().trim_end_matches(';').to_string()
                    }
                    Some(st) => {
                        let mut v = Vec::new();
                        self.stmt(ctx, st, &mut v)?;
                        if v.len() != 1 {
                            return Err("a for loop's initializer must be one statement".into());
                        }
                        v[0].trim().trim_end_matches(';').to_string()
                    }
                };
                ctx.can_hoist = false;
                let cond_text = match cond {
                    Some(c) => {
                        let cv = self.expr(ctx, c)?;
                        conv(&cv, &Type::Scalar(Sc::Bool))?.s
                    }
                    None => String::new(),
                };
                let mut steps = Vec::new();
                for st in step {
                    let t = self.expr_stmt(ctx, st)?;
                    if !ctx.pre.is_empty() {
                        return Err("a for loop's step can't need statements first".into());
                    }
                    steps.push(t.trim_end_matches(';').to_string());
                }
                if steps.len() > 1 {
                    return Err("a for loop with several steps isn't supported".into());
                }
                out.push(Self::line(ctx, &format!("for ({init_text}; {cond_text}; {}) {{", steps.join(""))));
                self.body(ctx, body, out)?;
                out.push(Self::line(ctx, "}"));
                if extra_block {
                    ctx.indent -= 1;
                    out.push(Self::line(ctx, "}"));
                }
                ctx.scopes.pop();
            }
            Stmt::While(c, body, _) => {
                ctx.can_hoist = false;
                let cv = self.expr(ctx, c)?;
                let cs = conv(&cv, &Type::Scalar(Sc::Bool))?.s;
                out.push(Self::line(ctx, &format!("while ({cs}) {{")));
                self.body(ctx, body, out)?;
                out.push(Self::line(ctx, "}"));
            }
            Stmt::DoWhile(body, c, _) => {
                out.push(Self::line(ctx, "loop {"));
                self.body(ctx, body, out)?;
                ctx.can_hoist = false;
                let cv = self.expr(ctx, c)?;
                let cs = conv(&cv, &Type::Scalar(Sc::Bool))?;
                out.push(Self::line(ctx, &format!("    continuing {{ break if !({}); }}", cs.s)));
                out.push(Self::line(ctx, "}"));
            }
            Stmt::Switch(e, cases, _) => {
                let ev = self.expr(ctx, e)?;
                Self::flush(ctx, out);
                out.push(Self::line(ctx, &format!("switch ({}) {{", ev.s)));
                let mut labels: Vec<String> = Vec::new();
                for (k, (vals, body)) in cases.iter().enumerate() {
                    for v in vals {
                        labels.push(match v {
                            Some(x) => {
                                let xv = self.expr(ctx, x)?;
                                conv(&xv, &ev.ty)?.s
                            }
                            None => "default".into(),
                        });
                    }
                    if body.is_empty() && k + 1 < cases.len() {
                        continue; // falls into the next case: share its body
                    }
                    let mut body = body.clone();
                    if matches!(body.last(), Some(Stmt::Break)) {
                        body.pop();
                    } else if k + 1 < cases.len() && !matches!(body.last(), Some(Stmt::Return(..)) | Some(Stmt::Continue) | Some(Stmt::Discard)) {
                        return Err("a switch case that falls through isn't supported".into());
                    }
                    let head = if labels == ["default"] { "default".to_string() } else { format!("case {}", labels.join(", ")) };
                    out.push(Self::line(ctx, &format!("    {head}: {{")));
                    ctx.indent += 1;
                    self.body(ctx, &Stmt::Block(body), out)?;
                    ctx.indent -= 1;
                    out.push(Self::line(ctx, "    }"));
                    labels.clear();
                }
                out.push(Self::line(ctx, "}"));
            }
            Stmt::Return(e, _) => match e {
                None => out.push(Self::line(ctx, "return;")),
                Some(e) => {
                    let ret = ctx.ret.clone();
                    let v = self.expr_to(ctx, e, &ret)?;
                    Self::flush(ctx, out);
                    out.push(Self::line(ctx, &format!("return {};", v.s)));
                }
            },
            Stmt::Break => out.push(Self::line(ctx, "break;")),
            Stmt::Continue => out.push(Self::line(ctx, "continue;")),
            Stmt::Discard => out.push(Self::line(ctx, "discard;")),
        }
        Ok(())
    }

    fn local_name(&self, ctx: &Ctx, n: &str) -> String {
        let _ = ctx;
        wname(n)
    }

    /// `var s: T;` for a struct whose Metal members default to something other than zero.
    fn struct_defaults(&mut self, t: &Type) -> R<Option<String>> {
        let Type::Struct(n) = t else { return Ok(None) };
        let st = &self.prog.structs[self.struct_idx[n]];
        if st.fields.iter().all(|f| f.default.as_ref().map_or(true, is_zero_literal)) {
            return Ok(None);
        }
        let mut ctx = self.empty_ctx();
        let mut parts = Vec::new();
        for f in &st.fields.clone() {
            parts.push(match &f.default {
                Some(d) => self.expr_to(&mut ctx, d, &f.ty)?.s,
                None => format!("{}()", ty_name(&f.ty)),
            });
        }
        Ok(Some(format!("{}({})", wname(n), parts.join(", "))))
    }

    /// An initializer (`= x` or `= { a, b }`) as a value of type t.
    fn init_value(&mut self, ctx: &mut Ctx, init: &Expr, t: &Type) -> R<String> {
        match (init, t) {
            (Expr::List(items), Type::Array(e, Some(n))) => {
                let mut parts = Vec::new();
                for k in 0..*n {
                    parts.push(match items.get(k) {
                        Some(it) => self.init_value(ctx, it, e)?,
                        None => format!("{}()", ty_name(e)),
                    });
                }
                Ok(format!("{}({})", ty_name(t), parts.join(", ")))
            }
            (Expr::List(items), Type::Struct(n)) => {
                let st = self.prog.structs[self.struct_idx[n]].clone();
                let mut parts = Vec::new();
                for (k, f) in st.fields.iter().enumerate() {
                    parts.push(match (items.get(k), &f.default) {
                        (Some(it), _) => self.init_value(ctx, it, &f.ty)?,
                        (None, Some(d)) => self.expr_to(ctx, d, &f.ty)?.s,
                        (None, None) => format!("{}()", ty_name(&f.ty)),
                    });
                }
                Ok(format!("{}({})", wname(n), parts.join(", ")))
            }
            (Expr::List(items), _) if items.len() == 1 => self.init_value(ctx, &items[0], t),
            (Expr::List(_), _) => Err("an initializer list for a non-aggregate".into()),
            (e, t) => Ok(self.expr_to(ctx, e, t)?.s),
        }
    }

    /// An expression used as a statement: assignments, increments and calls.
    fn expr_stmt(&mut self, ctx: &mut Ctx, e: &Expr) -> R<String> {
        match e {
            Expr::Assign(op, l, r) => self.assign(ctx, op, l, r),
            Expr::Postfix(op, x) | Expr::Unary(op @ ("++" | "--"), x) => {
                let lv = self.lvalue(ctx, x)?;
                if lv.ty.sc() == Some(Sc::F32) {
                    Ok(format!("{} {}= 1.0;", lv.s, if *op == "++" { "+" } else { "-" }))
                } else {
                    Ok(format!("{}{op};", lv.s))
                }
            }
            Expr::Call(..) | Expr::Method(..) => {
                let v = self.expr(ctx, e)?;
                if v.ty == Type::Void {
                    Ok(format!("{};", v.s))
                } else {
                    Ok(format!("_ = {};", v.s))
                }
            }
            _ => Err("an expression statement with no effect".into()),
        }
    }

    fn assign(&mut self, ctx: &mut Ctx, op: &str, l: &Expr, r: &Expr) -> R<String> {
        // swizzle assignment (`v.xz = ...`): WGSL can't, so rebuild the whole vector
        if let Expr::Member(base, swz) = l {
            let bv = self.expr(ctx, base)?;
            if let Type::Vector(sc, n) = bv.ty {
                if swz.len() > 1 {
                    let base_s = self.lvalue(ctx, base)?.s;
                    let target = Type::Vector(sc, swz.len() as u8);
                    let rhs = if op == "=" {
                        self.expr_to(ctx, r, &target)?
                    } else {
                        let cur = V::new(format!("{base_s}.{swz}"), target.clone(), P_PRIMARY);
                        let rv = self.expr(ctx, r)?;
                        self.binop(&op[..op.len() - 1], cur, rv, None, None)?
                    };
                    let t = self.tmp();
                    ctx.pre.push(format!("let {t} = {};", rhs.s));
                    let idx: Vec<usize> = swz.chars().map(|c| swizzle_index(c).unwrap()).collect();
                    let comps: Vec<String> = (0..n as usize)
                        .map(|i| match idx.iter().position(|&k| k == i) {
                            Some(j) => format!("{t}.{}", ['x', 'y', 'z', 'w'][j]),
                            None => format!("{base_s}.{}", ['x', 'y', 'z', 'w'][i]),
                        })
                        .collect();
                    return Ok(format!("{base_s} = vec{n}<{}>({});", sc_name(sc), comps.join(", ")));
                }
            }
        }
        let lv = self.lvalue(ctx, l)?;
        if op == "=" {
            let rv = self.expr_to(ctx, r, &lv.ty)?;
            return Ok(format!("{} = {};", lv.s, rv.s));
        }
        let bop = &op[..op.len() - 1];
        let rv = self.expr(ctx, r)?;
        // `x op= y` is fine in WGSL when `x op y` is, and has x's type
        let cur = V::new(lv.s.clone(), lv.ty.clone(), P_PRIMARY);
        let res = self.binop(bop, cur.clone(), rv.clone(), None, None)?;
        if res.ty == lv.ty {
            // keep the compound form, with the right side converted the way binop did it
            let rconv = if bop == "<<" || bop == ">>" {
                conv(&rv, &lv.ty.with_sc(Sc::U32))?
            } else {
                match (&lv.ty, &rv.ty) {
                    (Type::Vector(s, _), Type::Scalar(_)) if !matches!(bop, "&" | "|" | "^") => conv(&rv, &Type::Scalar(*s))?,
                    _ => conv(&rv, &lv.ty)?,
                }
            };
            return Ok(format!("{} {op} {};", lv.s, rconv.s));
        }
        let back = conv(&res, &lv.ty)?;
        Ok(format!("{} = {};", lv.s, back.s))
    }

    /// An assignable expression: its WGSL reference text (pointers dereferenced) and type.
    fn lvalue(&mut self, ctx: &mut Ctx, e: &Expr) -> R<V> {
        match e {
            Expr::Ident(n) => {
                let v = ctx.lookup(n).cloned().ok_or(format!("unknown variable {n}"))?;
                match v.kind {
                    Kind::Value => Ok(V::new(v.w, v.ty, P_PRIMARY)),
                    Kind::Ptr => Ok(V::new(format!("(*{})", v.w), v.ty, P_PRIMARY)),
                    Kind::Global(_) => Err(format!("can't assign to the resource {n}")),
                }
            }
            Expr::Member(b, f) => {
                let bv = self.lvalue(ctx, b)?;
                let ty = self.member_type(&bv.ty, f)?;
                Ok(V::new(format!("{}.{}", bv.s, member_name(&bv.ty, f)), ty, P_PRIMARY))
            }
            Expr::Index(b, i) => {
                let bv = self.lvalue(ctx, b)?;
                let iv = self.expr(ctx, i)?;
                let ty = index_type(&bv.ty)?;
                Ok(V::new(format!("{}[{}]", bv.s, iv.s), ty, P_PRIMARY))
            }
            _ => Err("not assignable".into()),
        }
    }

    fn member_type(&self, t: &Type, f: &str) -> R<Type> {
        match t {
            Type::Vector(sc, _) => {
                if f.chars().all(|c| swizzle_index(c).is_some()) {
                    Ok(if f.len() == 1 { Type::Scalar(*sc) } else { Type::Vector(*sc, f.len() as u8) })
                } else {
                    Err(format!("bad swizzle .{f}"))
                }
            }
            Type::Scalar(sc) if f == "x" || f == "r" => Ok(Type::Scalar(*sc)),
            Type::Struct(n) => {
                let st = &self.prog.structs[*self.struct_idx.get(n).ok_or(format!("unknown struct {n}"))?];
                st.fields.iter().find(|x| x.name == f).map(|x| x.ty.clone()).ok_or(format!("{n} has no field {f}"))
            }
            _ => Err(format!("no member {f} on {}", ty_name(t))),
        }
    }

    // ---------- expressions ----------

    fn expr_to(&mut self, ctx: &mut Ctx, e: &Expr, t: &Type) -> R<V> {
        let v = self.expr(ctx, e)?;
        conv(&v, t)
    }

    fn expr(&mut self, ctx: &mut Ctx, e: &Expr) -> R<V> {
        match e {
            Expr::Num(n) => Ok(literal(n)),
            Expr::Bool(b) => Ok(V::new(b.to_string(), Type::Scalar(Sc::Bool), P_PRIMARY)),
            Expr::Ident(n) => self.ident(ctx, n),
            Expr::Scoped(s) => Err(format!("unexpected {s}")),
            Expr::List(_) => Err("an initializer list inside an expression".into()),
            Expr::Cast(t, x) => {
                let v = self.expr(ctx, x)?;
                if v.ty == *t {
                    return Ok(v);
                }
                Ok(V::new(format!("{}({})", ty_name(t), v.s), t.clone(), P_PRIMARY))
            }
            Expr::Member(b, f) => {
                let bv = self.expr(ctx, b)?;
                let ty = self.member_type(&bv.ty, f)?;
                let bs = if bv.prec >= P_PRIMARY { bv.s.clone() } else { format!("({})", bv.s) };
                Ok(V::new(format!("{bs}.{}", member_name(&bv.ty, f)), ty, P_PRIMARY))
            }
            Expr::Index(b, i) => {
                let bv = self.expr(ctx, b)?;
                let iv = self.expr(ctx, i)?;
                let ty = index_type(&bv.ty)?;
                let bs = if bv.prec >= P_PRIMARY { bv.s.clone() } else { format!("({})", bv.s) };
                Ok(V::new(format!("{bs}[{}]", iv.s), ty, P_PRIMARY))
            }
            Expr::Unary(op, x) => {
                let v = self.expr(ctx, x)?;
                match *op {
                    "-" => {
                        let inner = if v.prec >= P_UNARY && !v.s.starts_with('-') { v.s.clone() } else { format!("({})", v.s) };
                        let mut out = V::new(format!("-{inner}"), v.ty.clone(), P_UNARY);
                        out.lit_int = v.lit_int && v.prec == P_PRIMARY;
                        out.lit_float = v.lit_float && v.prec == P_PRIMARY;
                        Ok(out)
                    }
                    "+" => Ok(v),
                    "!" => {
                        let b = conv(&v, &Type::Scalar(Sc::Bool))?;
                        Ok(V::new(format!("!{}", b.wrapped()), Type::Scalar(Sc::Bool), P_UNARY))
                    }
                    "~" => {
                        let v = if v.lit_int { conv(&v, &Type::Scalar(Sc::I32))? } else { v };
                        Ok(V::new(format!("~{}", v.wrapped()), v.ty.clone(), P_UNARY))
                    }
                    _ => self.inc_in_expr(ctx, op, x, true),
                }
            }
            Expr::Postfix(op, x) => self.inc_in_expr(ctx, op, x, false),
            Expr::Binary(op, l, r) => {
                if *op == "&&" || *op == "||" {
                    // the right side is short-circuited: it can't hoist statements before ours
                    let lv = self.expr(ctx, l)?;
                    let save = ctx.can_hoist;
                    ctx.can_hoist = false;
                    let rv = self.expr(ctx, r)?;
                    ctx.can_hoist = save;
                    return self.binop(op, lv, rv, op_of(l), op_of(r));
                }
                let lv = self.expr(ctx, l)?;
                let rv = self.expr(ctx, r)?;
                self.binop(op, lv, rv, op_of(l), op_of(r))
            }
            Expr::Assign(..) => Err("an assignment inside an expression isn't supported".into()),
            Expr::Ternary(c, a, b) => self.ternary(ctx, c, a, b),
            Expr::Call(n, args) => self.call(ctx, n, args),
            Expr::Method(obj, m, args) => self.method(ctx, obj, m, args),
        }
    }

    /// `x++` used as a value: the old value goes in a temporary first.
    fn inc_in_expr(&mut self, ctx: &mut Ctx, op: &str, x: &Expr, prefix: bool) -> R<V> {
        if !ctx.can_hoist {
            return Err(format!("{op} here would need a statement before this one"));
        }
        let lv = self.lvalue(ctx, x)?;
        let t = self.tmp();
        let step = if lv.ty.sc() == Some(Sc::F32) { format!("{} {}= 1.0;", lv.s, &op[..1]) } else { format!("{}{op};", lv.s) };
        if prefix {
            ctx.pre.push(step);
            ctx.pre.push(format!("let {t} = {};", lv.s));
        } else {
            ctx.pre.push(format!("let {t} = {};", lv.s));
            ctx.pre.push(step);
        }
        Ok(V::new(t, lv.ty, P_PRIMARY))
    }

    fn ident(&mut self, ctx: &mut Ctx, n: &str) -> R<V> {
        if let Some(v) = ctx.lookup(n) {
            let v = v.clone();
            return Ok(match v.kind {
                Kind::Value | Kind::Global(_) => V::new(v.w, v.ty, P_PRIMARY),
                Kind::Ptr => V::new(format!("(*{})", v.w), v.ty, P_PRIMARY),
            });
        }
        match n {
            "M_PI_F" => {
                let mut v = V::new("3.14159265358979".into(), Type::Scalar(Sc::F32), P_PRIMARY);
                v.lit_float = true;
                return Ok(v);
            }
            "M_PI_2_F" => return Ok(V::new("1.57079632679490".into(), Type::Scalar(Sc::F32), P_PRIMARY)),
            "M_PI_4_F" => return Ok(V::new("0.78539816339745".into(), Type::Scalar(Sc::F32), P_PRIMARY)),
            "M_1_PI_F" => return Ok(V::new("0.31830988618379".into(), Type::Scalar(Sc::F32), P_PRIMARY)),
            _ => {}
        }
        if let Some(&gi) = self.globals.get(n) {
            let g = &self.prog.globals[gi];
            let ty = array_type(&g.ty, &g.dims, Some(&g.init))?;
            if !self.spec.externals.contains(&n) {
                self.used_globals.insert(n.to_string());
            }
            return Ok(V::new(wname(n), ty, P_PRIMARY));
        }
        Err(format!("unknown name {n}"))
    }

    fn binop(&mut self, op: &str, l: V, r: V, lop: Option<&str>, rop: Option<&str>) -> R<V> {
        let p = bin_prec(op);
        let wrap = |v: &V, right: bool, vop: Option<&str>| if needs_parens(op, v, right, vop) { format!("({})", v.s) } else { v.s.clone() };
        match op {
            "&&" | "||" => {
                let a = conv(&l, &Type::Scalar(Sc::Bool))?;
                let b = conv(&r, &Type::Scalar(Sc::Bool))?;
                let (ao, bo) = (if a.ty == l.ty { lop } else { None }, if b.ty == r.ty { rop } else { None });
                Ok(V::new(format!("{} {op} {}", wrap(&a, false, ao), wrap(&b, true, bo)), Type::Scalar(Sc::Bool), p))
            }
            "<<" | ">>" => {
                // an untyped literal shifted stays abstract in WGSL, which naga only allows in constants
                let a = if l.lit_int { V::new(format!("{}i", l.s), Type::Scalar(Sc::I32), P_PRIMARY) } else { l.clone() };
                let b = conv(&r, &a.ty.with_sc(Sc::U32))?;
                Ok(V::new(format!("{} {op} {}", wrap(&a, false, lop), wrap(&b, true, rop)), a.ty.clone(), p))
            }
            _ => {
                if !l.ty.is_numeric() || !r.ty.is_numeric() {
                    return Err(format!("{op} on {} and {}", ty_name(&l.ty), ty_name(&r.ty)));
                }
                let sc = common_sc(&l, &r);
                let width = l.ty.width().max(r.ty.width());
                let mixed = l.ty.width() != r.ty.width();
                let cmp = matches!(op, "==" | "!=" | "<" | ">" | "<=" | ">=");
                let bitwise = matches!(op, "&" | "|" | "^");
                let target = |v: &V| -> Type {
                    if v.ty.width() == 1 && !(mixed && (cmp || bitwise)) {
                        Type::Scalar(sc)
                    } else {
                        Type::Vector(sc, width)
                    }
                };
                let a = conv(&l, &target(&l))?;
                let b = conv(&r, &target(&r))?;
                let (ao, bo) = (if a.s == l.s { lop } else { None }, if b.s == r.s { rop } else { None });
                let ty = if cmp {
                    if width > 1 {
                        Type::Vector(Sc::Bool, width)
                    } else {
                        Type::Scalar(Sc::Bool)
                    }
                } else if width > 1 {
                    Type::Vector(sc, width)
                } else {
                    Type::Scalar(sc)
                };
                Ok(V::new(format!("{} {op} {}", wrap(&a, false, ao), wrap(&b, true, bo)), ty, p))
            }
        }
    }

    fn ternary(&mut self, ctx: &mut Ctx, c: &Expr, a: &Expr, b: &Expr) -> R<V> {
        let cv = self.expr(ctx, c)?;
        let cb = conv(&cv, &Type::Scalar(Sc::Bool))?;
        let heavy = expensive(a) || expensive(b);
        if heavy && ctx.can_hoist {
            // an if, so only the chosen side runs (select evaluates both)
            let save = std::mem::take(&mut ctx.pre);
            let av = self.expr(ctx, a)?;
            let pre_a = std::mem::take(&mut ctx.pre);
            let bv = self.expr(ctx, b)?;
            let pre_b = std::mem::take(&mut ctx.pre);
            ctx.pre = save;
            let ty = self.ternary_type(&av, &bv)?;
            let (av, bv) = (conv(&av, &ty)?, conv(&bv, &ty)?);
            let t = self.tmp();
            let mut s = format!("var {t}: {};\n", ty_name(&ty));
            let ind = "    ".repeat(ctx.indent);
            s.push_str(&format!("{ind}if ({}) {{\n", cb.s));
            for p in pre_a {
                s.push_str(&format!("{ind}    {p}\n"));
            }
            s.push_str(&format!("{ind}    {t} = {};\n{ind}}} else {{\n", av.s));
            for p in pre_b {
                s.push_str(&format!("{ind}    {p}\n"));
            }
            s.push_str(&format!("{ind}    {t} = {};\n{ind}}}", bv.s));
            ctx.pre.push(s);
            return Ok(V::new(t, ty, P_PRIMARY));
        }
        let save = ctx.can_hoist;
        ctx.can_hoist = false;
        let av = self.expr(ctx, a)?;
        let bv = self.expr(ctx, b)?;
        ctx.can_hoist = save;
        let ty = self.ternary_type(&av, &bv)?;
        let (av, bv) = (conv(&av, &ty)?, conv(&bv, &ty)?);
        // select(false value, true value, condition); a vector picked by one bool is fine
        Ok(V::new(format!("select({}, {}, {})", bv.s, av.s, cb.s), ty, P_PRIMARY))
    }

    fn ternary_type(&self, a: &V, b: &V) -> R<Type> {
        if a.ty == b.ty && !a.lit_int {
            return Ok(a.ty.clone());
        }
        if a.ty.is_numeric() && b.ty.is_numeric() {
            let sc = common_sc(a, b);
            let w = a.ty.width().max(b.ty.width());
            return Ok(if w > 1 { Type::Vector(sc, w) } else { Type::Scalar(sc) });
        }
        if a.ty == b.ty {
            return Ok(a.ty.clone());
        }
        Err(format!("ternary of {} and {}", ty_name(&a.ty), ty_name(&b.ty)))
    }

    // ---------- calls ----------

    fn call(&mut self, ctx: &mut Ctx, n: &str, args: &[Expr]) -> R<V> {
        // constructors
        if let Some(t) = crate::parse::scalar_type(n) {
            return self.construct(ctx, &t, args);
        }
        if self.struct_idx.contains_key(n) {
            let st = self.prog.structs[self.struct_idx[n]].clone();
            let mut parts = Vec::new();
            if args.len() != st.fields.len() {
                return Err(format!("{n}(...) takes its {} fields, got {} values", st.fields.len(), args.len()));
            }
            for (f, a) in st.fields.iter().zip(args) {
                parts.push(self.expr_to(ctx, a, &f.ty)?.s);
            }
            return Ok(V::new(format!("{}({})", wname(n), parts.join(", ")), Type::Struct(n.into()), P_PRIMARY));
        }
        if self.by_name.contains_key(n) {
            return self.user_call(ctx, n, args);
        }
        self.builtin(ctx, n, args)
    }

    fn construct(&mut self, ctx: &mut Ctx, t: &Type, args: &[Expr]) -> R<V> {
        let vals: Vec<V> = args.iter().map(|a| self.expr(ctx, a)).collect::<R<_>>()?;
        match t {
            Type::Scalar(sc) => {
                if vals.len() != 1 {
                    return Err("a scalar conversion takes one value".into());
                }
                let v = &vals[0];
                if v.ty == *t && !v.lit_int {
                    return Ok(v.clone());
                }
                if v.lit_int || (v.lit_float && *sc == Sc::F32) {
                    return conv(v, t);
                }
                Ok(V::new(format!("{}({})", sc_name(*sc), v.s), t.clone(), P_PRIMARY))
            }
            Type::Vector(sc, n) => {
                if vals.is_empty() {
                    return Ok(V::new(format!("{}()", ty_name(t)), t.clone(), P_PRIMARY));
                }
                if vals.len() == 1 {
                    let v = &vals[0];
                    if v.ty.width() == 1 {
                        // a splat
                        let e = conv(v, &Type::Scalar(*sc))?;
                        return Ok(V::new(format!("{}({})", ty_name(t), e.s), t.clone(), P_PRIMARY));
                    }
                    if v.ty.width() == *n {
                        return Ok(V::new(format!("{}({})", ty_name(t), v.s), t.clone(), P_PRIMARY));
                    }
                }
                let mut parts = Vec::new();
                let mut count = 0;
                for v in &vals {
                    let w = v.ty.width();
                    count += w;
                    parts.push(conv(v, &v.ty.with_sc(*sc))?.s);
                }
                if count != *n {
                    return Err(format!("{} from {count} components", ty_name(t)));
                }
                Ok(V::new(format!("{}({})", ty_name(t), parts.join(", ")), t.clone(), P_PRIMARY))
            }
            _ => Err("bad constructor".into()),
        }
    }

    fn user_call(&mut self, ctx: &mut Ctx, n: &str, args: &[Expr]) -> R<V> {
        let cands = self.by_name[n].clone();
        let arity: Vec<usize> = cands.iter().copied().filter(|&fi| self.prog.funcs[fi].params.len() == args.len()).collect();
        // pick the overload whose value parameters match the arguments best
        let mut best: Option<(i32, usize, Vec<V>)> = if arity.len() == 1 { Some((0, arity[0], vec![])) } else { None };
        for &fi in if arity.len() == 1 { &[][..] } else { &arity[..] } {
            let f = &self.prog.funcs[fi];
            if f.params.len() != args.len() {
                continue;
            }
            let mut score = 0;
            let mut vals = Vec::new();
            let mut ok = true;
            for (p, a) in f.params.iter().zip(args) {
                if p.pass == Pass::Value {
                    let save = ctx.pre.len();
                    let v = self.expr(ctx, a)?;
                    ctx.pre.truncate(save);
                    if v.ty == p.ty {
                        score += 2;
                    } else if v.ty.is_numeric() && p.ty.is_numeric() && (v.ty.width() == p.ty.width() || v.ty.width() == 1) {
                        score += if v.ty.width() == p.ty.width() { 1 } else { 0 };
                    } else {
                        ok = false;
                    }
                    vals.push(v);
                }
            }
            if ok && best.as_ref().map_or(true, |b| score > b.0) {
                best = Some((score, fi, vals));
            }
        }
        let (_, fi, _) = best.ok_or(format!("no overload of {n} takes these arguments"))?;
        let f = self.prog.funcs[fi].clone();
        let mut res = Vec::new();
        let mut ptrs = Vec::new();
        let mut parts = Vec::new();
        for (k, (p, a)) in f.params.iter().zip(args).enumerate() {
            match p.pass {
                Pass::Value => parts.push(self.expr_to(ctx, a, &p.ty)?.s),
                Pass::Resource => {
                    let Expr::Ident(an) = a else { return Err(format!("{n}: resource argument {} must be a name", p.name)) };
                    let v = ctx.lookup(an).cloned();
                    let g = match v {
                        Some(Var { kind: Kind::Global(g), .. }) => g,
                        _ if self.spec.externals.contains(&an.as_str()) => an.clone(),
                        _ => return Err(format!("{n}: {an} isn't a resource")),
                    };
                    res.push((k, g));
                }
                Pass::Thread => {
                    let (text, ty) = self.address_of(ctx, a)?;
                    if p.pointer {
                        ptrs.push((k, ty_name(&ty)));
                    } else if ty != p.ty {
                        return Err(format!("{n}: {} needs a {}, got {}", p.name, ty_name(&p.ty), ty_name(&ty)));
                    }
                    parts.push(text);
                }
            }
        }
        let key = InstKey { func: fi, res, ptrs };
        let name = match self.instances.get(&key) {
            Some(nm) => nm.clone(),
            None => {
                let overload = cands.iter().position(|&c| c == fi).unwrap();
                let mut nm = wname(n);
                if overload > 0 {
                    nm = format!("{nm}_{overload}");
                }
                for (k, g) in &key.res {
                    if f.params[*k].name != *g {
                        nm = format!("{nm}_{g}");
                    }
                }
                if !key.ptrs.is_empty() && self.instances.keys().any(|o| o.func == fi && o.res == key.res) {
                    nm = format!("{nm}_{}", self.instances.len());
                }
                self.instances.insert(key.clone(), nm.clone());
                self.queue.push(key);
                nm
            }
        };
        Ok(V::new(format!("{name}({})", parts.join(", ")), f.ret.clone(), P_PRIMARY))
    }

    /// A `thread` argument: the pointer to pass, and the type it points at.
    fn address_of(&mut self, ctx: &mut Ctx, a: &Expr) -> R<(String, Type)> {
        if let Expr::Ident(n) = a {
            let v = ctx.lookup(n).cloned().ok_or(format!("unknown variable {n}"))?;
            return match v.kind {
                Kind::Ptr => Ok((v.w, v.ty)),
                Kind::Value => Ok((format!("&{}", v.w), v.ty)),
                Kind::Global(_) => Err(format!("{n} is a resource")),
            };
        }
        if let Expr::Member(b, f) = a {
            let bv = self.expr(ctx, b)?;
            if bv.ty.is_numeric() {
                return Err(format!("a vector component (.{f}) passed by reference isn't supported"));
            }
        }
        let lv = self.lvalue(ctx, a).map_err(|e| format!("{e}: a `thread` argument must be a variable, field or element (no pointer arithmetic)"))?;
        Ok((format!("&{}", lv.s), lv.ty))
    }

    fn method(&mut self, ctx: &mut Ctx, obj: &Expr, m: &str, args: &[Expr]) -> R<V> {
        let ov = self.expr(ctx, obj)?;
        let Type::Texture { sc, .. } = ov.ty else { return Err(format!(".{m}() on a {}", ty_name(&ov.ty))) };
        let t = ov.s.clone();
        let v4 = Type::Vector(sc, 4);
        let arity = match m {
            "read" => 1..=1,
            "write" => 2..=2,
            "get_width" | "get_height" => 0..=0,
            "sample" => 2..=3,
            _ => return Err(format!("unsupported texture method {m}")),
        };
        if !arity.contains(&args.len()) {
            // a mip level (`read(p, lod)`, `get_width(lod)`) would otherwise be dropped
            let n = if arity.start() == arity.end() { arity.start().to_string() } else { format!("{} or {}", arity.start(), arity.end()) };
            return Err(format!(".{m}() takes {n} arguments here, got {} (a mip level isn't supported)", args.len()));
        }
        match m {
            "read" => {
                let p = self.expr(ctx, &args[0])?;
                Ok(V::new(format!("textureLoad({t}, vec2<i32>({}), 0)", p.s), v4, P_PRIMARY))
            }
            "write" => {
                let v = self.expr_to(ctx, &args[0], &v4)?;
                let p = self.expr(ctx, &args[1])?;
                Ok(V::new(format!("textureStore({t}, vec2<i32>({}), {})", p.s, v.s), Type::Void, P_PRIMARY))
            }
            "get_width" => Ok(V::new(format!("textureDimensions({t}).x"), Type::Scalar(Sc::U32), P_PRIMARY)),
            "get_height" => Ok(V::new(format!("textureDimensions({t}).y"), Type::Scalar(Sc::U32), P_PRIMARY)),
            "sample" => {
                let Expr::Ident(sn) = &args[0] else { return Err("sample() needs a sampler by name".into()) };
                let su = ctx.samplers.get(sn).cloned().ok_or(format!("unknown sampler {sn}"))?;
                let global = su.global;
                let mut uv = self.expr_to(ctx, &args[1], &Type::Vector(Sc::F32, 2))?;
                if su.pixel {
                    uv = V::new(format!("{} / vec2<f32>(textureDimensions({t}))", uv.wrapped()), uv.ty, 10);
                }
                let level = match args.get(2) {
                    Some(Expr::Call(l, la)) if l == "level" && la.len() == 1 => Some(self.expr_to(ctx, &la[0], &Type::Scalar(Sc::F32))?.s),
                    Some(_) => return Err("only level() is supported as a sample option".into()),
                    None if su.mip => None,
                    None => Some("0.0".into()), // no mip filter: Metal reads the top level
                };
                Ok(match level {
                    Some(l) => V::new(format!("textureSampleLevel({t}, {global}, {}, {l})", uv.s), v4, P_PRIMARY),
                    None => {
                        if !ctx.fragment {
                            return Err("implicit-level sampling outside a fragment shader".into());
                        }
                        V::new(format!("textureSample({t}, {global}, {})", uv.s), v4, P_PRIMARY)
                    }
                })
            }
            _ => Err(format!("unsupported texture method {m}")),
        }
    }

    /// Metal's `round` takes halves away from zero; WGSL's takes them to even (Metal's `rint`).
    fn metal_round(&mut self, x: String, t: Type) -> V {
        let tn = ty_name(&t);
        let half = conv(&literal("0.5"), &t).map(|v| v.s).unwrap_or_else(|_| "0.5".into());
        let name = format!("metal_round_{}", tn.replace(['<', '>'], ""));
        self.helpers.entry(name.clone()).or_insert_with(|| {
            // exact: x - trunc(x) has no rounding error, where floor(abs(x) + 0.5) rounds
            // 0.49999997 up and is wrong for odd values from 2^23
            format!("// Metal's round: halves away from zero\nfn {name}(x: {tn}) -> {tn} {{\n    let t = trunc(x);\n    return select(t, t + sign(x), abs(x - t) >= {half});\n}}\n")
        });
        V::new(format!("{name}({x})"), t, P_PRIMARY)
    }

    fn builtin(&mut self, ctx: &mut Ctx, n: &str, args: &[Expr]) -> R<V> {
        if let Some(k) = builtin_arity(n) {
            if args.len() != k {
                return Err(format!("{n} takes {k} argument{}, got {}", if k == 1 { "" } else { "s" }, args.len()));
            }
        }
        let vals: Vec<V> = args.iter().map(|a| self.expr(ctx, a)).collect::<R<_>>()?;
        let f32s = Sc::F32;
        let call = |name: &str, parts: Vec<String>, ty: Type| Ok(V::new(format!("{name}({})", parts.join(", ")), ty, P_PRIMARY));
        let one = |vals: &Vec<V>| -> R<V> { vals.first().cloned().ok_or(format!("{n} needs an argument")) };
        match n {
            // float functions of one value, applied per component
            "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sinh" | "cosh" | "tanh" | "exp" | "exp2" | "log" | "log2" | "sqrt" | "rsqrt"
            | "floor" | "ceil" | "fract" | "trunc" | "round" | "rint" | "saturate" | "radians" | "degrees" | "dfdx" | "dfdy" | "fwidth" => {
                let v = one(&vals)?;
                let t = v.ty.with_sc(f32s);
                let a = conv(&v, &t)?;
                if n == "round" {
                    return Ok(self.metal_round(a.s, t));
                }
                let name = match n {
                    "rsqrt" => "inverseSqrt",
                    "dfdx" => "dpdx",
                    "dfdy" => "dpdy",
                    "rint" => "round",
                    other => other,
                };
                call(name, vec![a.s], t)
            }
            "abs" | "sign" => {
                let v = one(&vals)?;
                let v = if v.lit_int { conv(&v, &Type::Scalar(Sc::I32))? } else { v };
                call(n, vec![v.s.clone()], v.ty.clone())
            }
            "length" => call("length", vec![one(&vals)?.s], Type::Scalar(f32s)),
            "length_squared" => {
                let v = one(&vals)?;
                call("dot", vec![v.s.clone(), v.s], Type::Scalar(f32s))
            }
            "normalize" => {
                let v = one(&vals)?;
                call("normalize", vec![v.s], v.ty.clone())
            }
            "dot" | "distance" => call(n, vec![vals[0].s.clone(), vals[1].s.clone()], Type::Scalar(vals[0].ty.sc().unwrap_or(f32s))),
            "cross" | "reflect" => call(n, vec![vals[0].s.clone(), vals[1].s.clone()], vals[0].ty.clone()),
            "all" | "any" => call(n, vec![vals[0].s.clone()], Type::Scalar(Sc::Bool)),
            "isnan" | "isinf" => Err(format!("{n} has no WGSL equivalent")),
            // per component, with scalars splatted to the widest argument
            "pow" | "atan2" | "min" | "max" | "step" | "fmod" | "clamp" | "fma" | "smoothstep" | "mix" | "select" => {
                let width = vals.iter().take(if n == "mix" || n == "select" { 2 } else { vals.len() }).map(|v| v.ty.width()).max().unwrap_or(1);
                let float_only = !matches!(n, "min" | "max" | "clamp" | "select");
                let sc = if float_only {
                    f32s
                } else if n == "select" {
                    common_sc(&vals[0], &vals[1])
                } else {
                    vals.iter().skip(1).fold(vals[0].clone(), |acc, v| V { ty: Type::Scalar(common_sc(&acc, v)), lit_int: acc.lit_int && v.lit_int, ..acc }).ty.sc().unwrap()
                };
                let t = if width > 1 { Type::Vector(sc, width) } else { Type::Scalar(sc) };
                let mut parts = Vec::new();
                for (k, v) in vals.iter().enumerate() {
                    let target = if (n == "mix" || n == "select") && k == 2 {
                        if n == "select" {
                            v.ty.clone()
                        } else if v.ty.width() == 1 {
                            Type::Scalar(f32s)
                        } else {
                            t.clone()
                        }
                    } else {
                        t.clone()
                    };
                    parts.push(conv(v, &target)?.s);
                }
                match n {
                    "pow" => {
                        // Metal's pow is undefined for a negative base; D3D's gives NaN. A base
                        // raised to an even whole power is taken as its magnitude (what Metal's
                        // folded x * x gave), anything else is kept at 0 or above.
                        let even = vals[1].lit_float || vals[1].lit_int;
                        let e: Option<f64> = if even { vals[1].s.parse().ok() } else { None };
                        let base = if let Some(e) = e.filter(|e| e.fract() == 0.0 && (*e as i64) % 2 == 0) {
                            let _ = e;
                            format!("abs({})", parts[0])
                        } else {
                            format!("max({}, {})", parts[0], conv(&literal("0.0"), &t)?.s)
                        };
                        let base = if nonneg(&vals[0]) { parts[0].clone() } else { base };
                        call("pow", vec![base, parts[1].clone()], t)
                    }
                    "fmod" => {
                        let a = V::new(parts[0].clone(), t.clone(), P_PRIMARY);
                        let b = V::new(parts[1].clone(), t.clone(), P_PRIMARY);
                        let _ = (&a, &b);
                        Ok(V::new(format!("{} % {}", wrap_mul(&vals[0], &parts[0]), wrap_mul_r(&vals[1], &parts[1])), t, 10))
                    }
                    _ => call(n, parts, t),
                }
            }
            "level" => Err("level() outside sample()".into()),
            _ => Err(format!("unknown function {n}")),
        }
    }
}

/// A value that can't be negative, so pow needs no guard: a literal, or a call that returns
/// only magnitudes. Everything else gets one; max(x, 0) leaves a non-negative x exactly as it was.
fn nonneg(v: &V) -> bool {
    if v.lit_float || v.lit_int {
        return !v.s.starts_with('-');
    }
    false
}

fn wrap_mul(v: &V, s: &str) -> String {
    if v.prec >= 10 && !s.contains(' ') || v.prec >= P_UNARY {
        s.to_string()
    } else {
        format!("({s})")
    }
}

fn wrap_mul_r(v: &V, s: &str) -> String {
    if v.prec >= P_UNARY {
        s.to_string()
    } else {
        format!("({s})")
    }
}

fn is_zero_literal(e: &Expr) -> bool {
    match e {
        Expr::Num(n) => n.trim_end_matches(['f', 'u']).parse::<f64>().map_or(false, |x| x == 0.0),
        Expr::Call(c, args) => crate::parse::scalar_type(c).is_some() && args.iter().all(is_zero_literal),
        _ => false,
    }
}

fn op_of(e: &Expr) -> Option<&'static str> {
    match e {
        Expr::Binary(op, ..) => Some(op),
        _ => None,
    }
}

fn member_name(t: &Type, f: &str) -> String {
    match t {
        Type::Struct(_) => wname(f),
        _ => f.to_string(),
    }
}

fn index_type(t: &Type) -> R<Type> {
    match t {
        Type::Array(e, _) => Ok((**e).clone()),
        Type::Vector(sc, _) => Ok(Type::Scalar(*sc)),
        _ => Err(format!("indexing a {}", ty_name(t))),
    }
}

/// The array type a `thread const T*` parameter points at, from its WGSL name.
fn parse_array_name(name: &str, elem: &Type) -> Type {
    let n = name.rsplit(", ").next().and_then(|s| s.trim_end_matches('>').parse().ok());
    Type::Array(Box::new(elem.clone()), n)
}

/// Whether evaluating both sides of a ternary would cost real work (function calls or texture
/// reads), so it's better written as an if.
fn expensive(e: &Expr) -> bool {
    match e {
        Expr::Call(n, args) => crate::parse::scalar_type(n).is_none() && !is_cheap_builtin(n) || args.iter().any(expensive),
        Expr::Method(..) => true,
        Expr::Postfix(..) => true,
        Expr::Unary(op, x) => *op == "++" || *op == "--" || expensive(x),
        Expr::Member(b, _) => expensive(b),
        Expr::Index(b, i) => expensive(b) || expensive(i),
        Expr::Binary(_, a, b) => expensive(a) || expensive(b),
        Expr::Ternary(c, a, b) => expensive(c) || expensive(a) || expensive(b),
        Expr::Cast(_, x) => expensive(x),
        _ => false,
    }
}

fn is_cheap_builtin(n: &str) -> bool {
    matches!(
        n,
        "min" | "max" | "clamp" | "abs" | "sign" | "floor" | "ceil" | "fract" | "saturate" | "mix" | "step" | "dot" | "length" | "sqrt"
            | "normalize" | "cross" | "select" | "trunc" | "round" | "sq"
    )
}

// ---------- which names a function assigns ----------

/// For each function name, the parameter positions any of its overloads takes by `thread`
/// reference.
type Refs = HashMap<String, HashSet<usize>>;

fn collect_assigned_stmts(v: &[Stmt], out: &mut HashSet<String>, refs: &Refs) {
    for s in v {
        collect_assigned_stmt(s, out, refs);
    }
}

fn collect_assigned_stmt(s: &Stmt, out: &mut HashSet<String>, refs: &Refs) {
    match s {
        Stmt::Decl { vars, .. } => {
            for d in vars {
                if let Some(i) = &d.init {
                    collect_assigned_expr(i, out, refs);
                }
            }
        }
        Stmt::Expr(e, _) => collect_assigned_expr(e, out, refs),
        Stmt::If(c, a, b, _) => {
            collect_assigned_expr(c, out, refs);
            collect_assigned_stmt(a, out, refs);
            if let Some(b) = b {
                collect_assigned_stmt(b, out, refs);
            }
        }
        Stmt::For { init, cond, step, body, .. } => {
            if let Some(i) = init {
                collect_assigned_stmt(i, out, refs);
            }
            if let Some(c) = cond {
                collect_assigned_expr(c, out, refs);
            }
            for e in step {
                collect_assigned_expr(e, out, refs);
            }
            collect_assigned_stmt(body, out, refs);
        }
        Stmt::While(c, b, _) | Stmt::DoWhile(b, c, _) => {
            collect_assigned_expr(c, out, refs);
            collect_assigned_stmt(b, out, refs);
        }
        Stmt::Switch(e, cases, _) => {
            collect_assigned_expr(e, out, refs);
            for (_, b) in cases {
                collect_assigned_stmts(b, out, refs);
            }
        }
        Stmt::Return(Some(e), _) => collect_assigned_expr(e, out, refs),
        Stmt::Block(v) => collect_assigned_stmts(v, out, refs),
        _ => {}
    }
}

fn base_name(e: &Expr) -> Option<&str> {
    match e {
        Expr::Ident(n) => Some(n),
        Expr::Member(b, _) | Expr::Index(b, _) => base_name(b),
        _ => None,
    }
}

fn collect_assigned_expr(e: &Expr, out: &mut HashSet<String>, refs: &Refs) {
    match e {
        Expr::Assign(_, l, r) => {
            if let Some(n) = base_name(l) {
                out.insert(n.to_string());
            }
            collect_assigned_expr(l, out, refs);
            collect_assigned_expr(r, out, refs);
        }
        Expr::Postfix(_, x) | Expr::Unary("++" | "--", x) => {
            if let Some(n) = base_name(x) {
                out.insert(n.to_string());
            }
        }
        Expr::Call(f, args) => {
            // passed to a `thread` reference parameter: written through a pointer
            for (k, a) in args.iter().enumerate() {
                if refs.get(f).is_some_and(|s| s.contains(&k)) {
                    if let Some(n) = base_name(a) {
                        out.insert(n.to_string());
                    }
                }
                collect_assigned_expr(a, out, refs);
            }
        }
        Expr::Method(o, _, args) => {
            collect_assigned_expr(o, out, refs);
            for a in args {
                collect_assigned_expr(a, out, refs);
            }
        }
        Expr::Unary(_, x) | Expr::Cast(_, x) | Expr::Member(x, _) => collect_assigned_expr(x, out, refs),
        Expr::Index(a, b) | Expr::Binary(_, a, b) => {
            collect_assigned_expr(a, out, refs);
            collect_assigned_expr(b, out, refs);
        }
        Expr::Ternary(a, b, c) => {
            collect_assigned_expr(a, out, refs);
            collect_assigned_expr(b, out, refs);
            collect_assigned_expr(c, out, refs);
        }
        Expr::List(v) => {
            for x in v {
                collect_assigned_expr(x, out, refs);
            }
        }
        _ => {}
    }
}
