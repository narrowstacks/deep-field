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

// common.metal:176
fn fbm(p_in: vec3<f32>) -> f32 {
    var p = p_in;
    var s = 0.0;
    var a = 0.5;
    for (var i = 0; i < 4; i++) {
        s += a * noise3(p);
        p = p * 2.03 + 17.1;
        a *= 0.5;
    }
    return s / 0.9375;
}

// common.metal:232
@vertex
fn fullscreenVertex(@builtin(vertex_index) vid: u32) -> VOut {
    let p = vec2<f32>(f32((vid << 1u) & 2u), f32(vid & 2u));
    var o: VOut;
    o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

// common.metal:281
fn bayer8(p: vec2<u32>) -> f32 {
    let x = p.x & 7u;
    let y = p.y & 7u;
    let xy = x ^ y;
    let v = ((xy & 1u) << 5u) | ((x & 1u) << 4u) | ((xy & 2u) << 2u) | ((x & 2u) << 1u) | ((xy & 4u) >> 1u) | ((x & 4u) >> 2u);
    return (f32(v) + 0.5) / 64.0;
}

// common.metal:289
fn bayer4(p: vec2<u32>) -> f32 {
    let x = p.x & 3u;
    let y = p.y & 3u;
    let xy = x ^ y;
    let v = ((xy & 1u) << 3u) | ((x & 1u) << 2u) | (xy & 2u) | ((x & 2u) >> 1u);
    return (f32(v) + 0.5) / 16.0;
}

// common.metal:296
fn bayer2(p: vec2<u32>) -> f32 {
    let x = p.x & 1u;
    let y = p.y & 1u;
    return (f32(((x ^ y) << 1u) | y) + 0.5) / 4.0;
}

// common.metal:302
fn blueNoise(p: vec2<u32>) -> f32 {
    return (f32(blueNoise64[(p.y & 63u) * 64u + (p.x & 63u)]) + 0.5) / 256.0;
}

// common.metal:308
fn halftone(p: vec2<u32>) -> f32 {
    let q = (vec2<f32>(p) + 0.5) * (3.14159265358979 / 3.0);
    let spot = cos(q.x + q.y) + cos(q.x - q.y);
    return 0.5 - 0.245 * spot;
}

// common.metal:316
fn diagonalLines(p: vec2<u32>) -> f32 {
    let across = (p.x + p.y) & 3u;
    let acrossRank = select(select(select(3u, 2u, across == 3u), 1u, across == 1u), 0u, across == 0u);
    let along = p.x & 3u;
    let alongRank = (along & 1u) * 2u + (along >> 1u);
    return (f32(acrossRank * 4u + alongRank) + 0.5) / 16.0;
}

// common.metal:325
fn whiteNoise(p: vec2<u32>) -> f32 {
    var h = (p.x * 0x8da6b343u) ^ (p.y * 0xd8163841u);
    h ^= h >> 15u;
    h *= 0x2c1b3c6du;
    h ^= h >> 12u;
    h *= 0x297a2d39u;
    h ^= h >> 15u;
    return (f32(h >> 8u) + 0.5) / 16777216.0;
}

// common.metal:332
fn ditherAt(p: vec2<u32>, kind: f32) -> f32 {
    switch (i32(kind + 0.5)) {
        case 0: {
            return bayer8(p);
        }
        case 1: {
            return bayer4(p);
        }
        case 3: {
            return bayer2(p);
        }
        case 4: {
            return blueNoise(p);
        }
        case 5: {
            return halftone(p);
        }
        case 6: {
            return diagonalLines(p);
        }
        case 7: {
            return whiteNoise(p);
        }
        default: {
            return 0.5;
        }
    }
}

// common.metal:487
fn requantize(c: vec3<f32>, p: vec2<u32>, levels: f32, dither: f32) -> vec3<f32> {
    let L = max(levels - 1.0, 1.0);
    return saturate(floor(c * L + 0.02 + 0.96 * ditherAt(p, dither)) / L);
}

// common.metal:494
fn sampleAt_toTex(pos: vec2<f32>, aspect: f32) -> vec3<f32> {
    return textureSampleLevel(toTex, mirrored, pos / vec2<f32>(aspect, 1.0), 0.0).rgb;
}

// common.metal:494
fn sampleAt_fromTex(pos: vec2<f32>, aspect: f32) -> vec3<f32> {
    return textureSampleLevel(fromTex, mirrored, pos / vec2<f32>(aspect, 1.0), 0.0).rgb;
}

// common.metal:503
fn sampleSoft_toTex(pos: vec2<f32>, aspect: f32, radius: f32) -> vec3<f32> {
    var sum = sampleAt_toTex(pos, aspect);
    if (radius < 0.05) {
        return sum;
    }
    let px = radius / f32(textureDimensions(toTex).y);
    for (var i = 0; i < 8; i++) {
        let a = f32(i) * 0.785398 + 0.39;
        sum += sampleAt_toTex(pos + vec2<f32>(cos(a), sin(a)) * px * select(0.55, 1.0, (i % 2) == 0), aspect);
    }
    return sum / 9.0;
}

// common.metal:503
fn sampleSoft_fromTex(pos: vec2<f32>, aspect: f32, radius: f32) -> vec3<f32> {
    var sum = sampleAt_fromTex(pos, aspect);
    if (radius < 0.05) {
        return sum;
    }
    let px = radius / f32(textureDimensions(fromTex).y);
    for (var i = 0; i < 8; i++) {
        let a = f32(i) * 0.785398 + 0.39;
        sum += sampleAt_fromTex(pos + vec2<f32>(cos(a), sin(a)) * px * select(0.55, 1.0, (i % 2) == 0), aspect);
    }
    return sum / 9.0;
}

// common.metal:514
@fragment
fn transitionFragment(in: VOut) -> @location(0) vec4<f32> {
    let p = vec2<u32>(in.pos.xy);
    let t = T[0].x;
    let seed = T[0].y;
    let style = T[0].z;
    let size = vec2<f32>(f32(textureDimensions(fromTex).x), f32(textureDimensions(fromTex).y));
    let aspect = size.x / size.y;
    let q = (vec2<f32>(p) + 0.5) / size.y;
    let c = vec2<f32>(aspect * 0.5, 0.5);
    if (style < 0.5) {
        let n = smoothstep(0.25, 0.75, fbm(vec3<f32>(q * 2.2, seed)));
        let threshold = 0.65 * n + 0.35 * bayer8(p);
        var _t1: vec4<f32>;
        if (threshold < (t * 1.02 - 0.01)) {
            _t1 = textureLoad(toTex, vec2<i32>(p), 0);
        } else {
            _t1 = textureLoad(fromTex, vec2<i32>(p), 0);
        }
        return _t1;
    }
    var a: vec3<f32>;
    var b: vec3<f32>;
    var w: f32;
    if (style < 1.5) {
        a = textureLoad(fromTex, vec2<i32>(p), 0).rgb;
        b = textureLoad(toTex, vec2<i32>(p), 0).rgb;
        w = t;
    } else if (style < 2.5) {
        let band = 0.35;
        let dir = select(-1.0, 1.0, fract(seed * 0.37) < 0.5);
        var u = q.x / aspect;
        if (dir < 0.0) {
            u = 1.0 - u;
        }
        let X = u + t * (1.0 + band);
        var uo = X;
        var un = X - (1.0 + band);
        if (dir < 0.0) {
            uo = 1.0 - uo;
            un = 1.0 - un;
        }
        let soft = 1.5 * sin(3.14159 * t);
        a = sampleSoft_fromTex(vec2<f32>(uo * aspect, q.y), aspect, soft);
        b = sampleSoft_toTex(vec2<f32>(un * aspect, q.y), aspect, soft);
        a *= 1.0 - smoothstep(1.0, 1.0 + 0.6 * band, X);
        b *= smoothstep(1.0 + 0.4 * band, 1.0 + band, X);
        w = smoothstep(1.0, 1.0 + band, X);
    } else if (style < 3.5) {
        let ang = seed * 2.4;
        let dir = vec2<f32>(cos(ang) * aspect * 0.45, sin(ang) * 0.4);
        let sc = mix(1.0, 0.25, t);
        let P = c + (q - c - dir * t) / sc;
        a = sampleSoft_fromTex(P, aspect, min(t * 8.0, 1.0) * max(1.5, 0.8 / sc));
        let edge = min(min(P.x, aspect - P.x), min(P.y, 1.0 - P.y));
        let luma = dot(a, vec3<f32>(0.2126, 0.7152, 0.0722));
        let keep = max(smoothstep(0.08, 0.35, luma), 1.0 - smoothstep(0.0, 0.45, t));
        let border = mix(1.0, smoothstep(0.0, 0.08, edge), min(t * 10.0, 1.0));
        let alpha = keep * border * (1.0 - smoothstep(0.6, 1.0, t));
        b = sampleSoft_toTex(c + (q - c) * mix(0.85, 1.0, t), aspect, 2.0 * (1.0 - t));
        w = 1.0 - alpha;
    } else if (style < 4.5) {
        let zoom = 1.0 + 2.5 * t * t;
        a = vec3<f32>(0.0);
        let soft = min(t * 8.0, 1.0) * 1.5;
        for (var i = 0; i < 4; i++) {
            a += sampleSoft_fromTex(c + (q - c) / (zoom * (1.0 + 0.05 * f32(i) * t)), aspect, soft);
        }
        a *= 0.25;
        b = sampleSoft_toTex(c + (q - c) * mix(0.7, 1.0, t), aspect, 2.0 * (1.0 - t));
        let R = mix(-0.4, length(c), t);
        w = 1.0 - smoothstep(R, R + 0.4, length(q - c));
    } else {
        let thE = 0.2 * sin(3.14159 * t);
        let L = vec2<f32>(mix(-0.5, aspect + 0.5, t), 0.5 + 0.12 * sin(seed * 1.7));
        let d = q - L;
        let r2 = max(dot(d, d), 1e-6);
        let r = sqrt(r2);
        let src = q - thE * thE * d / r2;
        let soft = 1.5 * sin(3.14159 * t);
        a = sampleSoft_fromTex(src, aspect, soft);
        b = sampleSoft_toTex(src, aspect, soft);
        w = smoothstep(-0.15, 0.15, L.x - src.x);
        var col = mix(a, b, w);
        col *= smoothstep(0.45 * thE, 0.8 * thE, r);
        col += 0.25 * (thE / 0.2) * exp(-sq((r - thE) / (0.06 * thE + 0.002))) * vec3<f32>(1.0, 0.85, 0.7);
        let late = w > 0.5;
        return vec4<f32>(requantize(col, p, select(T[1].x, T[1].z, late), select(T[1].y, T[1].w, late)), 1.0);
    }
    let late = w > 0.5;
    return vec4<f32>(requantize(mix(a, b, w), p, select(T[1].x, T[1].z, late), select(T[1].y, T[1].w, late)), 1.0);
}

