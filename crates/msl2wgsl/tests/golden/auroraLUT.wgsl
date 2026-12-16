struct BakeParams {
    width: f32,
    height: f32,
    camDist: f32,
    camElev: f32,
    tanHalfFov: f32,
    diskIn: f32,
    diskOut: f32,
    roll: f32,
    shellR0: f32,
    shellR1: f32,
    throat: f32,
    starDensity: f32,
    lensing: f32,
    galaxies: f32,
    lookX: f32,
    lookY: f32,
    milkyWay: f32,
    nebulaType: f32,
    nebulaSeed: f32,
    shells: f32,
    skySeed: f32,
}

struct FrameParams {
    time: f32,
    levels: f32,
    diskIn: f32,
    diskOut: f32,
    exposure: f32,
    diskSpeed: f32,
    flowPeriod: f32,
    planetCount: f32,
    shellR0: f32,
    shellR1: f32,
    saturation: f32,
    scene: f32,
    dither: f32,
    twinkle: f32,
    pulsars: f32,
    skyBrightness: f32,
    pixelAngle: f32,
    starCount: f32,
    lightCount: f32,
    ringStrength: f32,
    nebulaType: f32,
    screenScale: f32,
    twinkleBrightness: f32,
    twinkleSpeed: f32,
    camPos: vec4<f32>,
    camRight: vec4<f32>,
    camUp: vec4<f32>,
    image: vec4<f32>,
    bloom: vec4<f32>,
    clock: vec4<f32>,
}

struct Palette {
    receding: vec4<f32>,
    approaching: vec4<f32>,
    core: vec4<f32>,
    ring: vec4<f32>,
    nebulaA: vec4<f32>,
    nebulaB: vec4<f32>,
    farA: vec4<f32>,
    farB: vec4<f32>,
    starWarm: vec4<f32>,
    starCool: vec4<f32>,
    galaxy: vec4<f32>,
}

struct Events {
    snDir: vec4<f32>,
    snParams: vec4<f32>,
    cometHead: vec4<f32>,
    cometTail: vec4<f32>,
    farSn: vec4<f32>,
    farSnParams: vec4<f32>,
    flare: vec4<f32>,
    obj: vec4<f32>,
    objDir: vec4<f32>,
    throat: vec4<f32>,
}

struct Planet {
    center: vec4<f32>,
    colorA: vec4<f32>,
    colorB: vec4<f32>,
    misc: vec4<f32>,
    axis: vec4<f32>,
    e1: vec4<f32>,
    e2: vec4<f32>,
    window: vec4<f32>,
}

struct Star {
    pos: vec4<f32>,
    color: vec4<f32>,
    misc: vec4<f32>,
}

struct Light {
    pos: vec4<f32>,
    color: vec4<f32>,
}

struct SceneParams {
    a: vec4<f32>,
    b: vec4<f32>,
    c: vec4<f32>,
    d: vec4<f32>,
    e: vec4<f32>,
    f: vec4<f32>,
    g: vec4<f32>,
    h: vec4<f32>,
    i: vec4<f32>,
    j: vec4<f32>,
    k: vec4<f32>,
    l: vec4<f32>,
    m: vec4<f32>,
    n: vec4<f32>,
    o: vec4<f32>,
    p: vec4<f32>,
    q: vec4<f32>,
    r: vec4<f32>,
}

struct Galaxy {
    shape: vec4<f32>,
    motion: vec4<f32>,
    core: vec4<f32>,
    arms: vec4<f32>,
    nebula: vec4<f32>,
    dust: vec4<f32>,
    misc: vec4<f32>,
}

struct VOut {
    @builtin(position) pos: vec4<f32>,
}

struct ShellRec {
    pos: vec4<f32>,
    dir: vec4<f32>,
    n: i32,
}

struct PlanetLook {
    kind: i32,
    ringOut: f32,
    ringIn: f32,
    axis: vec3<f32>,
    e1: vec3<f32>,
    e2: vec3<f32>,
}

struct ActiveRegion {
    D: vec3<f32>,
    e1: vec3<f32>,
    e2: vec3<f32>,
    vis: f32,
    size: f32,
    spots: f32,
}

struct SkyPlanet {
    dir: vec4<f32>,
    color: vec4<f32>,
    light: vec4<f32>,
    pole: vec4<f32>,
}

