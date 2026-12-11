//! One small Metal snippet per rule in crates/render-wgpu/wgsl/README.md: the WGSL it should become
//! (each translation is also validated with naga), and the Metal the translator must refuse with
//! the file and line rather than translate into something that means something else.

use msl2wgsl::emit::{self, ModuleSpec};

type Kernels = &'static [(&'static str, (u32, u32), Option<&'static str>)];

/// Translates `src` (as the file `test.metal`) into a module with the given entry points.
fn translate_with(src: &str, entries: &[&'static str], kernels: Kernels, renames: &'static [(&'static str, &'static str, &'static str)]) -> Result<String, String> {
    let prog = msl2wgsl::parse_program(&[("test.metal".into(), src.into(), 1)])?;
    let spec = ModuleSpec { name: "test", entries: Box::leak(entries.to_vec().into_boxed_slice()), externals: &[], renames, kernels };
    emit::generate(&prog, &spec)
}

/// Resources the snippets use, declared the way a bindings file would.
const GLUE: &str = "
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var other: texture_2d<f32>;
@group(0) @binding(2) var dst: texture_storage_2d<rgba16float, write>;
@group(0) @binding(3) var linearClamp: sampler;
@group(0) @binding(4) var mipRepeat: sampler;
@group(0) @binding(5) var mirrored: sampler;
@group(0) @binding(6) var<uniform> P: Params;
@group(0) @binding(7) var<uniform> Q: Params;
";

fn validate(wgsl: &str) {
    let module = naga::front::wgsl::parse_str(wgsl).unwrap_or_else(|e| panic!("{}\n{wgsl}", e.emit_to_string(wgsl)));
    let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all());
    if let Err(e) = v.validate(&module) {
        panic!("{}\n{wgsl}", e.emit_to_string(wgsl));
    }
}

/// The WGSL for `src` with the entry point `f`, after checking naga accepts it.
fn wgsl(src: &str) -> String {
    wgsl_entries(src, &["f"])
}

fn wgsl_entries(src: &str, entries: &[&'static str]) -> String {
    let out = translate_with(src, entries, &[], &[]).unwrap_or_else(|e| panic!("{e}"));
    validate_with_glue(&out);
    out
}

/// Validates a translation joined with the resources it may use (the uniforms only when the
/// snippet declares their struct).
fn validate_with_glue(out: &str) {
    let glue: Vec<&str> = GLUE.lines().filter(|l| out.contains("struct Params") || !l.contains("Params")).collect();
    validate(&format!("{}\n{out}", glue.join("\n")));
}

/// Asserts `expected` appear in `out` as consecutive lines (leading spaces ignored).
#[track_caller]
fn has(out: &str, expected: &[&str]) {
    let lines: Vec<&str> = out.lines().map(str::trim_start).collect();
    let found = lines.windows(expected.len()).any(|w| w == expected);
    assert!(found, "expected\n{}\nin\n{out}", expected.join("\n"));
}

/// The error translating `src` gives; it must name the line.
#[track_caller]
fn error(src: &str, line: usize, says: &str) {
    error_with(src, &["f"], &[], &[], line, says)
}

#[track_caller]
fn error_with(src: &str, entries: &[&'static str], kernels: Kernels, renames: &'static [(&'static str, &'static str, &'static str)], line: usize, says: &str) {
    match translate_with(src, entries, kernels, renames) {
        Ok(out) => panic!("expected an error saying {says:?}, got\n{out}"),
        Err(e) => {
            if line > 0 {
                assert!(e.starts_with(&format!("test.metal:{line}")), "{e:?} doesn't start with test.metal:{line}");
            }
            assert!(e.contains(says), "{e:?} doesn't say {says:?}");
        }
    }
}

// ---------- literals and implicit conversions ----------

#[test]
fn integer_literals_in_float_math() {
    let out = wgsl("float f(float x) { return x * 2 + 1; }");
    has(&out, &["fn f(x: f32) -> f32 {", "return x * 2.0 + 1.0;", "}"]);
}

#[test]
fn literal_spellings() {
    let out = wgsl("float f() { float a = .5; float b = 1.f; float c = 2.5h; uint d = 3u; int e = 0x1F; uint g = 0x10u; return a + b + c + float(d) + float(e) + float(g); }");
    has(&out, &["let a = 0.5;", "let b = 1.0;", "let c = 2.5;", "let d = 3u;", "let e = 0x1f;", "let g = 0x10u;"]);
}

#[test]
fn scalar_splats_to_vectors() {
    let out = wgsl("float3 f(float3 v) { float3 z = 0.0; return max(v, 0.0) + z; }");
    has(&out, &["let z = vec3<f32>(0.0);", "return max(v, vec3<f32>(0.0)) + z;"]);
}

#[test]
fn usual_arithmetic_conversions() {
    // int * float is float; C's 1 / 2 is integer division, then converted
    let out = wgsl("float f(int i, uint u, float x) { int j = i + u; return i * x + 1 / 2 * x + j; }");
    has(&out, &["let j = i32(u32(i) + u);", "return f32(i) * x + f32(1 / 2) * x + f32(j);"]);
}

#[test]
fn compound_assignment_converts_back() {
    // i += 1.5 is i = int(i + 1.5) in C
    let out = wgsl("int f(int i) { i += 1.5; i *= 2; return i; }");
    has(&out, &["var i = i_in;", "i = i32(f32(i) + 1.5);", "i *= 2;"]);
}

#[test]
fn truthiness_becomes_a_comparison() {
    let out = wgsl("float f(int i, float x) { if (i) { return 1.0; } if (!x) { return 2.0; } return 0.0; }");
    has(&out, &["if (i != 0) {"]);
    has(&out, &["if (!(x != 0.0)) {"]);
}

#[test]
fn c_casts_and_constructors() {
    let out = wgsl("float4 f(int i, float2 a) { float x = (float)i; return float4(a, x, 1); }");
    has(&out, &["let x = f32(i);", "return vec4<f32>(a, x, 1.0);"]);
}

#[test]
fn shifts_take_unsigned_amounts() {
    let out = wgsl("int f(int i, int k) { return (1 << k) | (i >> 2); }");
    has(&out, &["return (1i << u32(k)) | (i >> 2u);"]);
}

// ---------- precedence ----------

#[test]
fn precedence_keeps_c_grouping() {
    let out = wgsl("float f(float a, float b, float c) { return a - (b - c) + a / (b * c) - -a * b; }");
    has(&out, &["return a - (b - c) + a / (b * c) - -a * b;"]);
}

#[test]
fn wgsl_needs_parentheses_c_does_not() {
    // WGSL won't mix bitwise, shift, comparison or logical operators without parentheses
    let out = wgsl("bool f(int a, int b, int c) { return (a & b) == 0 && a < b || b < c && (a | b << 1) != c; }");
    has(&out, &["return (((a & b) == 0) && (a < b)) || ((b < c) && ((a | (b << 1u)) != c));"]);
}

#[test]
fn integer_and_float_remainder() {
    let out = wgsl("float f(int a, float x, float y) { return float(a % 3) + fmod(x, y) + fmod(x + 1.0, y * 2.0); }");
    has(&out, &["return f32(a % 3) + x % y + (x + 1.0) % (y * 2.0);"]);
}

// ---------- rewrites WGSL needs ----------

#[test]
fn cheap_ternary_becomes_select() {
    let out = wgsl("float3 f(float x, float3 v) { float3 w = x > 0.0 ? v : 1.0; return w * (x < 1.0 ? 2.0 : 3); }");
    has(&out, &["let w = select(vec3<f32>(1.0), v, x > 0.0);", "return w * select(3.0, 2.0, x < 1.0);"]);
}

#[test]
fn ternary_with_a_call_becomes_an_if() {
    // only the chosen side runs, as in Metal
    let out = wgsl("float g(float x) { return x * x; }\nfloat f(float x) { float y = x > 0.0 ? g(x) : 0.0; return y; }");
    has(&out, &["var _t1: f32;", "if (x > 0.0) {", "_t1 = g(x);", "} else {", "_t1 = 0.0;", "}", "let y = _t1;"]);
}

#[test]
fn swizzle_assignment_rebuilds_the_vector() {
    let out = wgsl("float3 f(float3 n) { n.xz = float2(1.0, 2.0); n.yx *= 2.0; n.y = 4.0; return n; }");
    has(&out, &["var n = n_in;", "let _t1 = vec2<f32>(1.0, 2.0);", "n = vec3<f32>(_t1.x, n.y, _t1.y);"]);
    has(&out, &["let _t2 = n.yx * 2.0;", "n = vec3<f32>(_t2.y, _t2.x, n.z);", "n.y = 4.0;"]);
}

#[test]
fn increment_inside_an_expression() {
    let out = wgsl("int f() { int a[3] = {1, 2, 3}; int k = 0; int v = a[k++]; int w = a[++k]; return v + w; }");
    has(&out, &["var a = array<i32, 3>(1, 2, 3);", "var k = 0;", "let _t1 = k;", "k++;", "let v = a[_t1];", "k++;", "let _t2 = k;", "let w = a[_t2];"]);
}

#[test]
fn float_increment_statement() {
    let out = wgsl("float f() { float x = 0.0; x++; x--; return x; }");
    has(&out, &["var x = 0.0;", "x += 1.0;", "x -= 1.0;"]);
}

#[test]
fn assigned_parameters_are_copied() {
    let out = wgsl("float f(float a, float b) { a = a + b; return a; }");
    has(&out, &["fn f(a_in: f32, b: f32) -> f32 {", "var a = a_in;", "a = a + b;"]);
}

#[test]
fn switch_groups_cases_that_share_a_body() {
    let src = "int f(int i) { int r = 0; switch (i) { case 0: case 1: return 1; case 2: r = 2; break; default: r = 3; break; } return r; }";
    let out = wgsl(src);
    has(&out, &["switch (i) {", "case 0, 1: {", "return 1;", "}", "case 2: {", "r = 2;", "}", "default: {", "r = 3;", "}", "}"]);
}

#[test]
fn control_flow() {
    let src = "float f(int n) { float s = 0.0; for (int i = 0, j = 1; i < n; i++) { if (i == 2) continue; else if (i == 5) break; else s += float(j); }
        int k = 0; while (k < 3) { k++; } do { k--; } while (k > 0); return s; }";
    let out = wgsl(src);
    has(&out, &["var i = 0;", "for (let j = 1; i < n; i++) {"]);
    has(&out, &["if (i == 2) {", "continue;", "} else if (i == 5) {", "break;", "} else {", "s += f32(j);", "}"]);
    has(&out, &["while (k < 3) {", "k++;", "}", "loop {", "k--;", "continuing { break if !(k > 0); }", "}"]);
}

// ---------- builtins ----------

#[test]
fn pow_keeps_the_base_defined() {
    let out = wgsl("float3 f(float x, float3 v) { return pow(x, 2.0) + pow(x, 2.5) + pow(2.0, x) + pow(v, 3.0) + pow(v, 4); }");
    has(&out, &["return pow(abs(x), 2.0) + pow(max(x, 0.0), 2.5) + pow(2.0, x) + pow(max(v, vec3<f32>(0.0)), vec3<f32>(3.0)) + pow(abs(v), vec3<f32>(4.0));"]);
}

#[test]
fn round_takes_halves_away_from_zero() {
    // WGSL's round is Metal's rint (halves to even)
    let out = wgsl("float2 f(float x, float2 v) { return round(v) + round(x) + rint(x); }");
    has(&out, &["fn metal_round_f32(x: f32) -> f32 {", "let t = trunc(x);", "return select(t, t + sign(x), abs(x - t) >= 0.5);", "}"]);
    has(&out, &["fn metal_round_vec2f32(x: vec2<f32>) -> vec2<f32> {", "let t = trunc(x);", "return select(t, t + sign(x), abs(x - t) >= vec2<f32>(0.5));", "}"]);
    has(&out, &["return metal_round_vec2f32(v) + metal_round_f32(x) + round(x);"]);
}

#[test]
fn renamed_builtins() {
    let out = wgsl("float f(float x, float3 v) { return rsqrt(x) + length_squared(v) + fast::sin(x) + precise::cos(x) + metal::exp(x) + saturate(x); }");
    has(&out, &["return inverseSqrt(x) + dot(v, v) + sin(x) + cos(x) + exp(x) + saturate(x);"]);
}

#[test]
fn mix_clamp_and_select_splat_scalars() {
    let out = wgsl("float3 f(float3 a, float3 b, float t, int i) { return mix(a, b, t) + clamp(a, 0.0, 1) + select(a, b, t > 0.5) + float(max(i, 2)); }");
    has(&out, &["return mix(a, b, t) + clamp(a, vec3<f32>(0.0), vec3<f32>(1.0)) + select(a, b, t > 0.5) + f32(max(i, 2));"]);
}

#[test]
fn constants_and_macros() {
    let out = wgsl("#define SQ(x) ((x) * (x))\n#define TWO 2.0\nfloat f(float a) { return SQ(a + 1.0) * TWO + M_PI_F; }");
    has(&out, &["return (a + 1.0) * (a + 1.0) * 2.0 + 3.14159265358979;"]);
}

#[test]
fn reserved_words_get_an_underscore() {
    let out = wgsl("float f(float filter) { float ref = filter * 2.0; return ref; }");
    has(&out, &["fn f(filter_: f32) -> f32 {", "let ref_ = filter_ * 2.0;", "return ref_;"]);
}

// ---------- structs, arrays and constants ----------

#[test]
fn struct_member_defaults() {
    let out = wgsl("struct S { float a = 1.0; float b; };\nfloat f() { S s; S t = { 2.0 }; return s.a + t.b; }");
    has(&out, &["var s = S(1.0, f32());", "let t = S(2.0, f32());"]);
}

#[test]
fn constant_tables() {
    let out = wgsl("constant int N = 3;\nconstant float T[N] = { 1.0, 2.0, 3.0 };\nconstant float3 C[] = { float3(1.0), float3(2.0) };\nfloat f(int i) { return T[i] + C[i].x + float(N); }");
    has(&out, &["const N: i32 = 3;"]);
    has(&out, &["var<private> T: array<f32, 3> = array<f32, 3>(1.0, 2.0, 3.0);"]);
    has(&out, &["var<private> C: array<vec3<f32>, 2> = array<vec3<f32>, 2>(vec3<f32>(1.0), vec3<f32>(2.0));"]);
}

#[test]
fn a_local_constant_sizes_arrays_only_in_its_block() {
    // g's N is the global one, not the local constant f declared before it
    let src = "constant int N = 4;\nfloat f() { const int N = 2; float a[N]; a[0] = 1.0; return a[0]; }\nfloat g() { float b[N]; b[0] = 1.0; return b[0]; }";
    let out = wgsl_entries(src, &["f", "g"]);
    has(&out, &["var a: array<f32, 2>;"]);
    has(&out, &["var b: array<f32, 4>;"]);
}

// ---------- references and resources ----------

#[test]
fn thread_references_become_pointers() {
    let src = "void g(thread float& a, thread float3& v) { a = 1.0; v.x += a; }\nfloat f() { float x = 0.0; float3 w = float3(0.0); g(x, w); return x + w.x; }";
    let out = wgsl(src);
    has(&out, &["fn g(a: ptr<function, f32>, v: ptr<function, vec3<f32>>) {", "(*a) = 1.0;", "(*v).x += (*a);", "}"]);
    has(&out, &["var x = 0.0;", "var w = vec3<f32>(0.0);", "g(&x, &w);"]);
}

#[test]
fn thread_array_pointers() {
    let src = "float g(thread const float* a, int i) { return a[i]; }\nfloat f() { float t[2] = { 1.0, 2.0 }; return g(t, 1); }";
    let out = wgsl(src);
    has(&out, &["fn g(a: ptr<function, array<f32, 2>>, i: i32) -> f32 {", "return (*a)[i];"]);
    has(&out, &["return g(&t, 1);"]);
}

#[test]
fn resource_parameters_read_the_caller_global() {
    // a helper called with two different buffers gets a copy for each
    let src = "struct Params { float a; };\nfloat g(constant Params& S) { return S.a; }\nfloat f(constant Params& P, constant Params& Q) { return g(P) + g(Q); }";
    let out = translate_with(src, &["f"], &[], &[]).unwrap();
    validate_with_glue(&out);
    has(&out, &["fn f() -> f32 {", "return g_P() + g_Q();"]);
    has(&out, &["fn g_P() -> f32 {", "return P.a;"]);
    has(&out, &["fn g_Q() -> f32 {", "return Q.a;"]);
}

#[test]
fn entry_point_renames() {
    let src = "struct Params { float a; };\nfloat f(constant Params& S [[buffer(0)]]) { return S.a; }";
    let out = translate_with(src, &["f"], &[], &[("f", "S", "Q")]).unwrap();
    has(&out, &["return Q.a;"]);
}

// ---------- textures and samplers ----------

#[test]
fn samplers_map_to_the_bindings() {
    let src = "struct VOut { float4 pos [[position]]; };
fragment float4 f(VOut in [[stage_in]], texture2d<float> tex [[texture(0)]]) {
    constexpr sampler a(filter::linear, address::clamp_to_edge);
    constexpr sampler b(filter::linear, mip_filter::linear, s_address::repeat, t_address::clamp_to_edge);
    constexpr sampler c(filter::linear, address::mirrored_repeat);
    constexpr sampler d(filter::linear, address::clamp_to_edge, coord::pixel);
    constexpr sampler e(filter::linear, s_address::repeat, t_address::clamp_to_edge);
    float2 uv = in.pos.xy;
    return tex.sample(a, uv) + tex.sample(b, uv) + tex.sample(b, uv, level(2.0)) + tex.sample(c, uv) + tex.sample(d, uv) + tex.sample(e, uv);
}";
    let out = wgsl(src);
    has(&out, &[
        "return textureSampleLevel(tex, linearClamp, uv, 0.0) + textureSample(tex, mipRepeat, uv) + textureSampleLevel(tex, mipRepeat, uv, 2.0) \
         + textureSampleLevel(tex, mirrored, uv, 0.0) + textureSampleLevel(tex, linearClamp, uv / vec2<f32>(textureDimensions(tex)), 0.0) \
         + textureSampleLevel(tex, mipRepeat, uv, 0.0);",
    ]);
}

#[test]
fn texture_read_write_and_size() {
    let src = "kernel void f(texture2d<float> tex [[texture(0)]], texture2d<float, access::write> dst [[texture(1)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x >= dst.get_width() || gid.y >= dst.get_height()) return;
    dst.write(tex.read(gid) * 0.5, gid);
}";
    let out = translate_with(src, &["f"], &[("f", (8, 4), Some("gid.x > 100u"))], &[]).unwrap();
    validate_with_glue(&out);
    has(&out, &[
        "@compute @workgroup_size(8, 4)",
        "fn f(@builtin(global_invocation_id) gid3: vec3<u32>) {",
        "let gid = gid3.xy;",
        "if (gid.x > 100u) { return; }",
        "if ((gid.x >= textureDimensions(dst).x) || (gid.y >= textureDimensions(dst).y)) {",
        "return;",
        "}",
        "textureStore(dst, vec2<i32>(gid), textureLoad(tex, vec2<i32>(gid), 0) * 0.5);",
    ]);
}

#[test]
fn vertex_and_fragment_entry_points() {
    let src = "struct VOut { float4 pos [[position]]; };
vertex VOut v(uint vid [[vertex_id]]) { VOut o; o.pos = float4(float(vid), 0.0, 0.0, 1.0); return o; }
fragment float4 f(VOut in [[stage_in]]) { if (in.pos.x < 0.0) discard_fragment(); return in.pos; }";
    let out = wgsl_entries(src, &["v", "f"]);
    has(&out, &["struct VOut {", "@builtin(position) pos: vec4<f32>,", "}"]);
    has(&out, &["@vertex", "fn v(@builtin(vertex_index) vid: u32) -> VOut {", "var o: VOut;"]);
    has(&out, &["@fragment", "fn f(in: VOut) -> @location(0) vec4<f32> {", "if (in.pos.x < 0.0) {", "discard;", "}"]);
}

// ---------- what the translator refuses ----------

#[test]
fn refuses_unknown_sampler_properties() {
    error("float4 f(texture2d<float> tex) {\n  constexpr sampler s(filter::linear, address::clamp_to_zero);\n  return tex.sample(s, float2(0.0)); }", 2, "address::clamp_to_zero");
    error("float4 f(texture2d<float> tex) {\n  constexpr sampler s(filter::linear, max_anisotropy(4));\n  return tex.sample(s, float2(0.0)); }", 2, "max_anisotropy");
}

#[test]
fn refuses_samplers_the_bindings_lack() {
    // Metal's default filter is nearest
    error("float4 f(texture2d<float> tex) {\n  constexpr sampler s(address::clamp_to_edge);\n  return tex.sample(s, float2(0.0)); }", 2, "filter::linear");
    error("float4 f(texture2d<float> tex) {\n  constexpr sampler s(filter::nearest);\n  return tex.sample(s, float2(0.0)); }", 2, "filter::linear");
    error("float4 f(texture2d<float> tex) {\n  constexpr sampler s(filter::linear, address::repeat);\n  return tex.sample(s, float2(0.0)); }", 2, "t_address::repeat");
    error("float4 f(texture2d<float> tex) {\n  constexpr sampler s(filter::linear, mip_filter::linear);\n  return tex.sample(s, float2(0.0)); }", 2, "mip_filter::linear");
    // checked where it's declared, even if nothing samples with it
    error("float f() {\n  constexpr sampler s(filter::linear, address::repeat);\n  return 1.0; }", 2, "no sampler in the bindings");
}

#[test]
fn refuses_sample_options_other_than_level() {
    error("float4 f(texture2d<float> tex) {\n  constexpr sampler s(filter::linear);\n  return tex.sample(s, float2(0.0), bias(1.0)); }", 3, "only level()");
    error("float4 f(texture2d<float> tex) {\n  constexpr sampler s(filter::linear);\n  return tex.sample(s, float2(0.0), level()); }", 3, "only level()");
}

#[test]
fn refuses_a_mip_level_it_would_drop() {
    error("float4 f(texture2d<float> tex) {\n  return tex.read(uint2(0), 1); }", 2, ".read() takes 1 arguments here, got 2");
    error("uint f(texture2d<float> tex) {\n  return tex.get_width(1); }", 2, ".get_width() takes 0 arguments");
    error("void f(texture2d<float, access::write> dst) {\n  dst.write(float4(0.0), uint2(0), 0); }", 2, ".write() takes 2 arguments");
}

#[test]
fn refuses_builtins_with_the_wrong_arity() {
    error("float f(float x) {\n  return sin(x, 2.0); }", 2, "sin takes 1 argument, got 2");
    error("float f(float x) {\n\n  return max(x); }", 3, "max takes 2 arguments, got 1");
    // these used to panic on a missing argument
    error("float f(float3 a) {\n  return dot(a); }", 2, "dot takes 2 arguments");
    error("float f(float a) {\n  return mix(a, a); }", 2, "mix takes 3 arguments");
    error("float4 f(texture2d<float> tex) {\n  return tex.read(); }", 2, ".read() takes 1");
}

#[test]
fn refuses_struct_constructors_with_the_wrong_count() {
    error("struct S { float a; float b; };\nfloat f() {\n  S s = S(1.0, 2.0, 3.0); return s.a; }", 3, "takes its 2 fields, got 3");
    error("struct S { float a; float b; };\nfloat f() {\n  S s = S(1.0); return s.a; }", 3, "takes its 2 fields, got 1");
}

#[test]
fn refuses_the_unsupported_subset() {
    error("float f(float x) {\n  return isnan(x) ? 0.0 : x; }", 2, "isnan has no WGSL equivalent");
    error("float f(float x) {\n  return isinf(x) ? 0.0 : x; }", 2, "isinf");
    error("float f(float x) {\n  float3x3 m;\n  return x; }", 2, "matrices");
    error("template<typename T> T f(T x) { return x; }", 1, "unknown type");
    error("float f(float x) {\n  float a = 1.0, b = 2.0;\n  a = b = x; return a; }", 3, "assignment inside an expression");
    error("float f(float x) {\n  return (x, 2.0); }", 2, "comma operator");
    error("int f(int i) {\n  int r = 0;\n  switch (i) { case 0: r = 1; case 1: r = 2; break; }\n  return r; }", 3, "falls through");
    error("float f() {\n  float s = 0.0;\n  for (int i = 0, j = 0; i < 4; i++, j++) { s += 1.0; }\n  return s; }", 3, "several steps");
    error("float f() {\n  int i = 0;\n  while (i++ < 4) {}\n  return 1.0; }", 3, "++ here");
    error("bool f(int i) {\n  return i > 0 && i++ < 4; }", 2, "++ here");
    error("void g(thread float& a) { a = 1.0; }\nfloat f(float3 v) {\n  g(v.x); return v.x; }", 3, "vector component");
    error("float f(float x) {\n  return nosuch(x); }", 2, "unknown function nosuch");
    error("float f(float x) {\n  return y; }", 2, "unknown name y");
    error("float g(thread const float* a) { return\n a[0]; }\nfloat f() { float t[2] = { 1.0, 2.0 };\n  return g(t + 1); }", 4, "no pointer arithmetic");
    error("struct Params { float a; };\nfloat g(constant Params& S) { return S.a; }\nfloat f(constant Params& P, constant Params& Q) {\n  return g(P.a > 0.0 ? P : Q); }", 4, "must be a name");
}

#[test]
fn refuses_vector_conditions() {
    // Metal picks per component; select() with one bool can't
    error("float3 f(float3 a, float3 b) {\n  return a > b ? a : b; }", 2, "can't convert");
}

#[test]
fn preprocessor_and_lexer_errors_name_the_line() {
    error("#define A 1\n\n#if A\nfloat f() { return 1.0; }\n#endif", 3, "unsupported directive #if");
    error("float f() { return 1.0; }\n/* never closed\n", 2, "unclosed /* comment");
    error("float f() {\n  return 1.0 @ 2.0; }", 2, "unexpected character");
    error("#define SQ(x) ((x) * (x))\nfloat f() {\n  return SQ(1.0, 2.0); }", 3, "macro SQ takes 1 arguments");
}

#[test]
fn parser_errors_name_the_line() {
    error("float f() {\n  return 1.0;\n", 2, "unclosed `{`");
    error("float f() {\n  float a[n];\n  return 1.0; }", 2, "array sizes must be numbers");
    error("float f() {\n  switch (1) { return 1.0; }\n}", 2, "before the first case");
    error("using namespace metal", 1, "expected `;`");
}

#[test]
fn refuses_module_specs_that_match_nothing() {
    let k = "kernel void k(texture2d<float, access::write> dst [[texture(0)]], uint2 gid [[thread_position_in_grid]]) { dst.write(float4(1.0), gid); }";
    // a kernel needs its workgroup size stated
    error_with(k, &["k"], &[], &[], 1, "kernel k has no workgroup size");
    // a rename of a parameter that doesn't exist
    error_with(k, &["k"], &[("k", (8, 8), None)], &[("k", "src", "x")], 0, "matches no resource parameter");
    error_with(k, &["nope"], &[], &[], 0, "no entry point nope");
}