struct DSRing {
    n: vec3<f32>,
    a1: vec3<f32>,
    a2: vec3<f32>,
    r: f32,
    phase: f32,
    hue: f32,
    hw: f32,
}

const EM_SCALE0: f32 = 6.5;
const EM_SCALE1: f32 = 26.0;
const EM_SCALE2: f32 = 105.0;
const EM_SCALE3: f32 = 420.0;

// common.metal:150
fn sq(x: f32) -> f32 {
    return x * x;
}

// common.metal:154
fn hash13(p_in: vec3<f32>) -> f32 {
    var p = p_in;
    p = fract(p * 0.1031);
    p += dot(p, p.zyx + 31.32);
    return fract((p.x + p.y) * p.z);
}

// common.metal:160
fn noise3(x: vec3<f32>) -> f32 {
    let i = floor(x);
    var f = fract(x);
    f = f * f * (3.0 - 2.0 * f);
    let n000 = hash13(i);
    let n100 = hash13(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash13(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash13(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash13(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash13(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash13(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash13(i + vec3<f32>(1.0, 1.0, 1.0));
    return mix(mix(mix(n000, n100, f.x), mix(n010, n110, f.x), f.y), mix(mix(n001, n101, f.x), mix(n011, n111, f.x), f.y), f.z);
}

// common.metal:275
fn clockPasses() -> i32 {
    return select(1, 2, F.clock.y > 0.0);
}

// common.metal:276
fn clockTime(k: i32) -> f32 {
    return select(F.clock.x, F.time, k == 0);
}

// common.metal:277
fn clockWeight(k: i32) -> f32 {
    return select(F.clock.y, 1.0 - F.clock.y, k == 0);
}

// aurora.metal:35
fn auWiggle(psi: f32, T: f32, act: f32, sub: f32, storm: f32, seed: f32) -> f32 {
    let slow = (noise3(vec3<f32>(psi * 4.0, T * 0.02 * act, seed)) - 0.5) * 0.06 + (noise3(vec3<f32>(psi * 11.0, T * 0.05 * act, seed + 3.0)) - 0.5) * 0.025;
    let clock = T * act + storm;
    let folds = sin(psi * 26.0 - clock * 0.3 + 3.0 * noise3(vec3<f32>(psi * 9.0, T * 0.03 * act, 2.0))) * 0.006 + sin(psi * 70.0 + clock * 0.6 + 2.0 * noise3(vec3<f32>(psi * 20.0, seed, T * 0.05 * act))) * 0.0018;
    return slow + folds * (1.8 + 1.2 * sub);
}

// aurora.metal:52
@compute @workgroup_size(64, 1)
fn auroraLUT(@builtin(global_invocation_id) gid3: vec3<u32>) {
    let gid = gid3.xy;
    if ((gid.x >= textureDimensions(dst).x) || (gid.y > 0u)) {
        return;
    }
    let psi = ((f32(gid.x) + 0.5) / f32(textureDimensions(dst).x) * 2.0 - 1.0) * 3.14159265358979;
    let act = S.c.w;
    let sub = S.d.w;
    let seed = S.g.y;
    var row0 = vec4<f32>(0.0);
    var row1 = vec4<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        let T = clockTime(k);
        let w = clockWeight(k);
        let r1 = noise3(vec3<f32>(psi * 220.0 + T * 0.6 * act, T * 0.7 * act, seed));
        let r2 = noise3(vec3<f32>(psi * 70.0 - T * 0.25 * act, T * 0.35 * act, seed + 9.0));
        var patches = 0.6 + 0.9 * smoothstep(0.25, 0.75, noise3(vec3<f32>(psi * 7.0, T * 0.06 * act, seed + 4.0)));
        patches *= 0.8 + 0.6 * smoothstep(0.0, 1.0, sin(psi * 12.0 - T * 0.45 * act + 2.0 * noise3(vec3<f32>(psi * 3.0, T * 0.02, seed))));
        let topH = 0.03 + 0.012 * noise3(vec3<f32>(psi * 16.0, T * 0.03 * act, seed + 6.0));
        let hue = smoothstep(0.25, 0.75, noise3(vec3<f32>(psi * 5.0, T * 0.04 * act, seed + 12.0)));
        row0 += w * vec4<f32>(auWiggle(psi, T, act, sub, S.h.x, seed), r1, r2, patches);
        row1 += w * vec4<f32>(topH, hue, pow(max(r1, 0.0), 2.5), pow(max(r2, 0.0), 3.0));
    }
    textureStore(dst, vec2<i32>(vec2<u32>(gid.x, 0u)), row0);
    textureStore(dst, vec2<i32>(vec2<u32>(gid.x, 1u)), row1);
}

// earthFromMoon.metal:30
fn emRotate(x: vec2<f32>, a: f32) -> vec2<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec2<f32>(c * x.x - s * x.y, s * x.x + c * x.y);
}

// earthFromMoon.metal:35
fn emHash(c: vec2<f32>, seed: f32) -> f32 {
    return hash13(vec3<f32>(c, seed));
}

// earthFromMoon.metal:42
fn emCraters(x: vec2<f32>, cell: f32, seed: f32, fp: f32) -> f32 {
    let q = emRotate(x, seed * 2.1) / cell;
    let c = floor(q);
    let f = q - c;
    let h0 = emHash(c, seed);
    if (h0 > 0.62) {
        return 0.0;
    }
    let r = 0.16 + 0.16 * emHash(c, seed + 1.7);
    let at = 0.5 + (vec2<f32>(emHash(c, seed + 3.1), emHash(c, seed + 4.9)) - 0.5) * (1.0 - 2.6 * r);
    let d = length(f - at) / r;
    if (d > 1.9) {
        return 0.0;
    }
    let age = emHash(c, seed + 6.3);
    let depth = r * cell * mix(0.42, 0.12, age);
    let soft = mix(0.16, 0.34, age);
    let bowl = depth * (sq(min(d, 1.0)) - 1.0);
    let rim = depth * 0.32 * exp(-sq((d - 1.0) / soft));
    let apron = depth * 0.08 * exp(-max(d - 1.0, 0.0) * 2.5) * step(1.0, d);
    let fade = 1.0 - smoothstep(0.5, 2.0, fp / (r * cell));
    return (bowl + rim + apron) * fade;
}

// earthFromMoon.metal:67
fn emPeak(x: vec2<f32>) -> f32 {
    return 5.0 * exp(-sqrt(dot(x, x) + 0.0025) / 15.0);
}

// earthFromMoon.metal:71
fn emHeight(x: vec2<f32>, fp: f32) -> f32 {
    let d = sqrt(dot(x, x) + 0.0025);
    let massif = emPeak(x) * (0.88 + 0.12 * noise3(vec3<f32>(x * 0.08, 1.3)));
    let az = atan2(x.x, x.y);
    let far = smoothstep(60.0, 180.0, d) * smoothstep(0.12, 0.45, abs(sin(az)));
    let hills = 2.6 * far * sq(noise3(vec3<f32>(x * 0.018, 7.7))) + 0.9 * noise3(vec3<f32>(x * 0.05, 3.1));
    var h = massif + hills;
    h += emCraters(x, 38.0, 1.0, fp);
    h += emCraters(x, 13.0, 2.0, fp);
    h += emCraters(x, 4.6, 3.0, fp);
    if (fp < 1.1) {
        h += emCraters(x, 1.7, 4.0, fp);
    }
    if (fp < 0.4) {
        h += emCraters(x, 0.6, 5.0, fp);
    }
    return h;
}

// earthFromMoon.metal:89
fn emDetail(uv: vec2<f32>, scale: f32, n: f32) -> f32 {
    let x = uv * scale;
    return emHeight(x, 3.0 * scale / n) - emPeak(x);
}

// earthFromMoon.metal:96
@compute @workgroup_size(8, 8)
fn earthFromMoonTerrain(@builtin(global_invocation_id) gid3: vec3<u32>) {
    let gid = gid3.xy;
    let n = f32(textureDimensions(dst).x);
    if ((gid.x >= textureDimensions(dst).x) || (gid.y >= textureDimensions(dst).y)) {
        return;
    }
    let uv = (vec2<f32>(gid) + 0.5) / n * 2.0 - 1.0;
    textureStore(dst, vec2<i32>(gid), vec4<f32>(emDetail(uv, EM_SCALE0, n), emDetail(uv, EM_SCALE1, n), emDetail(uv, EM_SCALE2, n), emDetail(uv, EM_SCALE3, n)));
}

