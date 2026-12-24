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

const kTiltC: f32 = 0.9396926;
const kTiltS: f32 = 0.3420201;
const RG_FLAT: f32 = 0.9;
const RG_STORM_LAT: f32 = 0.52;
const AU_BASE: f32 = 0.0155;
const AU_TOP: f32 = 0.08;
const AU_AIRGLOW: f32 = 0.0148;
const AU_VIEW_LAT: f32 = 0.75049;
const AU_MAP_SOUTH: f32 = -1.5707963;
const AU_TEXEL: f32 = 7.6699e-4;
const LE_ATMO: f32 = 0.06;
const LE_AURORA_FLOOR: f32 = 0.03;
const LE_SCALE_H: f32 = 0.0075;
const LE_SUN_R: f32 = 0.00465;
const LE_RAYLEIGH: vec3<f32> = vec3<f32>(0.17, 0.42, 1.0);
const GG_STORMS: i32 = 5;
const PD_GAPS: i32 = 7;
const NSM_R: f32 = 0.2;
const NSM_V: f32 = 0.6;
const BBH_V: f32 = 0.6;
const DS_MAX_RINGS: i32 = 20;
const DS_PANEL: f32 = 0.085;
const DS_FILL: f32 = 0.82;
const RP_AT: f32 = 0.08;
const RP_OVAL: f32 = 0.38;
const RP_STEPS: i32 = 14;
const EC_HEIGHT: f32 = 0.0098;
const EC_MOUNT: f32 = 0.012;
const EC_AXIS: f32 = 0.35;
const QSR_GALAXY_R: f32 = 4.4;
const QSR_TORUS_R: f32 = 0.55;
const QSR_TORUS_A: f32 = 0.22;
const QSR_TORUS_K: f32 = 5.0;
const QSR_KNOT_GAP: f32 = 1.4;
const EM_MOON_R: f32 = 1737.4;
const EM_EYE: f32 = 0.002;
const EM_FAR: f32 = 420.0;
const EM_GLARE: f32 = 0.2;
const EM_SCALE0: f32 = 6.5;
const EM_SCALE1: f32 = 26.0;
const EM_SCALE2: f32 = 105.0;
const EM_SCALE3: f32 = 420.0;
const LM_MOON_KM: f32 = 1737.4;
const LM_RELIEF_KM: f32 = 4.2;
const LM_MAP_W: f32 = 2048.0;
const LM_RELIEF_GAIN: f32 = 2.5;
const LM_STAR_LIGHT: f32 = 40.0;
const LM_STAR_MAX: f32 = 0.6;
const LM_STAR_GRID: f32 = 450.0;

// Metal's round: halves away from zero
fn metal_round_vec2f32(x: vec2<f32>) -> vec2<f32> {
    let t = trunc(x);
    return select(t, t + sign(x), abs(x - t) >= vec2<f32>(0.5));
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

// common.metal:187
fn fbmLOD(p_in: vec3<f32>, fp: f32) -> f32 {
    var p = p_in;
    var s = 0.0;
    var a = 0.5;
    var f = 1.0;
    for (var i = 0; i < 4; i++) {
        let keep = 1.0 - smoothstep(0.25, 0.6, fp * f);
        var _t6: f32;
        if (keep > 0.0) {
            _t6 = mix(0.5, noise3(p), keep);
        } else {
            _t6 = 0.5;
        }
        s += a * _t6;
        p = p * 2.03 + 17.1;
        f *= 2.03;
        a *= 0.5;
    }
    return s / 0.9375;
}

// common.metal:208
fn octDecode(e: vec2<f32>) -> vec3<f32> {
    var n = vec3<f32>(e.x, 1.0 - abs(e.x) - abs(e.y), e.y);
    if (n.y < 0.0) {
        let _t2 = (1.0 - abs(n.zx)) * vec2<f32>(select(-1.0, 1.0, n.x >= 0.0), select(-1.0, 1.0, n.z >= 0.0));
        n = vec3<f32>(_t2.x, n.y, _t2.y);
    }
    return normalize(n);
}

// common.metal:232
@vertex
fn fullscreenVertex(@builtin(vertex_index) vid: u32) -> VOut {
    let p = vec2<f32>(f32((vid << 1u) & 2u), f32(vid & 2u));
    var o: VOut;
    o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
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

// common.metal:348
fn toneMapped(x_in: vec3<f32>, p: vec2<u32>) -> vec3<f32> {
    var x = x_in;
    let im = F.image;
    if (im.x != 1.0) {
        x = 0.18 * pow(max(x / 0.18, vec3<f32>(0.0)), vec3<f32>(im.x));
    }
    if (im.z > 0.0) {
        x = x / (1.0 + im.z * x);
    }
    if (im.w > 0.0) {
        let uv = (vec2<f32>(p) + 0.5) / vec2<f32>(F.camRight.w, F.camUp.w) * 2.0 - 1.0;
        x *= 1.0 - im.w * smoothstep(0.2, 1.6, dot(uv, uv));
    }
    var col = 1.0 - exp(-x);
    if (im.y > 0.0) {
        let b = pow(max(im.y, 0.0), 2.2);
        col = max(col - b, vec3<f32>(0.0)) / (1.0 - b);
    }
    return col;
}

// common.metal:365
fn quantized(col_in: vec3<f32>, p: vec2<u32>) -> vec4<f32> {
    var col = col_in;
    let luma = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    col = max(mix(vec3<f32>(luma), col, F.saturation), vec3<f32>(0.0));
    col = pow(max(col, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
    let L = F.levels - 1.0;
    col = floor(col * L + ditherAt(p, F.dither)) / L;
    return vec4<f32>(saturate(col), 1.0);
}

// common.metal:376
fn finalize(col: vec3<f32>, p: vec2<u32>) -> vec4<f32> {
    if (F.bloom.z > 0.5) {
        return vec4<f32>(col, 1.0);
    }
    return quantized(toneMapped(max(col, vec3<f32>(0.0)) * F.exposure, p), p);
}

// sky.metal:161
fn skyColor(sky: vec4<f32>, idq: u32, dir: vec3<f32>, far: bool, T: f32) -> vec3<f32> {
    var col = vec3<f32>(0.0);
    let bright = sky.x;
    let tint = sky.y;
    let id = f32(idq) / 4096.0;
    if (bright > 0.0) {
        if (tint > 1.0) {
            col = mix(Pal.galaxy.rgb, Pal.starCool.rgb, 0.5 * (tint - 1.0)) * bright;
        } else {
            col = mix(Pal.starWarm.rgb, Pal.starCool.rgb, tint) * bright;
            if (id > 0.0) {
                let tt = T * F.twinkleSpeed;
                let slotPos = tt * 0.2 + id * 97.0;
                let roll = hash13(vec3<f32>(id * 1000.0, floor(slotPos), 7.0));
                if (roll > (1.0 - 0.06 * F.twinkle)) {
                    let env = sin(3.14159 * fract(slotPos));
                    let flick = 0.5 + 0.5 * sin(tt * 23.0 + id * 61.0) * sin(tt * 9.0 + id * 17.0);
                    col *= 1.0 + env * env * (1.0 + 3.0 * flick) * F.twinkleBrightness;
                }
                if ((F.pulsars > 0.5) && (fract(id * 7919.0) < 0.004)) {
                    col *= 0.25 + 3.5 * pow(abs(0.5 + 0.5 * sin(T * 5.71 + id * 10.0)), 12.0);
                }
            }
        }
    }
    if (far) {
        col += (Pal.farA.rgb * pow(max(sky.z, 0.0), 1.5) * 0.55 + Pal.farB.rgb * pow(max(sky.w, 0.0), 1.5) * 0.5) * F.skyBrightness;
        if (E.farSn.w > 0.0) {
            let c = length(dir - E.farSn.xyz);
            let hot = mix(vec3<f32>(0.75, 0.88, 1.0), vec3<f32>(1.0, 0.5, 0.25), E.farSnParams.y);
            col += hot * (E.farSn.w * exp(-pow(abs(c / 0.05), 2.0)) + E.farSnParams.x * exp(-c / 0.15));
        }
        return col;
    }
    col += (Pal.nebulaA.rgb * sky.z * 0.02 + Pal.nebulaB.rgb * sky.w * 0.012) * F.skyBrightness;
    let pa = F.pixelAngle;
    if (E.snDir.w > 0.0) {
        let S = E.snDir.xyz;
        let dd = dir - S;
        let c = length(dd);
        let core = E.snDir.w * exp(-pow(abs(c / (1.3 * pa)), 2.0));
        let halo = E.snParams.x * (exp(-c / (4.0 * pa)) + 0.15 * exp(-c / (14.0 * pa)));
        let hot = mix(vec3<f32>(0.70, 0.85, 1.00), vec3<f32>(1.00, 0.45, 0.20), E.snParams.w);
        var light = hot * (core + halo);
        let echoR = E.snParams.y;
        let echoW = (1.6 + 0.04 * echoR / pa) * pa;
        if ((c < (30.0 * pa)) || ((E.snParams.z > 0.0) && (abs(c - echoR) < (6.0 * echoW)))) {
            let t1 = normalize(cross(S, vec3<f32>(0.31, 0.92, 0.22)));
            let t2 = cross(S, t1);
            let xy = vec2<f32>(dot(dd, t1), dot(dd, t2)) / pa;
            let ax = abs(vec2<f32>(xy.x + xy.y, xy.x - xy.y)) * 0.7071;
            let spikes = exp(-ax.x / 0.6) * exp(-ax.y / 7.0) + exp(-ax.y / 0.6) * exp(-ax.x / 7.0);
            light += hot * spikes * E.snDir.w * 0.05;
            if (E.snParams.z > 0.0) {
                let dust = fbm(vec3<f32>(xy / 22.0, 3.0));
                let dust2 = fbm(vec3<f32>(xy / 15.0, 11.0));
                let patch1 = smoothstep(0.4, 0.72, dust);
                let patch2 = smoothstep(0.45, 0.8, dust2);
                let ring1 = exp(-pow(abs((c - echoR) / echoW), 2.0));
                let ring2 = exp(-pow(abs((c - echoR * 0.62) / (echoW * 0.8)), 2.0));
                let echo = E.snParams.z * (ring1 * (0.12 + 1.5 * patch1) + ring2 * patch2 * 0.7);
                let echoCol = mix(vec3<f32>(0.62, 0.62, 1.00), vec3<f32>(0.95, 0.55, 0.85), saturate((c - echoR) / echoW * 0.5 + 0.5));
                light += echoCol * echo;
            }
        }
        col += light;
    }
    if (E.cometHead.w > 0.0) {
        let H = E.cometHead.xyz;
        let seg = E.cometTail.xyz - H;
        let segLen2 = dot(seg, seg);
        let tt = saturate(dot(dir - H, seg) / segLen2);
        let dh = length(dir - H);
        let hw = E.cometTail.w;
        if (dh < (sqrt(segLen2) * 1.5 + hw * 8.0)) {
            let dseg = length(dir - (H + seg * tt));
            let w = hw * (0.8 + tt * 3.0);
            let streak = 0.75 + 0.25 * sin(tt * 40.0 - T * 0.3);
            let ion = exp(-pow(abs(dseg / w), 2.0)) * pow(max(1.0 - tt, 0.0), 2.2) * streak;
            let side = cross(H, seg);
            let bend = side * (0.35 / max(length(side), 1e-6)) * sqrt(segLen2);
            let dustPt = H + seg * (tt * 0.8) + bend * tt * tt;
            let dd = length(dir - dustPt);
            let dustT = exp(-pow(abs(dd / (hw * (1.0 + tt * 9.0))), 2.0)) * pow(abs(1.0 - tt), 2.0);
            let head = exp(-pow(abs(dh / (hw * 1.1)), 2.0));
            let coma = exp(-dh / (hw * 2.5));
            col += E.cometHead.w * (vec3<f32>(0.85, 1.00, 0.95) * head * 2.0 + vec3<f32>(0.45, 0.95, 0.65) * coma * 0.35 + vec3<f32>(0.35, 0.65, 1.00) * ion * 0.7 + vec3<f32>(1.00, 0.85, 0.60) * dustT * 0.45);
        }
    }
    return col;
}

// planets.metal:15
fn planetLook(pl: Planet) -> PlanetLook {
    var k: PlanetLook;
    k.kind = i32(pl.e2.w + 0.5);
    k.ringOut = pl.axis.w;
    k.ringIn = pl.e1.w;
    k.axis = pl.axis.xyz;
    k.e1 = pl.e1.xyz;
    k.e2 = pl.e2.xyz;
    return k;
}

// planets.metal:28
fn ringDensity(d: f32, k: PlanetLook, seed: f32) -> f32 {
    let x = (d - k.ringIn) / (k.ringOut - k.ringIn);
    if ((x <= 0.0) || (x >= 1.0)) {
        return 0.0;
    }
    let lets = 0.55 + 0.25 * sin(x * 47.0 + seed) * sin(x * 19.0 + seed * 2.0) + 0.2 * sin(x * 113.0);
    let division = smoothstep(0.02, 0.05, abs(x - 0.64));
    let edges = smoothstep(0.0, 0.06, x) * (1.0 - smoothstep(0.88, 1.0, x));
    let inner = mix(0.45, 1.0, smoothstep(0.0, 0.3, x));
    return saturate(lets * division * edges * inner);
}

// planets.metal:39
fn planetShadow(P: vec3<f32>, L: vec3<f32>, C: vec3<f32>, rp: f32) -> f32 {
    let oc = P - C;
    let b = dot(oc, L);
    let c = dot(oc, oc) - rp * rp;
    return select(1.0, 0.0, (b < 0.0) && ((b * b - c) > 0.0));
}

// planets.metal:48
fn shadePlanetSurfaceEx(pl: Planet, N: vec3<f32>, v: vec3<f32>, P: vec3<f32>, lightCount: i32, ringShadows: bool) -> vec3<f32> {
    let k = planetLook(pl);
    let sa = pl.misc.x;
    let cs = cos(sa);
    let sn = sin(sa);
    let l = vec3<f32>(dot(N, k.e1), dot(N, k.axis), dot(N, k.e2));
    let q = vec3<f32>(cs * l.x - sn * l.z, l.y, sn * l.x + cs * l.z);
    let seed = pl.colorB.w;
    let lat = q.y;
    let A = pl.colorA.rgb;
    let B = pl.colorB.rgb;
    var surf: vec3<f32>;
    var glow = vec3<f32>(0.0);
    var ocean = 0.0;
    var cloud = 0.0;
    var atmoCol = mix(A, vec3<f32>(0.6, 0.8, 1.0), 0.5);
    if (k.kind == 0) {
        let warp = fbm(vec3<f32>(q.x * 2.0, q.y * 6.0, q.z * 2.0) + seed);
        let lt = lat + (warp - 0.5) * 0.12;
        let band = 0.5 + 0.5 * sin(lt * pl.misc.y * 2.2 + seed);
        let streaks = fbm(vec3<f32>(q.x * 3.0, lt * pl.misc.y * 3.0, q.z * 3.0) + seed * 1.7);
        let t = smoothstep(0.2, 0.8, band + (streaks - 0.5) * 0.5);
        surf = mix(B, A, t);
        surf = mix(surf, mix(A, vec3<f32>(1.0, 0.95, 0.85), 0.5), smoothstep(0.75, 0.95, band) * 0.35);
        var lon = atan2(q.z, q.x) - seed;
        lon -= 6.2831853 * floor(lon / 6.2831853 + 0.5);
        let sd = vec2<f32>(lon * sqrt(max(1.0 - lat * lat, 0.0)) / 0.3, (lat + 0.32) / 0.11);
        let spot = exp(-dot(sd, sd));
        surf = mix(surf, mix(A, vec3<f32>(1.0, 0.55, 0.35), 0.5) * 1.15, spot * 0.8);
        atmoCol = mix(A, vec3<f32>(1.0), 0.4);
    } else if (k.kind == 1) {
        let band = 0.5 + 0.5 * sin(lat * pl.misc.y * 2.5 + seed);
        let haze = fbm(vec3<f32>(q.x * 2.0, q.y * 5.0, q.z * 2.0) + seed);
        surf = mix(A, B, 0.25 + 0.15 * band + 0.15 * (haze - 0.5));
        surf = mix(surf, mix(A, vec3<f32>(1.0), 0.5), smoothstep(0.65, 0.9, abs(lat)) * 0.5);
        atmoCol = mix(A, vec3<f32>(0.7, 0.9, 1.0), 0.4);
    } else if (k.kind == 2) {
        let land = smoothstep(0.5, 0.56, fbm(q * 2.3 + seed) + 0.04 * noise3(q * 12.0 + seed));
        let relief = fbm(q * 7.0 + seed * 3.0);
        let landCol = mix(A, A * 0.55 + vec3<f32>(0.12, 0.09, 0.05), relief);
        let seaCol = mix(B, B * 1.6 + vec3<f32>(0.0, 0.05, 0.08), smoothstep(0.42, 0.5, fbm(q * 2.3 + seed)));
        surf = mix(seaCol, landCol, land);
        ocean = 1.0 - land;
        let ice = smoothstep(0.78, 0.86, abs(lat) + 0.06 * (relief - 0.5));
        surf = mix(surf, vec3<f32>(0.9, 0.95, 1.0), ice);
        let cq = vec3<f32>(q.x * 2.6, q.y * 5.0, q.z * 2.6) + seed * 1.3;
        let swirl = fbm(cq + 1.5 * (fbm(cq * 0.5 + 7.0) - 0.5));
        cloud = smoothstep(0.52, 0.72, swirl) * pl.misc.z;
        surf = mix(surf, vec3<f32>(0.95), cloud * 0.85);
        atmoCol = vec3<f32>(0.35, 0.6, 1.0);
    } else {
        let n = fbm(q * 3.5 + seed);
        let crack = 1.0 - smoothstep(0.0, 0.05, abs(n - 0.5));
        let pool = smoothstep(0.68, 0.8, fbm(q * 1.8 + seed * 2.0));
        surf = mix(B, B * 1.8, fbm(q * 9.0 + seed));
        glow = A * (crack * 0.9 + pool * 0.6) * (0.85 + 0.3 * noise3(q * 20.0 + seed));
        atmoCol = mix(A, vec3<f32>(1.0, 0.6, 0.3), 0.5);
    }
    let mu = saturate(dot(N, -v));
    var lit = vec3<f32>(0.0);
    var spec = vec3<f32>(0.0);
    var dusk = vec3<f32>(0.0);
    var day = 0.0;
    for (var i = 0; i < lightCount; i++) {
        let L = normalize(lights[i].pos.xyz - P);
        let nl = dot(N, L);
        var shade = 1.0;
        if (ringShadows && (k.ringOut > 0.0)) {
            let la = dot(L, k.axis);
            if (abs(la) > 1e-3) {
                let tl = dot(pl.center.xyz - P, k.axis) / la;
                if (tl > 0.0) {
                    shade = 1.0 - 0.8 * ringDensity(length(P + L * tl - pl.center.xyz), k, seed);
                }
            }
        }
        let Lc = lights[i].color.rgb * lights[i].pos.w * shade;
        let wrap = select(0.12 * pl.misc.z, 0.0, k.kind == 3);
        lit += Lc * saturate((nl + wrap) / (1.0 + wrap));
        day = max(day, saturate(nl * 0.5 + 0.5));
        dusk += Lc * exp(-pow(abs(nl / 0.18), 2.0));
        if (ocean > 0.0) {
            let hlf = normalize(L - v);
            spec += Lc * pow(abs(saturate(dot(N, hlf))), 60.0) * ocean * (1.0 - cloud) * 0.8;
        }
    }
    let limb = select(0.8 + 0.2 * mu, 0.55 + 0.45 * sqrt(mu), k.kind <= 1);
    var col = surf * (lit * 1.25 * limb + 0.02) + spec + glow;
    col += surf * vec3<f32>(0.08, 0.14, 0.35) * pow(abs(1.0 - day), 2.0) * 0.25;
    let rim = pow(max(1.0 - mu, 0.0), 3.0);
    let sunlit = lit + 0.15 * dusk;
    col += atmoCol * rim * pl.misc.z * (0.15 + sunlit * 0.9);
    col += vec3<f32>(1.0, 0.45, 0.2) * dusk * pl.misc.z * 0.08 * (1.0 - mu * 0.5);
    return col;
}

// planets.metal:149
fn shadePlanetSurface(pl: Planet, N: vec3<f32>, v: vec3<f32>, P: vec3<f32>, lightCount: i32) -> vec3<f32> {
    return shadePlanetSurfaceEx(pl, N, v, P, lightCount, false);
}

// planets.metal:155
fn shadeRing(pl: Planet, k: PlanetLook, Q: vec3<f32>, density: f32, lightCount: i32) -> vec3<f32> {
    let C = pl.center.xyz;
    let rp = pl.colorA.w;
    let base = mix(pl.colorA.rgb, vec3<f32>(0.92, 0.86, 0.74), 0.55) * (0.75 + 0.35 * density);
    var lit = vec3<f32>(0.0);
    for (var i = 0; i < lightCount; i++) {
        let L = normalize(lights[i].pos.xyz - Q);
        lit += lights[i].color.rgb * lights[i].pos.w * (0.25 + 0.75 * abs(dot(L, k.axis))) * planetShadow(Q, L, C, rp);
    }
    return base * (lit * 1.1 + 0.015) * (0.35 + 0.65 * density);
}

// planets.metal:172
fn planetsInShellWindows(sp0: vec4<f32>, sp1: vec4<f32>, count: i32) -> bool {
    let tx = vec4<f32>(sp0.x, sp0.z, sp1.x, sp1.z);
    let ty = vec4<f32>(sp0.y, sp0.w, sp1.y, sp1.w);
    let packed = tx * 25.0 - 0.5;
    let theta = packed - floor(packed / 4.0) * 4.0;
    let phi = ty * 6.2831853 - 3.1415927;
    var hit = vec4<f32>(0.0);
    for (var i = 0; i < count; i++) {
        let w = planets[i].window;
        let onShell = select(vec4<f32>(0.0, 0.0, 1.0, 1.0), vec4<f32>(1.0, 1.0, 0.0, 0.0), planets[i].center.w < 0.5);
        var dphi = abs(phi - w.z);
        dphi = min(dphi, 6.2831853 - dphi);
        hit += onShell * step(vec4<f32>(w.x), theta) * step(theta, vec4<f32>(w.y)) * step(dphi, vec4<f32>(w.w));
    }
    return dot(hit * step(vec4<f32>(1e-6), tx), vec4<f32>(1.0)) > 0.0;
}

// planets.metal:193
fn planetsNearShellPoint(X: vec3<f32>, R: f32, shell: i32, count: i32) -> bool {
    for (var i = 0; i < count; i++) {
        let pl = planets[i];
        if (i32(pl.center.w) != shell) {
            continue;
        }
        let C = pl.center.xyz;
        let re = max(pl.colorA.w, pl.axis.w);
        let d = max(R - length(C) + re, 0.0);
        let reach = re + sqrt(2.0 * R * d) + 0.05;
        if (dot(X - C, X - C) < (reach * reach)) {
            return true;
        }
    }
    return false;
}

// planets.metal:209
fn shadePlanetsOnShell(X: vec3<f32>, v: vec3<f32>, shell: i32, count: i32, lightCount: i32) -> vec4<f32> {
    var best = 1e9;
    var out_ = vec4<f32>(0.0);
    let halfChord = abs(dot(X, v));
    let inbound = dot(X, v) < 0.0;
    for (var i = 0; i < count; i++) {
        let pl = planets[i];
        if (i32(pl.center.w) != shell) {
            continue;
        }
        let C = pl.center.xyz;
        let rp = pl.colorA.w;
        let oc = X - C;
        let k = planetLook(pl);
        if (k.ringOut > 0.0) {
            let va = dot(v, k.axis);
            if (abs(va) > 1e-4) {
                let t = dot(C - X, k.axis) / va;
                let valid = select((t <= k.ringOut) && (t >= (-halfChord - k.ringOut)), (t >= -k.ringOut) && (t <= (halfChord + k.ringOut)), inbound);
                let key = select(-t, t, inbound);
                if (valid && (key < best)) {
                    let Q = X + v * t;
                    let dens = ringDensity(length(Q - C), k, pl.colorB.w);
                    if (dens > 0.3) {
                        best = key;
                        out_ = vec4<f32>(shadeRing(pl, k, Q, dens, lightCount), 1.0);
                    }
                }
            }
        }
        let b = dot(oc, v);
        let c = dot(oc, oc) - rp * rp;
        let disc = b * b - c;
        if (disc <= 0.0) {
            continue;
        }
        let t = -b - sqrt(disc);
        if (select((t > rp) || (t < (-halfChord - rp)), (t < -rp) || (t > (halfChord + rp)), inbound)) {
            continue;
        }
        let key = select(-t, t, inbound);
        if (key >= best) {
            continue;
        }
        best = key;
        let P = X + v * t;
        out_ = vec4<f32>(shadePlanetSurfaceEx(pl, normalize(P - C), v, P, lightCount, true), 1.0);
    }
    return out_;
}

// lensed.metal:3
fn diskNoise(r: f32, ang: f32, seed: f32) -> f32 {
    let p = vec3<f32>(cos(ang) * 2.6, sin(ang) * 2.6, r * 3.2 + seed);
    let n = fbm(p);
    let q = vec3<f32>(cos(ang) * 7.0, sin(ang) * 7.0, r * 9.0 - seed);
    return n * 0.75 + noise3(q) * 0.25;
}

// lensed.metal:12
fn deepen(c: vec3<f32>) -> vec3<f32> {
    return c * c / max(max(c.r, max(c.g, c.b)), 1e-4);
}

// lensed.metal:18
fn shadeDisk(h: vec4<f32>, rec: vec3<f32>, app: vec3<f32>, core: vec3<f32>, rin: f32, rout: f32, time: f32) -> vec4<f32> {
    let r = h.x;
    let phi = h.y;
    let g = h.z;
    let x = (r - rin) / (rout - rin);
    let prof = smoothstep(-0.02, 0.05, x) * (1.0 - smoothstep(0.45, 1.0, x));
    if (prof <= 0.0) {
        return vec4<f32>(0.0);
    }
    let omega = F.diskSpeed * pow(max(r, 0.0), -1.5);
    let T = F.flowPeriod;
    let ph = fract(time / T);
    let t0 = ph * T;
    let t1 = fract(ph + 0.5) * T;
    let w0 = 1.0 - abs(2.0 * ph - 1.0);
    let n = diskNoise(r, phi - omega * t0, 0.0) * w0 + diskNoise(r, phi - omega * t1, 41.0) * (1.0 - w0);
    let dens = smoothstep(0.28, 0.80, n);
    let heat = 1.0 - saturate(x);
    var warm = mix(deepen(rec) * 0.5, rec, smoothstep(0.0, 0.6, heat));
    warm = mix(warm, core, smoothstep(0.7, 1.0, heat) * 0.6);
    let appMax = max(app.r, max(app.g, app.b));
    let cool = mix(deepen(app) * 0.85, mix(app, vec3<f32>(appMax), 0.35), smoothstep(0.2, 1.0, heat));
    let shift = smoothstep(0.95, 1.30, g);
    let col = mix(warm, cool, shift);
    let beaming = pow(max(clamp(g, 0.35, 1.8), 0.0), 2.2);
    let radial = pow(max(rin / r, 0.0), 1.3);
    let emit = prof * radial * beaming * (0.30 + 1.1 * dens);
    let alpha = saturate(prof * (0.55 + 0.7 * dens) * 1.25);
    return vec4<f32>(col * emit * 2.2, alpha);
}

// lensed.metal:55
fn tdeDisk(h: vec4<f32>, T: f32) -> vec4<f32> {
    return shadeDisk(h, S.d.rgb, S.e.rgb, S.f.rgb, F.diskIn, S.c.w, T);
}

// lensed.metal:61
fn tdeStarSurface(st: vec4<f32>, T: f32) -> vec3<f32> {
    let n = octDecode(st.xy);
    let mu = st.z;
    let t = T;
    let gran = fbm(n * 16.0 + vec3<f32>(0.0, 0.0, t * 0.02));
    let cells = noise3(n * 45.0 + t * 0.02);
    var _t31: f32;
    if (S.a.w > 0.0) {
        _t31 = smoothstep(0.7, 0.78, fbm(n * 5.0 + 5.3)) * S.a.w;
    } else {
        _t31 = 0.0;
    }
    let spots = _t31;
    let base = S.a.rgb;
    let tint = pow(max(max(base, vec3<f32>(0.001)), vec3<f32>(0.0)), vec3<f32>(4.0 - 3.0 * sqrt(mu)));
    var col = tint * (0.25 + 0.95 * pow(max(mu, 0.0), 0.7)) * (0.85 + 0.25 * gran + 0.1 * cells);
    col *= 1.0 - spots * (0.85 - 0.5 * base * base);
    let tip = smoothstep(0.6, 0.98, n.x);
    col += mix(base, vec3<f32>(1.0), 0.3) * tip * 0.3 * (0.6 + 0.8 * gran);
    col += S.f.rgb * saturate(n.x) * 0.12 * (0.3 + 0.7 * mu);
    return col * 0.8;
}

// lensed.metal:81
fn tdeStreamColor(s: f32, u: f32, T: f32, fil: ptr<function, f32>) -> vec3<f32> {
    let flow = T * 0.012;
    let streaks = fbm(vec3<f32>((s - flow) * 7.0, u * 3.2, 3.0));
    let clumps = noise3(vec3<f32>((s - flow * 1.3) * 30.0, u * 1.5, 11.0));
    (*fil) = 0.12 + 1.3 * smoothstep(0.32, 0.78, streaks) * (0.6 + 0.6 * clumps);
    (*fil) = max((*fil), 1.2 * (1.0 - smoothstep(0.0, 0.12, s)));
    let star = S.a.rgb;
    let warm = mix(S.d.rgb, S.f.rgb, 0.25);
    var col = mix(star, warm * 0.8, smoothstep(0.03, 0.32, s));
    col = mix(col, deepen(warm) * 0.7, smoothstep(0.1, 0.6, s) * smoothstep(0.9, -0.2, (*fil)));
    let shock = exp(-pow(abs((s - 1.0) / 0.14), 2.0));
    col = mix(col, mix(S.f.rgb, vec3<f32>(1.0), 0.4) * 1.4, shock * 0.7);
    let bright = (1.1 - 0.65 * smoothstep(0.0, 0.5, s)) * (1.0 - 0.5 * smoothstep(1.1, 1.8, s));
    return col * bright;
}

// lensed.metal:97
fn lensedScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let wormhole = (F.scene > 0.5) && (F.scene < 1.5);
    let lightCount = i32(F.lightCount);
    var layers = array<vec4<f32>, 6>(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    var opaque = 6;
    if (!wormhole) {
        let rec = Pal.receding.rgb;
        let app = Pal.approaching.rgb;
        let core = Pal.core.rgb;
        let A = textureLoad(hitA, vec2<i32>(p), 0);
        if (A.w > 0.0) {
            let ia = min(i32(A.w) - 1, 5);
            layers[ia] = shadeDisk(A, rec, app, core, F.diskIn, F.diskOut, T);
            if (layers[ia].a >= 1.0) {
                opaque = ia;
            }
            let B = textureLoad(hitB, vec2<i32>(p), 0);
            let ib = min(i32(B.w) - 1, 5);
            if ((B.w > 0.0) && (ib < opaque)) {
                layers[ib] = shadeDisk(B, rec, app, core, F.diskIn, F.diskOut, T);
                if (layers[ib].a >= 1.0) {
                    opaque = min(opaque, ib);
                }
            }
        }
    }
    let count = i32(F.planetCount);
    var sp0 = vec4<f32>(0.0);
    var sp1 = vec4<f32>(0.0);
    if (count > 0) {
        sp0 = textureLoad(shell0P, vec2<i32>(p), 0);
        sp1 = textureLoad(shell1P, vec2<i32>(p), 0);
    }
    if ((count > 0) && planetsInShellWindows(sp0, sp1, count)) {
        var sp = array<vec4<f32>, 2>(sp0, sp1);
        var radii = array<f32, 2>(F.shellR0, F.shellR1);
        for (var s = 0; s < 2; s++) {
            for (var k = 0; k < 2; k++) {
                let tp = select(sp[s].zw, sp[s].xy, k == 0);
                if (tp.x <= 0.0) {
                    continue;
                }
                let packed = tp.x * 25.0 - 0.5;
                let ev = floor(packed / 4.0);
                let il = min(i32(ev), 5);
                if (il >= opaque) {
                    continue;
                }
                let theta = packed - ev * 4.0;
                let phi = tp.y * 6.2831853 - 3.1415927;
                let Xs = radii[s] * vec3<f32>(sin(theta) * cos(phi), cos(theta), sin(theta) * sin(phi));
                if (!planetsNearShellPoint(Xs, radii[s], s, count)) {
                    continue;
                }
                var _t32: vec4<f32>;
                if (s == 0) {
                    _t32 = textureLoad(shell0D, vec2<i32>(p), 0);
                } else {
                    _t32 = textureLoad(shell1D, vec2<i32>(p), 0);
                }
                let sd = _t32;
                let v = octDecode(select(sd.zw, sd.xy, k == 0));
                let pc = shadePlanetsOnShell(Xs, v, s, count, lightCount);
                if (pc.a > 0.0) {
                    layers[il] = pc;
                    opaque = il;
                }
            }
        }
    }
    var col = vec3<f32>(0.0);
    let info = textureLoad(infoTex, vec2<i32>(p), 0).x;
    if (opaque < 6) {
    } else if (!wormhole) {
        if (info >= 1.0) {
            col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy), false, T);
            col += Pal.ring.rgb * exp(-(info - 1.5) * 40.0) * 1.2 * F.ringStrength;
        }
    } else {
        let far = info < 0.0;
        col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy), far, T);
        let graze = abs(abs(info) - 1.0);
        let pulse = 0.8 + 0.2 * sin(T * 0.5);
        let rel = vec2<f32>(p) + 0.5 - E.throat.xy;
        var flare = 0.0;
        if (E.flare.y > 0.0) {
            var dAng = atan2(rel.y, rel.x) - E.flare.x;
            dAng -= 6.2831853 * floor(dAng / 6.2831853 + 0.5);
            flare = E.flare.y * exp(-pow(abs(dAng / E.flare.z), 2.0));
        }
        col += Pal.ring.rgb * exp(-graze * 90.0) * (0.35 * pulse + 2.5 * flare) * F.ringStrength;
        col += Pal.ring.rgb * flare * 0.25 * exp(-graze * 8.0);
        if (E.obj.z > 0.0) {
            let d = vec2<f32>(p) + 0.5 - E.obj.xy;
            let radial = normalize(E.obj.xy - E.throat.xy + 1e-4);
            let tang = vec2<f32>(-radial.y, radial.x);
            let sz = E.obj.w;
            let a = dot(d, radial);
            let b = dot(d, tang) / E.objDir.z;
            let head = exp(-(a * a + b * b) / (sz * sz));
            let v = E.objDir.xy;
            let along = dot(d, -v);
            let across = dot(d, vec2<f32>(-v.y, v.x));
            var _t33: f32;
            if (along > 0.0) {
                _t33 = exp(-along / (sz * 7.0)) * exp(-across * across / (sz * sz * 0.6));
            } else {
                _t33 = 0.0;
            }
            let trail = _t33;
            col += (vec3<f32>(1.0, 0.85, 0.6) * head * 2.5 + vec3<f32>(0.55, 0.75, 1.0) * trail * 0.7) * E.obj.z;
        }
    }
    for (var i = 5; i >= 0; i--) {
        col = col * (1.0 - layers[i].a) + layers[i].rgb;
    }
    return col;
}

// lensed.metal:192
@fragment
fn lensedFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * lensedScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// lensed.metal:201
fn tdeScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    var layers = array<vec4<f32>, 6>(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    var opaque = 6;
    let A = textureLoad(hitA, vec2<i32>(p), 0);
    if (A.w > 0.0) {
        let ia = min(i32(A.w) - 1, 5);
        layers[ia] = tdeDisk(A, T);
        if (layers[ia].a >= 1.0) {
            opaque = ia;
        }
        let B = textureLoad(hitB, vec2<i32>(p), 0);
        let ib = min(i32(B.w) - 1, 5);
        if ((B.w > 0.0) && (ib < opaque)) {
            layers[ib] = tdeDisk(B, T);
            if (layers[ib].a >= 1.0) {
                opaque = min(opaque, ib);
            }
        }
    }
    let star = textureLoad(shell1P, vec2<i32>(p), 0);
    if (star.w > 0.0) {
        let is = min(i32(star.w) - 1, 5);
        if (is < opaque) {
            layers[is] = vec4<f32>(tdeStarSurface(star, T), 1.0);
            opaque = is;
        }
    }
    var col = vec3<f32>(0.0);
    let info = textureLoad(infoTex, vec2<i32>(p), 0);
    if ((opaque == 6) && (info.x >= 1.0)) {
        col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy), false, T);
        col += Pal.ring.rgb * exp(-(info.x - 1.5) * 40.0) * 1.2 * F.ringStrength;
    }
    let sv = textureLoad(shell0P, vec2<i32>(p), 0);
    var gasBack = vec3<f32>(0.0);
    var gasFront = vec3<f32>(0.0);
    var aBack = 0.0;
    var aFront = 0.0;
    if ((sv.x + sv.y) > 0.002) {
        var fil: f32;
        let sc = tdeStreamColor(sv.z, sv.w, T, &fil) * S.b.x;
        aBack = 1.0 - exp(-sv.y * fil * 1.4);
        aFront = 1.0 - exp(-sv.x * fil * 1.4);
        gasBack = sc * aBack * 1.3;
        gasFront = sc * aFront * 1.3;
    }
    if ((S.b.y > 0.0) && ((info.y + info.z) > 0.001)) {
        let y = info.w;
        let knots = 0.4 + 0.9 * smoothstep(0.4, 0.85, noise3(vec3<f32>(y * 0.5 - T * 0.25, 0.0, 5.0)));
        let jc = S.c.rgb * knots * (0.12 + 0.45 * exp(-y / 3.0));
        gasBack += jc * info.z;
        gasFront += jc * info.y;
    }
    for (var i = 5; i >= 1; i--) {
        col = col * (1.0 - layers[i].a) + layers[i].rgb;
    }
    col = col * (1.0 - aBack) + gasBack;
    col = col * (1.0 - layers[0].a) + layers[0].rgb;
    col = col * (1.0 - aFront) + gasFront;
    if (star.w == 0.0) {
        let d = max(-star.z - 0.93, 0.0);
        col += S.a.rgb * (exp(-d * 10.0) * 0.35 + exp(-d * 3.0) * 0.025);
    }
    return col;
}

// lensed.metal:265
@fragment
fn tdeFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * tdeScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// stars.metal:3
fn shadeStar(st: Star, N: vec3<f32>, rd: vec3<f32>, time: f32) -> vec3<f32> {
    let mu = saturate(dot(N, -rd));
    let limb = 0.35 + 0.65 * pow(max(mu, 0.0), 0.6);
    let sa = st.misc.x;
    let cs = cos(sa);
    let sn = sin(sa);
    let q = vec3<f32>(cs * N.x - sn * N.z, N.y, sn * N.x + cs * N.z);
    let seed = st.misc.y;
    let gran = fbm(q * 7.0 + seed + vec3<f32>(0.0, 0.0, time * 0.04));
    let spots = smoothstep(0.70, 0.80, fbm(q * 2.2 + seed * 3.0)) * st.misc.z;
    return st.color.rgb * 0.8 * limb * (0.7 + 0.6 * gran) * (1.0 - 0.7 * spots);
}

// stars.metal:14
fn systemScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rd = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let ro = F.camPos.xyz;
    let starCount = i32(F.starCount);
    let planetCount = i32(F.planetCount);
    let lightCount = i32(F.lightCount);
    var tBest = 1e9;
    var hitStar = -1;
    var hitPlanet = -1;
    for (var i = 0; i < starCount; i++) {
        let oc = ro - stars[i].pos.xyz;
        let R = stars[i].pos.w;
        let b = dot(oc, rd);
        let disc = b * b - (dot(oc, oc) - R * R);
        if (disc > 0.0) {
            let t = -b - sqrt(disc);
            if ((t > 0.0) && (t < tBest)) {
                tBest = t;
                hitStar = i;
                hitPlanet = -1;
            }
        }
    }
    for (var i = 0; i < planetCount; i++) {
        let oc = ro - planets[i].center.xyz;
        let R = planets[i].colorA.w;
        let b = dot(oc, rd);
        let disc = b * b - (dot(oc, oc) - R * R);
        if (disc > 0.0) {
            let t = -b - sqrt(disc);
            if ((t > 0.0) && (t < tBest)) {
                tBest = t;
                hitPlanet = i;
                hitStar = -1;
            }
        }
    }
    var col: vec3<f32>;
    if (hitStar >= 0) {
        let st = stars[hitStar];
        let P = ro + rd * tBest;
        col = shadeStar(st, normalize(P - st.pos.xyz), rd, T);
    } else if (hitPlanet >= 0) {
        let pl = planets[hitPlanet];
        let P = ro + rd * tBest;
        col = shadePlanetSurface(pl, normalize(P - pl.center.xyz), rd, P, lightCount);
    } else {
        col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, rd, false, T);
    }
    for (var i = 0; i < starCount; i++) {
        let st = stars[i];
        let oc = st.pos.xyz - ro;
        let tc = dot(oc, rd);
        if (tc <= 0.0) {
            continue;
        }
        if ((tBest < (tc - st.pos.w)) && (hitStar != i)) {
            continue;
        }
        let w = ro + rd * tc - st.pos.xyz;
        let dperp = length(w);
        let R = st.pos.w;
        let scale = R * 0.9 * st.color.w;
        let x = max(dperp - R, 0.0);
        if (x > (scale * 14.0)) {
            continue;
        }
        let ang = atan2(dot(w, F.camUp.xyz), dot(w, F.camRight.xyz));
        let rays = 0.7 + 0.45 * noise3(vec3<f32>(cos(ang) * 3.0, sin(ang) * 3.0, T * 0.08 + st.misc.y));
        let glow = (0.55 * exp(-x / (scale * 0.3)) + 0.12 * exp(-x / scale)) * rays;
        col += st.color.rgb * glow;
    }
    return col;
}

// stars.metal:80
@fragment
fn systemFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * systemScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// stars.metal:101
fn wrapPi(a: f32) -> f32 {
    return a - 6.2831853 * floor(a / 6.2831853 + 0.5);
}

// stars.metal:103
fn noise2(p: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(noise3(p), noise3(p + vec3<f32>(31.4, 17.7, 5.3))) - 0.5;
}

// stars.metal:110
fn toStar(N: vec3<f32>, rot: f32) -> vec3<f32> {
    let a = vec3<f32>(kTiltC * N.x - kTiltS * N.y, kTiltS * N.x + kTiltC * N.y, N.z);
    let c = cos(rot);
    let s = sin(rot);
    return vec3<f32>(a.x, c * a.y - s * a.z, s * a.y + c * a.z);
}

// stars.metal:118
fn threads(c: f32, v: f32, spacing: f32, px: f32, seed: f32) -> f32 {
    let sp = max(spacing, 2.5 * px);
    let t = smoothstep(0.38, 0.66, noise3(vec3<f32>(c / sp, v, seed))) * 2.0;
    return mix(1.0, t, spacing / sp);
}

// stars.metal:125
fn granulation(P: vec3<f32>, T: f32, fw: f32) -> f32 {
    let k = 1.0 - smoothstep(0.15, 0.45, fw * 300.0);
    if (k <= 0.0) {
        return 0.0;
    }
    let g = P * 300.0 + vec3<f32>(0.31, 0.53, 0.79) * T * 0.04;
    let lane = smoothstep(0.0, 0.12, abs(noise3(g) - 0.5));
    return k * ((lane - 0.8) * 0.4 + (noise3(g * 2.1 + 7.0) - 0.5) * 0.12);
}

// stars.metal:133
fn hash33(p_in: vec3<f32>) -> vec3<f32> {
    var p = p_in;
    p = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    p += dot(p, p.yxz + 33.33);
    return fract((p.xxy + p.yxx) * p.zyx);
}

// stars.metal:141
fn network(P: vec3<f32>, T: f32, fw: f32) -> f32 {
    let x = P * 26.0 + vec3<f32>(noise2(P * 7.0 + 3.0), noise3(P * 7.0 + 9.0) - 0.5) * 1.4;
    let i = floor(x);
    let f = fract(x);
    var f1 = 8.0;
    var f2 = 8.0;
    for (var z = -1; z <= 1; z++) {
        for (var y = -1; y <= 1; y++) {
            for (var xk = -1; xk <= 1; xk++) {
                let g = vec3<f32>(f32(xk), f32(y), f32(z));
                let o = g + hash33(i + g) - f;
                let dd = dot(o, o);
                if (dd < f1) {
                    f2 = f1;
                    f1 = dd;
                } else if (dd < f2) {
                    f2 = dd;
                }
            }
        }
    }
    let edge = sqrt(f2) - sqrt(f1);
    let width = 0.25;
    let we = max(width, fw * 26.0 * 1.5);
    let line = exp(-edge / we) * (width / we);
    let beads = smoothstep(0.35, 0.75, noise3(x * 2.5 + vec3<f32>(0.0, 0.0, T * 0.01)));
    let kb = 1.0 - smoothstep(0.5, 1.0, fw * 65.0);
    return line * mix(0.8, 0.4 + 0.8 * beads, kb);
}

// stars.metal:166
fn activeRegion(i: i32, T: f32, spotAmt: f32) -> ActiveRegion {
    let fi = f32(i);
    let life = 700.0 + 500.0 * hash13(vec3<f32>(fi, 1.0, 3.0));
    let cyc = T / life + hash13(vec3<f32>(fi, 2.0, 3.0));
    let gen = floor(cyc);
    let age = fract(cyc);
    var r: ActiveRegion;
    r.vis = smoothstep(0.0, 0.15, age) * (1.0 - smoothstep(0.75, 1.0, age));
    let lat = (0.08 + 0.5 * hash13(vec3<f32>(fi, gen, 5.0))) * select(1.0, -1.0, hash13(vec3<f32>(fi, gen, 6.0)) < 0.5);
    let lon = 6.2831853 * hash13(vec3<f32>(fi, gen, 7.0));
    let cl = cos(lat);
    let sl = sin(lat);
    let co = cos(lon);
    let so = sin(lon);
    r.D = vec3<f32>(sl, cl * co, cl * so);
    r.e1 = vec3<f32>(0.0, -so, co);
    r.e2 = vec3<f32>(cl, -sl * co, -sl * so);
    r.size = 0.05 + 0.05 * hash13(vec3<f32>(fi, gen, 8.0));
    r.spots = step(hash13(vec3<f32>(fi, gen, 4.0)), spotAmt * 1.6) * smoothstep(0.05, 0.25, age) * (1.0 - smoothstep(0.55, 0.85, age));
    return r;
}

// stars.metal:187
fn sunspot(l: vec2<f32>, r: f32, seed: f32, fw: f32) -> f32 {
    let d = length(l);
    if ((r <= 0.0) || (d > (r * 1.2 + fw))) {
        return 1.0;
    }
    let u = l / max(d, 1e-6);
    let edge = r * (1.0 + 0.3 * (noise3(vec3<f32>(u * 1.7, seed)) - 0.5));
    let rs = d / edge;
    let soft = 0.05 + fw / edge;
    let pen = 1.0 - smoothstep(1.0 - soft, 1.0 + soft, rs);
    let umb = 1.0 - smoothstep(0.42 - soft, 0.42 + soft, rs);
    let nf = max(floor(6.2831853 * edge / 0.0018), 6.0);
    let fil = 0.5 + 0.5 * sin(atan2(l.y, l.x) * nf + 2.5 * noise3(vec3<f32>(l / edge * 3.0, seed + 3.0)));
    let k = saturate(0.0012 / fw - 0.5);
    let penB = 0.66 + 0.34 * (fil - 0.5) * k + 0.1 * (rs - 0.7);
    let v = mix(1.0, mix(penB, 0.2, umb), pen);
    return mix(1.0, v, saturate(r * r / (fw * fw)));
}

// stars.metal:207
fn prominence(L: vec2<f32>, Lp: f32, Hp: f32, arch: f32, seed: f32, T: f32, px: f32) -> f32 {
    let sn = L.x / Lp;
    let body = sqrt(saturate(1.0 - sn * sn));
    let top = Hp * body * (0.35 + 0.6 * noise3(vec3<f32>(sn * 2.5, seed, T * 0.004)) + 0.4 * noise3(vec3<f32>(sn * 14.0, seed, T * 0.01)));
    let feet = smoothstep(0.55, 0.7, noise3(vec3<f32>(sn * 4.0, seed + 4.0, 0.0)));
    let bottom = arch * Hp * 0.45 * body * (1.0 - feet);
    let soft = 0.3 * Hp + 2.0 * px;
    let mask = smoothstep(top + soft * 0.5, top - soft * 0.5, L.y) * smoothstep(bottom - soft * 0.3, bottom + soft * 0.3, L.y);
    if (mask <= 0.0) {
        return 0.0;
    }
    let e = length(vec2<f32>(sn, L.y / Hp));
    let c = mix(L.x + 0.35 * L.y * (noise3(vec3<f32>(sn * 1.5, seed, 1.0)) - 0.5), e * Lp, arch);
    let v = mix(L.y, atan2(L.y / Hp, sn) * Hp, arch);
    var thr = threads(c, v / 0.03 + T * 0.04, 0.004, px, seed);
    thr *= threads(c + 0.37 * Hp, v / 0.05 + T * 0.03, 0.009, px, seed + 3.0);
    let bubbles = smoothstep(0.2, 0.7, fbm(vec3<f32>(L / Hp * vec2<f32>(1.2, 2.0), seed + T * 0.003)));
    return mask * thr * (0.25 + 0.75 * bubbles);
}

// stars.metal:229
fn loopFamily(L: vec2<f32>, W: f32, Hh: f32, n: i32, fanChance: f32, seed: f32, T: f32, px: f32) -> f32 {
    if ((L.y < 0.0) || (abs(L.x) > (W * 1.7 + Hh * 0.5)) || (L.y > (Hh * 1.15))) {
        return 0.0;
    }
    var em = 0.0;
    let fan = step(hash13(vec3<f32>(seed, 3.0, 17.0)), fanChance);
    let side = select(1.0, -1.0, hash13(vec3<f32>(seed, 4.0, 17.0)) < 0.5);
    for (var k = 0; k < n; k++) {
        let fk = f32(k);
        let hk = hash33(vec3<f32>(seed * 7.3 + fk * 1.91, fk * 3.7 + 1.3, seed + 11.0));
        let h2 = hash13(vec3<f32>(seed, fk, 19.0));
        let xa = -0.85 + 0.25 * (hk.x - 0.5);
        var xb = mix(0.85 + 0.45 * (hk.y - 0.5), -0.55 + 1.6 * hk.y, fan);
        xb = max(xb, xa + 0.25);
        let w = W * 0.5 * (xb - xa);
        let c = side * W * 0.5 * (xa + xb);
        let hh = min(Hh * (0.4 + 0.6 * hk.z) * (0.7 + 0.3 * w / W), w * (0.9 + 2.0 * fract(h2 * 7.13)));
        let sh = (h2 - 0.5) * 1.1;
        var x = L.x - c - sh * L.y;
        x += 0.06 * w * sin(L.y / hh * (4.0 + 3.0 * hk.x) + fk * 2.3 + seed);
        let ax = abs(x) / w;
        let ay = L.y / hh;
        let f = ax * ax * ax + ay * ay;
        let g = vec2<f32>(3.0 * ax * ax / w, 2.0 * ay / hh);
        let dist = (f - 1.0) / max(length(g), 1e-4);
        let wl = (0.0006 + 0.0007 * hk.z) * (0.6 + 0.8 * h2);
        let we = max(wl, 1.2 * px);
        if (abs(dist) > (we * 3.0)) {
            continue;
        }
        let leg = 1.0 - saturate(ay);
        let along = noise3(vec3<f32>(leg * 7.0 - T * 0.04, fk * 1.7 + sign(x) * 5.0, seed + 2.0));
        let shape = 0.45 + 0.6 * smoothstep(0.3, 0.9, leg) + 0.35 * smoothstep(0.25, 0.0, leg);
        let amp = select(0.7 + 0.6 * hk.x, 0.3, h2 < 0.3);
        em += exp(-dist * dist / (we * we)) * (wl / we) * amp * shape * (0.15 + 1.8 * along * along);
    }
    let en = vec2<f32>(L.x / (W * 1.2), L.y / Hh);
    let haze = exp(-dot(en, en) * 2.5) * 0.1;
    return (em * 1.4 + haze) * exp(-L.y / (0.8 * Hh + 0.02)) * smoothstep(0.0, 0.004, L.y);
}

// stars.metal:269
fn stellarScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    var col: vec3<f32>;
    let W = F.camRight.w;
    let H = F.camUp.w;
    var q = vec2<f32>((f32(p.x) + 0.5 - W * 0.5) / (H * 0.5), -(f32(p.y) + 0.5 - H * 0.5) / (H * 0.5));
    q *= F.screenScale;
    let C = S.a.xy;
    let R = S.a.z;
    let px = 2.0 * F.screenScale / (H * R);
    let d = (q - C) / R;
    let r = length(d);
    let ang = atan2(d.y, d.x);
    let h = r - 1.0;
    let starCol = S.b.rgb;
    let spotAmt = S.b.w;
    var surf = max(mix(vec3<f32>(dot(starCol, vec3<f32>(0.2126, 0.7152, 0.0722))), starCol, 10.0), vec3<f32>(0.0));
    surf = pow(max(surf / max(max(surf.r, surf.g), max(surf.b, 1e-3)), vec3<f32>(0.0)), vec3<f32>(2.0));
    let chrom = mix(vec3<f32>(1.0, 0.28, 0.2), surf, 0.4);
    let hot = mix(surf, vec3<f32>(1.0), 0.45);
    let offDisk = smoothstep(1.0 - px * 0.7, 1.0 + px * 0.7, r);
    if (r < 1.0) {
        let N = vec3<f32>(d, sqrt(max(1.0 - r * r, 0.0)));
        let mu = N.z;
        let om = 1.0 - mu;
        let P = toStar(N, S.a.w);
        let fw = px / max(mu, 0.08);
        let gran = granulation(P, T, fw);
        let net = network(P, T, fw);
        let big = fbm(vec3<f32>(P * 3.2 + 5.0)) + 0.6 * (noise3(P * 12.0 + 1.0) - 0.5);
        let mid = (noise3(P * 70.0 + 2.0) - 0.5) * (1.0 - smoothstep(0.2, 0.5, fw * 70.0));
        var spot = 1.0;
        var plage = 0.0;
        var core = 0.0;
        var glow = 0.0;
        for (var i = 0; i < 12; i++) {
            let ar = activeRegion(i, T, spotAmt);
            let dv = P - ar.D;
            if ((ar.vis <= 0.0) || (dot(dv, dv) > (ar.size * ar.size * 6.0))) {
                continue;
            }
            var l = vec2<f32>(dot(dv, ar.e1), dot(dv, ar.e2));
            let le = l / (ar.size * vec2<f32>(0.8, 0.5));
            let pl = exp(-dot(le, le) * 1.5);
            plage += pl * ar.vis * (0.5 + 1.6 * net + 1.2 * max(mid, 0.0));
            glow += exp(-dot(le, le) * 0.35) * ar.vis;
            let lc = l / (ar.size * vec2<f32>(0.36, 0.22));
            core += exp(-dot(lc, lc)) * ar.vis * (0.3 + 1.2 * net + 1.5 * max(mid, 0.0));
            if (ar.spots > 0.0) {
                let seed = f32(i) * 7.1 + ar.size * 100.0;
                let rl = ar.size * (0.2 + 0.12 * fract(seed * 3.7)) * ar.spots;
                spot *= sunspot(l - ar.size * vec2<f32>(0.32, 0.04), rl, seed, fw);
                spot *= sunspot(l + ar.size * vec2<f32>(0.3, 0.07), rl * (0.5 + 0.3 * fract(seed * 5.3)), seed + 1.0, fw);
                for (var k = 0; k < 3; k++) {
                    let fk = f32(k);
                    let pc = ar.size * vec2<f32>(0.45 * fk - 0.4 + 0.1 * fract(seed * (fk + 2.1)), 0.15 * (fract(seed * (fk + 5.3)) - 0.5));
                    spot *= sunspot(l - pc, ar.size * (0.05 + 0.05 * fract(seed * (fk + 7.9))) * ar.spots, seed + fk + 2.0, fw);
                }
            }
        }
        var fil = 0.0;
        for (var i = 0; i < 2; i++) {
            let fi = f32(i);
            let life = 900.0 + 400.0 * hash13(vec3<f32>(fi, 21.0, 1.0));
            let cyc = T / life + hash13(vec3<f32>(fi, 22.0, 1.0));
            let gen = floor(cyc);
            let age = fract(cyc);
            let lat = (0.2 + 0.7 * hash13(vec3<f32>(fi, gen, 23.0))) * select(1.0, -1.0, hash13(vec3<f32>(fi, gen, 24.0)) < 0.5);
            let lon = 6.2831853 * hash13(vec3<f32>(fi, gen, 25.0));
            let cl = cos(lat);
            let sl = sin(lat);
            let co = cos(lon);
            let so = sin(lon);
            let D = vec3<f32>(sl, cl * co, cl * so);
            let dv = P - D;
            let Lf = 0.08 + 0.12 * hash13(vec3<f32>(fi, gen, 26.0));
            if (dot(dv, dv) > (Lf * Lf * 1.5)) {
                continue;
            }
            let tw = (hash13(vec3<f32>(fi, gen, 27.0)) - 0.5) * 1.2;
            var l = vec2<f32>(dot(dv, vec3<f32>(0.0, -so, co)), dot(dv, vec3<f32>(cl, -sl * co, -sl * so)));
            l = vec2<f32>(cos(tw) * l.x + sin(tw) * l.y, -sin(tw) * l.x + cos(tw) * l.y);
            let al = l.x / Lf;
            let y = l.y - Lf * 0.15 * sin(al * 2.5 + fi * 3.0) - Lf * 0.08 * (noise3(vec3<f32>(al * 5.0, fi, gen)) - 0.5);
            let w = 0.003 + 0.003 * hash13(vec3<f32>(fi, gen, 28.0));
            let we = max(w, fw * 1.2);
            fil = max(fil, exp(-y * y / (we * we)) * (w / we) * smoothstep(1.0, 0.6, abs(al)) * (0.5 + 0.6 * noise3(vec3<f32>(al * 14.0, y / w, fi + gen))) * smoothstep(0.0, 0.2, age) * (1.0 - smoothstep(0.8, 1.0, age)));
        }
        let ld = max(1.0 - vec3<f32>(0.32, 0.46, 0.6) * om - 0.12 * om * om, vec3<f32>(0.05));
        let enh = smoothstep(0.25, 0.8, big);
        var b = (1.0 + gran) * (0.07 + 0.3 * enh + 0.06 * mid + net * (0.55 + 1.5 * enh)) * spot * (1.0 - 0.7 * fil);
        b += plage * (4.0 + 1.0 * om);
        col = surf * ld * b * 0.6 + hot * glow * 0.3 + mix(hot, vec3<f32>(1.0), 0.6) * core * 2.5;
        col += chrom * 0.3 * exp(-(1.0 - r) / 0.004);
    } else {
        col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy), false, T) * 0.6;
        let u = d / r;
        if (h < 0.05) {
            let sp = max(0.0035, 2.0 * px);
            var jets = 0.0;
            for (var k = 0; k < 2; k++) {
                let fk = f32(k);
                let as_ = ang + (0.9 * (noise3(vec3<f32>(u * 8.0, 2.0 + fk * 5.0)) - 0.5) + 0.3 * (fk - 0.5)) * h;
                let cs = vec2<f32>(cos(as_), sin(as_)) / (sp * (1.0 + 0.4 * fk));
                let top = 0.005 + 0.011 * noise3(vec3<f32>(cs * 0.5, T * 0.03 + fk * 7.0));
                jets += smoothstep(top, top * 0.2, h) * smoothstep(0.25, 0.8, noise3(vec3<f32>(cs, h / 0.015 - T * 0.05 + fk * 3.0)));
            }
            let fringe = mix(0.5 * smoothstep(0.012, 0.002, h), jets * 0.75, 0.0035 / sp);
            col += chrom * (fringe * 0.8 + exp(-h / 0.002) * 0.5);
        }
        let hs = h * R / F.screenScale;
        let fade = exp(-hs * hs / 0.035);
        if (fade > 0.002) {
            let st = fbm(vec3<f32>(u * 1.6, 7.0 + T * 0.0015));
            let stream = smoothstep(0.45 + 0.1 * saturate(h - 0.3), 0.75, st);
            let rays = 0.8 + 0.4 * noise3(vec3<f32>(u * 45.0, h * 1.5));
            let rr = 1.0 + h;
            col += chrom * (0.16 * exp(-h / 0.02) + 0.2 * exp(-h / 0.1) * (0.6 + 0.8 * stream)) * fade;
            col += mix(surf, hot, 0.5) * (0.07 * pow(abs(rr), -8.0) + 0.07 * stream * pow(max(rr, 0.0), -3.0) * rays) * fade;
        }
        let arcMid = S.g.x;
        let arcHalf = S.g.y;
        var prom = 0.0;
        var loops = 0.0;
        for (var i = 0; (i < 3) && (h < 0.2); i++) {
            let fi = f32(i);
            let life = 500.0 + 300.0 * hash13(vec3<f32>(fi, 11.0, 1.0));
            let cyc = T / life + hash13(vec3<f32>(fi, 12.0, 1.0));
            let gen = floor(cyc);
            let age = fract(cyc);
            let a0 = arcMid + arcHalf * 0.9 * (2.0 * hash13(vec3<f32>(fi, gen, 13.0)) - 1.0);
            let Lp = 0.04 + 0.08 * hash13(vec3<f32>(fi, gen, 14.0));
            let Hp = 0.025 + 0.055 * hash13(vec3<f32>(fi, gen, 15.0));
            let s = wrapPi(ang - a0);
            if ((abs(s) > (Lp * 1.3)) || (h > (Hp * 1.6))) {
                continue;
            }
            let vis = smoothstep(0.0, 0.2, age) * (1.0 - smoothstep(0.75, 1.0, age));
            prom += prominence(vec2<f32>(s, h), Lp, Hp, hash13(vec3<f32>(fi, gen, 16.0)), fi * 5.3 + gen * 1.7, T, px) * vis;
        }
        for (var i = 0; (i < 3) && (h < 0.2); i++) {
            let fi = f32(i);
            let life = 400.0 + 300.0 * hash13(vec3<f32>(fi, 31.0, 1.0));
            let cyc = T / life + hash13(vec3<f32>(fi, 32.0, 1.0));
            let gen = floor(cyc);
            let age = fract(cyc);
            let a0 = arcMid + arcHalf * 0.9 * (2.0 * hash13(vec3<f32>(fi, gen, 33.0)) - 1.0);
            let Wl = 0.025 + 0.04 * hash13(vec3<f32>(fi, gen, 34.0));
            let Hl = 0.04 + 0.07 * hash13(vec3<f32>(fi, gen, 35.0));
            let lean = (hash13(vec3<f32>(fi, gen, 36.0)) - 0.5) * 0.5;
            let L = vec2<f32>(wrapPi(ang - a0) - lean * h, h + 0.008 * hash13(vec3<f32>(fi, gen, 37.0)));
            if ((abs(L.x) > (Wl * 1.7 + Hl * 0.5)) || (L.y > (Hl * 1.15))) {
                continue;
            }
            let vis = smoothstep(0.0, 0.2, age) * (1.0 - smoothstep(0.75, 1.0, age));
            let boost = 1.0 + 2.0 * S.c.z * exp(-pow(abs(wrapPi(a0 - S.c.x) / 0.15), 2.0));
            loops += loopFamily(L, Wl, Hl, 6 + i32(4.0 * hash13(vec3<f32>(fi, gen, 38.0))), 0.5, fi * 3.1 + gen, T, px) * vis * boost;
        }
        col += chrom * prom * 0.22 + mix(surf, hot, 0.4) * loops * 0.35;
    }
    if (S.c.z > 0.0) {
        let fa = S.c.x;
        let fb = S.c.z;
        let sz = S.c.w;
        let fp = S.f.x;
        let nrm = vec2<f32>(cos(fa), sin(fa));
        let tg = vec2<f32>(-nrm.y, nrm.x);
        var l = d - nrm * (1.0 - S.c.y);
        l = vec2<f32>(dot(l, tg), dot(l, nrm));
        if ((abs(l.x) < (sz * 3.0)) && (l.y < (sz * 3.0)) && (l.y > (-sz * 2.0))) {
            let seed = fa * 17.0;
            let sep = sz * (0.3 + 0.6 * pow(max(fp, 0.0), 0.6));
            let len = sz * 0.6;
            let w = max(0.002, 1.2 * px);
            var rib = 0.0;
            for (var k = -1; k <= 1; k += 2) {
                let fk = f32(k);
                let x = l.x - fk * sep - sz * 0.25 * (noise3(vec3<f32>(l.y / sz * 2.0, fk * 3.0 + seed, 0.0)) - 0.5) - fk * sz * 0.3 * pow(abs(abs(l.y) / len), 2.0);
                let knots = 0.4 + smoothstep(0.4, 0.85, noise3(vec3<f32>(l.y / sz * 7.0, fk * 5.0, T * 0.1)));
                rib += exp(-x * x / (w * w)) * knots * (0.002 / w);
            }
            rib *= exp(-pow(abs(l.y / len), 4.0)) * (1.0 - offDisk);
            let kern = exp(-length(l) / (sz * 0.12)) * (1.0 - smoothstep(0.0, 0.25, fp));
            let ah = sz * (0.35 + 0.9 * smoothstep(0.03, 0.6, fp));
            let arc = loopFamily(l + vec2<f32>(0.0, sz * 0.1), sep, ah, 10, 0.0, seed, T, px) * 1.6 * smoothstep(0.0, 0.15, fp);
            var glow = exp(-dot(l - vec2<f32>(0.0, ah * 0.4), l - vec2<f32>(0.0, ah * 0.4)) / (sz * sz)) * smoothstep(0.0, 0.05, fp) * (1.0 - smoothstep(0.15, 0.6, fp));
            let arcCol = mix(mix(hot, vec3<f32>(1.0), 0.5), mix(chrom, hot, 0.4), smoothstep(0.25, 0.8, fp));
            col += mix(hot, vec3<f32>(1.0), 0.7) * fb * (rib * 1.2 + kern * 1.5) + arcCol * arc * (0.35 + 0.4 * fb) + mix(hot, vec3<f32>(1.0), 0.3) * glow * 0.3 * fb;
        }
    }
    if (offDisk > 0.0) {
        if (S.f.w > 0.0) {
            let sa = S.f.y;
            let sp = S.f.z;
            let seed = fract(sa * 13.7) * 50.0;
            let L = vec2<f32>(wrapPi(ang - sa), h);
            let top = (0.1 + 0.15 * hash13(vec3<f32>(seed, 2.0, 1.0))) * pow(max(sin(3.14159265 * sp), 0.0), 0.8);
            let lean = (hash13(vec3<f32>(seed, 3.0, 1.0)) - 0.5) * 0.6;
            let bend = (hash13(vec3<f32>(seed, 5.0, 1.0)) - 0.5) * 2.0;
            let x = L.x - lean * L.y - bend * L.y * L.y;
            let wid = 0.006 + 0.1 * L.y;
            if ((abs(x) < (wid * 3.0 + 3.0 * px)) && (L.y < (top * 1.3 + 0.02))) {
                let xa = x / wid;
                let topk = top * (0.6 + 0.5 * noise3(vec3<f32>(xa * 1.5, seed, sp * 3.0)));
                let env = exp(-xa * xa * 0.7) * smoothstep(topk + 0.02, topk - 0.02, L.y);
                let flow = select(0.2, -0.3, sp < 0.5);
                var thr = threads(x, L.y / 0.02 + T * flow, 0.003, px, seed);
                thr *= 0.4 + 0.9 * smoothstep(0.3, 0.7, noise3(vec3<f32>(xa * 0.8, L.y / 0.03 + T * flow * 0.5, seed + 4.0)));
                let base = exp(-L.y / 0.005) * exp(-x * x / 1e-4);
                col += (chrom * env * thr * 1.3 + hot * base * 0.6) * S.f.w * offDisk;
            }
        }
        if (S.e.z > 0.0) {
            let ea = S.e.x;
            let fp = S.e.y;
            let seed = S.e.w;
            let L = vec2<f32>(wrapPi(ang - ea), h);
            let rise = max(fp - 0.2, 0.0) / 0.8;
            let Hh = 0.07 + 0.03 * smoothstep(0.0, 0.2, fp) + 2.6 * pow(max(rise, 0.0), 1.8);
            let Wp = 0.08 + 0.05 * smoothstep(0.2, 0.7, fp) + 0.35 * rise;
            if ((abs(L.x) < (Wp * 1.5 + Hh * 0.4 + 0.05)) && (L.y < (Hh * 1.4 + 0.05))) {
                let Lw = L + noise2(vec3<f32>(L * 2.0 / (0.15 + Hh), seed + T * 0.01)) * (0.01 + 0.2 * Hh) * smoothstep(0.0, 0.3, L.y / Hh);
                let en = Lw / vec2<f32>(Wp, Hh);
                let e = length(en);
                let uu = atan2(max(en.y, 0.0), en.x);
                let spacing = 0.003 * (1.0 + 6.0 * rise);
                let rope = smoothstep(0.5 - 0.25 * rise, 0.75 - 0.2 * rise, e) * smoothstep(1.1 + 0.1 * rise, 0.92 - 0.1 * rise, e);
                var thr = threads(e * Hh, uu * 6.0 - T * 0.03, spacing, px, seed);
                let twist = threads(e * Hh + 0.3 * Hh * sin(uu * 3.0), uu * 3.0, spacing * 1.5, px, seed + 9.0);
                let wisps = smoothstep(0.3 + 0.2 * rise, 0.6 + 0.1 * rise, fbm(vec3<f32>(Lw / (0.1 + Hh) * 2.0, seed)));
                let ridge = 1.0 - abs(2.0 * fbm(vec3<f32>(Lw / (0.1 + Hh) * vec2<f32>(4.0, 3.0) + vec2<f32>(uu, 0.0), seed + 5.0)) - 1.0);
                let filaments = ridge * ridge * ridge * 2.2;
                let loose = smoothstep(0.0, 0.35, rise);
                let combed = mix(0.6 * thr + 0.4 * twist * smoothstep(0.1, 0.4, fp), 1.0, 0.6 * loose);
                var em = rope * combed * mix(1.0, wisps * mix(1.0, filaments, loose), smoothstep(0.25, 0.6, fp));
                em *= smoothstep(0.0, 0.01, L.y) / (1.0 + 5.0 * Hh) * (1.0 - 0.4 * loose);
                let hang = 1.0 - smoothstep(0.15, 0.4, fp);
                if (hang > 0.0) {
                    em += prominence(L, Wp * 0.9, Hh * 0.95, 0.3, seed, T, px) * hang;
                }
                if ((fp > 0.4) && (L.y < 0.15)) {
                    let lx = abs(L.x) - Wp * 0.85;
                    em += exp(-lx * lx / 2e-4) * threads(L.x, L.y / 0.01 + T * 0.4, 0.003, px, seed + 2.0) * smoothstep(0.15, 0.03, L.y) * smoothstep(0.4, 0.6, fp) * 0.5;
                }
                col += mix(chrom, hot, 0.1) * em * 1.0 * S.e.z * offDisk;
            }
        }
        if (S.d.z > 0.0) {
            let ca = S.d.x;
            let fp = S.d.y;
            let seed = S.d.w;
            let nrm = vec2<f32>(cos(ca), sin(ca));
            let tg = vec2<f32>(-nrm.y, nrm.x);
            let L = vec2<f32>(dot(d, tg), dot(d, nrm));
            let hw = 0.35 + 0.15 * fract(seed * 0.37);
            let rF = 1.06 + 3.6 * pow(max(fp, 0.0), 1.25);
            let sw = sin(hw);
            let rB = rF / (1.0 + sw);
            let rb = rB * sw;
            if ((L.y > 0.0) && (abs(L.x) < (rb * 1.4 + 0.05)) && (L.y < (rF + rb * 0.4))) {
                let Lw = L + noise2(vec3<f32>(L * 1.5 / rb, seed + T * 0.01)) * rb * 0.15;
                let rel = Lw - vec2<f32>(0.0, rB);
                let rr = length(rel);
                let phi = atan2(rel.x, rel.y);
                let dB = rr - rb * (1.0 + 0.15 * (noise3(vec3<f32>(rel / max(rr, 1e-4) * 1.3, seed)) - 0.5));
                let th = 0.22 * rb;
                let shell = exp(-pow(abs(max(dB, 0.0) / (th * 0.45)), 2.0)) * exp(min(dB, 0.0) / th);
                let lead = 0.25 + 0.75 * smoothstep(-0.6, 0.9, cos(phi));
                let fib = mix(1.0, threads(dB + 0.1 * rb * noise3(vec3<f32>(phi * 2.0, seed, 3.0)), phi * 4.0, 0.07 * rb, px, seed), 0.45);
                let cq = vec3<f32>(Lw * 4.0 / rb, seed + 1.0);
                let clumps = 0.35 + 0.9 * smoothstep(0.25, 0.75, (noise3(cq) * 2.0 + noise3(cq * 2.1 + 3.0)) / 3.0 + 0.17);
                let front = shell * lead * fib * clumps;
                let th2 = atan2(L.x, L.y);
                let legs = exp(-pow(abs((abs(th2) - hw * 0.85) / 0.08), 2.0)) * smoothstep(rB, rB * 0.6, length(L)) * 0.12 * smoothstep(1.0, 1.3, length(L)) * clumps;
                let cp = rel + vec2<f32>(0.0, rb * 0.4);
                var cw = cp / rb;
                var core = 0.0;
                if (dot(cw, cw) < 0.3) {
                    cw += noise2(vec3<f32>(cp / rb * 3.0, seed + 7.0)) * 0.25;
                    core = exp(-dot(cw, cw * vec2<f32>(1.0, 1.6)) / 0.06) * smoothstep(0.4, 0.75, fbm(vec3<f32>(cw * vec2<f32>(5.0, 2.5), seed + 4.0)));
                }
                let cav = smoothstep(0.0, -0.35 * rb, dB) * (1.0 - exp(-dot(cw, cw) / 0.08));
                let dim = 1.0 / (rF * rF);
                col *= 1.0 - 0.3 * cav * S.d.z * offDisk;
                col += (mix(surf, hot, 0.5) * (front + legs) * 0.55 + chrom * core * 1.0) * dim * S.d.z * offDisk;
            }
        }
    }
    return col;
}

// stars.metal:571
@fragment
fn stellarFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * stellarScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// galaxy.metal:5
fn galaxyVelocity(r: f32, darkMatter: bool) -> f32 {
    if (darkMatter) {
        return 1.0 - exp(-r / 0.12);
    }
    let a = 0.08;
    return r / pow(max(r * r + a * a, 0.0), 0.75) * sqrt(a) / 0.6204;
}

// galaxy.metal:13
fn flowingDisk(r: f32, phi: f32, omega: f32, time: f32, T: f32, scale: f32, fp: f32) -> f32 {
    let ph = fract(time / T);
    let w0 = 1.0 - abs(2.0 * ph - 1.0);
    let a0 = phi - omega * ph * T;
    let a1 = phi - omega * fract(ph + 0.5) * T;
    let n0 = fbmLOD(vec3<f32>(cos(a0) * r * scale, sin(a0) * r * scale, 1.0), fp);
    let n1 = fbmLOD(vec3<f32>(cos(a1) * r * scale, sin(a1) * r * scale, 9.0), fp);
    return n0 * w0 + n1 * (1.0 - w0);
}

// galaxy.metal:28
fn starFormingRegions(r: f32, phi: f32, time: f32, gate: f32, dm: bool, irregular: bool) -> vec2<f32> {
    let N = 30.0;
    let ri = floor(r * N);
    let rc = (ri + 0.5) / N;
    var _t29: f32;
    if (irregular) {
        _t29 = G.motion.y * min(rc / 0.45, 1.0) * 0.8 / max(rc, 0.05);
    } else {
        _t29 = G.motion.y * galaxyVelocity(rc, dm) / max(rc, 0.01);
    }
    let om = _t29;
    let n = max(floor(6.2831853 * rc * N + 0.5), 3.0);
    let ca = fract((phi - om * time) / 6.2831853) * n;
    let ci = floor(ca);
    let h = hash13(vec3<f32>(ri, ci, 23.0));
    if (h < 0.6) {
        return vec2<f32>(0.0);
    }
    let c = (vec2<f32>(hash13(vec3<f32>(ri, ci, 24.0)), hash13(vec3<f32>(ri, ci, 25.0))) - 0.5) * 0.4;
    var d = vec2<f32>(fract(ca) - 0.5, r * N - ri - 0.5) - c;
    d.x *= 6.2831853 * rc * N / n;
    let big = hash13(vec3<f32>(ri, ci, 26.0));
    let size = 0.06 + 0.2 * big * big;
    let life = 0.5 + 0.5 * sin(time * 0.015 * (0.5 + h) + h * 40.0);
    let g = gate * (0.2 + 0.8 * life) * (0.5 + 0.5 * (h - 0.6) / 0.4) * (0.6 + 1.2 * big);
    let q = dot(d, d) / (size * size);
    return vec2<f32>(exp(-q) + 0.25 * exp(-q * 0.15), exp(-q * 6.0)) * g;
}

// galaxy.metal:53
fn satellite(ro: vec3<f32>, rd: vec3<f32>, R: f32, orbit: f32, incl: f32, node: f32, ang: f32, size: f32, compact: bool, tSat: ptr<function, f32>) -> f32 {
    var o = orbit * R * vec3<f32>(cos(ang), sin(ang) * sin(incl), sin(ang) * cos(incl));
    o = vec3<f32>(o.x * cos(node) - o.z * sin(node), o.y, o.x * sin(node) + o.z * cos(node));
    (*tSat) = dot(o - ro, rd);
    var w = ro + rd * (*tSat) - o;
    w.y /= 0.7;
    let s = length(w) / (size * R);
    var _t30: f32;
    if (compact) {
        _t30 = exp(-5.0 * sqrt(s)) * 6.0 + exp(-s * s) * 0.05;
    } else {
        _t30 = exp(-s * s * 0.7) * 0.07 + exp(-s * 2.5) * 0.12;
    }
    return _t30;
}

// galaxy.metal:65
fn galaxyScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rd = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let ro = F.camPos.xyz;
    var col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, rd, false, T);
    let type_ = i32(G.shape.x);
    let R = G.misc.x;
    let dm = G.motion.z > 0.5;
    let flat_ = select(0.5, 0.72, type_ == 2);
    let re = select(0.09, 0.2, type_ == 2) * R;
    let o2 = ro / vec3<f32>(1.0, flat_, 1.0);
    let d2 = normalize(rd / vec3<f32>(1.0, flat_, 1.0));
    let s = length(o2 + d2 * max(-dot(o2, d2), 0.0)) / re;
    let bulgeAmt = select(select(1.0, 1.6, type_ == 2), 0.15, type_ == 3);
    var bulge = G.core.rgb * (exp(-3.2 * pow(max(s, 0.0), 0.65)) * 1.8 + exp(-s * 0.35) * 0.04) * bulgeAmt;
    bulge *= mix(vec3<f32>(1.0), vec3<f32>(1.08, 0.97, 0.85), exp(-s * 1.5));
    if (type_ == 2) {
        var shells = 0.0;
        let sa = atan2(d2.y, d2.x);
        for (var k = 0; k < 3; k++) {
            let rs = 2.4 + 1.25 * f32(k);
            let edge = smoothstep(rs - 0.7, rs, s) * (1.0 - smoothstep(rs, rs + 0.06, s));
            let side = pow(max(0.5 + 0.5 * cos(sa + f32(k) * 3.14159 + 0.4), 0.0), 3.0);
            shells += edge * side / (1.0 + f32(k));
        }
        bulge += G.core.rgb * shells * 0.018;
    }
    var bloom = G.core.rgb * (exp(-s * s * 60.0) * 2.5 + exp(-s * 1.2) * 0.10) * select(1.0, 0.0, type_ == 3);
    bloom = mix(bloom, vec3<f32>(dot(bloom, vec3<f32>(0.33))), 0.3);
    let tClose = -dot(ro, rd);
    let dPerp = length(ro + rd * tClose) / R;
    col += G.core.rgb * exp(-dPerp / 0.45) * 0.025;
    {
        let cell = floor(rd / F.pixelAngle * 0.7);
        let h = hash13(cell + 41.0);
        let halo = exp(-dPerp / 0.5) * select(1.0, 2.5, type_ == 2);
        if (h > (1.0 - 0.006 * halo)) {
            col += mix(G.core.rgb, vec3<f32>(1.0), 0.4) * (0.5 + 2.0 * fract(h * 97.0));
        }
    }
    var satFront = vec3<f32>(0.0);
    var satBack = vec3<f32>(0.0);
    var tSat0 = 0.0;
    var tSat1 = 0.0;
    if (type_ != 3) {
        let satCol = mix(G.core.rgb, vec3<f32>(1.0), 0.15);
        let l0 = satellite(ro, rd, R, 1.15, 1.05, 0.5, G.misc.z, 0.035, true, &tSat0);
        let l1 = satellite(ro, rd, R, 1.6, -0.75, -0.9, G.misc.w, 0.13, false, &tSat1);
        satFront = satCol * l0;
        satBack = satCol * l1;
    }
    var emission = vec3<f32>(0.0);
    var dustOpacity = 0.0;
    var frontFrac = 1.0;
    let t = -ro.y / rd.y;
    if ((type_ != 2) && (t > 0.0)) {
        let P = ro + rd * t;
        let r = length(P.xz) / R;
        let phi = atan2(P.z, P.x);
        frontFrac = smoothstep(-1.0, 1.0, clamp((t - tClose) / (1.2 * re), -1.0, 1.0));
        let path = clamp(0.3 / abs(rd.y), 1.0, 4.0);
        let dustPath = clamp(0.3 / abs(rd.y), 1.0, 7.0);
        let fp = F.pixelAngle * t / (R * max(abs(rd.y), 0.08));
        if (r < select(1.2, 1.3, type_ == 3)) {
            let omega = G.motion.y * galaxyVelocity(r, dm) / max(r, 0.01);
            let a = phi - G.motion.x;
            let tanp = G.shape.z;
            let m = G.shape.y;
            let clumps = flowingDisk(r, phi, omega, T, G.motion.w, 9.0, fp * 9.0);
            let fine = flowingDisk(r, phi, omega, T, G.motion.w, 26.0, fp * 26.0);
            var smoothDisk = exp(-r / 0.24) * (1.0 - smoothstep(0.7, 1.1, r));
            var arm = 0.0;
            var ring = 0.0;
            var bar = 0.0;
            var knotsBand = 0.0;
            var irrGate = 0.0;
            if ((type_ == 0) || (type_ == 1)) {
                let r0 = select(0.12, G.shape.w, type_ == 1);
                let psi = m * (a - log(max(r, 0.02) / r0) / tanp);
                let env = smoothstep(r0 * 0.8, r0 * 1.4, r) * (1.0 - smoothstep(0.75, 1.2, r));
                let spurs = 0.55 + 0.75 * fine;
                let wave = 0.5 + 0.5 * cos(psi);
                arm = (pow(max(wave, 0.0), 3.0) * 0.8 + pow(abs(wave), 12.0) * 0.5) * env * spurs;
                var _t27: f32;
                if (type_ == 0) {
                    _t27 = smoothstep(r0 * 0.3, r0 * 1.1, r);
                } else {
                    _t27 = smoothstep(r0, r0 * 1.8, r);
                }
                let laneIn = _t27;
                let lane = pow(abs(0.5 + 0.5 * cos(psi + 0.6)), 10.0) * laneIn * (1.0 - smoothstep(0.7, 1.05, r));
                knotsBand = pow(abs(0.5 + 0.5 * cos(psi + 0.25)), 6.0) * env;
                let filaments = 0.35 + 0.9 * fine;
                let feather = smoothstep(0.62, 0.85, fine) * pow(max(0.5 + 0.5 * cos(psi + 1.3), 0.0), 3.0) * env;
                dustOpacity = lane * (0.3 + 0.7 * clumps) * filaments * 1.45 + feather * 0.35 + smoothDisk * smoothstep(0.55, 0.8, fine) * 0.12;
                if (type_ == 1) {
                    let bx = r * cos(a);
                    let by = r * sin(a);
                    let u = bx / G.shape.w;
                    let w = 0.08 * (1.0 - 0.45 * min(u * u, 1.6));
                    let v = by / w;
                    let lumpy = 0.85 + 0.3 * fine;
                    bar = (exp(-u * u * 1.4) + 0.3 * exp(-pow(abs((abs(u) - 0.9) / 0.16), 2.0))) * exp(-v * v) * lumpy;
                    let side = by * sign(bx) - w * (0.75 + 0.25 * u * u);
                    dustOpacity += exp(-u * u * 0.9) * exp(-pow(abs(side / (w * 0.35)), 2.0)) * 0.45 * (0.6 + 0.6 * clumps);
                    knotsBand += exp(-pow(abs((abs(u) - 0.95) / 0.12), 2.0)) * exp(-v * v * 0.8) * 0.7;
                }
            } else if (type_ == 4) {
                ring = exp(-pow(abs((r - 0.62) / 0.07), 2.0)) * (0.6 + 0.6 * fine);
                knotsBand = ring;
                dustOpacity = exp(-pow(abs((r - 0.55) / 0.03), 2.0)) * 0.5 * (0.4 + 0.8 * fine);
                smoothDisk *= 0.25;
            } else if (type_ == 3) {
                let env_a = phi - G.misc.y * 0.25;
                let e = vec2<f32>(cos(env_a), sin(env_a)) * r;
                let envelope = exp(-length(e / vec2<f32>(0.75, 0.45)) * 2.2) * (0.7 + 0.6 * fbmLOD(vec3<f32>(e * 1.8, 2.0 + T * 0.003), fp * 2.0)) * (1.0 - smoothstep(0.85, 1.3, r));
                let omIrr = G.motion.y * min(r / 0.45, 1.0) * 0.8 / max(r, 0.05);
                let Tf = G.motion.w;
                let ph = fract(T / Tf);
                let w0 = 1.0 - abs(2.0 * ph - 1.0);
                var lumps = 0.0;
                for (var k = 0; k < 2; k++) {
                    let tk = select(fract(ph + 0.5), ph, k == 0) * Tf;
                    let ak = phi - omIrr * tk;
                    let qk = vec3<f32>(cos(ak) * r, sin(ak) * r, 0.0) * 3.2 + vec3<f32>(0.0, 0.0, T * 0.006 + f32(k) * 7.0);
                    let warp = vec3<f32>(fbm(qk * 0.7 + 3.0), fbm(qk * 0.7 - 5.0), 0.0) - 0.5;
                    let v = fbmLOD(qk + warp * 1.6, fp * 3.2);
                    lumps += v * select(1.0 - w0, w0, k == 0);
                }
                smoothDisk = envelope * smoothstep(0.3, 0.7, lumps) * 1.2;
                arm = smoothstep(0.55, 0.8, lumps) * envelope * 3.0;
                let burst = 0.5 + 0.5 * sin(T * 0.15 + hash13(floor(vec3<f32>(e * 14.0, 1.0))) * 6.283);
                knotsBand = arm * (0.3 + 1.2 * burst * burst);
                irrGate = smoothstep(0.42, 0.7, lumps) * saturate(envelope * 4.0) * (0.5 + burst);
                dustOpacity = smoothDisk * smoothstep(0.62, 0.8, fine) * 0.35;
            }
            if (type_ != 3) {
                dustOpacity += exp(-r / 0.35) * (1.0 - smoothstep(0.6, 1.0, r)) * (0.05 + 0.08 * clumps);
            }
            let young = (arm + ring) * select(1.0, 1.5, type_ == 3);
            let knots = smoothstep(0.6, 0.8, clumps * 0.6 + fine * 0.4) * knotsBand;
            let armCol = mix(G.arms.rgb, mix(G.arms.rgb, vec3<f32>(1.0), 0.45), exp(-r / 0.25));
            let oldCol = select(G.core.rgb, mix(G.core.rgb, G.arms.rgb, 0.35), type_ == 3);
            let diskLight = oldCol * smoothDisk * (0.5 + 0.35 * clumps + 0.15 * fine) * 0.9 + G.core.rgb * bar * 1.3 + armCol * young * (0.3 + 0.8 * clumps) * exp(-r / 0.5) * 1.15 + G.nebula.rgb * knots * 1.1;
            emission = diskLight * mix(1.0, path, 0.35);
            var _t28: f32;
            if (type_ == 3) {
                _t28 = irrGate;
            } else {
                _t28 = smoothstep(0.2, 0.75, knotsBand);
            }
            let gate = _t28;
            if ((gate > 0.01) && (r > 0.1)) {
                let sf = starFormingRegions(r, phi, T, gate, dm, type_ == 3);
                emission += (G.nebula.rgb * sf.x * (0.55 + 0.6 * fine) * 1.1 + mix(G.arms.rgb, vec3<f32>(1.0), 0.6) * sf.y * 2.0) * mix(1.0, path, 0.35);
            }
            let ri = floor(r * 160.0);
            let rc = (ri + 0.5) / 160.0;
            let om = G.motion.y * galaxyVelocity(rc, dm) / max(rc, 0.01);
            let cellAng = (phi - om * T) * rc * 160.0;
            let h = hash13(vec3<f32>(ri, floor(cellAng), 5.0));
            if (h > (0.985 - 0.05 * young)) {
                emission += mix(G.core.rgb, G.arms.rgb, saturate(young * 2.0)) * (0.5 + young) * smoothDisk * 3.0;
            }
            dustOpacity = saturate(dustOpacity * dustPath);
        }
    }
    if (type_ != 2) {
        let edgeOn = 1.0 - smoothstep(0.08, 0.45, abs(rd.y));
        if (edgeOn > 0.0) {
            let P0 = ro + rd * tClose;
            let rr = length(P0.xz) / R;
            let z = abs(P0.y) / R;
            col += G.core.rgb * exp(-rr / 0.3) * exp(-z / 0.03) * 0.25 * edgeOn * (1.0 - 0.8 * dustOpacity);
        }
    }
    let dusty = mix(vec3<f32>(1.0), G.dust.rgb, dustOpacity);
    var behind = col + bulge * (1.0 - frontFrac);
    var inFront = bulge * frontFrac + bloom;
    let diskHit = (type_ != 2) && (t > 0.0);
    if (diskHit && (tSat0 > t)) {
        behind += satFront;
    } else {
        inFront += satFront;
    }
    if (diskHit && (tSat1 > t)) {
        behind += satBack;
    } else {
        inFront += satBack;
    }
    col = behind * dusty + emission * (1.0 - 0.8 * dustOpacity) + inFront;
    return col;
}

// galaxy.metal:273
@fragment
fn galaxyFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * galaxyScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// pulsar.metal:9
fn quadSpan(A: f32, B: f32, C: f32, s: vec2<f32>) -> vec2<f32> {
    let disc = B * B - 4.0 * A * C;
    if (abs(A) < 1e-6) {
        return s;
    }
    if (disc < 0.0) {
        return select(vec2<f32>(1.0, 0.0), s, A > 0.0);
    }
    let q = sqrt(disc);
    let r0 = (-B - q) / (2.0 * A);
    let r1 = (-B + q) / (2.0 * A);
    let lo = min(r0, r1);
    let hi = max(r0, r1);
    if (A < 0.0) {
        return vec2<f32>(max(s.x, lo), min(s.y, hi));
    }
    return vec2<f32>(select(max(s.x, hi), s.x, lo > s.x), select(min(s.y, lo), s.y, hi < s.y));
}

// pulsar.metal:21
fn spanUnion(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    if (a.x > a.y) {
        return b;
    }
    if (b.x > b.y) {
        return a;
    }
    return vec2<f32>(min(a.x, b.x), max(a.y, b.y));
}

// pulsar.metal:28
fn rotateAbout(v: vec3<f32>, k: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return v * c + cross(k, v) * s + k * dot(k, v) * (1.0 - c);
}

// pulsar.metal:37
fn beamLight(ro: vec3<f32>, rd: vec3<f32>, axis: vec3<f32>, spin: vec3<f32>, w: f32, trail: f32, pixAng: f32, T: f32, tHit: ptr<function, f32>) -> vec2<f32> {
    var ax = axis;
    var t = 0.0;
    var s = 0.0;
    var den = 1.0;
    for (var it = 0; it < 2; it++) {
        let b = dot(rd, ax);
        let e = dot(ax, ro);
        let dd = dot(rd, ro);
        den = max(1.0 - b * b, 1e-5);
        t = (b * e - dd) / den;
        s = e + t * b;
        if (it == 0) {
            ax = rotateAbout(axis, spin, -trail * clamp(s, 0.0, 40.0) * smoothstep(0.05, 0.4, sqrt(den)));
        }
    }
    (*tHit) = t;
    if ((s < 0.15) || (t < 0.0)) {
        return vec2<f32>(0.0);
    }
    let d0 = length(ro + rd * t - ax * s);
    let ws = w * s;
    if (d0 > (ws * 12.0)) {
        return vec2<f32>(0.0);
    }
    let along = smoothstep(0.15, 0.9, s) * exp(-s / 16.0) * smoothstep(6.0, 16.0, length(ax * s - ro));
    let sinPhi = sqrt(den);
    let path = smoothstep(0.08, 0.3, sinPhi) / max(sinPhi, 0.25);
    let wc = max(ws * 0.13, pixAng * t * 0.6);
    let knots = mix(1.0, 0.7 + 0.6 * noise3(vec3<f32>(s * 0.8 - T * 3.0, dot(axis, spin) * 7.0, 0.0)), max(sinPhi, 0.25));
    let wg = ws * 0.4;
    let glow = (exp(-(d0 * d0) / (wg * wg)) * knots + exp(-(d0 * d0) / (ws * ws)) * 0.25 + exp(-d0 / (ws * 1.5)) * 0.03) * along * path;
    let core = exp(-(d0 * d0) / (wc * wc)) * (ws * 0.13 / wc) * along * path * (0.85 + 0.3 * knots);
    return vec2<f32>(glow, core);
}

// pulsar.metal:70
fn pulsarScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rd = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let ro = F.camPos.xyz;
    let m = S.a.xyz;
    let spin = S.b.xyz;
    let b1 = normalize(cross(spin, m) + vec3<f32>(1e-6, 0.0, 0.0));
    let b2 = cross(m, b1);
    let w = S.a.w;
    let beamCol = S.c.rgb;
    let nebCol = S.d.rgb;
    let fieldCol = S.e.rgb;
    let ringCol = S.f.rgb;
    let beams = i32(S.c.w + 0.5);
    let fieldStyle = i32(S.d.w + 0.5);
    let nebulaOn = dot(nebCol, vec3<f32>(1.0)) > 0.0;
    let ringOn = dot(ringCol, vec3<f32>(1.0)) > 0.0;
    let tc = -dot(ro, rd);
    let dmin = length(ro + rd * tc);
    var tRing = 1e9;
    var ringT = 1.0;
    var ringEm = vec3<f32>(0.0);
    if (ringOn) {
        let sd = dot(rd, spin);
        let tp = -dot(ro, spin) / select(1e-4, sd, abs(sd) > 1e-4);
        let xp = ro + rd * tp;
        let rp = length(xp);
        if ((tp > 0.0) && (rp > 1.5) && (rp < 7.6)) {
            let e1 = normalize(cross(spin, vec3<f32>(1.0, 0.0, 0.0)));
            let e2 = cross(spin, e1);
            let az = atan2(dot(xp, e2), dot(xp, e1)) - T * 0.04;
            let pp = vec2<f32>(cos(az), sin(az)) * rp;
            let prof = smoothstep(1.6, 2.1, rp) * (1.0 - smoothstep(4.0, 7.5, rp));
            let lanes = 0.75 + 0.25 * sin(rp * 5.0 + 3.0 * noise3(vec3<f32>(pp * 0.6, T * 0.01)));
            let clumps = fbm(vec3<f32>(pp * 1.6, 3.0 + T * 0.015));
            let dens = prof * lanes * (0.15 + 1.4 * smoothstep(0.3, 0.8, clumps));
            let slant = 1.0 / max(abs(sd), 0.18);
            let fwd = pow(abs(max(dot(normalize(xp), -rd), 0.0)), 6.0);
            let lit = 2.5 / (rp * rp) * (0.3 + 2.5 * fwd) + 0.6 * exp(-(rp - 1.9) * 4.0);
            ringEm = ringCol * dens * lit * min(slant, 3.0) * 0.6;
            ringT = exp(-dens * 1.6 * slant);
            tRing = tp;
        }
    }
    var col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, rd, false, T) * ringT;
    let Rv = 14.0;
    if (dmin < Rv) {
        let half_ = sqrt(Rv * Rv - dmin * dmin);
        let N = 48;
        let dt = 2.0 * half_ / f32(N);
        let fieldOn = fieldStyle > 0;
        var lineAcc = 0.0;
        var lobeAcc = 0.0;
        var nebAcc = 0.0;
        let t0 = tc - half_;
        let seg = vec2<f32>(t0, tc + half_);
        let ro2 = dot(ro, ro);
        let rord = dot(ro, rd);
        var span = vec2<f32>(1.0, 0.0);
        if (nebulaOn) {
            let s0 = dot(ro, spin);
            let s1 = dot(rd, spin);
            span = quadSpan(s1 * s1 - 1.0, -2.0 * (rord - s0 * s1), 3.8 * 3.8 - ro2 + s0 * s0, seg);
        }
        let Rs = select(6.6, 7.8, nebulaOn);
        if (fieldOn || nebulaOn) {
            span = spanUnion(span, quadSpan(-1.0, -2.0 * rord, Rs * Rs - ro2, seg));
        }
        var iLo = 0;
        var iHi = -1;
        if (span.x <= span.y) {
            iLo = max(i32(floor((span.x - t0) / dt - 0.5)), 0);
            iHi = min(i32(ceil((span.y - t0) / dt - 0.5)), N - 1);
        }
        for (var i = iLo; i <= iHi; i++) {
            let ti = t0 + (f32(i) + 0.5) * dt;
            let x = ro + rd * ti;
            let r2 = dot(x, x);
            if (r2 < 0.09) {
                continue;
            }
            let r = sqrt(r2);
            let wgt = select(1.0, ringT, ti > tRing);
            if (fieldOn && (r < 6.5)) {
                let c = dot(x, m) / r;
                let s2 = max(1.0 - c * c, 1e-3);
                let L = r / s2;
                if (fieldStyle == 1) {
                    if ((L > 1.5) && (L < 6.5)) {
                        let u = dot(x, b1);
                        let v = dot(x, b2);
                        let rho = sqrt(u * u + v * v);
                        let ca = select(1.0, u / rho, rho > 1e-6);
                        let c3 = ca * (4.0 * ca * ca - 3.0);
                        if (c3 > 0.0) {
                            var lines = 0.0;
                            for (var k = 0; k < 3; k++) {
                                let Lk = 2.0 + 1.6 * f32(k);
                                let e = (L - Lk) / (0.06 * Lk);
                                lines += exp(-e * e);
                            }
                            let h1 = 0.5 + 0.5 * c3;
                            let h2 = h1 * h1;
                            let h4 = h2 * h2;
                            let h8 = h4 * h4;
                            let flow = 0.6 + 0.8 * smoothstep(0.55, 0.95, sin(c * 9.0 - T * 2.0 + L * 2.0) * 0.5 + 0.5);
                            lineAcc += lines * (h8 * h8 * h8) * smoothstep(0.3, 0.6, r) * flow * wgt;
                        }
                    }
                } else if (L < 7.0) {
                    let sh = 0.5 + 0.5 * cos(6.2831853 * (L * 0.85 - T * 0.12));
                    let lobe = exp(-L / 1.7) * (0.3 + 0.7 * sh * sh) * smoothstep(1.0, 1.7, L) * smoothstep(6.8, 5.5, L);
                    lobeAcc += lobe * (0.7 + 0.6 * noise3(x * 1.3 + vec3<f32>(0.0, T * 0.25, 0.0))) * wgt;
                }
            }
            if (nebulaOn) {
                let hgt = dot(x, spin);
                let ah = abs(hgt);
                let perp = sqrt(max(r2 - hgt * hgt, 0.0));
                let dp = perp - 4.2;
                let tq = (dp * dp + hgt * hgt * 3.0) / 0.9;
                if (tq < 12.0) {
                    let churn = noise3(x * 0.9 + vec3<f32>(0.0, T * 0.15, 0.0));
                    nebAcc += exp(-tq) * (0.4 + 0.9 * churn) * 0.07 * wgt;
                }
                let jq = perp / (0.25 + 0.06 * ah);
                if ((ah > 0.6) && (jq < 3.5)) {
                    let churn = noise3(x * 1.4 - vec3<f32>(0.0, T * 0.6 * sign(hgt), 0.0));
                    nebAcc += exp(-jq * jq) * exp(-ah / 5.0) * smoothstep(0.6, 1.6, ah) * (0.4 + 0.9 * churn) * 0.22 * wgt;
                }
            }
        }
        col += (fieldCol * (lineAcc * 0.14 + lobeAcc * 0.16) + nebCol * nebAcc) * dt;
    }
    if (beams > 0) {
        let coreCol = mix(beamCol, vec3<f32>(dot(beamCol, vec3<f32>(0.33))), 0.6) * 1.6;
        for (var k = 0; k < 2; k++) {
            if ((beams & (1i << u32(k))) == 0) {
                continue;
            }
            var tHit: f32;
            let bl = beamLight(ro, rd, select(-m, m, k == 0), spin, w, S.e.w, F.pixelAngle, T, &tHit);
            let vis = select(1.0, ringT, tHit > tRing);
            col += (beamCol * bl.x * 1.0 + coreCol * bl.y * 2.4) * vis;
        }
    }
    let starVis = select(1.0, ringT, tc > tRing);
    let b = dot(ro, rd);
    let disc = b * b - (dot(ro, ro) - 0.09);
    if (disc > 0.0) {
        let P = ro + rd * (-b - sqrt(disc));
        let pole = pow(abs(abs(dot(normalize(P), m))), 8.0);
        col = mix(col, vec3<f32>(0.85, 0.92, 1.0) * (2.0 + 4.0 * pole), starVis);
    }
    col += vec3<f32>(0.8, 0.9, 1.0) * (exp(-dmin / 0.35) * 1.2 + exp(-dmin / 1.5) * 0.12) * starVis;
    col += ringEm;
    let fl = S.b.w;
    if (fl > 0.001) {
        let wv = ro + rd * tc;
        let wx = abs(dot(wv, F.camRight.xyz));
        let wy = abs(dot(wv, F.camUp.xyz));
        let spikes = exp(-wy / 0.04) * exp(-wx / 1.6) + exp(-wx / 0.04) * exp(-wy / 1.1);
        col += (beamCol * (exp(-dmin / 1.1) * 1.8 + exp(-dmin / 2.5) * 0.15) + mix(beamCol, vec3<f32>(1.0), 0.5) * spikes * 1.2) * fl * starVis;
    }
    return col;
}

// pulsar.metal:237
@fragment
fn pulsarFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * pulsarScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// comet.metal:7
fn cometScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    var col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy), false, T);
    let W = F.camRight.w;
    let H = F.camUp.w;
    var q = vec2<f32>((f32(p.x) + 0.5 - W * 0.5) / (H * 0.5), -(f32(p.y) + 0.5 - H * 0.5) / (H * 0.5));
    q *= F.screenScale;
    let v = q - S.a.xy;
    let act = S.a.z;
    let L = S.a.w;
    let burst = S.b.w;
    let u = S.b.xy;
    let n = vec2<f32>(-u.y, u.x);
    let time = T;
    let a = dot(v, u);
    let b = dot(v, n);
    var ion = 0.0;
    let width = 0.012 + 0.05 * max(a, 0.0);
    let kink = (sin(a * 6.0 - time * 0.5) * 0.008 + sin(a * 2.3 - time * 0.21 + 1.7) * 0.012) * a;
    var bb = (b - kink) / width;
    let dc = select(0.0, max(a - S.c.w, 0.0), S.c.w > 0.0);
    if (dc > 0.0) {
        let sag = S.d.w * (0.06 * smoothstep(0.0, 0.5, dc) + 0.02 * sin(dc * 9.0 - time * 0.4));
        bb = (b - kink - sag) / (width * (1.0 + 0.6 * S.d.w * smoothstep(0.0, 0.3, dc)));
    }
    if ((a > -0.03) && ((bb * bb) < 14.0)) {
        let fan = b / (a + 0.06);
        let streak = fbm(vec3<f32>(a * 2.6 - time * 0.22, fan * 26.0, time * 0.03));
        let rays = pow(max(streak, 0.0), 3.0) * 3.2 + 0.35 * pow(abs(0.5 + 0.5 * cos(fan * 70.0 + streak * 6.0)), 6.0);
        ion = exp(-bb * bb) * exp(-max(a, 0.0) / (1.4 * L)) * (0.3 + rays) * smoothstep(-0.03, 0.04, a);
        ion += exp(-bb * bb * 9.0) * exp(-max(a, 0.0) / 0.12) * 0.6;
        if (S.c.w > 0.0) {
            let gap = exp(-pow(abs((a - S.c.w) / (0.05 + 0.08 * S.c.w)), 2.0));
            let regrow = smoothstep(S.c.w * 0.45, S.c.w * 0.95, a) * (1.0 - step(S.c.w, a));
            ion *= 1.0 - S.d.w * saturate(gap * 0.92 + regrow * 0.45);
            let knot = exp(-pow(abs((dc - 0.1) / 0.07), 2.0)) * step(S.c.w, a);
            let piece = smoothstep(0.0, 0.12, dc) * (1.0 - smoothstep(0.2, 0.7, dc));
            ion *= 1.0 + S.d.w * (1.8 * knot + 0.8 * piece);
        }
    }
    let ud = normalize(u + n * 0.45);
    let nd = vec2<f32>(-ud.y, ud.x);
    let ad = dot(v, ud);
    let bd = dot(v, nd) + S.b.z * ad * ad;
    var dustT = 0.0;
    let widthD = 0.02 + 0.16 * max(ad, 0.0);
    let bbD = bd / widthD;
    if ((ad > -0.03) && ((bbD * bbD) < 16.0)) {
        var bb = bbD;
        let side = select(0.8, 1.4, bb < 0.0);
        let prof = exp(-bb * bb * 0.8 * side * side) * (1.0 + 0.35 * exp(-pow(abs((bb + 0.9) / 0.5), 2.0)));
        let sl = bd * 40.0 + ad * 8.0 - time * 0.05;
        let striae = 0.72 + 0.28 * sin(sl) * fbm(vec3<f32>(ad * 2.0 - time * 0.04, bb, 9.0)) + 0.12 * sin(sl * 0.37 + 1.3);
        let grain = 0.85 + 0.3 * noise3(vec3<f32>(ad * 30.0, bb * 3.0, time * 0.02));
        dustT = prof * exp(-max(ad, 0.0) / (1.1 * L)) * striae * grain * smoothstep(-0.03, 0.06, ad);
    }
    let rr = length(v);
    let ang = atan2(v.y, v.x);
    let sunward = dot(v, -u) / max(rr, 1e-4);
    let lop = 1.0 + 0.45 * sunward;
    let spiral = ang - S.e.y + rr * 55.0;
    let jets = (pow(abs(0.5 + 0.5 * cos(spiral * 2.0)), 12.0) + 0.6 * pow(abs(0.5 + 0.5 * cos(spiral + 2.2)), 16.0)) * exp(-rr / 0.04) * smoothstep(-0.5, 0.6, sunward) * 0.9;
    let inner = exp(-rr / (0.022 * lop));
    let outer = exp(-rr / (0.08 * lop)) * 0.3 + exp(-rr / 0.22) * 0.035;
    let nucleus = exp(-pow(abs(rr / 0.005), 2.0)) * 5.0;
    let k = act * (1.0 + 2.5 * burst);
    let gas = mix(S.d.rgb, vec3<f32>(0.5, 1.0, 0.7), 0.7);
    var comaCol = gas * (inner * 1.5 + jets + outer * 0.6) + mix(S.d.rgb, gas, 0.4) * outer * 0.5;
    if (S.e.z > 0.0) {
        let c = S.a.xy + u * S.e.x * 0.45;
        let w = q - c;
        let rs = length(w);
        let facing = dot(w, -u) / max(rs, 1e-4);
        let hood = pow(max(saturate(0.5 + 0.5 * facing), 0.0), 1.5);
        let lumpy = 0.7 + 0.6 * noise3(vec3<f32>(atan2(w.y, w.x) * 3.0, rs * 12.0, 4.0));
        let front = exp(-pow(abs((rs - S.e.x) / (0.02 + S.e.x * 0.35)), 2.0)) * hood * lumpy;
        let fill = exp(-rs / max(S.e.x * 0.7, 0.01)) * 0.3;
        comaCol += mix(S.d.rgb, vec3<f32>(1.0), 0.35) * (front * 0.6 + fill * 0.7) * S.e.z;
    }
    col += S.c.rgb * mix(vec3<f32>(1.0), vec3<f32>(0.75, 0.9, 1.0), exp(-max(a, 0.0) / 0.2)) * ion * 0.9 * act;
    col += S.d.rgb * mix(vec3<f32>(1.0), vec3<f32>(1.05, 1.0, 0.92), exp(-max(ad, 0.0) / 0.3)) * dustT * 0.6 * act;
    col += comaCol * k + vec3<f32>(1.0) * nucleus;
    return col;
}

// comet.metal:108
@fragment
fn cometFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * cometScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// nebula.metal:191
fn nebulaScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rd = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let A = textureLoad(hitA, vec2<i32>(p), 0);
    let B = textureLoad(hitB, vec2<i32>(p), 0);
    let phase = fbm(vec3<f32>(vec2<f32>(p) * 0.004, 2.0)) * 6.2831853;
    let w = 0.5 + 0.5 * sin(T * 6.2831853 / S.a.x + phase * 2.0);
    let v = mix(A, B, w);
    let shimmer = 0.9 + 0.1 * sin(T * 0.3 + phase * 3.0);
    var col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, rd, false, T) * v.w;
    col += (S.b.rgb * v.x + S.c.rgb * v.y + S.d.rgb * v.z) * shimmer;
    if (i32(F.nebulaType) == 1) {
        let ro = F.camPos.xyz;
        let dmin = length(ro - rd * dot(ro, rd));
        col += vec3<f32>(0.85, 0.92, 1.0) * exp(-dmin / 0.18) * 2.5;
    }
    return col;
}

// nebula.metal:212
@fragment
fn nebulaFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * nebulaScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// planetary.metal:16
fn spheroidSpan(ro: vec3<f32>, rd: vec3<f32>, ax: vec3<f32>, a: f32, c: f32) -> vec2<f32> {
    let k = 1.0 / c - 1.0 / a;
    let o = ro / a + ax * (dot(ro, ax) * k);
    let d = rd / a + ax * (dot(rd, ax) * k);
    let A = dot(d, d);
    let B = dot(o, d);
    let C = dot(o, o) - 1.0;
    let disc = B * B - A * C;
    if (disc <= 0.0) {
        return vec2<f32>(1.0, 0.0);
    }
    let q = sqrt(disc);
    return vec2<f32>((-B - q) / A, (-B + q) / A);
}

// planetary.metal:27
fn sphereSpan(ro: vec3<f32>, rd: vec3<f32>, r: f32) -> vec2<f32> {
    let b = dot(ro, rd);
    let disc = b * b - (dot(ro, ro) - r * r);
    if (disc <= 0.0) {
        return vec2<f32>(1.0, 0.0);
    }
    let q = sqrt(disc);
    return vec2<f32>(-b - q, -b + q);
}

// planetary.metal:34
fn spanLength(s: vec2<f32>) -> f32 {
    return max(s.y - s.x, 0.0);
}

// planetary.metal:39
fn pnRimTexture(x: vec3<f32>, ax: vec3<f32>, R: f32, T: f32, seed: f32) -> f32 {
    let r = length(x);
    let u = x / max(r, 1e-4);
    let caps = 1.0 - 0.97 * smoothstep(0.35, 0.8, abs(dot(u, ax)));
    let clumps = fbm(x / R * 3.2 + vec3<f32>(seed, 0.0, T * 0.004));
    let fil = fbm(u * 7.0 + vec3<f32>(seed * 0.7, 0.0, r / R * 1.6 - T * 0.006));
    let streaks = pow(max(1.0 - abs(2.0 * fil - 1.0), 0.0), 3.0);
    let lanes = smoothstep(0.52, 0.68, fbm(x / R * 6.5 + vec3<f32>(seed + 2.0, T * 0.003, 0.0)));
    let body = 0.06 + 2.4 * pow(max(smoothstep(0.36, 0.76, clumps), 0.0), 1.6);
    return caps * body * (0.4 + 1.3 * streaks) * (1.0 - 0.75 * lanes);
}

// planetary.metal:53
fn pnRimColor(c: vec3<f32>, s: f32) -> vec3<f32> {
    let gold = c * vec3<f32>(1.0, 1.9, 0.55) + vec3<f32>(0.0, 0.03, 0.0);
    let deep = c * vec3<f32>(0.95, 0.5, 1.3);
    var _t26: vec3<f32>;
    if (s < 0.45) {
        _t26 = mix(gold, c, smoothstep(0.0, 0.45, s));
    } else {
        _t26 = mix(c, deep, smoothstep(0.45, 1.0, s));
    }
    return _t26;
}

// planetary.metal:60
fn pnRadius(x: vec3<f32>, ax: vec3<f32>, R: f32, el: f32) -> f32 {
    let h = dot(x, ax);
    return length(x - ax * h + ax * (h / el)) / R;
}

// planetary.metal:69
fn pnShell(ro: vec3<f32>, rd: vec3<f32>, ax: vec3<f32>, R: f32, el: f32, jitter: f32, colRim: vec3<f32>, T: f32, seed: f32) -> vec3<f32> {
    var front = 0.0;
    var back = 0.0;
    var outer = vec2<f32>(1.0, 0.0);
    for (var k = 0; k < 3; k++) {
        let ko = (0.8 + 0.16 * f32(k)) * jitter;
        let ki = 0.6 + 0.09 * f32(k);
        let so = spheroidSpan(ro, rd, ax, R * ko, R * el * ko);
        if (so.x >= so.y) {
            continue;
        }
        let si = spheroidSpan(ro, rd, ax, R * ki, R * el * ki);
        if (si.x < si.y) {
            front += si.x - so.x;
            back += so.y - si.y;
        } else {
            front += 0.5 * (so.y - so.x);
            back += 0.5 * (so.y - so.x);
        }
        outer = so;
    }
    if (outer.x >= outer.y) {
        return vec3<f32>(0.0);
    }
    let depth = min(0.2 * R, 0.5 * (outer.y - outer.x));
    let pf = ro + rd * (outer.x + depth);
    let pb = ro + rd * (outer.y - depth);
    let ca = abs(dot(ax, normalize(-ro)));
    let sp = saturate((pnRadius(ro + rd * dot(-ro, rd), ax, R, el) - 0.6) / 0.5);
    let sf = mix(saturate((pnRadius(pf, ax, R, el) - 0.8) / 0.35), sp, ca * ca);
    let sb = mix(saturate((pnRadius(pb, ax, R, el) - 0.8) / 0.35), sp, ca * ca);
    return (front * pnRimTexture(pf, ax, R, T, seed) * pnRimColor(colRim, sf) + back * pnRimTexture(pb, ax, R, T, seed + 3.1) * pnRimColor(colRim, sb)) / 3.0;
}

// planetary.metal:109
fn pnKnots(X: vec3<f32>, v: vec3<f32>, ap: vec3<f32>, bp: vec3<f32>, sa: f32, R: f32, amount: f32, colRim: vec3<f32>, pixW: f32, T: f32, seed: f32) -> vec4<f32> {
    let q = vec2<f32>(dot(X, ap) / sa, dot(X, bp) / R);
    let rho = length(q);
    let rho0 = 0.6;
    let dr = 0.075;
    let N = 72;
    if ((rho < (rho0 - 2.0 * dr)) || (rho > (rho0 + 6.0 * dr))) {
        return vec4<f32>(0.0);
    }
    let th = atan2(q.y, q.x);
    let ci = i32(floor((th / 6.2831853 + 0.5) * f32(N)));
    let cj = i32(floor((rho - rho0) / dr));
    var light = vec3<f32>(0.0);
    var absorb = 0.0;
    for (var dj = -2; dj <= 1; dj++) {
        let j = cj + dj;
        if ((j < 0) || (j > 4)) {
            continue;
        }
        for (var di = -1; di <= 1; di++) {
            let i = (ci + di + N) % N;
            let h3 = vec3<f32>(f32(i), f32(j), seed);
            let keep = amount * (0.42 - 0.07 * f32(j));
            if (hash13(h3) > keep) {
                continue;
            }
            let tk = (f32(i) + 0.15 + 0.7 * hash13(h3 + 1.7)) / f32(N) * 6.2831853 - 3.14159265;
            let rk = rho0 + (f32(j) + 0.15 + 0.7 * hash13(h3 + 4.3)) * dr;
            let K = ap * (cos(tk) * rk * sa) + bp * (sin(tk) * rk * R);
            let er = normalize(K);
            let et = cross(v, er);
            let d = X - K;
            let along = dot(d, er);
            let perp = dot(d, et);
            let hA = hash13(h3 + 11.1);
            let hB = hash13(h3 + 13.7);
            let hC = hash13(h3 + 17.3);
            let hD = hash13(h3 + 19.9);
            let hE = hash13(h3 + 23.5);
            let hF = hash13(h3 + 29.3);
            let h = max(R * (0.012 + 0.022 * hash13(h3 + 7.9) * hash13(h3 + 8.3)), pixW * 1.4);
            let lean = (hA - 0.5) * 1.1;
            let cl = cos(lean);
            let sl = sin(lean);
            let a2 = cl * along + sl * perp;
            let p2 = -sl * along + cl * perp;
            let stretch = 1.0 + 1.4 * hB;
            let hd = length(vec2<f32>(a2 / (h * stretch), p2 / h));
            let wrap = mix(0.6, -0.3, hC);
            let side = smoothstep(wrap, -1.0, a2 / (h * stretch));
            let lit = exp(-sq((hd - 0.85) / 0.6)) * side + 0.05 * exp(-hd * hd);
            let bright = select(0.35 + 1.3 * hD * hD, 0.0, hF < 0.15);
            let flick = 0.85 + 0.3 * noise3(vec3<f32>(f32(i), f32(j), T * 0.12));
            var kc = pnRimColor(colRim, 0.3 + 0.6 * hE);
            if (hE > 0.93) {
                kc = mix(kc, vec3<f32>(1.0, 0.92, 0.8), 0.55);
            }
            light += kc * lit * bright * flick;
            let L = h * (2.0 + 6.0 * hash13(h3 + 2.2));
            let curl = (hash13(h3 + 31.1) - 0.5) * 1.2 / L;
            let pc = perp - curl * along * along;
            var _t25: f32;
            if (along > 0.0) {
                _t25 = exp(-sq(pc / (h * (0.7 + 0.6 * along / L)))) * exp(-along / L);
            } else {
                _t25 = 0.0;
            }
            let tail = _t25;
            absorb = max(absorb, max(exp(-hd * hd * 1.2) * (0.35 + 0.4 * hB), tail * (0.2 + 0.35 * hA)));
        }
    }
    return vec4<f32>(light, absorb);
}

// planetary.metal:165
fn planetaryScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rd = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let ro = F.camPos.xyz;
    let ax = S.a.xyz;
    let R = S.a.w;
    let el = S.b.w;
    let seed = S.e.y;
    let colIn = S.b.rgb;
    let colRim = S.c.rgb;
    let colHalo = S.d.rgb;
    let tc = -dot(ro, rd);
    let X = ro + rd * tc;
    let dmin = length(X);
    let pixW = F.pixelAngle * length(ro);
    var col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, rd, false, T);
    var neb = vec3<f32>(0.0);
    var absorb = 0.0;
    var knotLight = vec3<f32>(0.0);
    if (dmin < (R * 3.6)) {
        let jitter = 0.9 + 0.22 * fbm(normalize(X + 1e-4) * 1.7 + vec3<f32>(seed, 1.0, 0.0));
        neb += pnShell(ro, rd, ax, R, el, jitter, colRim, T, seed) * 0.24;
        let skirt = exp(-pow(max(max(dmin - 0.9 * R, 0.0) / (0.45 * R), 0.0), 1.5)) * smoothstep(0.55 * R, 0.95 * R, dmin);
        neb += pnRimColor(colRim, 1.0) * skirt * 0.14 * sq(fbm(X / R * 2.2 + seed + 4.0));
        var inner = 0.0;
        for (var k = 0; k < 4; k++) {
            let ki = 0.54 + 0.11 * f32(k);
            inner += spanLength(spheroidSpan(ro, rd, ax, R * ki, R * el * ki * 1.04));
        }
        if (inner > 0.0) {
            let tex = 0.45 + 1.1 * pow(max(fbm(X / R * 2.4 + vec3<f32>(seed + 5.0, 0.0, T * 0.006)), 0.0), 1.5);
            let hollow = spanLength(spheroidSpan(ro, rd, ax, R * 0.32, R * el * 0.32));
            let c = saturate(dmin / (0.7 * R));
            let tint = mix(colIn * vec3<f32>(0.55, 0.8, 1.5), colIn * vec3<f32>(0.8, 1.15, 0.75), c * c);
            neb += tint * (inner / 4.0 - 0.55 * hollow) * tex * 0.046;
        }
        if (S.d.w > 0.5) {
            let out_ = smoothstep(0.9 * R, 1.3 * R, dmin) * exp(-max(dmin - 1.1 * R, 0.0) / (0.6 * R)) * smoothstep(3.5 * R, 2.2 * R, dmin);
            neb += colHalo * out_ * 0.03 * pow(max(fbm(X / R * 1.8 + seed + 9.0) * 1.6, 0.0), 2.5);
            for (var k = 0; k < 4; k++) {
                let ph = fract(T / 400.0 + f32(k) * 0.25);
                let rr = R * (1.15 + 0.85 * ph);
                let w = R * 0.07;
                let ring = exp(-sq((dmin - rr) / w));
                if (ring < 0.01) {
                    continue;
                }
                let u = normalize(X + 1e-4);
                let arcs = smoothstep(0.4, 0.75, fbm(u * 2.2 + vec3<f32>(f32(k) * 7.3 + seed, 0.0, 0.0)));
                let life = sq(sin(3.14159265 * ph)) * (1.0 - 0.6 * ph);
                neb += mix(colHalo, colHalo * vec3<f32>(1.0, 0.6, 1.4), ph) * ring * arcs * life * 0.09;
            }
        }
        if (S.e.w > 0.001) {
            let rr = S.e.z * R;
            let w = R * (0.05 + 0.06 * S.e.z);
            let shell = exp(-sq((dmin - rr) / w)) + 0.25 * smoothstep(rr, 0.5 * rr, dmin);
            let clumpy = 0.55 + 0.9 * fbm(normalize(X + 1e-4) * 4.0 + vec3<f32>(seed, 3.0, 0.0));
            neb += mix(colIn, vec3<f32>(1.0, 0.95, 0.9), 0.35) * shell * clumpy * S.e.w * 0.32;
        }
        if (S.c.w > 0.0) {
            let v = normalize(-ro);
            var ap = ax - v * dot(ax, v);
            ap = select(F.camRight.xyz, normalize(ap), length(ap) > 1e-3);
            let bp = cross(v, ap);
            let ca = abs(dot(ax, v));
            let sa = R * sqrt(el * el * (1.0 - ca * ca) + ca * ca);
            let kn = pnKnots(X, v, ap, bp, sa, R, S.c.w * mix(0.15, 1.0, smoothstep(0.35, 0.85, ca)), colRim, pixW, T, seed);
            knotLight = kn.rgb;
            absorb = kn.w;
        }
    }
    col = (col + neb) * (1.0 - 0.8 * absorb);
    col += knotLight * 0.9;
    let core = max(pixW * 0.9, R * 0.006);
    col += S.f.rgb * S.f.w * (exp(-(dmin * dmin) / (core * core)) * 5.0 + exp(-dmin / (R * 0.05)) * 0.35 + exp(-dmin / (R * 0.25)) * 0.05);
    return col;
}

// planetary.metal:256
@fragment
fn planetaryFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * planetaryScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// ringed.metal:21
fn rgDrift(lat: f32, T: f32, wind: f32) -> f32 {
    return T * wind * (0.0025 + 0.004 * cos(lat * 19.0));
}

// ringed.metal:25
fn rgBand(r: f32, a: f32, b: f32, e: f32) -> f32 {
    return smoothstep(a - e, a + e, r) * (1.0 - smoothstep(b - e, b + e, r));
}

// ringed.metal:35
fn rgRingOpacity(r_in: f32, fp_in: f32, P: vec4<f32>) -> f32 {
    var r = r_in;
    var fp = fp_in;
    let style = i32(P.x + 0.5);
    if (style == 3) {
        return 0.0;
    }
    r = 1.24 + (r - 1.24) / P.y;
    fp /= P.y;
    if ((r < 1.18) || (r > 2.42)) {
        return 0.0;
    }
    let e = max(fp * 0.7, 0.004);
    let k1 = 1.0 - smoothstep(0.25, 0.7, fp * 160.0);
    let k2 = 1.0 - smoothstep(0.25, 0.7, fp * 50.0);
    let fine = (noise3(vec3<f32>(r * 160.0, 1.0, 0.5)) - 0.5) * k1 + (noise3(vec3<f32>(r * 50.0, 2.0, 0.5)) - 0.5) * 0.9 * k2;
    let broad = noise3(vec3<f32>(r * 14.0, 3.0, 0.5)) - 0.5;
    var o: f32;
    if (style == 1) {
        o = rgBand(r, 1.3, 2.3, e * 4.0) * saturate(0.25 + 0.4 * smoothstep(1.3, 1.7, r) + 0.45 * broad + 0.25 * fine) * (1.0 - smoothstep(2.0, 2.3, r) * 0.5);
    } else if (style == 2) {
        o = rgBand(r, 1.4, 2.28, e * 4.0) * 0.035;
        for (var k = 0; k < 6; k++) {
            let rk = 1.55 + 0.13 * f32(k) + 0.03 * sin(f32(k) * 2.7);
            let wk = max(0.005 + 0.004 * fract(f32(k) * 0.618), e);
            o += exp(-sq((r - rk) / wk)) * (0.55 + 0.35 * fract(f32(k) * 0.37)) * min(1.0, 0.008 / wk);
        }
    } else {
        let c = rgBand(r, 1.24, 1.53, e * 2.0) * (0.14 + 0.08 * fine + 0.08 * broad + 0.08 * smoothstep(1.42, 1.53, r));
        let b = rgBand(r, 1.53, 1.95, e) * saturate(0.55 + 0.3 * smoothstep(1.58, 1.78, r) + 0.4 * fine + 0.5 * broad);
        let d = rgBand(r, 1.95, 2.02, e) * (0.1 + 0.08 * fine);
        var a = rgBand(r, 2.02, 2.27, e * 1.5) * saturate(0.45 + 0.3 * fine + 0.25 * broad - 0.15 * smoothstep(2.12, 2.27, r));
        a *= 0.25 + 0.75 * smoothstep(0.004, 0.01 + e, abs(r - 2.215));
        let w = max(0.006, e);
        let f = exp(-sq((r - 2.33) / w)) * 0.3 * (0.006 / w);
        o = c + b + d + a + f;
    }
    return saturate(o * P.z);
}

// ringed.metal:72
fn rgRingTint(col: vec3<f32>, r: f32) -> vec3<f32> {
    let inner = col * vec3<f32>(0.7, 0.75, 0.85);
    let middle = col * vec3<f32>(1.05, 1.0, 0.9);
    let outer = col * vec3<f32>(0.92, 0.94, 0.98);
    var _t24: vec3<f32>;
    if (r < 1.53) {
        _t24 = mix(inner, middle, smoothstep(1.4, 1.6, r));
    } else {
        _t24 = mix(middle, outer, smoothstep(1.9, 2.1, r));
    }
    let c = _t24;
    let v = noise3(vec3<f32>(r * 30.0, 5.0, 0.5)) - 0.5;
    return c * (vec3<f32>(1.0) + v * vec3<f32>(0.18, 0.04, -0.16));
}

// ringed.metal:82
fn rgUnit(P: vec3<f32>, n: vec3<f32>, R: f32) -> vec3<f32> {
    let h = dot(P, n);
    return normalize((P - n * h) / R + n * (h / (R * RG_FLAT)));
}

// ringed.metal:88
fn rgSphereShadow(P: vec3<f32>, L: vec3<f32>, M: vec3<f32>, rm: f32) -> f32 {
    if (rm <= 0.0) {
        return 1.0;
    }
    let s = dot(M - P, L);
    if (s <= 0.0) {
        return 1.0;
    }
    let d = length(M - (P + L * s));
    return smoothstep(rm * 0.75, rm * 1.25, d);
}

// ringed.metal:100
fn rgClouds(q: vec3<f32>, n: vec3<f32>, e1: vec3<f32>, e2: vec3<f32>, T: f32, light: vec3<f32>, dark: vec3<f32>, stormHead: f32, storm: f32, look: vec4<f32>) -> vec3<f32> {
    let lat = dot(q, n);
    let bs = look.x;
    let turb = look.y;
    let qr = rotateAbout(q, n, rgDrift(lat, T, look.z));
    let u1 = dot(qr, e1);
    let u2 = dot(qr, e2);
    let warp = fbm(vec3<f32>(u1 * 3.0, lat * 16.0 * bs, u2 * 3.0) + 4.0);
    let lt = lat + (warp - 0.5) * 0.05 * turb / bs;
    let fineBands = 0.5 + 0.5 * sin(lt * 38.0 * bs + 1.7 * sin(lt * 11.0 * bs));
    let broad = 0.5 + 0.5 * sin(lt * 9.0 * bs + 1.0);
    let streak = fbm(vec3<f32>(u1 * 5.0, lt * 70.0 * bs, u2 * 5.0) + 9.0);
    let t = smoothstep(0.12, 0.88, 0.5 * fineBands + 0.3 * broad + 0.4 * turb * (streak - 0.5));
    var c = mix(dark, light, t);
    c = mix(c, light * 1.06, smoothstep(0.2, 0.0, abs(lat)) * 0.45);
    c = mix(c, dark * vec3<f32>(0.55, 0.68, 0.85), smoothstep(0.72, 0.95, abs(lat)) * 0.7);
    if (storm > 0.0) {
        let lon = atan2(u2, u1);
        var dl = lon - stormHead;
        dl -= 6.2831853 * floor(dl / 6.2831853 + 0.5);
        let spread = 0.3 + 5.5 * storm;
        let across = (lat - RG_STORM_LAT) / (0.05 + 0.04 * storm);
        let churn = fbm(vec3<f32>(u1 * 9.0, lat * 60.0, u2 * 9.0) + vec3<f32>(0.0, 0.0, T * 0.02));
        let head = exp(-(dl * dl) / 0.05 - across * across);
        let tail = smoothstep(0.05, -0.1, dl) * smoothstep(-spread, -spread * 0.6, dl) * exp(-across * across * 0.7);
        let fade = smoothstep(0.0, 0.03, storm) * (1.0 - smoothstep(0.75, 1.0, storm));
        let white = saturate(head * 1.4 + tail * (0.45 + 1.0 * churn)) * fade;
        c = mix(c, vec3<f32>(1.0, 0.97, 0.9) * max(max(light.r, light.g), 0.8) * 1.2, white * 0.95);
    }
    return c;
}

// ringed.metal:132
fn ringedScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rd = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let ro = F.camPos.xyz;
    let n = S.a.xyz;
    let R = S.a.w;
    let L = S.b.xyz;
    let sunI = S.b.w;
    let sunCol = vec3<f32>(1.0, 0.97, 0.92) * sunI;
    let e1 = normalize(cross(n, F.camRight.xyz));
    let e2 = cross(n, e1);
    let ringCol = S.e.rgb;
    var tOpaque = 1e9;
    var base = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, rd, false, T);
    let sp = spheroidSpan(ro, rd, n, R, R * RG_FLAT);
    if ((sp.x < sp.y) && (sp.x > 0.0)) {
        tOpaque = sp.x;
        let P = ro + rd * sp.x;
        let h = dot(P, n);
        let N = normalize((P - n * h) / (R * R) + n * (h / (R * R * RG_FLAT * RG_FLAT)));
        let q = rgUnit(P, n, R);
        let head = S.c.w + rgDrift(RG_STORM_LAT, T - F.time, S.i.z);
        let alb = rgClouds(q, n, e1, e2, T, S.c.rgb, S.d.rgb, head, S.d.w, S.i);
        let nl = dot(N, L);
        let mu = saturate(dot(N, -rd));
        var shade = 1.0;
        let ln = dot(L, n);
        if (abs(ln) > 1e-3) {
            let ts = -h / ln;
            if (ts > 0.0) {
                shade *= 1.0 - 0.9 * rgRingOpacity(length(P + L * ts) / R, 0.004, S.j);
            }
        }
        shade *= rgSphereShadow(P, L, S.f.xyz, S.f.w) * rgSphereShadow(P, L, S.g.xyz, S.g.w) * rgSphereShadow(P, L, S.h.xyz, S.h.w);
        let diffuse = saturate((nl + 0.04) / 1.04);
        let limb = 0.6 + 0.4 * pow(max(mu, 0.0), 0.5);
        var col = alb * sunCol * diffuse * shade * limb;
        if ((h * ln) > 0.0) {
            col += alb * ringCol * 0.045 * sunI * (1.0 - saturate(nl * 3.0 + 0.3)) * (0.4 + 0.6 * abs(dot(N, n)));
        }
        col += mix(S.c.rgb, vec3<f32>(0.65, 0.78, 1.0), 0.4) * pow(max(1.0 - mu, 0.0), 3.0) * saturate(nl + 0.25) * 0.3 * sunI;
        base = col;
    }
    for (var m = 0; m < 3; m++) {
        let M = select(select(S.h, S.g, m == 1), S.f, m == 0);
        if (M.w <= 0.0) {
            continue;
        }
        let s = sphereSpan(ro - M.xyz, rd, M.w);
        if ((s.x < s.y) && (s.x > 0.0) && (s.x < tOpaque)) {
            tOpaque = s.x;
            let P = ro + rd * s.x;
            let N = normalize(P - M.xyz);
            let alb = 0.55 + 0.35 * fbm(N * 4.0 + f32(m) * 7.0);
            let lit = saturate(dot(N, L));
            let sh = spheroidSpan(M.xyz, L, n, R, R * RG_FLAT);
            let ecl = select(1.0, 0.03, (sh.x < sh.y) && (sh.y > 0.0));
            base = vec3<f32>(0.9, 0.9, 0.95) * alb * sunCol * lit * ecl * 0.9;
        }
    }
    var col = base;
    let dn = dot(rd, n);
    if (abs(dn) > 1e-4) {
        let tr = -dot(ro, n) / dn;
        if ((tr > 0.0) && (tr < tOpaque)) {
            let Q = ro + rd * tr;
            let r = length(Q) / R;
            let fp = F.pixelAngle * tr / R / max(abs(dn), 0.08);
            let a = rgRingOpacity(r, fp, S.j);
            if (a > 0.002) {
                let rs = 1.24 + (r - 1.24) / S.j.y;
                let period = select(select(700.0, 420.0, rs < 1.98), 260.0, rs < 1.53);
                let qa = rotateAbout(Q / length(Q), n, -T * 6.2831853 / period);
                let clumps = 0.85 + 0.3 * noise3(vec3<f32>(dot(qa, e1) * 5.0, dot(qa, e2) * 5.0, rs * 55.0));
                let qs = rotateAbout(Q / length(Q), n, -T * 0.012 + (rs - 1.75) * 0.25);
                let az = noise3(vec3<f32>(dot(qs, e1) * 28.0, dot(qs, e2) * 28.0, T * 0.003 + rs * 0.8));
                let spokes = smoothstep(0.68, 0.88, az) * rgBand(rs, 1.6, 1.92, 0.08) * S.j.w;
                let ln = dot(L, n);
                let litFace = (ln * dot(ro - Q, n)) > 0.0;
                let fwd = pow(abs(saturate(dot(rd, L))), 6.0);
                let grazing = pow(max(abs(ln), 0.0), 0.35);
                var I = select(a * (1.0 - a) * (1.0 + 3.5 * fwd) * grazing * (1.0 + 0.6 * spokes * fwd), a * grazing * (1.0 + 0.8 * fwd * (1.0 - a)) * (1.0 - 0.12 * spokes), litFace);
                let sh = spheroidSpan(Q, L, n, R, R * RG_FLAT);
                if ((sh.x < sh.y) && (sh.y > 0.0)) {
                    I *= 0.02;
                }
                col = rgRingTint(ringCol, rs) * sunCol * I * clumps * 0.85 + base * (1.0 - a);
            }
        }
    }
    return col;
}

// ringed.metal:234
@fragment
fn ringedFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * ringedScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// aurora.metal:78
fn auEmission_auLut(p: vec3<f32>, pole: vec3<f32>, pe1: vec3<f32>, pe2: vec3<f32>, T: f32) -> vec3<f32> {
    let r = length(p);
    let a = r - 1.0;
    if ((a < (AU_BASE - 0.0015)) || (a > AU_TOP)) {
        return vec3<f32>(0.0);
    }
    let u = p / r;
    let gam = acos(clamp(dot(u, pole), -1.0, 1.0));
    let act = S.c.w;
    let sub = S.d.w;
    let rho = S.a.w + 0.012 + 0.012 * sub;
    if (abs(gam - rho) > 0.12) {
        return vec3<f32>(0.0);
    }
    let psi = atan2(dot(u, pe2), dot(u, pe1));
    let lu = psi * (0.5 / 3.14159265358979) + 0.5;
    let la = textureSampleLevel(auLut, linearClamp, vec2<f32>(lu, 0.25), 0.0);
    let edge = rho + la.x;
    let d = gam - edge;
    if (abs(d) > 0.08) {
        return vec3<f32>(0.0);
    }
    let above = max(a - AU_BASE, 0.0);
    let spread = 1.0 + 70.0 * above;
    var sheets = 0.0;
    for (var k = 0; k < 3; k++) {
        let off = f32(k) * 0.011 + 0.004 * sin(psi * (3.0 + f32(k)) + f32(k) * 1.7 + T * 0.01 * act);
        let w = (0.0024 + 0.0012 * f32(k)) * spread;
        let dk = d - off;
        sheets += exp(-dk * dk / (w * w)) * (1.0 - 0.28 * f32(k)) / sqrt(spread);
    }
    let diffuse = 0.012 * smoothstep(0.0, 0.01, d) * exp(-max(d, 0.0) / 0.025) * smoothstep(0.075, 0.04, d);
    let lb = textureSampleLevel(auLut, linearClamp, vec2<f32>(lu, 0.75), 0.0);
    let r1 = la.y;
    let r2 = la.z;
    let fineK = exp(-above / 0.012);
    let rays = 0.12 + 0.9 * lb.z * fineK + (0.9 * lb.w + 0.25 * (1.0 - fineK));
    let patches = la.w;
    let boost = S.b.w * (1.0 + 1.3 * sub);
    let bright = boost * sheets * rays * patches;
    let green = smoothstep(AU_BASE - 0.0008, AU_BASE + 0.0008, a) * (0.3 + 0.9 * exp(-max(a - AU_BASE, 0.0) / 0.004)) * exp(-max(a - AU_BASE - 0.002, 0.0) / 0.014);
    let topH = lb.x;
    let red = smoothstep(topH - 0.012, topH, a) * exp(-max(a - topH, 0.0) / 0.012) * 0.24;
    let fringe = exp(-sq((a - AU_BASE + 0.0004) / 0.0011)) * (0.45 + 0.6 * sub);
    let reach = 0.036 + 0.008 * r1 + 0.03 * r2;
    let top = smoothstep(reach + 0.022, reach - 0.014, a);
    let g = mix(S.b.rgb * vec3<f32>(0.35, 0.95, 1.25), S.b.rgb * vec3<f32>(1.25, 1.0, 0.55), lb.y);
    return bright * (g * green + S.c.rgb * red) * top + bright * S.d.rgb * fringe + boost * diffuse * patches * g * green;
}

// aurora.metal:144
fn auGeo(P: vec3<f32>, lat: ptr<function, f32>, lon: ptr<function, f32>) -> vec3<f32> {
    let phi = AU_VIEW_LAT;
    let north = vec3<f32>(0.0, sin(phi), cos(phi));
    let meridian = vec3<f32>(0.0, cos(phi), -sin(phi));
    (*lat) = asin(clamp(dot(P, north), -1.0, 1.0));
    (*lon) = S.g.w + atan2(P.x, dot(P, meridian));
    return vec3<f32>(cos((*lat)) * cos((*lon)), cos((*lat)) * sin((*lon)), sin((*lat)));
}

// aurora.metal:155
fn auEarth_earthLights_earthGround(lat: f32, lon: f32, g: vec3<f32>, fp: f32, T: f32, cloudOut: ptr<function, f32>) -> vec3<f32> {
    let uv = vec2<f32>(lon / (2.0 * 3.14159265358979) + 0.5, (1.57079632679490 - lat) / (1.57079632679490 - AU_MAP_SOUTH));
    let lod = log2(max(fp, 1e-6) / (AU_TEXEL * sqrt(max(cos(lat), 0.05))));
    var li = sq(textureSampleLevel(earthLights, mipRepeat, uv, max(lod, 0.0)).r);
    let gr = sq(textureSampleLevel(earthGround, mipRepeat, uv, max(lod - 2.0, 0.0)).r);
    let sharp = 1.0 - smoothstep(-1.5, 0.0, lod);
    let specks = smoothstep(0.42, 0.7, fbmLOD(g * 1400.0 + 13.0, fp * 1400.0));
    li *= mix(1.0, 0.35 + 2.2 * specks, sharp);
    let lights = li * S.e.w * 2.6;
    let lc = mix(S.e.rgb, vec3<f32>(0.85, 0.9, 1.0), smoothstep(0.15, 0.9, li) * 0.55);
    let cloud = smoothstep(0.46, 0.78, fbm(g * 4.0 + vec3<f32>(S.g.y + 7.0, 0.0, T * 0.0004))) * S.f.x;
    (*cloudOut) = cloud;
    let moon = S.f.y;
    var col = lc * lights * (1.0 - 0.85 * cloud);
    col += (vec3<f32>(0.0015, 0.003, 0.008) + vec3<f32>(0.11, 0.1, 0.095) * max(gr - 0.027, 0.0)) * moon;
    col += vec3<f32>(0.02, 0.022, 0.03) * cloud * moon;
    return col;
}

// aurora.metal:184
fn auGround(g: vec3<f32>, fp: f32, T: f32, cloudOut: ptr<function, f32>) -> vec3<f32> {
    let seed = S.g.y;
    let land = smoothstep(0.5, 0.54, fbm(g * 2.2 + seed) + 0.12 * (fbmLOD(g * 9.0 + 3.0, fp * 9.0) - 0.5));
    let pop = smoothstep(0.36, 0.7, fbm(g * 5.0 + seed + 11.0)) * land;
    let fine = fbmLOD(g * 160.0 + 7.0, fp * 160.0);
    let specks = smoothstep(0.5, 0.66, fbmLOD(g * 700.0 + 13.0, fp * 700.0));
    let towns = smoothstep(0.5, 0.78, fine) * (0.5 + 5.0 * specks) + smoothstep(0.45, 0.6, fbmLOD(g * 35.0 + 2.0, fp * 35.0)) * 0.2;
    let lights = pop * towns * S.e.w * 0.6;
    let lc = mix(S.e.rgb, vec3<f32>(0.85, 0.9, 1.0), smoothstep(0.55, 0.8, noise3(g * 300.0 + 5.0)) * 0.6);
    let cloud = smoothstep(0.46, 0.78, fbm(g * 4.0 + vec3<f32>(seed + 7.0, 0.0, T * 0.0004))) * S.f.x;
    (*cloudOut) = cloud;
    let moon = S.f.y;
    var col = lc * lights * (1.0 - 0.85 * cloud);
    col += mix(vec3<f32>(0.002, 0.004, 0.01), vec3<f32>(0.007, 0.006, 0.005), land) * moon;
    col += vec3<f32>(0.02, 0.022, 0.03) * cloud * moon;
    return col;
}

// aurora.metal:205
fn auLightning(g: vec3<f32>, cloud: f32, T: f32, rate: f32, seed: f32) -> vec3<f32> {
    if ((rate <= 0.0) || (cloud < 0.2)) {
        return vec3<f32>(0.0);
    }
    let cell = 0.06;
    let base = floor(g / cell);
    var col = vec3<f32>(0.0);
    for (var i = 0; i < 8; i++) {
        let c = base + vec3<f32>(f32(i & 1), f32((i >> 1u) & 1), f32((i >> 2u) & 1));
        let h = hash13(c + seed);
        if (h > 0.18) {
            continue;
        }
        let center = (c + vec3<f32>(hash13(c + 1.3), hash13(c + 2.7), hash13(c + 4.1))) * cell;
        let dist = length(g - center);
        if (dist > 0.03) {
            continue;
        }
        let slot = T * (2.2 + 2.0 * h) * rate + h * 40.0;
        let roll = hash13(vec3<f32>(c.xy, floor(slot)));
        var _t23: f32;
        if (roll > 0.86) {
            _t23 = exp(-fract(slot) * 7.0) * (0.6 + 0.8 * fract(roll * 13.0));
        } else {
            _t23 = 0.0;
        }
        let flash = _t23;
        col += vec3<f32>(0.75, 0.82, 1.0) * flash * exp(-sq(dist / 0.012)) * (0.5 + cloud) * 2.2;
    }
    return col;
}

// aurora.metal:228
fn auCone(ro: vec3<f32>, rd: vec3<f32>, axis: vec3<f32>, c: f32) -> vec2<f32> {
    let ra = dot(ro, axis);
    let da = dot(rd, axis);
    let c2 = sq(c);
    let A = sq(da) - c2;
    let B = ra * da - c2 * dot(ro, rd);
    let C = sq(ra) - c2 * dot(ro, ro);
    let disc = sq(B) - A * C;
    if (disc <= 0.0) {
        return vec2<f32>(1.0, 0.0);
    }
    let q = -(B + select(1.0, -1.0, B < 0.0) * sqrt(disc));
    let x1 = clamp(q / A, -1e9, 1e9);
    let x2 = C / q;
    let lo = min(x1, x2);
    let hi = max(x1, x2);
    if (A < 0.0) {
        return select(vec2<f32>(1.0, 0.0), vec2<f32>(lo, hi), (ra + da * x2) > 0.0);
    }
    return select(vec2<f32>(-1e9, lo), vec2<f32>(hi, 1e9), da > 0.0);
}

// aurora.metal:243
fn auroraScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rdw = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let right = F.camRight.xyz;
    let up = F.camUp.xyz;
    let fwd = cross(right, up);
    let l = vec3<f32>(dot(rdw, right), dot(rdw, up), dot(rdw, fwd));
    let pitch = S.a.x;
    let rd = normalize(vec3<f32>(l.x, l.y * cos(pitch) + l.z * sin(pitch), -l.y * sin(pitch) + l.z * cos(pitch)));
    let h = S.a.y;
    let ro = vec3<f32>(0.0, 1.0 + h, 0.0);
    let pixAng = F.pixelAngle;
    let ground = sphereSpan(ro, rd, 1.0);
    let hitGround = (ground.x < ground.y) && (ground.x > 0.0);
    let tEnd = select(1e9, ground.x, hitGround);
    let b = length(ro - rd * dot(ro, rd));
    var col = vec3<f32>(0.0);
    if (hitGround) {
        let P = ro + rd * ground.x;
        let fp = pixAng * ground.x / max(dot(P, -rd), 0.06);
        var lat: f32;
        var lon: f32;
        var cloud: f32;
        let g = auGeo(P, &lat, &lon);
        var _t22: vec3<f32>;
        if (S.g.z > 0.5) {
            _t22 = auEarth_earthLights_earthGround(lat, lon, g, fp, T, &cloud);
        } else {
            _t22 = auGround(g, fp, T, &cloud);
        }
        col = _t22;
        col += auLightning(g, cloud, T, S.f.w, S.g.y);
        let pole = vec3<f32>(0.0, cos(S.a.z), sin(S.a.z));
        let gam = acos(clamp(dot(P, pole), -1.0, 1.0));
        col += S.b.rgb * S.b.w * (1.0 + 2.0 * S.d.w) * exp(-sq((gam - S.a.w) / 0.03)) * (0.006 + 0.03 * cloud);
        let slant = 1.0 / max(dot(normalize(P), -rd), 0.05);
        col = col * exp(-0.035 * slant) + vec3<f32>(0.001, 0.003, 0.009) * (1.0 - exp(-0.03 * slant)) * (0.3 + S.f.y);
    } else {
        col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, rdw, false, T) * smoothstep(1.0, 1.03, b);
    }
    {
        let so = sphereSpan(ro, rd, 1.0 + AU_AIRGLOW + 0.0012);
        let si = sphereSpan(ro, rd, 1.0 + AU_AIRGLOW - 0.0012);
        var len = max(min(so.y, tEnd) - max(so.x, 0.0), 0.0);
        if (si.x < si.y) {
            len -= max(min(si.y, tEnd) - max(si.x, 0.0), 0.0);
        }
        col += vec3<f32>(0.35, 1.0, 0.45) * max(len, 0.0) * select(0.9, 0.12, hitGround) * (0.8 + 0.4 * noise3(rd * 40.0 + vec3<f32>(T * 0.01, 0.0, 0.0)));
    }
    let rim = exp(-max(b - 1.0, 0.0) / 0.0025) * select(0.0, 1.0, (b > 1.0) || !hitGround);
    let dawn = S.g.x * smoothstep(0.1, 0.85, rd.x / max(length(rd.xz), 1e-3));
    col += (vec3<f32>(0.03, 0.06, 0.16) * 0.35 + mix(vec3<f32>(0.25, 0.4, 0.9), vec3<f32>(1.0, 0.45, 0.15), exp(-max(b - 1.0, 0.0) / 0.004)) * dawn * 0.7) * rim;
    let top = sphereSpan(ro, rd, 1.0 + AU_TOP);
    let t0 = max(top.x, 0.0);
    let t1 = min(top.y, tEnd);
    if ((t1 > t0) && (S.b.w > 0.0)) {
        let split = 0.05;
        let N = 44;
        let M = 14;
        let pole = vec3<f32>(0.0, cos(S.a.z), sin(S.a.z));
        let pe1 = vec3<f32>(1.0, 0.0, 0.0);
        let pe2 = cross(pole, pe1);
        let jit = hash13(vec3<f32>(vec2<f32>(p), 1.0));
        let rho = S.a.w + 0.012 + 0.012 * S.d.w;
        let oc = auCone(ro, rd, pole, cos(rho + 0.12));
        let ic = auCone(ro, rd, pole, cos(max(rho - 0.12, 0.0)));
        var band = array<vec2<f32>, 2>(oc, vec2<f32>(1.0, 0.0));
        if (ic.x < ic.y) {
            band[0].y = min(oc.y, ic.x);
            band[1] = vec2<f32>(max(oc.x, ic.y), oc.y);
        }
        let low = sphereSpan(ro, rd, 1.0 + split);
        let l0 = max(low.x, 0.0);
        let l1 = min(low.y, tEnd);
        let hasLow = l1 > l0;
        let base = sphereSpan(ro, rd, 1.0 + AU_BASE - 0.0015);
        let hasBase = base.x < base.y;
        let dtL = (l1 - l0) / f32(N);
        let dtH = (t1 - t0) / f32(M);
        var piece = array<vec3<f32>, 4>(vec3<f32>(t0, select(t1, l0, hasLow), 0.0), vec3<f32>(select(t1, l1, hasLow), t1, 0.0), vec3<f32>(l0, select(l1, min(base.x, l1), hasBase), 1.0), vec3<f32>(select(l1, max(base.y, l0), hasBase), l1, 1.0));
        var acc = vec3<f32>(0.0);
        for (var k = 0; k < 4; k++) {
            let dense = piece[k].z > 0.5;
            if (dense && !hasLow) {
                continue;
            }
            let org = select(t0, l0, dense);
            let dt = select(dtH, dtL, dense);
            let n = select(M, N, dense);
            for (var j = 0; j < 2; j++) {
                let s = max(piece[k].x, band[j].x) - 1e-4;
                let e = min(piece[k].y, band[j].y) + 1e-4;
                if (e <= s) {
                    continue;
                }
                let i0 = max(i32(ceil((s - org) / dt - jit)), 0);
                let i1 = min(i32(ceil((e - org) / dt - jit)), n);
                for (var i = i0; i < i1; i++) {
                    var x = ro + rd * (org + (f32(i) + jit) * dt);
                    if (!dense && (length(x) < (1.0 + split))) {
                        continue;
                    }
                    acc += auEmission_auLut(x, pole, pe1, pe2, T) * dt;
                }
            }
        }
        col += acc * 14.0;
    }
    {
        var x = max(col, vec3<f32>(0.0)) * 1.3 * F.exposure;
        x = 0.18 * pow(max(x / 0.18, vec3<f32>(0.0)), vec3<f32>(1.3));
        col = x / max(F.exposure, 1e-3);
    }
    return col;
}

// aurora.metal:354
@fragment
fn auroraFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * auroraScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// skyPlanets.metal:24
fn skyPlanets_skyP(col_in: vec3<f32>, rd: vec3<f32>, pixAng: f32, count: i32, scale: f32) -> vec3<f32> {
    var col = col_in;
    for (var i = 0; i < count; i++) {
        let dir = skyP[i].dir.xyz;
        let b = dot(rd, dir);
        if (b <= 0.0) {
            continue;
        }
        let d = asin(min(length(cross(rd, dir)), 1.0));
        let R = skyP[i].dir.w * scale;
        let saturn = (skyP[i].pole.w > 3.5) && (skyP[i].pole.w < 4.5);
        let reach = max(R * select(1.0, 2.4, saturn), pixAng) * 3.0;
        if (d > reach) {
            continue;
        }
        let tint = skyP[i].color.rgb;
        let flux = max(skyP[i].color.w, 0.35 * smoothstep(1.0, 20.0, scale));
        let disk = smoothstep(0.6, 1.6, R / pixAng);
        let sigma = pixAng * 0.75;
        col += tint * flux * exp(-sq(d / sigma)) * (1.0 - disk);
        if (disk <= 0.0) {
            continue;
        }
        let h = b * b - (1.0 - R * R);
        var tSphere = 1e9;
        var dcol = vec3<f32>(0.0);
        var cover = 0.0;
        let surface = clamp(flux * 0.3, 0.3, 0.8);
        if (h > 0.0) {
            tSphere = b - sqrt(h);
            let n = normalize(rd * tSphere - dir);
            let lit = max(dot(n, skyP[i].light.xyz), 0.0);
            let limb = 0.55 + 0.45 * max(dot(n, -rd), 0.0);
            let lat = asin(clamp(dot(n, skyP[i].pole.xyz), -1.0, 1.0));
            var bands = 1.0;
            if ((skyP[i].pole.w > 2.5) && (skyP[i].pole.w < 4.5)) {
                bands = 0.82 + 0.18 * sin(lat * 14.0 + 1.3 * sin(lat * 5.0)) * select(0.6, 1.0, skyP[i].pole.w < 3.5);
            }
            dcol = tint * bands * limb * lit * surface;
            cover = smoothstep(R + pixAng * 0.5, R - pixAng * 0.5, d);
        }
        if (saturn) {
            let pole = skyP[i].pole.xyz;
            let denom = dot(rd, pole);
            if (abs(denom) > 1e-5) {
                let t = dot(dir, pole) / denom;
                let rr = length(rd * t - dir) / R;
                if ((t > 0.0) && (rr > 1.2) && (rr < 2.3) && (t < tSphere)) {
                    let ring = smoothstep(1.2, 1.3, rr) * smoothstep(2.3, 2.2, rr) * (1.0 - 0.8 * exp(-sq((rr - 1.99) / 0.035))) * (0.55 + 0.45 * smoothstep(1.5, 1.6, rr));
                    let face = select(0.3, 1.0, sign(dot(skyP[i].light.xyz, pole)) == sign(-denom));
                    let rc = tint * vec3<f32>(1.0, 0.97, 0.9) * surface * face * 0.85;
                    let a = ring * smoothstep(0.0, 0.25, abs(denom) * 4.0);
                    dcol = mix(dcol, rc, a);
                    cover = max(cover, a);
                }
            }
        }
        col = mix(col, dcol, cover * disk);
    }
    return col;
}

// liveEarth.metal:32
fn leUV(n: vec3<f32>) -> vec2<f32> {
    let lat = asin(clamp(n.z, -1.0, 1.0));
    let lon = atan2(n.y, n.x);
    return vec2<f32>(lon / (2.0 * 3.14159265358979) + 0.5, 0.5 - lat / 3.14159265358979);
}

// liveEarth.metal:40
fn leSunColor(mu: f32) -> vec3<f32> {
    let airmass = 1.0 / max(mu + 0.12, 0.04);
    return exp(-LE_RAYLEIGH * 0.09 * airmass) * smoothstep(-0.12, 0.02, mu);
}

// liveEarth.metal:46
fn leSphere(ro: vec3<f32>, rd: vec3<f32>, c: vec3<f32>, r: f32) -> vec2<f32> {
    let oc = ro - c;
    let b = dot(oc, rd);
    let near = oc - b * rd;
    var h = r * r - dot(near, near);
    if (h < 0.0) {
        return vec2<f32>(1.0, 0.0);
    }
    h = sqrt(h);
    return vec2<f32>(-b - h, -b + h);
}

// liveEarth.metal:61
fn leEclipse(p: vec3<f32>, s: vec3<f32>, moon: vec3<f32>, rm: f32) -> f32 {
    let v = moon - p;
    let dv = length(v);
    let am = rm / dv;
    let u = v / dv;
    if (dot(u, s) <= 0.0) {
        return 0.0;
    }
    let sep = asin(min(length(cross(u, s)), 1.0));
    let covered = 1.0 - smoothstep(abs(LE_SUN_R - am), LE_SUN_R + am, sep);
    return covered * min(sq(am / LE_SUN_R), 1.0);
}

// liveEarth.metal:76
fn leAuroraMap_auroraTex(n: vec3<f32>) -> f32 {
    let lat = asin(clamp(n.z, -1.0, 1.0)) * (180.0 / 3.14159265358979);
    let lon = atan2(n.y, n.x) * (180.0 / 3.14159265358979);
    let uv = vec2<f32>((lon + 0.5) / 360.0, (90.0 - lat + 0.5) / 181.0);
    return textureSampleLevel(auroraTex, mipRepeat, uv, 0.0).r;
}

// liveEarth.metal:89
fn leAuroraEmit_auroraTex(p: vec3<f32>, a: f32, T: f32, s: vec3<f32>) -> vec3<f32> {
    let n = p / (1.0 + a);
    let chance = leAuroraMap_auroraTex(n);
    if (chance < LE_AURORA_FLOOR) {
        return vec3<f32>(0.0);
    }
    let mu = dot(n, s);
    let dark = smoothstep(0.05, -0.2, mu);
    if (dark <= 0.0) {
        return vec3<f32>(0.0);
    }
    let lat = asin(clamp(n.z, -1.0, 1.0));
    let lon = atan2(n.y, n.x);
    let lean = (a - 0.019) * 0.4 * sign(lat);
    let latA = lat - lean;
    let fold = noise3(vec3<f32>(lon * 6.0 - T * 0.02, latA * 12.0, T * 0.12));
    let arcRaw = noise3(vec3<f32>(lon * 3.0 + T * 0.035, latA * 70.0 + 5.0 * fold, T * 0.1));
    let glow = noise3(vec3<f32>(lon * 2.0 + T * 0.03, latA * 22.0 + 2.0 * fold, T * 0.06));
    let arcs = mix(smoothstep(0.3, 0.92, arcRaw), smoothstep(0.35, 0.85, glow), 0.2);
    let rays = 0.45 + 0.55 * noise3(vec3<f32>(lon * 260.0 - T * 0.25, latA * 20.0, T * 0.7));
    let surge = 0.55 + 0.9 * smoothstep(0.2, 1.0, sin(lon * 14.0 - T * 0.45 + 3.0 * fold));
    let strength = smoothstep(LE_AURORA_FLOOR, 0.25, chance) * (0.4 + chance) * dark;
    let sharp = (0.15 + 1.8 * arcs * rays * surge) * strength;
    let soft = (0.08 + 1.2 * mix(smoothstep(0.15, 0.9, arcRaw), glow, 0.25) * surge) * strength;
    let green = exp(-sq((a - 0.019) / 0.006)) + 0.3 * exp(-max(a - 0.019, 0.0) / 0.008) * step(0.017, a);
    let red = exp(-sq((a - 0.038) / 0.013)) * (0.35 + 0.8 * chance);
    let fringe = exp(-sq((a - 0.0155) / 0.0025)) * 0.42 * smoothstep(0.1, 0.5, chance);
    let sunlitTop = exp(-sq((a - 0.05) / 0.012)) * smoothstep(-0.4, -0.12, mu) * 0.35;
    return sharp * (vec3<f32>(0.12, 1.0, 0.38) * green * 1.9 + vec3<f32>(0.85, 0.2, 1.0) * fringe) + soft * (vec3<f32>(1.0, 0.1, 0.32) * red + vec3<f32>(0.5, 0.3, 1.0) * sunlitTop);
}

// liveEarth.metal:131
fn leSkyUV(c: vec3<f32>) -> vec2<f32> {
    var ra = atan2(c.y, c.x);
    if (ra < 0.0) {
        ra += 2.0 * 3.14159265358979;
    }
    return vec2<f32>(ra / (2.0 * 3.14159265358979), 0.5 - asin(clamp(c.z, -1.0, 1.0)) / 3.14159265358979);
}

// liveEarth.metal:138
fn leMilkyWay_milkyTex(uv: vec2<f32>) -> vec3<f32> {
    var mw = textureSampleLevel(milkyTex, mipRepeat, uv, 0.0).rgb;
    mw *= smoothstep(0.006, 0.04, dot(mw, vec3<f32>(0.3, 0.5, 0.2)));
    return mix(vec3<f32>(dot(mw, vec3<f32>(0.3, 0.5, 0.2))), mw, 0.6);
}

// liveEarth.metal:153
fn leStars_starTex(c: vec3<f32>, uv: vec2<f32>, pixAng: f32, floorTexels: f32) -> vec3<f32> {
    let dec = (0.5 - uv.y) * 3.14159265358979;
    let W = i32(textureDimensions(starTex).x);
    let H = i32(textureDimensions(starTex).y);
    let texel = 2.0 * 3.14159265358979 / f32(W);
    let sigma = max(pixAng * 0.75, texel * floorTexels);
    let reach = 2.2 * sigma;
    let ny = min(i32(ceil(reach / texel)), 3);
    let nx = min(i32(ceil(reach / (texel * max(cos(dec), 0.05)))), 8);
    let at = vec2<i32>(floor(uv * vec2<f32>(f32(W), f32(H))));
    var acc = vec3<f32>(0.0);
    for (var dy = -ny; dy <= ny; dy++) {
        let y = at.y + dy;
        if ((y < 0) || (y >= H)) {
            continue;
        }
        for (var dx = -nx; dx <= nx; dx++) {
            let x = (at.x + dx + W) % W;
            let t = textureLoad(starTex, vec2<i32>(vec2<u32>(u32(x), u32(y))), 0);
            if (t.a <= 0.0) {
                continue;
            }
            let sra = (f32(x) + 0.5) / f32(W) * 2.0 * 3.14159265358979;
            let sdec = (0.5 - (f32(y) + 0.5) / f32(H)) * 3.14159265358979;
            let sd = vec3<f32>(cos(sdec) * cos(sra), cos(sdec) * sin(sra), sin(sdec));
            let off = sd - c;
            let d2 = dot(off, off);
            let v = 7.0 - 9.0 * t.a;
            acc += t.rgb * exp2(-0.9966 * v) * exp(-d2 / sq(sigma));
        }
    }
    return acc;
}

// liveEarth.metal:190
fn leSky_starTex_milkyTex(rd: vec3<f32>, pixAng: f32, floorTexels: f32) -> vec3<f32> {
    let c = vec3<f32>(dot(S.k.xyz, rd), dot(S.l.xyz, rd), dot(S.m.xyz, rd));
    let uv = leSkyUV(c);
    return leMilkyWay_milkyTex(uv) * S.n.y * 0.06 + leStars_starTex(c, uv, pixAng, floorTexels) * S.n.x * 4.0;
}

// liveEarth.metal:197
fn leMoonColor(q: vec3<f32>, mc: vec3<f32>, rTrue: f32, s: vec3<f32>, mapped: bool) -> vec3<f32> {
    let n = normalize(q - mc);
    let xm = normalize(-mc);
    let zm = normalize(vec3<f32>(0.0, 0.0, 1.0) - xm * xm.z);
    let ym = cross(zm, xm);
    let lat = asin(clamp(dot(n, zm), -1.0, 1.0));
    let lon = atan2(dot(n, ym), dot(n, xm));
    var _t5: f32;
    if (mapped) {
        _t5 = sq(textureSampleLevel(moonTex, mipRepeat, vec2<f32>(lon / (2.0 * 3.14159265358979) + 0.5, 0.5 - lat / 3.14159265358979), 0.0).r) * 0.9;
    } else {
        _t5 = 0.18 + 0.1 * noise3(n * 6.0);
    }
    let alb = _t5;
    let qt = mc + n * rTrue;
    let along = dot(qt, -s);
    var lit = vec3<f32>(1.0);
    if (along > 0.0) {
        let off = length(qt + s * along);
        let um = 1.0 - along * 0.0045;
        let pen = 1.0 + along * 0.0045;
        let f = smoothstep(um, pen, off);
        lit = mix(vec3<f32>(0.06, 0.018, 0.008), vec3<f32>(1.0), f);
    }
    let ndl = max(dot(n, s), 0.0);
    let earthshine = max(dot(n, xm), 0.0) * 0.004 * (0.5 - 0.5 * dot(s, -xm));
    return vec3<f32>(1.0, 0.97, 0.92) * alb * (ndl * 1.6 * lit + earthshine);
}

// liveEarth.metal:231
fn leView_earthLights_earthGround(in: VOut, ro: vec3<f32>, rd: vec3<f32>, rdw: vec3<f32>, pixAng: f32, sunShow: f32, glare: f32, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let s = S.e.xyz;
    let moonC = S.f.xyz;
    let mapped = S.h.z > 0.5;
    let ground = leSphere(ro, rd, vec3<f32>(0.0), 1.0);
    let hit = (ground.x < ground.y) && (ground.x > 0.0);
    let tEnd = select(1e9, ground.x, hit);
    var col = vec3<f32>(0.0);
    let moonlight = S.g.w * 0.5 * (1.0 - dot(s, normalize(moonC)));
    if (hit) {
        let P = ro + rd * ground.x;
        let n = P;
        let fp = pixAng * ground.x / max(dot(n, -rd), 0.05);
        let uv = leUV(n);
        let mu = dot(n, s);
        var sun = leSunColor(mu);
        if (S.j.w > 0.5) {
            sun *= 1.0 - leEclipse(P, s, moonC, S.j.y);
        }
        let m = normalize(moonC - P);
        let mlight = max(dot(n, m), 0.0) * moonlight;
        let lat = asin(clamp(n.z, -1.0, 1.0));
        let lod = log2(max(fp, 1e-6) / (7.67e-4 * sqrt(max(cos(lat), 0.05))));
        var alb: vec3<f32>;
        var water: f32;
        var lights: f32;
        var gr: f32;
        if (mapped) {
            let lodDay = log2(max(fp, 1e-6) / (2.1817e-3 * sqrt(max(cos(lat), 0.05))));
            alb = mix(textureSampleLevel(dayJan, mipRepeat, uv, max(lodDay, 0.0)).rgb, textureSampleLevel(dayJul, mipRepeat, uv, max(lodDay, 0.0)).rgb, S.h.w);
            water = textureSampleLevel(waterTex, mipRepeat, uv, max(lodDay - 1.0, 0.0)).r;
            lights = sq(textureSampleLevel(earthLights, mipRepeat, uv, max(lod, 0.0)).r);
            gr = sq(textureSampleLevel(earthGround, mipRepeat, uv, max(lod - 2.0, 0.0)).r);
        } else {
            let land = smoothstep(0.5, 0.54, fbm(n * 2.2 + 5.3));
            alb = mix(vec3<f32>(0.004, 0.008, 0.03), vec3<f32>(0.12, 0.13, 0.07), land);
            water = 1.0 - land;
            lights = land * smoothstep(0.6, 0.8, fbm(n * 30.0)) * 0.3;
            gr = land * 0.1;
        }
        var cloud = 0.0;
        if ((S.p.x > 0.5) && (S.g.x > 0.0)) {
            let f = S.p.y;
            let fl = textureSampleLevel(pastFlow, mipRepeat, uv, 0.0).rg;
            let lodC = max(lod - 1.0, 0.0);
            let ca = textureSampleLevel(pastA, mipRepeat, uv - f * fl, lodC).r;
            let cb = textureSampleLevel(pastB, mipRepeat, uv + (1.0 - f) * fl, lodC).r;
            let w = smoothstep(0.0, 1.0, f);
            cloud = mix(ca, cb, w) * min(S.g.x, 1.0);
            cloud = min(cloud * max(S.g.x, 1.0), 1.0);
        } else if ((S.h.x > 0.5) && (S.g.x > 0.0)) {
            let c = textureSampleLevel(cloudTex, mipRepeat, uv, max(lod - 1.0, 0.0)).r;
            cloud = smoothstep(0.58, 0.97, c) * min(S.g.x, 1.0);
            cloud = min(cloud * max(S.g.x, 1.0), 1.0);
        }
        let ndl = max(mu, 0.0);
        let surf = alb * mix(1.0, 0.25, cloud) + vec3<f32>(0.82, 0.84, 0.88) * cloud;
        var day = surf * sun * (ndl * 1.25 + 0.03 * smoothstep(-0.08, 0.05, mu));
        let h = normalize(s - rd);
        let nh = max(dot(n, h), 0.0);
        let glint = (pow(abs(nh), 1500.0) * 1.4 + pow(abs(nh), 120.0) * 0.07) * water * (1.0 - cloud) * smoothstep(0.0, 0.1, mu);
        day += sun * glint;
        let night = smoothstep(0.08, -0.12, mu);
        let lc = mix(vec3<f32>(1.0, 0.62, 0.3), vec3<f32>(0.85, 0.9, 1.0), smoothstep(0.15, 0.9, lights) * 0.55);
        let flicker = 0.92 + 0.08 * noise3(n * 900.0 + vec3<f32>(0.0, 0.0, T * 0.6));
        let city = lc * lights * S.g.z * 4.0 * flicker * (1.0 - 0.85 * cloud) * night;
        let moonlit = (alb * 0.9 + vec3<f32>(0.01, 0.015, 0.03) * gr) * mlight * 0.03 * (1.0 - cloud) + vec3<f32>(0.8, 0.84, 0.95) * cloud * mlight * 0.022;
        col = day + city + moonlit * night * vec3<f32>(0.85, 0.9, 1.1);
        if (S.i.w > 0.5) {
            let d = acos(clamp(dot(n, S.i.xyz), -1.0, 1.0)) / max(fp, 1e-5);
            let ring = exp(-sq((d - 3.2) / 0.9)) + 0.6 * exp(-sq(d / 1.1));
            col = mix(col, vec3<f32>(1.0, 0.85, 0.55) * (0.08 + 0.4 * max(mu, 0.0)), ring * 0.8);
        }
    } else {
        var _t3: vec3<f32>;
        if (S.j.z > 0.5) {
            _t3 = leSky_starTex_milkyTex(rd, pixAng, 0.6);
        } else {
            _t3 = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, rdw, false, T);
        }
        col = _t3;
        col = skyPlanets_skyP(col, rd, pixAng, i32(S.o.x), S.o.y);
        var _t4: vec2<f32>;
        if (S.f.w > 0.0) {
            _t4 = leSphere(ro, rd, moonC, S.f.w);
        } else {
            _t4 = vec2<f32>(1.0, 0.0);
        }
        let mh = _t4;
        if ((mh.x < mh.y) && (mh.x > 0.0)) {
            let q = ro + rd * mh.x;
            let edge = smoothstep(0.0, 1.5, (S.f.w - length(cross(moonC - ro, rd))) / (pixAng * mh.x));
            col = mix(col, leMoonColor(q, moonC, S.j.y, s, mapped), edge);
        }
        if (sunShow > 0.0) {
            let ang = acos(clamp(dot(rd, s), -1.0, 1.0));
            let disk = smoothstep(LE_SUN_R + pixAng, LE_SUN_R - pixAng * 0.5, ang);
            col += vec3<f32>(1.0, 0.96, 0.9) * (disk * 40.0 * sunShow + (0.5 * exp(-ang / 0.012) + 0.08 * exp(-ang / 0.08)) * glare);
        }
    }
    let shell = leSphere(ro, rd, vec3<f32>(0.0), 1.0 + LE_ATMO);
    if ((shell.x < shell.y) && (S.j.x > 0.0)) {
        let t0 = max(shell.x, 0.0);
        let t1 = min(shell.y, tEnd);
        let N = 16;
        let dt = (t1 - t0) / f32(N);
        let jit = hash13(vec3<f32>(vec2<f32>(p), 3.0));
        var scat = vec3<f32>(0.0);
        var aur = vec3<f32>(0.0);
        var depth = 0.0;
        let cosTheta = dot(rd, s);
        let phase = 0.75 * (1.0 + sq(cosTheta)) + 1.2 * exp((cosTheta - 1.0) * 12.0);
        let auroraOn = (S.h.y > 0.5) && (S.g.y > 0.0);
        let auroraT = T * S.n.z;
        for (var i = 0; i < N; i++) {
            let x = ro + rd * (t0 + (f32(i) + jit) * dt);
            let r = length(x);
            let a = r - 1.0;
            let dens = exp(-max(a, 0.0) / LE_SCALE_H);
            let mu = dot(x / r, s);
            var sunHere = leSunColor(mu);
            if (S.j.w > 0.5) {
                sunHere *= 1.0 - leEclipse(x, s, moonC, S.j.y);
            }
            let light = sunHere * phase + vec3<f32>(0.2, 0.25, 0.4) * moonlight * 0.004;
            scat += dens * light * exp(-depth * LE_RAYLEIGH * 1.6) * dt;
            depth += dens * dt;
            if (auroraOn && (a > 0.012)) {
                aur += leAuroraEmit_auroraTex(x, a, auroraT, s) * dt;
            }
        }
        col *= exp(-depth * LE_RAYLEIGH * 0.9);
        col += scat * LE_RAYLEIGH * 9.0 * S.j.x;
        col += aur * S.g.y * 18.0;
    }
    return col;
}

// liveEarth.metal:372
fn liveEarthScene_earthLights_earthGround(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rdw = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let right = F.camRight.xyz;
    let up = F.camUp.xyz;
    let fwd = cross(right, up);
    let l = vec3<f32>(dot(rdw, right), dot(rdw, up), dot(rdw, fwd));
    let rd = normalize(l.x * S.b.xyz + l.y * S.c.xyz + l.z * S.d.xyz);
    let show = select(0.0, 1.0, S.e.w > 0.5);
    return leView_earthLights_earthGround(in, S.a.xyz, rd, rdw, F.pixelAngle, show, show, T);
}

// liveEarth.metal:383
@fragment
fn liveEarthFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * liveEarthScene_earthLights_earthGround(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// gasGiant.metal:21
fn ggWind(sl: f32, wind: f32) -> f32 {
    return wind * 0.0025 * (0.75 * sin(sl * 21.0) + 0.35 * cos(sl * 8.0) + 0.25);
}

// gasGiant.metal:27
fn ggStorm(k: i32, tint: ptr<function, f32>) -> vec4<f32> {
    switch (k) {
        case 0: {
            (*tint) = 0.0;
            return vec4<f32>(0.36, -0.05, 0.12, -0.05);
        }
        case 1: {
            (*tint) = 1.0;
            return vec4<f32>(0.55, 1.0, 0.05, -0.08);
        }
        case 2: {
            (*tint) = 1.0;
            return vec4<f32>(0.55, -0.4, 0.045, -0.08);
        }
        case 3: {
            (*tint) = 0.7;
            return vec4<f32>(0.2, 0.9, 0.035, 0.09);
        }
        default: {
            (*tint) = 1.0;
            return vec4<f32>(0.68, 0.2, 0.04, -0.07);
        }
    }
}

// gasGiant.metal:37
fn ggPoint(sl: f32, lon: f32, axis: vec3<f32>, e1: vec3<f32>, e2: vec3<f32>) -> vec3<f32> {
    let cl = sqrt(max(1.0 - sl * sl, 0.0));
    return axis * sl + (e1 * cos(lon) + e2 * sin(lon)) * cl;
}

// gasGiant.metal:43
fn ggTexture(q: vec3<f32>, axis: vec3<f32>, fp: f32, turb: f32, zone: vec3<f32>, belt: vec3<f32>, seed: f32) -> vec3<f32> {
    let sl = dot(q, axis);
    let warp = fbm(q * 3.0 + seed) - 0.5;
    let lt = sl + warp * 0.05 * turb;
    let bands = 0.5 + 0.5 * sin(lt * 34.0 + 2.6 * sin(lt * 9.0 + seed));
    let cw = vec2<f32>(fbmLOD(q * 22.0 + seed, fp * 22.0), fbmLOD(q * 22.0 + seed + 7.0, fp * 22.0)) - 0.5;
    let fine = fbmLOD(q * 26.0 + vec3<f32>(cw * 1.6 * turb, lt * 70.0 + seed), fp * 26.0);
    let eddies = fbmLOD(q * 60.0 + seed * 1.7, fp * 60.0);
    let edge = 1.0 - abs(2.0 * bands - 1.0);
    let t = smoothstep(0.12, 0.88, bands + (fine - 0.5) * (0.6 + 1.2 * edge) * turb + (eddies - 0.5) * 0.4 * turb);
    var c = mix(belt, zone, t);
    c = mix(c, belt * vec3<f32>(0.65, 0.5, 0.42), smoothstep(0.35, 0.0, bands) * 0.6);
    c *= 0.88 + 0.24 * fbmLOD(q * 12.0 + seed + 3.0, fp * 12.0);
    let eq = smoothstep(0.14, 0.0, abs(sl));
    c = mix(c, zone * 1.05, eq * 0.4);
    let fest = smoothstep(0.58, 0.85, fbmLOD(q * 9.0 + vec3<f32>(seed, 0.0, 3.0), fp * 9.0)) * smoothstep(0.05, 0.1, abs(sl)) * smoothstep(0.18, 0.12, abs(sl));
    c = mix(c, vec3<f32>(0.25, 0.3, 0.4) * dot(belt, vec3<f32>(0.5)), fest * 0.6);
    c = mix(c, belt * vec3<f32>(0.6, 0.7, 0.85), smoothstep(0.65, 0.95, abs(sl)) * 0.7);
    return c;
}

// gasGiant.metal:68
fn gasGiantScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rdw = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let right = F.camRight.xyz;
    let up = F.camUp.xyz;
    let fwd = cross(right, up);
    let rd = vec3<f32>(dot(rdw, right), dot(rdw, up), dot(rdw, fwd));
    let C = S.a.xyz;
    let R = S.a.w;
    let axis = S.b.xyz;
    let L = S.c.xyz;
    let wind = S.b.w;
    let turb = S.c.w;
    let seed = S.i.x;
    let e1 = normalize(vec3<f32>(0.0, 0.0, -1.0) - axis * dot(vec3<f32>(0.0, 0.0, -1.0), axis));
    let e2 = cross(axis, e1);
    var col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, rdw, false, T);
    let s = sphereSpan(-C, rd, R);
    let tP = s.x;
    let hit = (s.x < s.y) && (s.x > 0.0);
    if (hit) {
        let P = rd * tP;
        let N = normalize(P - C);
        let sl = dot(N, axis);
        let mu = saturate(dot(N, -rd));
        let fp = F.pixelAngle * tP / R / max(mu, 0.1);
        let cycle = S.e.w;
        var alb = vec3<f32>(0.0);
        var stormMask = 0.0;
        var rimMask = 0.0;
        var paleMask = 0.0;
        var stormRed = 0.0;
        var stormTint = vec3<f32>(0.0);
        for (var k = 0; k < 2; k++) {
            let ph = T / cycle + 0.5 * f32(k);
            let f = fract(ph);
            let w = 1.0 - abs(2.0 * f - 1.0);
            let tau = f * cycle;
            var q = N;
            var zonal = ggWind(sl, wind);
            for (var j = 0; j < GG_STORMS; j++) {
                var tint: f32;
                let st = ggStorm(j, &tint);
                let size = st.z * S.d.w;
                let ws = ggWind(st.x, wind);
                let c = ggPoint(st.x, st.y + ws * 0.12 * T, axis, e1, e2);
                let dq = q - c;
                let east = dot(dq, normalize(cross(axis, c)));
                let north = dot(dq, axis);
                let r = length(vec2<f32>(east / 1.7, north));
                if (r > (size * 3.0)) {
                    continue;
                }
                let inside = exp(-sq(r / size));
                let spin = st.w * wind * smoothstep(0.0, 0.6 * size, r) * exp(-sq(r / (1.3 * size)));
                q = rotateAbout(q, c, -spin * tau);
                zonal = mix(zonal, ws, inside);
                if (k == 0) {
                    let m = smoothstep(1.2 * size, 0.35 * size, r);
                    if (m > stormMask) {
                        stormMask = m;
                        stormTint = mix(S.f.rgb, vec3<f32>(1.0, 0.97, 0.92) * max(S.d.r, 0.8), tint);
                        stormRed = 1.0 - tint;
                    }
                    let collar = exp(-sq((r - 1.2 * size) / (0.32 * size)));
                    rimMask = max(rimMask, collar * tint);
                    paleMask = max(paleMask, collar * (1.0 - tint));
                }
            }
            q = rotateAbout(q, axis, -zonal * tau);
            alb += ggTexture(q, axis, fp, turb, S.d.rgb, S.e.rgb, seed + f32(k) * 0.0) * w;
        }
        let lum = dot(alb, vec3<f32>(0.3, 0.5, 0.2));
        alb = mix(alb, stormTint * (0.45 + 0.9 * lum), stormMask * mix(0.6, 0.85, stormRed));
        alb = mix(alb, S.d.rgb * 1.05, paleMask * 0.5);
        alb *= 1.0 - 0.22 * rimMask;
        if (S.h.w > 0.0) {
            let site = S.h.xyz;
            for (var i = 0; i < 4; i++) {
                let lonOff = f32(i) * 0.09 - 0.12;
                let c = rotateAbout(site, axis, lonOff + ggWind(dot(site, axis), wind) * S.h.w * 360.0);
                let d = N - c;
                let along = dot(d, cross(axis, c));
                let across = dot(d, axis);
                let size = (0.012 + 0.03 * sqrt(S.h.w)) * (1.0 - 0.15 * f32(i));
                let scar = exp(-sq(along / (size * (1.0 + 4.0 * S.h.w))) - sq(across / size));
                let fade = smoothstep(0.0, 0.03, S.h.w) * (1.0 - smoothstep(0.75, 1.0, S.h.w));
                alb = mix(alb, vec3<f32>(0.12, 0.08, 0.06), scar * fade * 0.85);
            }
        }
        let nl = dot(N, L);
        var shade = 1.0;
        if (S.g.w > 0.0) {
            let sm = dot(S.g.xyz - P, L);
            if (sm > 0.0) {
                shade *= smoothstep(S.g.w * 0.7, S.g.w * 1.2, length(S.g.xyz - (P + L * sm)));
            }
        }
        let day = saturate((nl + 0.05) / 1.05);
        let limb = 0.35 + 0.65 * pow(max(mu, 0.0), 0.6);
        col = alb * day * shade * limb * 0.85;
        col += mix(S.d.rgb, vec3<f32>(0.6, 0.75, 1.0), 0.5) * pow(max(1.0 - mu, 0.0), 2.5) * saturate(nl + 0.3) * 0.16;
        if ((S.f.w > 0.0) && (nl < 0.1)) {
            let cell = 0.05;
            let base = floor(N / cell);
            for (var i = 0; i < 8; i++) {
                let cc = base + vec3<f32>(f32(i & 1), f32((i >> 1u) & 1), f32((i >> 2u) & 1));
                let h = hash13(cc + seed);
                if (h > 0.12) {
                    continue;
                }
                let ctr = (cc + vec3<f32>(hash13(cc + 1.3), hash13(cc + 2.7), hash13(cc + 4.1))) * cell;
                let dist = length(N - ctr);
                if (dist > 0.03) {
                    continue;
                }
                let slot = T * (0.5 + 0.8 * h) * S.f.w + h * 50.0;
                let roll = hash13(vec3<f32>(cc.xy, floor(slot)));
                var _t21: f32;
                if (roll > 0.9) {
                    _t21 = exp(-fract(slot) * 8.0);
                } else {
                    _t21 = 0.0;
                }
                let flash = _t21;
                col += vec3<f32>(0.7, 0.8, 1.0) * flash * exp(-sq(dist / 0.006)) * 2.5 * smoothstep(0.1, -0.15, nl);
            }
        }
        if ((S.h.w > 0.0) && (S.h.w < 0.03)) {
            let d = length(N - S.h.xyz);
            col += vec3<f32>(1.0, 0.9, 0.75) * exp(-sq(d / 0.03)) * (1.0 - S.h.w / 0.03) * 6.0;
        }
    } else {
        let b = length(-C - rd * dot(-C, rd)) / R;
        col += mix(S.d.rgb, vec3<f32>(0.55, 0.7, 1.0), 0.5) * exp(-max(b - 1.0, 0.0) / 0.012) * 0.1;
    }
    if (S.g.w > 0.0) {
        let ms = sphereSpan(-S.g.xyz, rd, S.g.w);
        if ((ms.x < ms.y) && (ms.x > 0.0) && (!hit || (ms.x < tP))) {
            let N = normalize(rd * ms.x - S.g.xyz);
            var alb = 0.6 + 0.4 * fbm(N * 5.0 + 3.0);
            let mc = mix(vec3<f32>(0.95, 0.75, 0.35), vec3<f32>(1.0, 0.95, 0.7), fbm(N * 9.0 + 1.0)) * alb;
            col = mc * saturate(dot(N, L)) * 1.1;
        }
    }
    return col;
}

// gasGiant.metal:210
@fragment
fn gasGiantFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * gasGiantScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// protoDisk.metal:26
fn pdOutburst(a: f32) -> f32 {
    var _t20: f32;
    if (a <= 0.0) {
        _t20 = 0.0;
    } else {
        _t20 = exp(-sq((a - 9.0) / 5.0)) + 0.12 * smoothstep(0.0, 12.0, a) * exp(-a / 45.0);
    }
    return _t20;
}

// protoDisk.metal:32
fn pdGap(k: i32, n: i32, gw: f32, seed: f32) -> vec2<f32> {
    let h = hash13(vec3<f32>(f32(k), f32(n), seed));
    let u = (f32(k) + 0.5 + 0.45 * (h - 0.5)) / f32(n);
    let x = 0.14 + 0.74 * pow(max(u, 0.0), 0.9);
    let w = gw * (0.016 + 0.035 * x) * (0.75 + 0.5 * hash13(vec3<f32>(f32(k), seed, 1.7)));
    return vec2<f32>(x, w);
}

// protoDisk.metal:41
fn pdNearestGap(x: f32, n: i32) -> i32 {
    let u = pow(max(saturate((x - 0.14) / 0.74), 0.0), 1.0 / 0.9);
    return clamp(i32(u * f32(n)), 0, n - 1);
}

// protoDisk.metal:47
fn pdP125(x: f32) -> f32 {
    return x * sqrt(sqrt(x));
}

// protoDisk.metal:50
fn pdCavity(x: f32) -> vec2<f32> {
    if (x > 0.2) {
        return vec2<f32>(1.0, 0.0);
    }
    let q = sq(sq(x / 0.07));
    let cav = 1.0 - exp(-q);
    return vec2<f32>(cav, exp(-q) * 4.0 * q / x / max(cav, 1e-4));
}

// protoDisk.metal:59
fn pdGas(x: f32, n: i32, gaps: ptr<function, array<vec4<f32>, 7>>) -> vec2<f32> {
    let xs = max(x, 1e-3);
    let cav = pdCavity(xs);
    var gas = exp2(-0.8 * log2(xs) - 1.442695 * sq(xs * xs)) * cav.x;
    var dln = -0.8 / xs - 4.0 * xs * xs * xs + cav.y;
    let k0 = pdNearestGap(x, n);
    for (var k = max(k0 - 1, 0); k <= min(k0 + 1, n - 1); k++) {
        let d = (x - (*gaps)[k].x) * (*gaps)[k].w;
        if (abs(d) > 3.5) {
            continue;
        }
        let e = exp(-d * d);
        let keep = 1.0 - 0.8 * e;
        gas *= keep;
        dln += 1.6 * e * d * (*gaps)[k].w / keep;
    }
    return vec2<f32>(gas, dln);
}

// protoDisk.metal:78
fn pdDust(x: f32, n: i32, gaps: ptr<function, array<vec4<f32>, 7>>) -> f32 {
    let xs = max(x, 1e-3);
    var mm = inverseSqrt(xs) * exp(-sq(sq(xs / 0.9) * (xs / 0.9))) * pdCavity(xs).x;
    let k0 = pdNearestGap(x, n);
    for (var k = max(k0 - 1, 0); k <= min(k0 + 1, n - 1); k++) {
        let d = (x - (*gaps)[k].x) * (*gaps)[k].w;
        if (abs(d) > 4.0) {
            continue;
        }
        mm *= (1.0 - 0.97 * exp(-0.7 * d * d)) * (1.0 + 1.4 * exp(-sq(d - 1.9) * 1.3));
    }
    return mm;
}

// protoDisk.metal:91
fn pdRot(p: vec2<f32>, a: f32) -> vec2<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec2<f32>(c * p.x - s * p.y, s * p.x + c * p.y);
}

// protoDisk.metal:100
fn pdClumps(q: vec2<f32>, x: f32, T: f32, om0: f32, cycMax: f32, seed: f32) -> f32 {
    let om = om0 * pow(max(max(x, 0.05), 0.0), -1.5);
    let cyc = clamp(1.9 / max(om, 1e-4), 12.0, cycMax);
    var s = 0.0;
    for (var k = 0; k < 2; k++) {
        let ph = T / cyc + 0.5 * f32(k);
        let f = fract(ph);
        let w = 1.0 - abs(2.0 * f - 1.0);
        let n = floor(ph);
        let r = pdRot(q, -om * f * cyc + 6.2831853 * hash13(vec3<f32>(n, f32(k), seed)));
        let p3 = vec3<f32>(r * 9.0, seed + n * 3.7 + f32(k) * 11.0);
        s += w * (0.65 * noise3(p3) + 0.35 * noise3(p3 * 2.3 + 5.0));
    }
    return s;
}

// protoDisk.metal:118
fn pdWake(x: f32, phi: f32, xp: f32, ap: f32) -> f32 {
    let u = x / xp;
    let eps = u - 1.0;
    if (abs(eps) > 0.9) {
        return 0.0;
    }
    let shape = 2.0 / 3.0 * pow(max(u, 0.0), 1.5) - log(u) - 2.0 / 3.0;
    let dphi = -sign(eps) * shape / 0.12;
    var d = phi - ap - dphi;
    d -= 6.2831853 * floor(d / 6.2831853 + 0.5);
    let width = 0.1 + 0.3 * abs(eps);
    return exp(-sq(d / width)) * exp(-abs(eps) * 2.0);
}

// protoDisk.metal:130
fn pdTexture(X: vec3<f32>, ax: vec3<f32>, e1: vec3<f32>, e2: vec3<f32>, R: f32, n: i32, gaps: ptr<function, array<vec4<f32>, 7>>, T: f32, om0: f32, cyc: f32, seed: f32) -> vec2<f32> {
    let q = vec2<f32>(dot(X, e1), dot(X, e2)) / R;
    let x = length(q);
    let tex = pdClumps(q, x, T, om0, cyc, seed);
    let phi = atan2(q.y, q.x);
    var wake = 0.0;
    for (var k = 0; k < PD_GAPS; k++) {
        if (k >= n) {
            break;
        }
        wake += pdWake(x, phi, (*gaps)[k].x, (*gaps)[k].z);
    }
    return vec2<f32>(tex, wake);
}

// protoDisk.metal:146
fn pdBoost(X: vec3<f32>, ro: vec3<f32>, age: f32, echoV: f32, amp: f32) -> f32 {
    if (age < 0.0) {
        return 1.0;
    }
    let delay = length(X) + length(ro - X) - length(ro);
    return 1.0 + amp * pdOutburst(age - delay / echoV);
}

// protoDisk.metal:152
fn protoDiskScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rd = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let ro = F.camPos.xyz;
    let ax = S.a.xyz;
    let e1 = S.b.xyz;
    let e2 = cross(ax, e1);
    let R = S.a.w;
    let hR = S.b.w;
    let gw = S.c.w;
    let n = i32(S.g.x);
    let seed = S.g.y;
    let om0 = S.g.z;
    let cyc = S.g.w;
    let age = S.h.x;
    let echoV = S.h.y;
    let amp = S.h.z;
    let kMm = S.d.w;
    let wScat = S.i.x;
    let wTherm = S.i.y;
    let colDust = S.c.rgb;
    let colGas = S.d.rgb;
    let colStar = S.e.rgb;
    let pixW = F.pixelAngle * length(ro);
    let tStar = -dot(ro, rd);
    let dStar = length(ro + rd * tStar);
    var col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, rd, false, T);
    var gaps: array<vec4<f32>, 7>;
    var tPlanet = 0.0;
    var dPlanet = 1e9;
    for (var k = 0; k < PD_GAPS; k++) {
        if (k >= n) {
            break;
        }
        let g = pdGap(k, n, gw, seed);
        let a = 6.2831853 * hash13(vec3<f32>(f32(k), seed, 9.1)) + om0 * pow(max(g.x, 0.0), -1.5) * T;
        gaps[k] = vec4<f32>(g, a, 1.0 / g.y);
        let P = R * g.x * (e1 * cos(a) + e2 * sin(a));
        let tk = dot(P - ro, rd);
        let dk = length(ro + rd * tk - P);
        if (dk < dPlanet) {
            dPlanet = dk;
            tPlanet = tk;
        }
    }
    var tJet = 0.0;
    var sJet = 0.0;
    var dJet = 1e9;
    if (S.f.w > 0.0) {
        let b = dot(rd, ax);
        let dd = dot(rd, ro);
        let e = dot(ax, ro);
        let den = max(1.0 - b * b, 1e-4);
        tJet = (b * e - dd) / den;
        sJet = (e - b * dd) / den;
        dJet = length(ro + rd * tJet - ax * sJet);
    }
    let Rc = 1.35 * R;
    let Zm = 4.8 * hR * R * pow(1.35, 1.25);
    let zo = dot(ro, ax);
    let zd = dot(rd, ax);
    var t0 = 0.0;
    var t1 = -1.0;
    var span = 0.0;
    {
        let ta = (-Zm - zo) / zd;
        let tb = (Zm - zo) / zd;
        let s0 = select(min(ta, tb), -1e9, abs(zd) < 1e-6);
        let s1 = select(max(ta, tb), 1e9, abs(zd) < 1e-6);
        let o = ro - ax * zo;
        let d = rd - ax * zd;
        let A = dot(d, d);
        let B = dot(o, d);
        let C = dot(o, o) - Rc * Rc;
        let disc = B * B - A * C;
        if ((disc > 0.0) && (A > 1e-8)) {
            let q = sqrt(disc);
            t0 = max(max(s0, (-B - q) / A), 0.0);
            t1 = min(s1, (-B + q) / A);
        }
        span = t1 - t0;
        var k = Zm / Rc;
        let qa = zd * zd - k * k * A;
        let qb = zo * zd - k * k * B;
        let qc = zo * zo - k * k * dot(o, o);
        let qd = qb * qb - qa * qc;
        if (qa > 0.0) {
            if (qd <= 0.0) {
                t1 = -1.0;
            } else {
                let sq_ = sqrt(qd);
                t0 = max(t0, (-qb - sq_) / qa);
                t1 = min(t1, (-qb + sq_) / qa);
            }
        } else if ((qd > 0.0) && (t1 > t0)) {
            let rb = (-qb - sqrt(qd)) / qa;
            let f0 = (qa * t0 + 2.0 * qb) * t0 + qc;
            if (f0 > 0.0) {
                t0 = max(t0, rb);
            }
        }
    }
    var Tr = 1.0;
    var acc = 0.0;
    var wSum = 0.0;
    var wPos = vec3<f32>(0.0);
    var trStar = -1.0;
    var trJet = -1.0;
    var trPlanet = -1.0;
    var trMid = -1.0;
    let kView = 25.0;
    let kStar = 1.5;
    let tMid = select(-1.0, -zo / zd, abs(zd) > 1e-5);
    if (t1 > t0) {
        let dsMin = span / 130.0;
        let dsMax = span / 8.0;
        let X0 = ro + rd * t0;
        let z0 = dot(X0, ax);
        let H0 = hR * R * pdP125(max(length(X0 - ax * z0) / R, 0.08));
        let j0 = min(dsMin * 2.0, max(0.45 * H0, 0.8 * (abs(z0) - 4.0 * H0)));
        var t = t0 + j0 * hash13(vec3<f32>(f32(p.x), f32(p.y), 7.3));
        for (var i = 0; i < 40; i++) {
            if ((t >= t1) || ((Tr * max(wScat, 0.15)) < 0.003)) {
                break;
            }
            let X = ro + rd * t;
            let z = dot(X, ax);
            let x = length(X - ax * z) / R;
            let H = hR * R * pdP125(max(x, 0.08));
            let zh = abs(z) / H;
            let ds = min(clamp(max(0.45 * H, 0.8 * (abs(z) - 4.0 * H)), min(dsMin, 0.4 * H), dsMax), t1 - t);
            if ((trStar < 0.0) && ((t + ds) > tStar)) {
                trStar = Tr;
            }
            if ((trJet < 0.0) && ((t + ds) > tJet)) {
                trJet = Tr;
            }
            if ((trPlanet < 0.0) && ((t + ds) > tPlanet)) {
                trPlanet = Tr;
            }
            if ((trMid < 0.0) && ((t + ds) > tMid)) {
                trMid = Tr;
            }
            if ((zh < 4.8) && (x < 1.35)) {
                let cm = pdGas(x, n, &gaps);
                let g = exp(-0.5 * zh * zh);
                let dens = cm.x * g / H * smoothstep(1.34, 0.95, x) * smoothstep(4.8, 3.6, zh);
                let lnc = log(max(10.0 * cm.x, 1.0001));
                let zeta = max(sqrt(2.0 * lnc), 0.6);
                let dzeta = select(0.0, cm.y / zeta, lnc > 0.18);
                let alpha = H / R * (dzeta + 0.25 * zeta / max(x, 0.02));
                let above = g * 2.0 / (zh + sqrt(zh * zh + 2.546));
                let lit = exp(-kStar * cm.x * above / max(alpha, 0.008));
                let v = 1.2025 - 0.9 * dot(X, -rd) * inverseSqrt(max(dot(X, X), 1e-6));
                let phase = 0.48 / (v * sqrt(v)) + 0.4;
                let xf = max(x, 0.15);
                let jS = lit * phase * dens * 4.5 * wScat / (xf * sqrt(xf));
                let od = kView * dens * ds;
                let att = exp(-od);
                let w = Tr * jS * ds * select(1.0, (1.0 - att) / od, od > 1e-3);
                var _t18: f32;
                if (age >= 0.0) {
                    _t18 = w * pdBoost(X, ro, age, echoV, amp);
                } else {
                    _t18 = w;
                }
                acc += _t18;
                wPos += X * w;
                wSum += w;
                Tr *= att;
            }
            t += ds;
        }
    }
    if (trStar < 0.0) {
        trStar = select(Tr, 1.0, (tStar < t0) || (t1 <= t0));
    }
    if (trJet < 0.0) {
        trJet = select(Tr, 1.0, (tJet < t0) || (t1 <= t0));
    }
    if (trPlanet < 0.0) {
        trPlanet = select(Tr, 1.0, (tPlanet < t0) || (t1 <= t0));
    }
    if (trMid < 0.0) {
        trMid = select(Tr, 1.0, (tMid < t0) || (t1 <= t0));
    }
    var accS = vec3<f32>(0.0);
    if (wSum > 1e-6) {
        let X = wPos / wSum;
        let x = length(X - ax * dot(X, ax)) / R;
        var sc = mix(mix(colStar, colGas, 0.4), colGas, smoothstep(0.08, 0.5, x));
        sc = mix(sc, colGas * vec3<f32>(0.8, 0.9, 1.25), smoothstep(0.6, 1.2, x));
        let tw = pdTexture(X, ax, e1, e2, R, n, &gaps, T, om0, cyc, seed);
        accS = sc * acc * (0.55 + 0.9 * tw.x) * (1.0 + 2.5 * tw.y);
    }
    var accM = vec3<f32>(0.0);
    var visMid = 1.0;
    if ((tMid > 0.0) && (wTherm > 0.0)) {
        let X = ro + rd * tMid;
        let x = length(X) / R;
        if (x < 1.35) {
            let cz = max(abs(zd), 0.06);
            let cg = pdGas(x, n, &gaps);
            visMid = pow(max(max(trMid, 1e-6), 0.0), kMm) * exp(-kMm * kView * cg.x * 1.2533 / max(cz, 0.1));
            var tc = mix(colDust * vec3<f32>(1.0, 1.5, 1.9) + vec3<f32>(0.08, 0.06, 0.0), colDust, smoothstep(0.1, 0.45, x));
            tc = mix(tc, colDust * vec3<f32>(0.95, 0.45, 1.1), smoothstep(0.5, 1.05, x));
            let glow = pdDust(x, n, &gaps) * inverseSqrt(max(x, 0.04)) * 2.5066 / cz * 0.22 * wTherm;
            let boost = pdBoost(X, ro, age, echoV, amp);
            let tw = pdTexture(X, ax, e1, e2, R, n, &gaps, T, om0, cyc, seed);
            accM = tc * glow * (0.45 + 1.1 * tw.x) * (1.0 + 1.5 * tw.y) * (1.0 + 0.8 * (boost - 1.0)) * visMid;
        }
    }
    let vis = saturate(wScat);
    let visStar = mix(pow(max(max(trStar, 1e-6), 0.0), kMm), trStar, vis);
    let visJet = mix(pow(max(max(trJet, 1e-6), 0.0), kMm), trJet, vis);
    let visPlanet = mix(pow(max(max(trPlanet, 1e-6), 0.0), kMm), trPlanet, vis);
    let visBack = mix(pow(max(max(Tr, 1e-6), 0.0), kMm) * visMid, Tr, vis);
    let pe = (ro + rd * tStar) / R * 1.6 + seed;
    let env = exp(-dStar / (0.9 * R)) * (0.4 + 0.9 * (0.65 * noise3(pe) + 0.35 * noise3(pe * 2.1 + 3.0)));
    let envBoost = 1.0 + 0.5 * (pdBoost(ro + rd * tStar, ro, age, echoV, amp) - 1.0);
    col += mix(colGas, colDust, 0.35) * env * 0.035 * envBoost;
    col = col * visBack + accS + accM;
    if ((S.f.w > 0.0) && (tJet > 0.0)) {
        let as_ = abs(sJet);
        let L = 1.3 * R;
        if (as_ < (1.2 * L)) {
            let side = select(1.0, 0.0, sJet > 0.0);
            let wj = 0.003 * R + 0.012 * as_ + pixW * 0.5;
            let base = smoothstep(0.03 * R, 0.15 * R, as_) * smoothstep(1.15 * L, 0.5 * L, as_);
            let stream = (exp(-sq(dJet / wj)) + 0.25 * exp(-dJet / (3.0 * wj))) * base * 0.12;
            var knots = 0.0;
            for (var k = 0; k < 6; k++) {
                let hk = hash13(vec3<f32>(f32(k), side, seed + 4.0));
                let sk = fract(T / 110.0 + f32(k) / 6.0 + 0.12 * hk) * L * 1.15;
                let lk = 0.012 * R + 0.02 * sk;
                let bk = (0.4 + 1.2 * hk) * smoothstep(0.0, 0.15 * L, sk) * smoothstep(1.15 * L, 0.6 * L, sk);
                let da = as_ - sk;
                var _t19: f32;
                if (da > 0.0) {
                    _t19 = exp(-sq(da / (0.4 * lk)));
                } else {
                    _t19 = exp(da / lk);
                }
                let along = _t19;
                let wk = wj * 1.6 + 0.4 * lk * saturate(-da / lk + 0.3);
                knots += bk * along * exp(-sq(dJet / wk));
            }
            let jc = S.f.rgb;
            let jetLight = jc * stream + mix(jc, vec3<f32>(1.0, 0.85, 0.9) * max(jc.r, 0.5), 0.35) * knots * 0.5;
            col += jetLight * visJet;
        }
    }
    let pr = max(0.007 * R, pixW * 1.2);
    let pc = mix(colDust, vec3<f32>(1.0, 0.85, 0.6), 0.5);
    let seeThrough = 0.5 * smoothstep(0.2, 0.6, abs(zd));
    col += pc * (exp(-sq(dPlanet / pr)) * 4.0 + exp(-dPlanet / (0.03 * R)) * 0.6) * max(visPlanet, seeThrough);
    let core = max(pixW * 0.9, 0.004 * R);
    let sb = S.e.w;
    col += colStar * sb * (exp(-sq(dStar / core)) * 6.0 + exp(-dStar / (0.03 * R)) * 0.5 + exp(-dStar / (0.12 * R)) * 0.08) * visStar;
    return col;
}

// protoDisk.metal:388
@fragment
fn protoDiskFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * protoDiskScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// neutronMerger.metal:28
fn nsmEllipsoid(ro: vec3<f32>, rd: vec3<f32>, c: vec3<f32>, u: vec3<f32>, R: f32, s: f32, nrm: ptr<function, vec3<f32>>) -> f32 {
    let o = ro - c;
    let k = sqrt(s);
    let ou = dot(o, u);
    let du = dot(rd, u);
    let op = o - u * ou;
    let dp = rd - u * du;
    let O = op * (k / R) + u * (ou / (R * s));
    let D = dp * (k / R) + u * (du / (R * s));
    let a = dot(D, D);
    let b = dot(O, D);
    let cc = dot(O, O) - 1.0;
    let disc = b * b - a * cc;
    if (disc < 0.0) {
        return -1.0;
    }
    let t = (-b - sqrt(disc)) / a;
    if (t < 0.0) {
        return -1.0;
    }
    let P = O + D * t;
    let pu = dot(P, u);
    let pp = P - u * pu;
    (*nrm) = normalize(pp * (k / R) + u * (pu / (R * s)));
    return t;
}

// neutronMerger.metal:50
fn nsmMix(a: vec3<f32>, b: vec3<f32>, t: f32) -> vec3<f32> {
    let c = mix(a, b, t);
    let ma = dot(a, vec3<f32>(0.333));
    let mb = dot(b, vec3<f32>(0.333));
    let m = dot(c, vec3<f32>(0.333));
    let sa = length(a - ma) / max(ma, 1e-4);
    let sb = length(b - mb) / max(mb, 1e-4);
    let sc = length(c - m) / max(m, 1e-4);
    return max(m + (c - m) * mix(sa, sb, t) / max(sc, 1e-3), vec3<f32>(0.0));
}

// neutronMerger.metal:60
fn nsmField(q: vec3<f32>, m: vec3<f32>, R: f32, T: f32, seed: f32) -> f32 {
    let r = length(q);
    if ((r < (R * 1.05)) || (r > (R * 12.0))) {
        return 0.0;
    }
    let c = dot(q, m) / r;
    let s2 = max(1.0 - c * c, 1e-3);
    let L = r / s2;
    var lines = 0.0;
    for (var k = 0; k < 3; k++) {
        let Lk = R * (2.6 + 2.0 * f32(k));
        let e = (L - Lk) / (0.1 * Lk);
        lines += (exp(-e * e) + 0.08 * exp(-abs(e) * 0.7)) * (1.0 - 0.3 * f32(k));
    }
    let flow = 0.55 + 0.45 * sin(c * 7.0 - T * 2.5 + seed);
    return lines * flow * smoothstep(R * 1.05, R * 1.8, r) * (1.0 - smoothstep(R * 6.0, R * 12.0, r));
}

// neutronMerger.metal:76
fn neutronMergerScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rd = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let ro = F.camPos.xyz;
    let cA = S.a.xyz;
    let cB = S.b.xyz;
    let n = S.c.xyz;
    let e1 = S.d.xyz;
    let e2 = cross(n, e1);
    let R = NSM_R;
    let vw = NSM_V;
    let remGlow = S.a.w;
    let stretch = S.b.w;
    let tau = S.d.w;
    let presence = S.e.w;
    let glowCol = S.e.rgb;
    let age = S.f.w;
    let kfade = S.g.w;
    let hotCol = S.f.rgb;
    let coolCol = S.g.rgb;
    let K = S.j.x;
    let phi0 = S.j.y;
    let tauC = S.j.z;
    let flash = S.j.w;
    let glowSize = S.i.w;
    let pair = presence > 0.0;
    let pixW = F.pixelAngle * length(ro);
    let sepV = cB - cA;
    let sep = select(0.0, length(sepV), pair);
    let dn = dot(rd, n);
    let tp = -dot(ro, n) / select(1e-4, dn, abs(dn) > 1e-4);
    var wave = 0.0;
    var disp = vec2<f32>(0.0);
    if ((tp > 0.0) && (S.c.w > 0.0)) {
        let x = ro + rd * tp;
        let rho = length(x);
        let tr = tau + rho / vw;
        let th = atan2(dot(x, e2), dot(x, e1));
        let foot = F.pixelAngle * tp / max(abs(dn), 0.05);
        var amp = 0.0;
        var psi = 0.0;
        if ((tr > 0.0) && (tr < tauC)) {
            let trc = max(tr, 0.03);
            let omega = 0.625 * K * pow(max(trc, 0.0), -0.375);
            let phiR = phi0 - K * pow(max(trc, 0.0), 0.625);
            psi = 2.0 * (th - phiR);
            let lam = 3.14159 * vw / omega;
            amp = min(pow(max(omega / 0.4, 0.0), 0.667), 2.0) * smoothstep(foot * 4.0, foot * 10.0, lam);
            amp *= smoothstep(0.5 * sep, 1.5 * sep + 0.4, rho) * smoothstep(tauC, tauC * 0.6, tr);
        } else if ((tr <= 0.0) && (tr > -0.8)) {
            let omega = 14.0;
            psi = 2.0 * th - omega * tr * 2.0;
            amp = 1.5 * exp(tr / 0.2) * smoothstep(foot * 4.0, foot * 10.0, 3.14159 * vw / omega);
        }
        amp *= smoothstep(0.2, 1.0, rho) / (1.0 + rho / 5.0);
        wave = amp * cos(psi);
        let er = x / max(rho, 1e-3);
        let g = amp * sin(psi) * S.c.w;
        disp = vec2<f32>(dot(er, F.camRight.xyz), -dot(er, F.camUp.xyz)) * g * 2.2;
    }
    var q = vec2<i32>(p) + vec2<i32>(metal_round_vec2f32(disp));
    q = clamp(q, vec2<i32>(0), vec2<i32>(i32(F.camRight.w) - 1, i32(F.camUp.w) - 1));
    var col = skyColor(textureLoad(skyTex, vec2<i32>(vec2<u32>(q)), 0), textureLoad(idTex, vec2<i32>(vec2<u32>(q)), 0).r, rd, false, T);
    col *= clamp(1.0 + 0.06 * wave * S.c.w, 0.75, 1.3);
    col += glowCol * vec3<f32>(0.45, 0.6, 1.0) * sq(max(wave, 0.0)) * 0.004 * S.c.w;
    let tc0 = -dot(ro, rd);
    let d0 = length(ro + rd * tc0);
    let x0 = ro + rd * tc0;
    let hotN = hotCol / max(max(hotCol.r, hotCol.g), max(hotCol.b, 1e-3));
    let Rk = 0.3 + 3.6 * (1.0 - exp(-age / 14.0)) + age * 0.004;
    let Rb = Rk * 1.45;
    if ((d0 < Rb) && (kfade > 0.0)) {
        let half_ = sqrt(Rb * Rb - d0 * d0);
        let N = select(12, 22, kfade > 0.5);
        let dt = 2.0 * half_ / f32(N);
        let jitter = hash13(vec3<f32>(vec2<f32>(p), 7.0));
        var acc = vec3<f32>(0.0);
        let heat0 = exp(-age / 7.0);
        let bright = (dot(hotCol, vec3<f32>(0.33)) + dot(coolCol, vec3<f32>(0.33))) * 0.5;
        let warm = vec3<f32>(1.2, 0.8, 0.4) * bright;
        let white = vec3<f32>(1.0, 0.97, 0.92) * bright * 1.3;
        let polarC = nsmMix(warm, nsmMix(hotCol, white, heat0 * 0.3), exp(-age / 24.0));
        var _t15: vec3<f32>;
        if (heat0 > 0.5) {
            _t15 = nsmMix(warm, white, heat0 * 2.0 - 1.0);
        } else {
            _t15 = nsmMix(coolCol, warm, heat0 * 2.0);
        }
        let equatC = _t15;
        for (var i = 0; i < N; i++) {
            let ti = tc0 - half_ + (f32(i) + jitter) * dt;
            let x = ro + rd * ti;
            let r = length(x) / Rk;
            if (r > 1.45) {
                continue;
            }
            let dir = x / max(length(x), 1e-4);
            let z = dot(dir, n);
            let z2 = z * z;
            let sN = noise3(dir * 13.0 + 3.0) * 0.65 + noise3(dir * 29.0 + 9.0) * 0.35;
            let streak = sq(smoothstep(0.48, 0.82, sN));
            let clump = fbm(x / Rk * 2.6 + vec3<f32>(0.0, 0.0, age * 0.04));
            let rr = r * (1.0 + 0.35 * (0.5 - clump));
            let edge = 1.0 - smoothstep(0.45, 1.05, rr);
            let blue = exp(-sq((rr - 0.5 - 0.3 * z2) / 0.32)) * (0.08 + z2 * 1.6) * edge;
            let red = exp(-sq(rr / 0.6)) * (1.0 - 0.75 * z2) * edge * 1.3;
            let lumpy = 0.15 + 1.8 * sq(clump);
            let st = streak * (1.0 - smoothstep(0.5, 1.45, r)) * smoothstep(0.15, 0.6, r) * (0.5 + 1.1 * clump);
            let pw = smoothstep(0.15, 0.6, z2);
            acc += polarC * (blue * lumpy * 1.3 + st * pw) + equatC * (red * lumpy + st * (1.0 - pw));
        }
        let lum = smoothstep(0.0, 1.2, age) * (0.3 + 1.3 * exp(-age / 9.0)) / (Rk * 0.5 + 0.4);
        col += acc * dt * lum * kfade * 0.6;
    }
    let u = select(n, sepV / max(sep, 1e-4), pair);
    var _t16: f32;
    if (pair) {
        _t16 = smoothstep(2.2, 0.6, sep);
    } else {
        _t16 = 0.0;
    }
    let close = _t16;
    if (close > 0.0) {
        if (tp > 0.0) {
            let x = ro + rd * tp;
            let rho = length(x);
            let th = atan2(dot(x, e2), dot(x, e1));
            let phi = phi0 - K * pow(max(max(tau, 0.0), 0.0), 0.625);
            let arms = 0.5 + 0.5 * cos(2.0 * (th - phi) + log(max(rho, 0.05)) * 5.0);
            let tail = exp(-rho / (0.5 + 0.6 * sep)) * pow(max(arms, 0.0), 3.0) * smoothstep(0.3 * sep, 0.6 * sep, rho);
            col += mix(glowCol, hotCol, 0.5) * tail * close * 1.4;
        }
        col += mix(glowCol, hotCol, 0.4) * exp(-d0 / (0.35 + 0.3 * sep)) * close * close * 1.5;
    }
    var tHit = 1e9;
    var surfVis = 1.0;
    var surf = vec3<f32>(0.0);
    for (var k = 0; k < 2; k++) {
        let vis = select(presence, 1.0, k == 0);
        if (vis <= 0.0) {
            continue;
        }
        let c = select(cB, cA, k == 0);
        let m = select(S.i.xyz, S.h.xyz, k == 0);
        let toward = select(-u, u, k == 0);
        let gain = select(1.0, remGlow, k == 0);
        var _t17: vec3<f32>;
        if (k == 0) {
            _t17 = nsmMix(glowCol, hotN * dot(glowCol, vec3<f32>(0.33)), 0.5 * saturate(remGlow - 1.0));
        } else {
            _t17 = glowCol;
        }
        let sc = _t17;
        let tcs = dot(c - ro, rd);
        let qv = ro + rd * tcs - c;
        let d = length(qv);
        let gs = glowSize * (1.0 + 0.6 * close);
        col += sc * (exp(-d / (R * 0.9 * gs)) * 1.6 + exp(-d / (R * 3.0 * gs)) * 0.15 * gain + exp(-d / (R * 10.0 * gs)) * 0.012 * gain) * vis;
        let fl = nsmField(qv, m, R, T, f32(k) * 2.1);
        let fieldCol = mix(sc, vec3<f32>(0.45, 0.55, 1.0) * dot(sc, vec3<f32>(0.33)), 0.55);
        col += fieldCol * fl * (0.22 + 0.4 * close) * gain * gain * vis;
        var nrm: vec3<f32>;
        let th = nsmEllipsoid(ro, rd, c, u, R, select(1.0, stretch, pair), &nrm);
        if ((th > 0.0) && (th < tHit)) {
            tHit = th;
            surfVis = vis;
            let mu = max(dot(nrm, -rd), 0.0);
            let limb = 0.55 + 0.45 * mu;
            let pole = pow(abs(abs(dot(nrm, m))), 10.0);
            let tidal = pow(max(max(dot(nrm, toward), 0.0), 0.0), 3.0) * close;
            let white = mix(sc, vec3<f32>(dot(sc, vec3<f32>(0.33))), 0.6);
            surf = white * (3.0 * limb + 3.0 * pole) + hotCol * tidal * 3.0;
        }
    }
    if (tHit < 1e9) {
        col = mix(col, surf, surfVis);
    }
    if ((S.h.w > 0.5) && (age < 20.0)) {
        var jl = 0.0;
        let head = min(age * 6.0, 7.0);
        let b = dot(rd, n);
        let e = dot(n, ro);
        let dd = dot(rd, ro);
        let den = max(1.0 - b * b, 1e-4);
        let t = (b * e - dd) / den;
        let s = e + t * b;
        let as_ = abs(s);
        if ((t > 0.0) && (as_ < head)) {
            let d = length(ro + rd * t - n * s);
            let w = 0.06 + 0.05 * as_;
            let knots = 0.6 + 0.8 * noise3(vec3<f32>(as_ * 1.2 - age * 6.0, select(5.0, 0.0, s > 0.0), 0.0));
            let along = smoothstep(0.05, 0.6, as_) * (1.0 - smoothstep(head * 0.4, head, as_)) * exp(-as_ / 5.0);
            let wc = max(w * 0.25, pixW * 0.7);
            jl = (exp(-sq(d / w)) * knots * 0.6 + exp(-d / (w * 3.0)) * 0.15) * along + exp(-sq(d / wc)) * along * (w * 0.3 / wc) * 0.35;
        }
        let jt = smoothstep(0.2, 0.8, age) * exp(-age / 3.0);
        col += mix(hotN, vec3<f32>(1.0), 0.3) * jl * jt * 3.2;
    }
    if (flash > 0.001) {
        let wx = abs(dot(x0, F.camRight.xyz));
        let wy = abs(dot(x0, F.camUp.xyz));
        let spikes = exp(-wy / 0.05) * exp(-wx / 3.0) + exp(-wx / 0.05) * exp(-wy / 2.0);
        let fc = mix(hotN, vec3<f32>(1.0), 0.6);
        col += fc * (exp(-d0 / 0.4) * 14.0 + exp(-d0 / 1.6) * 1.8 + exp(-d0 / 5.0) * 0.05 + spikes * 2.5) * flash;
        col += fc * 0.015 * flash * flash * flash;
    }
    return col;
}

// neutronMerger.metal:285
@fragment
fn neutronMergerFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * neutronMergerScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// blackHoleMerger.metal:30
fn bbhMirror(x_in: i32, n: i32) -> i32 {
    var x = x_in;
    let m = 2 * n;
    x = x % m;
    if (x < 0) {
        x += m;
    }
    return select(m - 1 - x, x, x < n);
}

// blackHoleMerger.metal:39
fn bbhLens(ro: vec3<f32>, rd: vec3<f32>, c: vec3<f32>, rE: f32, b: ptr<function, f32>, perp: ptr<function, vec3<f32>>) -> vec3<f32> {
    let oc = c - ro;
    let dist = length(oc);
    let l = oc / dist;
    let v = rd - l * dot(rd, l);
    let th = max(length(v), 1e-6);
    (*b) = th * dist;
    (*perp) = v / th;
    let thE = rE / dist;
    return -(*perp) * min(thE * thE / th, 0.5);
}

// blackHoleMerger.metal:53
fn bbhStretch(perp: vec3<f32>, l: vec3<f32>, axis: vec3<f32>, e: f32) -> f32 {
    let a = axis - l * dot(axis, l);
    let la = length(a);
    if ((la < 1e-4) || (e <= 0.0)) {
        return 1.0;
    }
    let ee = e * min(la / max(length(axis), 1e-4), 1.0);
    let c = dot(perp, a / la);
    return sqrt(c * c / sq(1.0 + ee) + (1.0 - c * c) * (1.0 + ee));
}

// blackHoleMerger.metal:62
fn bbhSmin(a: f32, b: f32, k: f32) -> f32 {
    let h = saturate(0.5 + 0.5 * (b - a) / k);
    return mix(b, a, h) - k * h * (1.0 - h);
}

// blackHoleMerger.metal:69
fn bbhJet(ro: vec3<f32>, rd: vec3<f32>, o: vec3<f32>, j: vec3<f32>, T: f32, pixW: f32) -> f32 {
    let w = ro - o;
    let b = dot(rd, j);
    let e = dot(j, w);
    let dd = dot(rd, w);
    let den = max(1.0 - b * b, 1e-4);
    let t = (b * e - dd) / den;
    if (t <= 0.0) {
        return 0.0;
    }
    let s = e + t * b;
    let as_ = abs(s);
    if (as_ > 13.0) {
        return 0.0;
    }
    let d = length(w + rd * t - j * s);
    let wd = 0.07 + 0.045 * as_;
    let knots = 0.55 + 0.9 * sq(noise3(vec3<f32>(as_ * 0.9 - T * 0.8, select(7.0, 0.0, s > 0.0), 0.0)));
    let along = smoothstep(0.4, 1.5, as_) * (1.0 - smoothstep(5.0, 13.0, as_));
    let wc = max(wd * 0.22, pixW * 0.7);
    return (exp(-sq(d / wd)) * knots * 0.5 + exp(-d / (wd * 3.0)) * 0.12 + exp(-sq(d / wc)) * (wd * 0.22 / wc) * 0.15) * along;
}

// blackHoleMerger.metal:90
fn bbhGas(X: vec3<f32>, rd: vec3<f32>, nD: vec3<f32>, cA: vec3<f32>, cB: vec3<f32>, rA: f32, rB: f32, bDir: vec3<f32>, presence: f32, sep: f32, cavity: f32, afterglow: f32, hotCol: vec3<f32>, coolCol: vec3<f32>, T: f32) -> vec4<f32> {
    let g1 = normalize(select(cross(nD, vec3<f32>(1.0, 0.0, 0.0)), cross(nD, vec3<f32>(0.0, 1.0, 0.0)), abs(nD.y) < 0.9));
    let g2 = cross(nD, g1);
    let P = vec2<f32>(dot(X, g1), dot(X, g2));
    let rho = length(P);
    if (rho > 20.0) {
        return vec4<f32>(0.0);
    }
    let th = atan2(P.y, P.x);
    let phB = atan2(dot(bDir, g2), dot(bDir, g1));
    let om = 0.9 * pow(max(max(rho, 0.6), 0.0), -1.5);
    let per = 40.0;
    let f1 = fract(T / per);
    let f2 = fract(T / per + 0.5);
    let a1 = th - om * f1 * per;
    let a2 = th - om * f2 * per;
    let t1 = fbm(vec3<f32>(cos(a1) * rho, sin(a1) * rho, rho * 0.5) * 0.55);
    let t2 = fbm(vec3<f32>(cos(a2) * rho, sin(a2) * rho, rho * 0.5 + 9.0) * 0.55);
    let tex = mix(t1, t2, abs(2.0 * f1 - 1.0));
    let inner = smoothstep(cavity * 0.75, cavity * 1.25, rho);
    let prof = inner * exp(-rho / 4.5) * (1.0 - smoothstep(11.0, 20.0, rho)) * 1.1 * pow(max(cavity / max(rho, cavity * 0.75), 0.0), 0.5);
    let arms = 1.0 + 0.45 * presence * cos(2.0 * (th - phB) + 2.2 * log(max(rho / cavity, 0.2)));
    let lump = 1.0 + 1.2 * presence * exp(-sq((rho - 1.25 * cavity) / (0.3 * cavity))) * (0.5 + 0.5 * cos(th - T * 0.9 * pow(max(1.25 * cavity, 0.0), -1.5)));
    var dens = prof * arms * lump * (0.35 + 1.3 * sq(tex));
    let inside = 1.0 - smoothstep(cavity * 0.9, cavity * 1.3, rho);
    let sp = 0.5 + 0.5 * cos(2.0 * (th - phB) - 3.0 * log(max(rho / cavity, 0.05)));
    let stream = pow(abs(sp), 10.0) * inside * smoothstep(0.4 * sep, 0.9 * sep + 0.3, rho) * presence;
    dens += stream * (0.5 + tex) * 0.9;
    var hot = vec3<f32>(0.0);
    for (var i = 0; i < 2; i++) {
        let c = select(cB, cA, i == 0);
        let r = select(rB, rA, i == 0);
        let w = select(presence, mix(1.0, 0.6, presence), i == 0);
        if ((w <= 0.0) || (r <= 0.0)) {
            continue;
        }
        let size = select(clamp(0.3 * sep, 0.2, 1.4), mix(1.6, clamp(0.3 * sep, 0.4, 1.6), presence), i == 0);
        let d = length(X - c);
        var md = exp(-(d - r) / (0.35 * size)) * smoothstep(r, r * 2.5, d) * (1.0 - smoothstep(size, size * 2.2, d));
        let boost = select(1.0, 1.0 + 2.0 * afterglow, i == 0);
        md *= (0.6 + 0.8 * tex) * boost * w;
        dens += md * 1.5;
        hot += hotCol * md * 1.6;
    }
    if (dens < 1e-4) {
        return vec4<f32>(0.0);
    }
    let heat = saturate(1.4 * pow(max(cavity / max(rho, 0.3), 0.0), 0.75) - 0.35);
    let c = nsmMix(coolCol, hotCol, heat * 0.7);
    let vdir = normalize(cross(nD, X / max(rho, 1e-3)));
    let beam = 1.0 + 0.5 * dot(vdir, -rd) * saturate(1.5 / sqrt(max(rho, 0.5)));
    let em = (c * (dens - min(dens, length(hot) / 1.6)) + hot) * beam * (1.0 + 0.6 * afterglow * heat) * 0.6;
    let alpha = 1.0 - exp(-dens * 2.5);
    return vec4<f32>(em, alpha);
}

// blackHoleMerger.metal:155
fn bbhSignal(tr: f32) -> vec4<f32> {
    let K = S.h.x;
    let phi0 = S.h.y;
    let tauC = S.h.z;
    let qnmW = S.j.x;
    let qnmT = S.j.y;
    if ((tr > 0.0) && (tr < tauC)) {
        let trc = max(tr, 0.03);
        var omega = 0.625 * K * pow(max(trc, 0.0), -0.375);
        var phiR = phi0 - K * pow(max(trc, 0.0), 0.625);
        let fade = smoothstep(tauC, tauC * 0.6, tr);
        var amp = min(pow(max(omega / 0.4, 0.0), 0.667), 2.2) * fade;
        var strain = pow(max(omega / (0.625 * K * 3.72), 0.0), 0.667) * fade;
        let ecc = S.n.y * smoothstep(0.3, 4.0, tr);
        if (ecc > 0.0) {
            let peri = S.n.x;
            let m = phiR - peri;
            var E = m + ecc * sin(m);
            for (var i = 0; i < 4; i++) {
                E -= (E - ecc * sin(E) - m) / (1.0 - ecc * cos(E));
            }
            let nu = 2.0 * atan2(sqrt(1.0 + ecc) * sin(0.5 * E), sqrt(1.0 - ecc) * cos(0.5 * E));
            let rr = 1.0 - ecc * cos(E);
            amp *= pow(max(1.0 - ecc, 0.0), 1.5) / (rr * rr);
            strain *= pow(max(1.0 - ecc, 0.0), 1.5) / (rr * rr);
            omega *= sqrt(1.0 - ecc * ecc) / (rr * rr);
            phiR = nu + peri - S.n.z * K * pow(max(trc, 0.0), 0.625);
        }
        return vec4<f32>(amp, phiR, omega, strain);
    }
    if ((tr <= 0.0) && (tr > (-6.0 * qnmT))) {
        return vec4<f32>(2.2 * exp(tr / qnmT), phi0 - K * 0.112 + 0.5 * qnmW * tr, -qnmW, exp(tr / qnmT));
    }
    return vec4<f32>(0.0);
}

// blackHoleMerger.metal:190
fn bbhGalaxy(dir: vec3<f32>, ro: vec3<f32>) -> vec3<f32> {
    let dist = length(ro);
    let l0 = -ro / dist;
    let v = (dir - l0 * dot(dir, l0)) * dist;
    let w = vec2<f32>(dot(v, F.camRight.xyz), dot(v, F.camUp.xyz)) - vec2<f32>(0.45, 0.3);
    let ca = cos(0.6);
    let sa = sin(0.6);
    let g = vec2<f32>(ca * w.x + sa * w.y, (-sa * w.x + ca * w.y) / 0.5);
    let r = length(g);
    if (r > 5.0) {
        return vec3<f32>(0.0);
    }
    let th = atan2(g.y, g.x);
    let arms = 0.5 + 0.5 * cos(2.0 * th - 3.0 * log(max(r, 0.05)));
    let bulge = exp(-r / 0.2);
    let disk = exp(-r / 0.75) * (0.3 + 1.1 * pow(max(arms, 0.0), 3.0)) * smoothstep(0.05, 0.35, r);
    let knots = smoothstep(0.62, 0.8, noise3(vec3<f32>(g * 5.0, 2.0))) * pow(abs(arms), 4.0) * exp(-r / 1.2);
    return vec3<f32>(1.0, 0.78, 0.5) * bulge * 1.2 + vec3<f32>(0.45, 0.65, 1.0) * disk * 0.65 + vec3<f32>(1.0, 0.3, 0.6) * knots * 1.0;
}

// blackHoleMerger.metal:213
fn bbhAgn(X: vec3<f32>, nD: vec3<f32>, cA: vec3<f32>, rA: f32, cB: vec3<f32>, rB: f32, flare: f32, vel: vec3<f32>, hotCol: vec3<f32>, coolCol: vec3<f32>, T: f32) -> vec4<f32> {
    let g1 = normalize(select(cross(nD, vec3<f32>(1.0, 0.0, 0.0)), cross(nD, vec3<f32>(0.0, 1.0, 0.0)), abs(nD.y) < 0.9));
    let g2 = cross(nD, g1);
    let P = vec2<f32>(dot(X, g1), dot(X, g2));
    let R = length(P);
    if (R > 60.0) {
        return vec4<f32>(0.0);
    }
    let per = 50.0;
    let f1 = fract(T / per);
    let f2 = fract(T / per + 0.5);
    let sp0 = 0.35 + 0.02 * P.y;
    let t1 = fbm(vec3<f32>((P.x - sp0 * f1 * per) * 0.3, P.y * 0.45, 0.0));
    let t2 = fbm(vec3<f32>((P.x - sp0 * f2 * per) * 0.3, P.y * 0.45, 5.0));
    let tex = mix(t1, t2, abs(2.0 * f1 - 1.0));
    var dens = (0.25 + 1.1 * sq(tex)) * min(exp(P.y / 18.0), 1.6) * (1.0 - smoothstep(25.0, 60.0, R));
    let d = length(X - cA);
    var _t14: f32;
    if (rB > 0.0) {
        _t14 = smoothstep(rB * 1.5, rB * 7.0, length(X - cB));
    } else {
        _t14 = 1.0;
    }
    let hollow = smoothstep(rA * 1.5, rA * 7.0, d) * _t14;
    dens *= hollow;
    var em = nsmMix(coolCol, hotCol, saturate(0.15 + 0.45 * tex)) * dens * 0.1;
    em += hotCol * flare * exp(-d / 2.2) * (0.3 + 0.4 * tex) * smoothstep(rA * 1.2, rA * 3.0, d);
    let sp = length(vel);
    if (sp > 1e-3) {
        let vd = vel / sp;
        let along = dot(X - cA, -vd);
        let off = length(X - cA + vd * along);
        let wk = exp(-sq(off / (0.25 + 0.06 * max(along, 0.0)))) * smoothstep(0.0, 0.6, along) * exp(-max(along, 0.0) / 4.0);
        em += hotCol * wk * min(sp * 3.0, 1.2);
    }
    return vec4<f32>(em, 1.0 - exp(-dens * 0.45));
}

// blackHoleMerger.metal:244
fn bbhStrain(tr: f32) -> f32 {
    let sig = bbhSignal(tr);
    let noise = 0.05 * (hash13(vec3<f32>(floor(tr * 160.0), 3.0, 1.0)) - 0.5);
    return sig.w * cos(2.0 * sig.y) + noise;
}

// blackHoleMerger.metal:250
fn blackHoleMergerScene(in: VOut, T: f32, Tm: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rd = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let ro = F.camPos.xyz;
    let flags = i32(S.o.w + 0.5);
    let cA = S.a.xyz;
    let cB = S.b.xyz;
    let n = S.c.xyz;
    let e1 = S.d.xyz;
    let e2 = cross(n, e1);
    let rA = S.a.w;
    let rB = S.b.w;
    let tau = S.d.w;
    let presence = S.e.w;
    let age = S.f.w;
    let ringCol = S.e.rgb;
    let hotCol = S.f.rgb;
    let coolCol = S.g.rgb;
    let model = i32(S.g.w + 0.5);
    let harm = S.h.w;
    let O = S.o.xyz;
    let chi = S.i.z;
    let ringBoost = S.i.w;
    let qnmW = S.j.x;
    let qnmT = S.j.y;
    let cavity = S.j.z;
    let afterglow = S.j.w;
    let pair = S.b.w > 0.0;
    let pixW = F.pixelAngle * length(ro);
    let sep = length(cB - cA);
    let W = S.c.w;
    var bA: f32;
    var bB = 1e9;
    var perpA: vec3<f32>;
    var perpB = vec3<f32>(0.0);
    var shift = bbhLens(ro, rd, cA, S.i.x, &bA, &perpA);
    if (pair) {
        shift += bbhLens(ro, rd, cB, S.i.y, &bB, &perpB);
    }
    let rs = normalize(rd + shift);
    let dC = 0.8 * (rA + rB);
    let axis = cB - cA;
    var tide = 0.0;
    var neck = 0.0;
    if (pair) {
        tide = 0.35 * smoothstep(2.2 * dC, 1.05 * dC, sep) * S.n.w;
        neck = 0.6 * rB * smoothstep(1.6 * dC, 1.05 * dC, sep);
    }
    let lA = normalize(cA - ro);
    let sAx = S.k.xyz - lA * dot(S.k.xyz, lA);
    let side = length(sAx);
    let wA = select(F.camRight.xyz, cross(lA, sAx / side), side > 1e-3);
    let flat_ = 0.2 * chi * side;
    let x = dot(perpA, wA);
    let rAe = rA * (1.0 + 0.04 * flat_ - flat_ * sq(max(x, 0.0)));
    let dA = bA * bbhStretch(perpA, lA, axis, tide) - rAe;
    var dS = dA;
    var rRef = rA;
    if (pair) {
        let dB = bB * bbhStretch(perpB, normalize(cB - ro), axis, tide) - rB;
        dS = bbhSmin(dA, dB, 0.45 * rB + 0.02 + neck);
        if (dB < dA) {
            rRef = max(rB, 0.15);
        }
    }
    let soft = max(pixW * 0.9, 0.025 * rRef);
    let shadow = 1.0 - smoothstep(-soft, soft, dS);
    let crush = smoothstep(0.15 * rRef, 0.9 * rRef, dS);
    let dn = dot(rd, n);
    let tp = -dot(ro - O, n) / select(1e-4, dn, abs(dn) > 1e-4);
    var wave = 0.0;
    var disp = vec2<f32>(0.0);
    if ((tp > 0.0) && (W > 0.0)) {
        let xp = ro + rd * tp - O;
        let rho = length(xp);
        let tr = tau + rho / BBH_V;
        let th = atan2(dot(xp, e2), dot(xp, e1));
        let foot = F.pixelAngle * tp / max(abs(dn), 0.05);
        let sig = bbhSignal(tr);
        var amp = sig.x;
        let psi = 2.0 * (th - sig.y);
        var h3 = 0.0;
        amp *= smoothstep(foot * 4.0, foot * 10.0, 3.14159 * BBH_V / abs(sig.z + 1e-4));
        if (sig.z > 0.0) {
            h3 = harm * 0.6 * min(pow(max(sig.z / 0.6, 0.0), 0.333), 1.6);
            let src = max(select(0.0, sep, pair), 0.8 * (rA + rB));
            amp *= smoothstep(0.5 * src, 1.5 * src + 0.5, rho);
        }
        amp *= smoothstep(0.3, 1.4, rho) / (1.0 + rho / 6.0);
        wave = amp * (cos(psi) + h3 * cos(1.5 * psi));
        let er = xp / max(rho, 1e-3);
        let gw = amp * (sin(psi) + h3 * 1.5 * sin(1.5 * psi)) * W;
        disp = vec2<f32>(dot(er, F.camRight.xyz), -dot(er, F.camUp.xyz)) * gw * 2.4;
    }
    let lp = vec2<f32>(dot(rs - rd, F.camRight.xyz), -dot(rs - rd, F.camUp.xyz)) / F.pixelAngle;
    let qp = vec2<i32>(p) + vec2<i32>(metal_round_vec2f32(lp + disp));
    let Wd = i32(F.camRight.w);
    let Hd = i32(F.camUp.w);
    let q = vec2<u32>(u32(bbhMirror(qp.x, Wd)), u32(bbhMirror(qp.y, Hd)));
    var col = skyColor(textureLoad(skyTex, vec2<i32>(q), 0), textureLoad(idTex, vec2<i32>(q), 0).r, rs, false, T) * crush;
    col *= clamp(1.0 + 0.06 * wave * W, 0.75, 1.3);
    col += ringCol * sq(max(wave, 0.0)) * 0.004 * W;
    if ((flags & 2) != 0) {
        col += bbhGalaxy(rs, ro) * crush;
    }
    if (model == 1) {
        let toCam = normalize(ro);
        let tz = -dot(ro, toCam) / min(dot(rs, toCam), -1e-3);
        let X = ro + rs * tz;
        let w2 = vec2<f32>(dot(X, F.camRight.xyz), dot(X, F.camUp.xyz));
        let rc = 4.5;
        let r2 = dot(w2, w2) / (rc * rc);
        let king = pow(max(1.0 + r2, 0.0), -1.5);
        let glow = mix(coolCol, vec3<f32>(dot(coolCol, vec3<f32>(0.33))), 0.4) * (0.05 * king + 0.006 / (1.0 + r2));
        var stars = vec3<f32>(0.0);
        let cs = pixW * 6.0;
        for (var L = 0; L < 3; L++) {
            let om = select(select(0.005, -0.008, L == 1), 0.012, L == 0);
            let ca = cos(om * Tm);
            let sa = sin(om * Tm);
            let wr = vec2<f32>(ca * w2.x - sa * w2.y, sa * w2.x + ca * w2.y);
            let cell = floor(wr / cs);
            let hs = vec3<f32>(cell, f32(L) * 17.0 + 3.0);
            let h0 = hash13(hs);
            let h1 = hash13(hs + 11.0);
            let h2 = hash13(hs + 23.0);
            let h3s = hash13(hs + 37.0);
            if (h0 > (0.5 * king + 0.01)) {
                continue;
            }
            let c = (cell + 0.2 + 0.6 * vec2<f32>(h1, h2)) * cs;
            let d = length(wr - c);
            let br = 0.15 + 2.5 * pow(abs(h3s), 6.0);
            let sz = pixW * (0.55 + 0.5 * h3s);
            let sc = select(mix(coolCol, vec3<f32>(dot(coolCol, vec3<f32>(0.33))) * 1.2, 0.5 * h2), hotCol, h1 > 0.8);
            stars += sc * br * exp(-sq(d / sz));
        }
        col += (glow + stars) * crush;
    }
    var front = vec4<f32>(0.0);
    let nD = S.m.xyz;
    if (model >= 2) {
        let toCam = normalize(ro);
        let df = dot(rd, nD);
        if (abs(df) > 1e-4) {
            let tf = -dot(ro - O, nD) / df;
            let behind = -dot(ro + rd * tf - O, toCam);
            let rg = normalize(rd + shift * smoothstep(0.0, 4.0, behind));
            let dg = dot(rg, nD);
            let tg = select(-1.0, -dot(ro - O, nD) / dg, abs(dg) > 1e-4);
            if (tg > 0.0) {
                let X = ro + rg * tg - O;
                var _t11: vec4<f32>;
                if (model == 2) {
                    _t11 = bbhGas(X, rg, nD, cA - O, cB - O, rA, rB, cos(S.m.w) * e1 + sin(S.m.w) * e2, presence, sep, cavity, afterglow, hotCol, coolCol, Tm);
                } else {
                    _t11 = bbhAgn(X + O, nD, cA, rA, cB, select(0.0, rB, pair), afterglow, S.p.xyz, hotCol, coolCol, Tm);
                }
                let g = _t11;
                if (dot(X, toCam) > 0.0) {
                    front = g;
                } else {
                    col = col * (1.0 - g.a) + g.rgb * crush;
                }
            }
        }
        var _t12: f32;
        if (S.k.w > 0.0) {
            _t12 = bbhJet(ro, rd, cA, S.k.xyz, Tm, pixW) * S.k.w;
        } else {
            _t12 = 0.0;
        }
        let jn = _t12;
        var _t13: f32;
        if (S.l.w > 0.0) {
            _t13 = bbhJet(ro, rd, cA, S.l.xyz, Tm, pixW) * S.l.w;
        } else {
            _t13 = 0.0;
        }
        let jo = _t13;
        col += mix(hotCol, vec3<f32>(dot(hotCol, vec3<f32>(0.33))), 0.3) * (jn + jo) * 0.6;
        if ((model == 3) && (afterglow > 0.0)) {
            let d0 = length(cross(rd, cA - ro));
            col += hotCol * afterglow * (exp(-d0 / 1.2) * 0.45 + exp(-d0 / 5.0) * 0.1);
        }
    }
    col *= 1.0 - shadow;
    let wR = max(0.1 * rRef, pixW * 1.2);
    var ring = exp(-sq(dS / wR)) * 0.7 + exp(-max(dS, 0.0) / (0.3 * rRef)) * 0.2 * (1.0 - shadow);
    ring += exp(-sq((dS - 0.06 * rRef) / (wR * 0.5))) * 0.25;
    col += ringCol * ring * ringBoost;
    col = col * (1.0 - front.a) + front.rgb;
    if ((flags & 1) != 0) {
        let Hf = F.camUp.w;
        let Wf = F.camRight.w;
        let yc = Hf * 0.86;
        let hh = Hf * 0.055;
        let px = in.pos.x;
        let py = in.pos.y;
        let dy = abs(py - yc);
        if (dy < (hh * 1.8)) {
            let span = 4.0;
            let yA = yc - bbhStrain(tau + (1.0 - px / Wf) * span) * hh;
            let yB = yc - bbhStrain(tau + (1.0 - (px + 1.0) / Wf) * span) * hh;
            let lo = min(yA, yB) - 0.5;
            let hi = max(yA, yB) + 0.5;
            let dd = max(max(lo - py, py - hi), 0.0);
            let fade = smoothstep(0.0, 0.3, px / Wf) * smoothstep(1.0, 0.98, px / Wf);
            col *= 1.0 - 0.45 * smoothstep(hh * 1.8, hh * 1.2, dy) * fade;
            col += ringCol * exp(-sq(dd / 0.8)) * fade;
        }
    }
    return col;
}

// blackHoleMerger.metal:449
@fragment
fn blackHoleMergerFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * blackHoleMergerScene(in, clockTime(k), select(F.clock.z, S.p.w, k == 0));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// dyson.metal:26
fn dsOrbit(k: i32) -> f32 {
    let q = k / 4;
    let c = k - 4 * q;
    let v = select(select(select(select(S.l, S.k, q == 3), S.j, q == 2), S.i, q == 1), S.h, q == 0);
    return select(select(select(v.w, v.z, c == 2), v.y, c == 1), v.x, c == 0);
}

// dyson.metal:32
fn dsRing(k: i32, count: f32) -> DSRing {
    var g: DSRing;
    let seed = S.d.w;
    let fk = f32(k);
    let x = (fk + 0.5 + 0.5 * (hash13(vec3<f32>(fk, seed, 1.7)) - 0.5)) / count;
    g.r = mix(S.e.w, S.f.w, x);
    let z = 2.0 * fract(fk * 0.618034 + seed * 0.37) - 1.0;
    let az = fk * 2.39996 + seed * 5.1;
    let s = sqrt(max(1.0 - z * z, 0.0));
    g.n = vec3<f32>(s * cos(az), s * sin(az), z);
    g.phase = dsOrbit(k);
    g.hw = mix(0.05, 0.24, S.c.y) * (0.75 + 0.5 * hash13(vec3<f32>(fk, seed, 7.9)));
    return g;
}

// dyson.metal:49
fn dsFrame(g: ptr<function, DSRing>, k: i32) {
    (*g).a1 = normalize(cross((*g).n, select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs((*g).n.y) < 0.9)));
    (*g).a2 = cross((*g).n, (*g).a1);
    (*g).hue = hash13(vec3<f32>(f32(k), S.d.w, 4.2));
}

// dyson.metal:57
fn dsPresence(g: DSRing, k: i32, lon: f32, lat: f32, density: f32) -> f32 {
    let band = 1.0 - smoothstep(0.35 * g.hw, g.hw, abs(lat));
    if (band <= 0.0) {
        return 0.0;
    }
    let fk = f32(k);
    let cl = 0.5 + 0.22 * sin(3.0 * lon + fk * 1.7 + 1.3 * sin(2.0 * lon + fk)) + 0.16 * sin(7.0 * lon - fk * 2.3 + lat * 14.0) + 0.12 * sin(lat * 23.0 + 5.0 * lon + fk * 4.1);
    let a = mix(0.56, 0.12, density);
    return band * smoothstep(a - 0.1, a + 0.1, cl);
}

// dyson.metal:69
fn dsBlock(g_in: DSRing, k: i32, u: vec3<f32>, density: f32) -> f32 {
    var g = g_in;
    let z = dot(u, g.n);
    if (abs(z) > g.hw) {
        return 0.0;
    }
    dsFrame(&g, k);
    let lon = atan2(dot(u, g.a2), dot(u, g.a1)) - g.phase;
    return dsPresence(g, k, lon, asin(z), density) * DS_FILL * DS_FILL;
}

// dyson.metal:78
fn dsPanels(g_in: DSRing, k: i32, rd: vec3<f32>, t: f32, T: f32) -> vec4<f32> {
    var g = g_in;
    let C = S.a.xyz;
    let u = (rd * t - C) / g.r;
    let z = dot(u, g.n);
    if (abs(z) > g.hw) {
        return vec4<f32>(0.0);
    }
    dsFrame(&g, k);
    let lat = asin(z);
    let lon = atan2(dot(u, g.a2), dot(u, g.a1)) - g.phase;
    let count = max(floor(6.2832 * g.r / DS_PANEL), 8.0);
    let cx = lon / 6.2832 * count;
    let cy = lat * g.r / DS_PANEL;
    var ix = floor(cx);
    let iy = floor(cy);
    let f = vec2<f32>(cx - ix, cy - iy) - 0.5;
    ix -= count * floor(ix / count);
    let cell = vec3<f32>(ix, iy, f32(k) * 17.0 + S.d.w);
    let pres = dsPresence(g, k, (ix + 0.5) / count * 6.2832, (iy + 0.5) * DS_PANEL / g.r, S.c.y);
    let hp = hash13(cell);
    let fp = F.pixelAngle * t / DS_PANEL / max(abs(dot(u, rd)), 0.25);
    let e = 0.5 * fp + 0.04;
    let hf = 0.5 * DS_FILL;
    let m = smoothstep(hf + e, hf - e, abs(f.x)) * smoothstep(hf + e, hf - e, abs(f.y));
    var cov = select(0.0, 1.0, hash13(cell + 3.1) < pres) * m;
    cov = mix(cov, pres * DS_FILL * DS_FILL, smoothstep(0.7, 1.8, fp));
    if (cov <= 0.0) {
        return vec4<f32>(0.0);
    }
    let elon = normalize(cross(g.n, u));
    let elat = cross(u, elon);
    let w1 = sin(T * (0.12 + 0.2 * hp) + hp * 40.0);
    let w2 = sin(T * (0.09 + 0.17 * fract(hp * 7.3)) + hp * 91.0);
    let L = -u;
    let V = -rd;
    var nrm = normalize(L + 0.2 * (w1 * elon + w2 * elat));
    var turn = 0.0;
    if ((S.g.w > 0.0) && (f32(k) > (S.g.x - 0.5)) && (f32(k) < (S.g.x + 2.5))) {
        let lon0 = lon + g.phase;
        let far = atan2(g.a2.z, g.a1.z);
        var dl = lon0 - far;
        dl -= 6.2832 * floor(dl / 6.2832 + 0.5);
        let lag = f32(k) - S.g.x;
        let tt = S.g.y - (dl / 3.2 + 0.5) * S.g.z - lag * 2.5 - hp * 0.8;
        turn = smoothstep(0.0, 1.6, tt) * (1.0 - smoothstep(5.5, 9.0, tt));
        turn *= 1.0 - smoothstep(1.2, 1.55, abs(dl));
        if (dot(L, V) > -0.92) {
            nrm = normalize(mix(nrm, normalize(L + V), turn));
        }
    }
    let E = S.b.w / sq(g.r);
    let nl = dot(nrm, L);
    let nv = dot(nrm, V);
    let face = mix(S.d.rgb, S.e.rgb, saturate(g.hue * 1.4 - 0.2 + 0.25 * sin(lon * 2.0 + g.hue * 9.0)));
    var col: vec3<f32>;
    if ((nv > 0.0) && (nl > 0.0)) {
        let gl = dot(reflect(-L, nrm), V);
        let alpha = asin(min(S.a.w / g.r, 1.0));
        let mirror = smoothstep(cos(alpha * 0.22), cos(alpha * 0.05), gl);
        let sheen = pow(abs(saturate(gl)), 24.0);
        col = face * E * nl * 0.22 * (0.4 + 0.6 * nv);
        col += mix(S.b.rgb, face, 0.35) * S.c.z * (mirror * S.b.w * 0.55 + sheen * E * 0.12);
        col += mix(S.b.rgb, face, 0.25) * turn * mirror * S.b.w * 0.6;
    } else {
        col = S.f.rgb * 0.05 * sq(S.e.w / g.r) * (0.6 + 0.8 * hp) + face * 0.002;
        if (nv > 0.0) {
            col += face * E * 0.05 * nv;
        }
    }
    return vec4<f32>(col, cov);
}

// dyson.metal:144
fn dysonScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rdw = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let right = F.camRight.xyz;
    let up = F.camUp.xyz;
    let fwd = cross(right, up);
    let rd = vec3<f32>(dot(rdw, right), dot(rdw, up), dot(rdw, fwd));
    let C = S.a.xyz;
    let R = S.a.w;
    let star = pow(max(S.b.rgb, vec3<f32>(0.0)), vec3<f32>(1.4));
    let I = S.b.w;
    let density = S.c.y;
    let N = min(i32(S.c.x), DS_MAX_RINGS);
    var col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, rdw, false, T);
    let ss = sphereSpan(-C, rd, R);
    let hitStar = (ss.x < ss.y) && (ss.x > 0.0);
    let tc = dot(C, rd);
    let b = length(rd * tc - C);
    if (hitStar) {
        let N3 = normalize(rd * ss.x - C);
        let mu = saturate(dot(N3, -rd));
        let gran = fbm(N3 * 11.0 + vec3<f32>(0.0, 0.0, T * 0.05) + S.d.w);
        let limb = 0.3 + 0.7 * pow(max(mu, 0.0), 0.55);
        let tint = mix(star * vec3<f32>(1.0, 0.55, 0.35), star, smoothstep(0.0, 0.7, mu));
        col = tint * I * 0.38 * limb * (0.8 + 0.4 * gran);
    }
    let NS = 4;
    var su: array<vec3<f32>, 4>;
    var sd: array<f32, 4>;
    var tr: array<f32, 4>;
    let jit = bayer4(p);
    let tStar = select(1e9, ss.x, hitStar);
    for (var i = 0; i < NS; i++) {
        let th = -1.35 + 2.7 * (f32(i) + jit) / f32(NS);
        let tq = tc + b * tan(th);
        let q = rd * tq - C;
        sd[i] = length(q);
        su[i] = q / max(sd[i], 1e-4);
        var _t10: f32;
        if ((tq > tStar) || (tq < 0.0) || (sd[i] < R) || (tc <= 0.0)) {
            _t10 = 0.0;
        } else {
            _t10 = cos(th);
        }
        tr[i] = _t10;
    }
    for (var k = N - 1; k >= 0; k--) {
        let g = dsRing(k, f32(N));
        for (var i = 0; i < NS; i++) {
            if ((tr[i] > 0.0) && (g.r < sd[i])) {
                tr[i] *= 1.0 - dsBlock(g, k, su[i], density);
            }
        }
        if (hitStar) {
            continue;
        }
        let s = sphereSpan(-C, rd, g.r);
        if (s.x >= s.y) {
            continue;
        }
        let pc = dsPanels(g, k, rd, s.y, T);
        col = mix(col, pc.rgb, pc.w);
    }
    let x = max(b - R, 0.0);
    if (tc > 0.0) {
        let ang = atan2(dot(rd * tc - C, vec3<f32>(0.0, 1.0, 0.0)), dot(rd * tc - C, vec3<f32>(1.0, 0.0, 0.0)));
        let rays = 0.75 + 0.4 * noise3(vec3<f32>(cos(ang) * 4.0, sin(ang) * 4.0, T * 0.06 + S.d.w));
        col += star * I * (0.22 * exp(-x / (0.08 * R)) + 0.07 * exp(-x / (0.45 * R))) * rays;
        var glow = 0.0;
        for (var i = 0; i < NS; i++) {
            glow += tr[i];
        }
        glow *= 2.7 / f32(NS);
        let bb = max(b, R);
        let fall = exp(-max(bb - R, 0.0) / (1.0 * S.f.w)) / (pow(max(bb / R, 0.0), 1.3) + 0.6);
        let flick = 0.9 + 0.1 * noise3(vec3<f32>(T * 0.6, b * 2.0, 3.0));
        let deep = star * star;
        let dustCol = mix(deep, deep * vec3<f32>(1.0, 0.5, 0.35), smoothstep(R, 1.5 * S.f.w, bb));
        col += dustCol * I * 0.13 * glow * fall * flick;
    }
    for (var k = 0; k < N; k++) {
        let g = dsRing(k, f32(N));
        let s = sphereSpan(-C, rd, g.r);
        if ((s.x >= s.y) || (s.x <= 0.0)) {
            continue;
        }
        let pc = dsPanels(g, k, rd, s.x, T);
        col = mix(col, pc.rgb, pc.w);
    }
    return col;
}

// dyson.metal:235
@fragment
fn dysonFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * dysonScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// roguePlanet.metal:27
fn rpMilkyWay(d: vec3<f32>, pa: f32, density: ptr<function, f32>) -> vec3<f32> {
    (*density) = 0.0;
    let mw = S.e.w;
    if (mw <= 0.0) {
        return vec3<f32>(0.0);
    }
    let nb = S.i.xyz;
    let gc = S.j.xyz;
    let lat = dot(d, nb);
    let lon = atan2(dot(d, cross(nb, gc)), dot(d, gc));
    let bulge = exp(-sq(lon / 0.26));
    let wob = 0.03 * (fbmLOD(d * 2.5 + 11.0, pa * 2.5) - 0.5) + 0.012 * sin(lon * 5.0 + 1.0);
    let l = lat + wob;
    let width = 0.06 * (1.0 + 0.6 * bulge);
    let glow = exp(-sq(l / width));
    let outer = exp(-sq(l / (width * 2.6)));
    if (outer < 0.003) {
        return vec3<f32>(0.0);
    }
    let clouds = smoothstep(0.3, 0.8, fbmLOD(d * 6.0 + 3.0, pa * 6.0));
    let knots = fbmLOD(d * 20.0 + 5.0, pa * 20.0);
    var lum = glow * (0.12 + 1.4 * clouds * clouds) * (0.5 + knots) + 0.025 * outer;
    lum += 1.2 * bulge * exp(-sq(l / (0.55 * width))) * (0.4 + 0.8 * clouds);
    let lane = smoothstep(0.35, 0.75, fbmLOD(d * 5.0 + 9.0, pa * 5.0)) * exp(-sq((l - 0.006 + 0.03 * (knots - 0.5)) / 0.02));
    let fil = smoothstep(0.5, 0.85, fbmLOD(d * 18.0 + 2.0, pa * 18.0)) * exp(-sq(l / (width * 1.3)));
    let dust = saturate(lane * 0.85 + fil * 0.45);
    (*density) = glow * (1.0 - dust) * (0.5 + 0.8 * clouds);
    let h = noise3(d * 3.5 + 1.0);
    let cool = mix(vec3<f32>(0.42, 0.58, 1.0), vec3<f32>(0.5, 0.85, 1.0), h);
    let warm = mix(vec3<f32>(1.0, 0.72, 0.38), vec3<f32>(1.0, 0.5, 0.42), h);
    let c = mix(cool, warm, saturate(bulge * 1.1 + 0.25 * glow * clouds));
    let hii = smoothstep(0.7, 0.88, fbmLOD(d * 26.0 + 17.0, pa * 26.0)) * glow * clouds;
    var col = c * lum * (1.0 - dust) * 0.035;
    col += vec3<f32>(1.0, 0.18, 0.45) * hii * (1.0 - dust) * 0.08;
    col += vec3<f32>(0.4, 0.18, 0.08) * dust * glow * 0.006;
    return col * mw;
}

// roguePlanet.metal:63
fn rpStars(d: vec3<f32>, pa: f32, density: f32) -> vec3<f32> {
    if (density <= 0.0) {
        return vec3<f32>(0.0);
    }
    let p = d / pa * 0.9;
    let c = floor(p);
    let h = hash13(c + 41.0);
    let thresh = 1.0 - 0.06 * density;
    if (h <= thresh) {
        return vec3<f32>(0.0);
    }
    let ctr = c + 0.5 + (vec3<f32>(hash13(c + 3.1), hash13(c + 7.7), hash13(c + 11.3)) - 0.5) * 0.5;
    if (distance(p, ctr) > 0.45) {
        return vec3<f32>(0.0);
    }
    let b = (h - thresh) / (1.0 - thresh);
    let t = hash13(c + 5.0);
    let tint = select(mix(vec3<f32>(1.0, 0.9, 0.78), vec3<f32>(0.62, 0.75, 1.0), t * 2.0 - 1.0), mix(vec3<f32>(1.0, 0.62, 0.38), vec3<f32>(1.0, 0.9, 0.78), t * 2.0), t < 0.5);
    return tint * (0.06 + 0.7 * b * b * b);
}

// roguePlanet.metal:81
fn rpOval(u: vec3<f32>, m: vec3<f32>, m1: vec3<f32>, m2: vec3<f32>, T: f32, psi: ptr<function, f32>, hemi: ptr<function, f32>) -> f32 {
    let cm = dot(u, m);
    (*hemi) = select(-1.0, 1.0, cm >= 0.0);
    let gam = acos(min(abs(cm), 1.0));
    (*psi) = atan2(dot(u, m2), dot(u, m1)) * (*hemi);
    let edge = RP_OVAL + 0.035 * sin((*psi) + 0.4 + (*hemi)) + 0.02 * (noise3(vec3<f32>((*psi) * 3.0, T * 0.01, (*hemi) * 5.0)) - 0.5);
    return edge - gam;
}

// roguePlanet.metal:92
fn rpAurora(x: vec3<f32>, m: vec3<f32>, m1: vec3<f32>, m2: vec3<f32>, T: f32) -> vec3<f32> {
    let r = length(x);
    let a = r - 1.0;
    if ((a < 0.0) || (a > RP_AT)) {
        return vec3<f32>(0.0);
    }
    let u = x / r;
    if (abs(dot(u, m)) < cos(RP_OVAL + 0.3)) {
        return vec3<f32>(0.0);
    }
    var psi: f32;
    var hemi: f32;
    let d = rpOval(u, m, m1, m2, T, &psi, &hemi);
    if ((d < -0.12) || (d > 0.3)) {
        return vec3<f32>(0.0);
    }
    let fold = 0.012 * sin(psi * 9.0 - T * 0.12 + hemi) + 0.006 * sin(psi * 23.0 + T * 0.2);
    let dk = d - fold;
    let sheet = exp(-sq(dk / 0.03)) + 0.4 * exp(-sq((dk - 0.06) / 0.045)) + 0.25 * exp(-abs(dk) / 0.08);
    let cap = 0.07 * smoothstep(0.0, 0.08, dk) * exp(-max(dk, 0.0) / 0.2);
    let rays = 0.35 + 0.9 * smoothstep(0.35, 0.85, noise3(vec3<f32>(psi * 40.0 + T * 0.08, T * 0.12, hemi)));
    let breathe = 0.6 + 0.4 * sin(T * 0.14 + hemi * 1.7);
    let travel = 0.55 + 0.75 * smoothstep(0.2, 0.9, 0.5 + 0.5 * sin(psi * 2.0 - T * 0.03 + hemi * 2.0 + 2.0 * noise3(vec3<f32>(psi, T * 0.006, hemi))));
    let bright = S.c.w * breathe * travel * (sheet * rays + cap);
    let low = smoothstep(0.0, 0.01, a) * exp(-max(a - 0.01, 0.0) / 0.01);
    let reach = 0.035 + 0.03 * noise3(vec3<f32>(psi * 14.0, T * 0.02, hemi + 3.0));
    let high = smoothstep(0.006, 0.025, a) * exp(-max(a - reach, 0.0) / 0.014) * 0.5;
    let hue = noise3(vec3<f32>(psi * 2.5, T * 0.01, hemi + 7.0));
    let lc = S.d.rgb * mix(vec3<f32>(0.7, 1.0, 1.2), vec3<f32>(1.15, 1.0, 0.7), hue);
    return bright * (lc * low + S.e.rgb * high);
}

// roguePlanet.metal:122
fn rogueScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rdw = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let right = F.camRight.xyz;
    let up = F.camUp.xyz;
    let fwd = cross(right, up);
    let rd = vec3<f32>(dot(rdw, right), dot(rdw, up), dot(rdw, fwd));
    let pa = F.pixelAngle;
    let C = S.a.xyz;
    let axis = S.b.xyz;
    let m = S.c.xyz;
    let gc = S.j.xyz;
    let seed = S.f.w;
    let Cn = normalize(C);
    let ex = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), Cn));
    let ey = cross(Cn, ex);
    let q2 = vec2<f32>(dot(rd, ex), dot(rd, ey)) / dot(rd, Cn) / S.j.w;
    let r2 = length(q2);
    let pxR = S.j.w / pa;
    var density: f32;
    let band = rpMilkyWay(rd, pa, &density);
    var sky = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, rdw, false, T) + band + rpStars(rd, pa, density) * S.e.w;
    let starCol = mix(vec3<f32>(0.7, 0.82, 1.0), vec3<f32>(1.0, 0.88, 0.7), S.h.w);
    let rho = length(S.h.xy);
    if (S.h.z > 0.0) {
        let dpx = length(q2 - S.h.xy) * pxR;
        sky += starCol * S.h.z * (2.5 * exp(-sq(dpx / 0.9)) + 0.25 * exp(-dpx / 2.5) + 0.03 * exp(-dpx / 12.0));
    }
    let bAir = (r2 - 1.0) * pxR;
    let trans = mix(vec3<f32>(0.08, 0.04, 0.03), vec3<f32>(1.0), smoothstep(-0.5, 6.0, bAir));
    var col = sky * trans;
    let s = sphereSpan(-C, rd, 1.0);
    let hit = (s.x < s.y) && (s.x > 0.0);
    let tP = select(1e9, s.x, hit);
    let mwLight = S.e.w;
    if (hit) {
        let P = rd * tP;
        let N = normalize(P - C);
        let mu = saturate(dot(N, -rd));
        let qb = rotateAbout(N, axis, -S.b.w);
        let fp = pa * tP / max(mu, 0.08);
        let plains = fbmLOD(qb * 2.2 + seed, fp * 2.2);
        let alb = 0.35 + 0.45 * smoothstep(0.3, 0.75, plains);
        let w = vec3<f32>(fbmLOD(qb * 3.0 + 1.0, fp * 3.0), fbmLOD(qb * 3.0 + 5.0, fp * 3.0), 0.0) - 0.5;
        let qs = vec3<f32>(qb.y + qb.z, qb.z - qb.x, qb.x + qb.y) * 0.7071;
        let n1 = mix(noise3(qb * 6.0 + w * 1.5 + seed), noise3(qs * 9.7 + w + seed + 4.0), 0.4);
        let n2 = mix(noise3(qb * 13.0 + w * 2.0 + seed + 9.0), noise3(qs * 21.0 + seed + 2.0), 0.4);
        let px = 1.0 / max(pxR * mu, 1.0);
        let w1 = max(0.02, 12.0 * px);
        let w2 = max(0.025, 26.0 * px);
        let c1 = exp(-sq(abs(2.0 * n1 - 1.0) / w1)) * (0.02 / w1);
        let c2 = exp(-sq(abs(2.0 * n2 - 1.0) / w2)) * 0.6 * (0.025 / w2);
        let cracks = saturate(c1 + c2) * smoothstep(0.35, 0.6, fbmLOD(qb * 4.0 + 3.0, fp * 4.0));
        var ice = mix(vec3<f32>(0.55, 0.6, 0.7), vec3<f32>(0.75, 0.85, 1.0), smoothstep(0.4, 0.7, plains)) * alb;
        ice += vec3<f32>(0.8, 0.95, 1.1) * cracks * 0.8;
        let lit = saturate(dot(N, gc));
        let sky0 = 0.0008 + 0.0035 * (1.0 - sq(dot(N, S.i.xyz))) * mwLight;
        var light = vec3<f32>(1.0, 0.82, 0.6) * pow(max(lit, 0.0), 1.5) * 0.18 * mwLight + vec3<f32>(0.6, 0.7, 1.0) * sky0;
        light *= 1.0 + cracks * 1.5 * (1.0 - mu);
        col = ice * light;
        col += vec3<f32>(0.55, 0.7, 1.0) * cracks * 0.0028 * (0.3 + 0.7 * mwLight) * (0.5 + 0.5 * mu);
        let m1 = normalize(cross(m, vec3<f32>(0.31, 0.12, 0.94)));
        let m2 = cross(m, m1);
        var psi: f32;
        var hemi: f32;
        let dov = rpOval(N, m, m1, m2, T, &psi, &hemi);
        col += S.d.rgb * ice * exp(-sq(dov / 0.06)) * 0.02 * S.c.w * (0.6 + 0.4 * sin(T * 0.14 + hemi * 1.7));
        if (S.d.w > 0.0) {
            let rq = qb * 2.4 + w * 0.8 + seed + 20.0;
            let nr = noise3(rq);
            let t1 = normalize(cross(qb, vec3<f32>(0.0, 1.0, 0.0)) + 1e-4);
            let t2 = cross(qb, t1);
            let eps = 0.01;
            let slope = length(vec2<f32>(noise3(rq + t1 * eps * 2.4) - nr, noise3(rq + t2 * eps * 2.4) - nr)) / eps;
            let dr = abs(nr - 0.5) / max(slope, 0.05);
            let wr = max(0.006, px);
            let core = exp(-sq(dr / wr));
            let halo = exp(-dr / 0.03);
            let segs = smoothstep(0.55, 0.78, fbmLOD(qb * 1.6 + seed + 30.0, fp * 1.6));
            let pulse = 0.8 + 0.2 * sin(T * 0.11 + nr * 20.0);
            let heat = segs * pulse * (core * 0.25 + halo * 0.025);
            let rc = mix(S.f.rgb, S.f.rgb * vec3<f32>(1.0, 1.6, 2.2) + vec3<f32>(0.0, 0.15, 0.05), core * segs * 0.7);
            col += rc * heat * S.d.w * smoothstep(0.05, 0.6, mu);
        }
        let rim = exp(-mu / 0.05) * 0.85 + exp(-mu / 0.2) * 0.15;
        let airCol = mix(vec3<f32>(0.3, 0.45, 1.0), vec3<f32>(0.55, 0.35, 1.0), noise3(vec3<f32>(atan2(q2.y, q2.x) * 2.0, 3.0, seed)));
        let behind = 0.1 + 3.0 * dot(band, vec3<f32>(0.33)) / max(S.e.w, 0.05) + 0.6 * exp(-acos(clamp(dot(rd, gc), -1.0, 1.0)) / 0.25);
        col += airCol * rim * behind * 0.035 * (0.3 + 0.7 * mwLight);
    } else {
        let b = max(r2 - 1.0, 0.0);
        let halo = exp(-b / 0.006) * 0.6 + exp(-b / 0.03) * 0.4;
        let airCol = mix(vec3<f32>(0.3, 0.45, 1.0), vec3<f32>(0.55, 0.35, 1.0), noise3(vec3<f32>(atan2(q2.y, q2.x) * 2.0, 3.0, seed)));
        let behind = 0.1 + 3.0 * dot(band, vec3<f32>(0.33)) / max(S.e.w, 0.05) + 0.6 * exp(-acos(clamp(dot(rd, gc), -1.0, 1.0)) / 0.25);
        col += airCol * halo * behind * 0.035 * (0.3 + 0.7 * mwLight);
    }
    if (S.c.w > 0.0) {
        let sh = sphereSpan(-C, rd, 1.0 + RP_AT);
        if ((sh.x < sh.y) && (sh.y > 0.0)) {
            let t0 = max(sh.x, 0.0);
            let t1 = select(sh.y, tP, hit);
            let m1 = normalize(cross(m, vec3<f32>(0.31, 0.12, 0.94)));
            let m2 = cross(m, m1);
            let dt = (t1 - t0) / f32(RP_STEPS);
            let j = hash13(vec3<f32>(vec2<f32>(p), 3.0));
            var acc = vec3<f32>(0.0);
            for (var i = 0; i < RP_STEPS; i++) {
                let x = rd * (t0 + (f32(i) + j) * dt) - C;
                acc += rpAurora(x, m, m1, m2, T);
            }
            col += acc * dt * 9.0;
        }
    }
    if (S.g.w > 0.0) {
        let ms = sphereSpan(-S.g.xyz, rd, S.g.w);
        if ((ms.x < ms.y) && (ms.x > 0.0) && (ms.x < tP)) {
            let N = normalize(rd * ms.x - S.g.xyz);
            let alb = 0.5 + 0.5 * fbm(N * 4.0 + 3.0);
            let mc = mix(vec3<f32>(0.7, 0.62, 0.55), vec3<f32>(0.85, 0.8, 0.75), fbm(N * 9.0 + 1.0)) * alb;
            let lit = saturate(dot(N, gc));
            let fill = 0.0008 + 0.004 * (1.0 - sq(dot(N, S.i.xyz))) * mwLight;
            col = mc * (vec3<f32>(1.0, 0.82, 0.6) * pow(max(lit, 0.0), 1.5) * 0.2 * mwLight + vec3<f32>(0.6, 0.7, 1.0) * fill);
        }
    }
    if ((S.h.z > 0.0) && (rho < 1.25)) {
        let ringR = 1.0 + 1.2 / pxR;
        let dr = (r2 - ringR) * pxR;
        let radial = exp(-sq(dr / 1.1)) + 0.25 * exp(-abs(dr) / 4.0) + 0.05 * exp(-abs(dr) / 16.0);
        let phi = atan2(q2.y, q2.x);
        let phiS = atan2(S.h.y, S.h.x);
        let dphi = abs((phi - phiS + 9.42478) % 6.28318 - 3.14159);
        let depth = saturate(1.0 - rho);
        let sigma = 0.07 + 2.6 * sq(depth);
        let arc = exp(-sq(dphi / sigma)) + 0.8 * depth * exp(-sq((3.14159 - dphi) / sigma));
        var amp = 1.6 * exp(-sq((rho - 1.0) / 0.08)) + 0.4 + 0.5 * depth + 1.2 * exp(-sq(rho / 0.1));
        amp *= smoothstep(1.25, 1.0, rho);
        var gcol = mix(starCol, vec3<f32>(1.0, 0.42, 0.22), smoothstep(0.98, 0.6, rho));
        gcol = mix(gcol, vec3<f32>(1.0, 0.3, 0.6), smoothstep(0.5, 1.5, dphi) * depth * 0.6);
        col += gcol * S.h.z * amp * arc * radial * 1.2;
    }
    return col;
}

// roguePlanet.metal:288
@fragment
fn rogueFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * rogueScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// eclipse.metal:33
fn ecLimb(a: f32) -> f32 {
    let hills = 0.35 * sin(7.0 * a + 1.3) + 0.2 * sin(13.0 * a + 0.4) + 0.1 * sin(29.0 * a + 2.1);
    let notches = pow(abs(max(sin(11.0 * a + 0.7), 0.0)), 12.0) + 0.8 * pow(abs(max(sin(17.0 * a + 2.9), 0.0)), 12.0) + 0.7 * pow(abs(max(sin(23.0 * a + 4.4), 0.0)), 16.0);
    return hills - 1.3 * notches;
}

// eclipse.metal:41
fn ecUncovered(d: f32, R: f32) -> f32 {
    if (d >= (1.0 + R)) {
        return 1.0;
    }
    if (d <= (R - 1.0)) {
        return 0.0;
    }
    let a1 = acos(clamp((d * d + 1.0 - R * R) / (2.0 * d), -1.0, 1.0));
    let a2 = acos(clamp((d * d + R * R - 1.0) / (2.0 * d * R), -1.0, 1.0));
    let k = max((-d + 1.0 + R) * (d + 1.0 - R) * (d - 1.0 + R) * (d + 1.0 + R), 0.0);
    return 1.0 - (a1 + R * R * a2 - 0.5 * sqrt(k)) / 3.14159265358979;
}

// eclipse.metal:54
fn ecCorona(d: vec2<f32>, r: f32, T: f32, size: f32, tint: vec3<f32>) -> vec3<f32> {
    let a = atan2(d.y, d.x);
    let rs = 1.0 + (r - 1.0) / size;
    let u = log(rs);
    let cs = vec2<f32>(cos(a), sin(a));
    let base = 0.42 * pow(abs(rs), -14.0) + 0.16 * pow(max(rs, 0.0), -3.0);
    var str = 0.0;
    for (var k = 0; k < 12; k++) {
        let fk = f32(k);
        let hk = hash33(vec3<f32>(fk * 3.1, 7.7, 1.9));
        let h4 = fract(hk.x * 7.3 + hk.y * 3.1);
        let side = select(3.14159265358979, 0.0, hk.x < 0.5);
        let sway = 0.12 * sin(T * (0.006 + 0.004 * hk.z) + fk * 1.7) + 0.05 * sin(T * 0.017 + fk * 4.1);
        let a0 = EC_AXIS + 1.5708 + side + (hk.y - 0.5) * select(2.6, 1.2, k < 6) + sway;
        let bend = ((hk.z - 0.5) * 0.9 + 0.25 * sin(T * 0.009 + fk * 2.3)) * (1.0 - 1.0 / rs);
        let breathe = 0.85 + 0.25 * sin(T * (0.011 + 0.006 * h4) + fk * 5.3);
        let w = (0.16 + 0.24 * hk.z) * (0.45 + 1.0 * exp(-(rs - 1.0) * 1.6)) * breathe;
        let da = wrapPi(a - a0 - bend);
        let reach = 1.0 + 1.3 * h4;
        let amp = (0.25 + 0.5 * h4) * (0.75 + 0.35 * sin(T * (0.008 + 0.005 * hk.y) + fk * 3.7));
        str += exp(-sq(da / w)) * amp * pow(max(rs, 0.0), -reach);
    }
    let stream = str;
    let pa = abs(cos(wrapPi(a - EC_AXIS)));
    let plumes = smoothstep(0.75, 0.97, pa) * pow(max(rs, 0.0), -4.5) * (0.4 + 0.9 * smoothstep(0.45, 0.8, noise3(vec3<f32>(cs * 30.0, 3.0 + T * 0.01))));
    let rays = 0.7 + 0.6 * noise3(vec3<f32>(cs * 16.0, u * 0.8 + 4.0 + T * 0.004));
    let flow = 0.7 + 0.6 * noise3(vec3<f32>(cs * 7.0, u * 5.0 - T * 0.05));
    let flow2 = 0.8 + 0.4 * noise3(vec3<f32>(cs * 12.0, u * 7.0 - T * 0.09 + 9.0));
    var I = base * (0.85 + 0.3 * rays) + stream * mix(1.0, rays * flow * flow2, 0.7) * 0.6 + plumes * rays * 0.4 + 0.06 * pow(max(rs, 0.0), -1.8);
    I *= exp(-sq((rs - 1.0) / 8.0));
    let drift = noise3(vec3<f32>(cs * 2.0, 11.0 + T * 0.003));
    let pearl = vec3<f32>(1.0, 0.96, 0.9);
    var c = mix(pearl, tint, smoothstep(1.1, 2.6, rs) * (0.65 + 0.5 * drift));
    c = mix(c, c * vec3<f32>(1.05, 0.92, 1.1), smoothstep(0.4, 0.8, drift) * smoothstep(1.4, 3.0, rs));
    return c * I;
}

// eclipse.metal:104
fn ecCraters(uv: vec2<f32>, cell: f32, seed: f32, fp: f32, fps: f32, depth: f32, L1: vec4<f32>, L2: vec4<f32>, h: ptr<function, f32>, g: ptr<function, vec2<f32>>, sh1: ptr<function, f32>, sh2: ptr<function, f32>, alb: ptr<function, f32>, occ: ptr<function, f32>, ej: ptr<function, f32>) {
    if (((cell * 0.12) < fps) || ((cell * 2.1) < fp)) {
        return;
    }
    let cid = floor(uv / cell);
    let occIn = (*occ);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let c = cid + vec2<f32>(f32(i), f32(j));
            let hh = hash33(vec3<f32>(c, seed));
            if (hh.z > 0.75) {
                continue;
            }
            let size = sq(hh.z / 0.75);
            let rr = 0.12 + 0.3 * size;
            let rad = cell * rr;
            let D = (0.28 - 0.19 * size) * depth;
            let RIM = (0.06 - 0.02 * size) * depth;
            let ctr = (c + 0.5 + (0.5 - rr * 1.12) * (2.0 * hh.xy - 1.0)) * cell;
            let l = (uv - ctr) / rad;
            let r0 = length(l);
            if (r0 > 2.3) {
                continue;
            }
            let wob = noise3(vec3<f32>(l / max(r0, 1e-4) * 1.8, seed * 3.0 + c.x * 0.37 + c.y));
            let rho = r0 * (1.0 + 0.14 * (wob - 0.5));
            if (rho > 2.1) {
                continue;
            }
            let k = smoothstep(0.8, 2.5, rad / fps) * smoothstep(0.2, 0.5, rad / fp) * (1.0 - 0.9 * occIn);
            let pw = 2.0 + 2.0 * size;
            let rp = pow(max(max(rho, 1e-4), 0.0), pw - 1.0);
            let fin = D * (rp * rho - 1.0) + RIM;
            let din = pw * D * rp;
            let eo = exp(-(rho - 1.0) * 2.8);
            let fout = RIM * eo * smoothstep(2.1, 1.5, rho);
            let dout = -2.8 * RIM * eo * smoothstep(2.1, 1.5, rho);
            let m = smoothstep(0.92, 1.08, rho);
            let f = mix(fin, fout, m);
            let df = mix(din, dout, m);
            (*h) += k * f * rad;
            (*g) += k * df * l / max(r0, 1e-4);
            let band = smoothstep(0.45, 0.85, rho) * smoothstep(1.6, 1.05, rho);
            (*occ) = max((*occ), k * band);
            (*ej) = max((*ej), k * smoothstep(0.9, 1.15, rho) * smoothstep(2.0, 1.2, rho) * depth);
            (*alb) += k * depth * (0.12 * smoothstep(0.55, 0.9, rho) * smoothstep(1.15, 0.95, rho) - 0.07 * smoothstep(0.7, 0.3, rho));
            if (rho < 1.05) {
                let b1 = dot(l, L1.xy);
                let b2 = dot(l, L2.xy);
                let t1 = -b1 + sqrt(max(b1 * b1 - rho * rho + 1.0, 0.0));
                let t2 = -b2 + sqrt(max(b2 * b2 - rho * rho + 1.0, 0.0));
                let drop = RIM + 0.02 * depth - f;
                let p1 = 0.04 + L1.w * t1;
                let p2 = 0.04 + L2.w * t2;
                (*sh1) *= mix(1.0, smoothstep(-p1, p1, t1 * L1.z - drop), k);
                (*sh2) *= mix(1.0, smoothstep(-p2, p2, t2 * L2.z - drop), k);
            }
            if (hh.x > 0.86) {
                let ang = atan2(l.y, l.x);
                let streak = 0.5 + 0.8 * smoothstep(0.45, 0.8, noise3(vec3<f32>(cos(ang) * 6.0, sin(ang) * 6.0, seed + c.x)));
                (*alb) += 0.45 * k * depth * exp(-max(rho - 1.0, 0.0) * 1.1) * smoothstep(0.6, 1.0, rho) * streak;
            }
        }
    }
}

// eclipse.metal:168
fn ecBoulders(uv: vec2<f32>, cell: f32, seed: f32, fp: f32, fps: f32, chance: f32, ej: f32, L: vec4<f32>, g: ptr<function, vec2<f32>>, sh: ptr<function, f32>, alb: ptr<function, f32>) {
    if (((cell * 0.15) < fps) || ((cell * 1.1) < fp)) {
        return;
    }
    let cid = floor(uv / cell);
    let perpL = vec2<f32>(-L.y, L.x);
    let len = 0.7 / max(L.z, 0.15);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let c = cid + vec2<f32>(f32(i), f32(j));
            let hh = hash33(vec3<f32>(c, seed));
            if (hh.z > (chance * (0.35 + 1.6 * ej))) {
                continue;
            }
            let rad = cell * (0.06 + 0.16 * fract(hh.z * 13.7));
            let ctr = (c + 0.2 + 0.6 * hh.xy) * cell;
            let l = (uv - ctr) / rad;
            let k = smoothstep(0.7, 2.0, rad / fps) * smoothstep(0.2, 0.5, rad / fp);
            let ax = vec2<f32>(cos(hh.x * 6.28), sin(hh.x * 6.28));
            let le = l + ax * dot(l, ax) * 0.35;
            let r2 = dot(le, le);
            if (r2 < 1.0) {
                let hz = sqrt(1.0 - r2);
                (*g) -= k * le / max(hz, 0.25) * 0.7;
                (*alb) += k * 0.06 * (hh.y - 0.5);
            }
            let along = dot(l, -L.xy);
            let across = abs(dot(l, perpL));
            if ((along > 0.0) && (r2 > 0.8)) {
                let s = smoothstep(1.0, 0.6, across) * smoothstep(len + 0.4, len - 0.3, along);
                (*sh) *= 1.0 - 0.85 * k * s;
            }
        }
    }
}

// eclipse.metal:202
fn ecCellEdge(x: vec2<f32>, seed: f32) -> f32 {
    let i = floor(x);
    let f = fract(x);
    var f1 = 8.0;
    var f2 = 8.0;
    for (var yy = -1; yy <= 1; yy++) {
        for (var xx = -1; xx <= 1; xx++) {
            let g = vec2<f32>(f32(xx), f32(yy));
            let o = g + hash33(vec3<f32>(i + g, seed)).xy - f;
            let dd = dot(o, o);
            if (dd < f1) {
                f2 = f1;
                f1 = dd;
            } else if (dd < f2) {
                f2 = dd;
            }
        }
    }
    return 0.5 * (sqrt(f2) - sqrt(f1));
}

// eclipse.metal:216
fn ecSkyline(az: f32, relief: f32) -> f32 {
    let c = vec2<f32>(cos(az), sin(az));
    let mesa = smoothstep(0.35, 0.75, fbm(vec3<f32>(c * 2.6, 1.7)));
    return (0.003 + 0.016 * mesa + 0.006 * fbm(vec3<f32>(c * 11.0, 5.0))) * relief + 0.002 * noise3(vec3<f32>(c * 40.0, 2.0));
}

// eclipse.metal:223
fn ecRing(rr: f32, fpR: f32) -> f32 {
    if ((rr < 1.28) || (rr > 2.4)) {
        return 0.0;
    }
    let fine = 1.0 - smoothstep(0.004, 0.012, fpR);
    var a = 0.55 + 0.25 * sin(rr * 41.0) + 0.15 * sin(rr * 113.0 + 1.0) * fine;
    a *= smoothstep(1.28, 1.42, rr) * smoothstep(2.4, 2.22, rr);
    a *= mix(0.35, 1.0, smoothstep(1.42, 1.68, rr));
    a *= 1.0 - 0.85 * exp(-sq((rr - 1.97) / 0.03));
    a *= mix(1.0, 0.6, smoothstep(2.0, 2.06, rr));
    return saturate(a) * 0.9;
}

// eclipse.metal:235
fn ecAirmass(y: f32) -> f32 {
    let yy = max(y, 0.0);
    return 1.0 / (yy + 0.065 * exp(-yy * 10.0) + 0.012);
}

// eclipse.metal:240
fn eclipseScene(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let W = F.camRight.w;
    let H = F.camUp.w;
    let q = vec2<f32>((f32(p.x) + 0.5 - W * 0.5) / (H * 0.5), -(f32(p.y) + 0.5 - H * 0.5) / (H * 0.5)) * F.screenScale;
    let th = S.i.x;
    let pitch = S.i.y;
    let rc = normalize(vec3<f32>(q * th, 1.0));
    let cp = cos(pitch);
    let sp = sin(pitch);
    let rd = vec3<f32>(rc.x, rc.y * cp + rc.z * sp, -rc.y * sp + rc.z * cp);
    let pixA = 2.0 * th * F.screenScale / H;
    let sunD = S.a.xyz;
    let ts = S.a.w;
    let sx = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), sunD));
    let sy = cross(sunD, sx);
    let o = S.b.xy;
    let Ro = S.b.z;
    let eCam = S.b.w;
    let gain = S.j.z;
    let logE = S.j.w;
    let adapt = gain / 2.5;
    let coronaVis = smoothstep(-2.4, -4.3, logE);
    var starVis = smoothstep(-2.6, -4.5, logE);
    let glareAmp = smoothstep(-5.6, -4.0, logE) * (0.6 + 2.4 * smoothstep(-3.5, 0.0, logE));
    let sunCol = vec3<f32>(1.0, 0.94, 0.85);
    let body = i32(S.l.z + 0.5);
    let world = i32(S.l.w + 0.5);
    let dens = S.k.w;
    let air = dens > 0.0;
    let airC = S.k.rgb;
    let haze = S.l.x;
    let clouds = S.l.y;
    let beta = airC * (1.0 - 0.5 * saturate(haze)) + 0.6 * haze * mix(vec3<f32>(1.0), max(1.15 - airC, vec3<f32>(0.0)), 0.7);
    var Tview = vec3<f32>(1.0);
    var skyIn = vec3<f32>(0.0);
    var sunT = vec3<f32>(1.0);
    var sunset = vec3<f32>(1.0);
    var shadeDeep = 0.0;
    let sunLight = gain * eCam;
    if (air) {
        let mV = ecAirmass(rd.y);
        let mS = ecAirmass(sunD.y);
        Tview = exp(-dens * 0.3 * mV * beta);
        sunT = exp(-dens * 0.13 * mS * beta);
        let cosS = dot(rd, sunD);
        let hazeCol = mix(airC, vec3<f32>(1.0, 0.95, 0.88), 0.35);
        let aureole = mix(vec3<f32>(1.0), normalize(max(1.15 - airC, vec3<f32>(0.05))) * 1.5, 0.55);
        let near = exp((cosS - 1.0) / 0.04);
        let phaseR = 0.75 * (1.0 + cosS * cosS);
        let phaseM = 0.3 + 3.0 * near + 0.6 * exp((cosS - 1.0) / 0.3);
        let scat = (airC * phaseR + haze * mix(hazeCol, aureole, near) * phaseM) / (beta + 1e-3);
        skyIn = sunLight * sunT * scat * (1.0 - Tview) * 0.5;
        shadeDeep = 1.0 - smoothstep(-2.6, -0.9, logE);
        let blueness = saturate(airC.b - airC.r);
        sunset = mix(pow(max(airC, vec3<f32>(0.0)), vec3<f32>(1.6)), vec3<f32>(1.0, 0.42, 0.12), blueness);
        sunset /= max(max(sunset.r, sunset.g), max(sunset.b, 1e-3));
        let yy = max(rd.y, 0.0);
        let band = 0.75 * exp(-yy / 0.035) + 0.25 * exp(-yy / 0.12);
        let low = mix(sunset, sunset * vec3<f32>(1.0, 0.6, 0.5), exp(-yy / 0.015) * 0.6);
        let above = airC * vec3<f32>(0.6, 0.45, 1.2);
        skyIn += gain * 0.0045 * min(dens, 2.0) * shadeDeep * (low * band * 1.2 + above * 0.22 * (1.0 - band));
        let lum = dot(skyIn, vec3<f32>(0.2126, 0.7152, 0.0722));
        starVis *= exp(-dens * 0.2 * mV) / (1.0 + lum * 60.0);
    }
    let ground = S.e.w > 0.5;
    let Cm = vec3<f32>(0.0, -(1.0 + EC_HEIGHT), 0.0);
    var _t7: vec2<f32>;
    if (ground) {
        _t7 = sphereSpan(-Cm, rd, 1.0);
    } else {
        _t7 = vec2<f32>(0.0);
    }
    let gs = _t7;
    let hitG = ground && (gs.x < gs.y) && (gs.x > 0.0);
    let sd = dot(rd, sunD);
    var d = vec2<f32>(dot(rd, sx), dot(rd, sy)) / max(sd, 1e-3) / ts;
    if (sd <= 0.0) {
        d = vec2<f32>(1e4);
    }
    let r = length(d);
    let px = pixA / ts;
    var col = vec3<f32>(0.0);
    if (!hitG) {
        col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy), false, T) * starVis;
    }
    let tp = S.f.w;
    var pHit = 0.0;
    let planetCol = S.g.rgb;
    if ((tp > 0.0) && !hitG) {
        let Pc = S.f.xyz;
        let Rp = tp / sqrt(1.0 + tp * tp);
        let ps = sphereSpan(-Pc, rd, Rp);
        let bp = length(cross(rd, Pc));
        let hitP = (ps.x < ps.y) && (ps.x > 0.0);
        let rn = normalize(vec3<f32>(0.6, 1.0, -0.1));
        if (hitP) {
            let Pp = rd * ps.x;
            let N = normalize(Pp - Pc);
            let ax = select(normalize(vec3<f32>(-0.25, 1.0, -0.1)), rn, body == 2);
            let lat = dot(N, ax);
            let fpP = pixA / Rp;
            let warp = fbm(N * 3.0 + 2.0) - 0.5;
            let mu = saturate(dot(N, -rd));
            let nl = dot(N, sunD);
            var alb: vec3<f32>;
            var rim = 0.6;
            if (body == 4) {
                let big = fbm(N * 2.2 + 4.0);
                let cr = ecCellEdge(vec2<f32>(atan2(N.x, N.z), lat) * 7.0, 3.0);
                let rimL = exp(-sq(cr / max(0.06, fpP * 10.0)));
                alb = planetCol * (0.55 + 0.6 * smoothstep(0.35, 0.65, big) + 0.25 * (fbmLOD(N * 16.0, fpP * 16.0) - 0.5) + 0.2 * rimL);
                rim = 0.0;
            } else {
                let lt = lat + warp * select(0.06, 0.1, body == 1);
                let bands = 0.5 + 0.5 * sin(lt * 26.0 + 2.0 * sin(lt * 7.0 + 1.0));
                let fine = fbmLOD(vec3<f32>(N.xz * 18.0, lt * 60.0), fpP * 18.0);
                if (body == 1) {
                    let tz = smoothstep(0.3, 0.7, bands + (fine - 0.5) * 0.7);
                    alb = mix(planetCol * vec3<f32>(0.72, 0.48, 0.32), planetCol, tz);
                    alb *= 1.0 - 0.35 * smoothstep(0.6, 0.95, abs(lat));
                } else if (body == 2) {
                    alb = planetCol * (0.85 + 0.2 * bands + 0.12 * (fine - 0.5));
                } else if (body == 3) {
                    alb = planetCol * (0.93 + 0.06 * bands + 0.04 * (fine - 0.5));
                    rim = 1.0;
                } else {
                    alb = planetCol * (0.62 + 0.5 * bands + 0.25 * (fine - 0.5));
                    alb = mix(alb, alb * vec3<f32>(1.15, 0.95, 0.8), smoothstep(0.6, 0.85, bands) * 0.25);
                }
            }
            var _t8: f32;
            if (body == 4) {
                _t8 = smoothstep(-0.02, 0.1, nl) * saturate(nl + 0.05);
            } else {
                _t8 = smoothstep(-0.06, 0.25, nl) * (0.35 + 0.65 * saturate(nl));
            }
            var day = _t8;
            if (body == 2) {
                let den = dot(sunD, rn);
                if (abs(den) > 1e-3) {
                    let tS = dot(Pc - Pp, rn) / den;
                    if (tS > 0.0) {
                        day *= 1.0 - 0.85 * ecRing(length(Pp + sunD * tS - Pc) / Rp, fpP);
                    }
                }
            }
            var pc = alb * day * 1.1 * (0.5 + 0.5 * pow(max(mu, 0.0), 0.4)) * pow(max(adapt, 0.0), 0.2);
            pc += mix(planetCol, vec3<f32>(0.7, 0.85, 1.0), 0.5) * pow(max(1.0 - mu, 0.0), 3.0) * smoothstep(-0.2, 0.4, nl) * rim;
            pc += alb * 0.0003 * adapt * (1.0 - day);
            pHit = smoothstep(Rp + pixA * 1.0, Rp - pixA * 1.0, bp);
            col = mix(col, pc, pHit);
        } else if (body != 4) {
            let off = (bp - Rp) / Rp;
            let Nl = normalize(rd * dot(rd, Pc) - Pc);
            col += mix(planetCol, vec3<f32>(0.6, 0.8, 1.0), 0.5) * exp(-max(off, 0.0) / 0.012) * smoothstep(-0.2, 0.5, dot(Nl, sunD)) * 0.25;
        }
        if (body == 2) {
            let den = dot(rd, rn);
            let tR = select(-1.0, dot(Pc, rn) / den, abs(den) > 1e-4);
            if ((tR > 0.0) && (!hitP || (tR < ps.x))) {
                let R3 = rd * tR;
                let fpR = pixA * tR / Rp / max(abs(den), 0.05);
                let ra = ecRing(length(R3 - Pc) / Rp, fpR);
                if (ra > 0.0) {
                    let litFace = (dot(rn, sunD) * dot(rn, -rd)) > 0.0;
                    let sh = sphereSpan(R3 - Pc, sunD, Rp);
                    let inShadow = select(1.0, 0.03, (sh.x < sh.y) && (sh.y > 0.0));
                    let lightR = select(0.6 * (1.0 - ra), 0.35 + 0.65 * abs(dot(rn, sunD)), litFace);
                    let grain = 0.85 + 0.3 * noise3(vec3<f32>(length(R3 - Pc) / Rp * 60.0, 1.0, 2.0));
                    let rcol = planetCol * vec3<f32>(1.0, 0.95, 0.86) * grain * lightR * inShadow * 1.1 * pow(max(adapt, 0.0), 0.2);
                    col = mix(col, rcol, ra);
                    pHit = max(pHit, ra);
                }
            }
        }
    }
    var sky = vec3<f32>(0.0);
    if (!hitG && (r < (1.0 + 20.0 * S.c.w))) {
        let cor = ecCorona(d, max(r, 1.0), T, S.c.w, S.c.rgb) * S.g.w;
        sky += cor * mix(0.05, 1.0, coronaVis) * smoothstep(1.0 - px, 1.0 + px, r);
        let h = r - 1.0;
        let ang = atan2(d.y, d.x);
        let promCol = S.d.rgb;
        let promVis = smoothstep(-1.8, -3.4, logE);
        let amt = S.d.w;
        if ((h > -px) && (h < 0.08)) {
            let cs = vec2<f32>(cos(ang), sin(ang));
            let jets = smoothstep(0.35, 0.8, noise3(vec3<f32>(cs * 140.0, h / 0.01 - T * 0.05)));
            let top = 0.012 + 0.012 * noise3(vec3<f32>(cs * 60.0, T * 0.02));
            let chrom = exp(-max(h, 0.0) / 0.006) * 0.8 + smoothstep(top, top * 0.3, h) * jets * 0.6;
            sky += promCol * chrom * smoothstep(-px, px, h) * 2.5 * promVis;
        }
        if ((amt > 0.0) && (h < 0.45) && (h > -px)) {
            var prom = 0.0;
            for (var i = 0; i < 7; i++) {
                let fi = f32(i);
                let life = 220.0 + 200.0 * hash13(vec3<f32>(fi, 11.0, 2.0));
                let cyc = T / life + hash13(vec3<f32>(fi, 12.0, 2.0));
                let gen = floor(cyc);
                let age = fract(cyc);
                if (hash13(vec3<f32>(fi, gen, 19.0)) > (amt * 0.6)) {
                    continue;
                }
                let a0 = 6.2831853 * hash13(vec3<f32>(fi, gen, 13.0));
                let Lp = 0.09 + 0.13 * hash13(vec3<f32>(fi, gen, 14.0));
                let Hp = (0.1 + 0.16 * hash13(vec3<f32>(fi, gen, 15.0))) * (0.55 + 0.6 * smoothstep(0.0, 0.6, age));
                let lean = (hash13(vec3<f32>(fi, gen, 17.0)) - 0.5) * 0.8 + 0.35 * sin(T * 0.015 + fi * 2.1);
                let s = wrapPi(ang - a0) - lean * h;
                if ((abs(s) > (Lp * 1.4)) || (h > (Hp * 1.7))) {
                    continue;
                }
                var vis = smoothstep(0.0, 0.15, age) * (1.0 - smoothstep(0.8, 1.0, age));
                vis *= 1.0 - smoothstep(0.7, 1.0, age) * smoothstep(0.0, Hp, h) * 0.7;
                prom += prominence(vec2<f32>(s, h), Lp, Hp, hash13(vec3<f32>(fi, gen, 16.0)), fi * 5.3 + gen * 1.7, T, px) * vis;
            }
            sky += promCol * prom * (4.0 + amt) * promVis;
        }
        if ((amt > 0.0) && (h < 0.6) && (h > -px)) {
            for (var k = 0; k < 2; k++) {
                let per = 75.0 + 30.0 * f32(k);
                let ph = T / per + 0.43 * f32(k);
                let n = floor(ph);
                let f = fract(ph) * per / 42.0;
                if ((f >= 1.0) || (hash13(vec3<f32>(n, f32(k), 41.0)) > (0.2 + 0.4 * min(amt, 1.5)))) {
                    continue;
                }
                let sa = 6.2831853 * hash13(vec3<f32>(n, f32(k), 42.0));
                let seed = hash13(vec3<f32>(n, f32(k), 43.0)) * 50.0;
                let L = vec2<f32>(wrapPi(ang - sa), h);
                let top = (0.16 + 0.24 * hash13(vec3<f32>(seed, 2.0, 1.0))) * pow(max(sin(3.14159265 * f), 0.0), 0.8);
                let lean = (hash13(vec3<f32>(seed, 3.0, 1.0)) - 0.5) * 0.6;
                let x = L.x - lean * L.y;
                let wid = 0.012 + 0.12 * L.y;
                if ((abs(x) < (wid * 3.0 + 3.0 * px)) && (L.y < (top * 1.3 + 0.05))) {
                    let xa = x / wid;
                    let topk = top * (0.6 + 0.5 * noise3(vec3<f32>(xa * 1.5, seed, f * 3.0)));
                    let env = exp(-xa * xa * 0.7) * smoothstep(topk + 0.03, topk - 0.03, L.y);
                    let flowV = select(0.2, -0.3, f < 0.5);
                    var thr = threads(x, L.y / 0.03 + T * flowV, 0.006, px, seed);
                    thr *= 0.4 + 0.9 * smoothstep(0.3, 0.7, noise3(vec3<f32>(xa * 0.8, L.y / 0.05 + T * flowV * 0.5, seed + 4.0)));
                    var bright = smoothstep(0.0, 0.05, f) * (1.0 - smoothstep(0.85, 1.0, f));
                    sky += promCol * env * thr * 2.2 * bright * promVis;
                }
                let flash = exp(-dot(L, L) / 0.006) * (1.0 - smoothstep(0.0, 0.12, f)) * smoothstep(0.0, 0.01, f);
                sky += mix(promCol, vec3<f32>(1.0, 0.95, 0.9), 0.6) * flash * 2.5 * promVis;
            }
        }
        if (S.h.z > 0.0) {
            let ea = S.h.x;
            let fp = S.h.y;
            let seed = S.h.w;
            let bare = S.m.x > 0.5;
            let sc = select(1.0, S.m.y, S.m.y > 0.0);
            let L = vec2<f32>(wrapPi(ang - ea), h);
            let rise = max(fp - 0.12, 0.0) / 0.88;
            let Hh = 0.14 + 0.05 * smoothstep(0.0, 0.12, fp) + 2.4 * sc * pow(max(rise, 0.0), 1.6);
            let Wp = 0.16 + 0.06 * smoothstep(0.1, 0.5, fp) + 0.3 * sc * rise;
            if (!bare && (abs(L.x) < (Wp * 1.5 + Hh * 0.4 + 0.08)) && (L.y < (Hh * 1.5 + 0.08)) && (L.y > -px)) {
                let Lw = L + noise2(vec3<f32>(L * 2.0 / (0.15 + Hh), seed + T * 0.01)) * (0.01 + 0.18 * Hh) * smoothstep(0.0, 0.3, L.y / Hh);
                let en = Lw / vec2<f32>(Wp, Hh);
                let e = length(en);
                let uu = atan2(max(en.y, 0.0), en.x);
                let spacing = 0.006 * (1.0 + 5.0 * rise);
                let rope = smoothstep(0.45 - 0.2 * rise, 0.72 - 0.2 * rise, e) * smoothstep(1.15 + 0.1 * rise, 0.9 - 0.1 * rise, e);
                var thr = threads(e * Hh, uu * 6.0 - T * 0.03, spacing, px, seed);
                let twist = threads(e * Hh + 0.3 * Hh * sin(uu * 3.0), uu * 3.0, spacing * 1.5, px, seed + 9.0);
                let wisps = smoothstep(0.3 + 0.15 * rise, 0.62, fbm(vec3<f32>(Lw / (0.1 + Hh) * 2.0, seed)));
                let loose = smoothstep(0.0, 0.4, rise);
                var em = rope * mix(0.6 * thr + 0.4 * twist, 1.0, 0.5 * loose) * mix(1.0, wisps, smoothstep(0.2, 0.6, fp));
                em *= smoothstep(0.0, 0.015, L.y) * 1.6 / (1.0 + 2.5 * Hh);
                let hang = 1.0 - smoothstep(0.08, 0.3, fp);
                if (hang > 0.0) {
                    em += prominence(L, Wp * 0.9, Hh * 0.95, 0.4, seed, T, px) * hang * 1.5;
                }
                if ((fp > 0.35) && (L.y < 0.2)) {
                    let lx = abs(L.x) - Wp * 0.8;
                    em += exp(-lx * lx / 8e-4) * threads(L.x, L.y / 0.015 + T * 0.4, 0.006, px, seed + 2.0) * smoothstep(0.2, 0.04, L.y) * smoothstep(0.35, 0.55, fp) * 0.6;
                }
                sky += mix(promCol, vec3<f32>(1.0, 0.8, 0.85), 0.15 * loose) * em * S.h.z * promVis * 4.0;
            }
            let nrm = vec2<f32>(cos(ea), sin(ea));
            let tg = vec2<f32>(-nrm.y, nrm.x);
            let Lc = vec2<f32>(dot(d, tg), dot(d, nrm));
            let rF = 1.1 + select(4.5, 6.0, bare) * sc * pow(max(max(fp - select(0.08, 0.02, bare), 0.0), 0.0), select(1.15, 1.0, bare));
            let hw = select(0.42, 0.5, bare);
            let sw = sin(hw);
            let rB = rF / (1.0 + sw);
            let rb = rB * sw;
            if ((Lc.y > 0.0) && (abs(Lc.x) < (rb * 1.6 + 0.2)) && (Lc.y < (rF + rb * 0.6))) {
                let Lw = Lc + noise2(vec3<f32>(Lc * 1.5 / rb, seed + T * 0.01)) * rb * 0.18;
                let rel = Lw - vec2<f32>(0.0, rB);
                let rr = length(rel);
                let phi = atan2(rel.x, rel.y);
                let dB = rr - rb * (1.0 + 0.15 * (noise3(vec3<f32>(rel / max(rr, 1e-4) * 1.3, seed)) - 0.5));
                let thk = 0.4 * rb;
                let shell = exp(-sq(max(dB, 0.0) / (thk * 0.8))) * exp(min(dB, 0.0) / thk);
                let lead = 0.25 + 0.75 * smoothstep(-0.6, 0.9, cos(phi));
                let fib = mix(1.0, threads(dB + 0.1 * rb * noise3(vec3<f32>(phi * 2.0, seed, 3.0)), phi * 4.0, 0.07 * rb, px, seed), 0.25);
                let clumps = 0.65 + 0.5 * smoothstep(0.25, 0.75, noise3(vec3<f32>(Lw * 2.5 / rb, seed + 1.0)));
                let cav = smoothstep(0.0, -0.4 * rb, dB) * smoothstep(0.0, 0.1, fp);
                let fade = smoothstep(0.03, 0.2, fp) / (0.4 + 0.6 * rF);
                sky *= 1.0 - 0.3 * cav * S.h.z;
                sky += mix(vec3<f32>(1.0, 0.97, 0.94), S.c.rgb, 0.4) * shell * lead * fib * clumps * fade * S.h.z * select(0.6, 0.9, bare) * S.g.w * mix(0.1, 1.0, coronaVis);
                if (bare) {
                    var cw = (rel + vec2<f32>(0.0, rb * 0.4)) / rb;
                    cw += noise2(vec3<f32>(cw * 3.0, seed + 7.0)) * 0.25;
                    let core = exp(-dot(cw, cw * vec2<f32>(1.0, 1.6)) / 0.05) * smoothstep(0.35, 0.7, fbm(vec3<f32>(cw * vec2<f32>(5.0, 2.5), seed + 4.0)));
                    sky += promCol * core * fade * S.h.z * 3.0 * promVis;
                }
            }
        }
        let limbD = 1.0 - 0.55 * (1.0 - sqrt(max(1.0 - r * r, 0.0)));
        sky += sunCol * gain * 14.0 * limbD * smoothstep(1.0 + px, 1.0 - px, r);
        let dv = d - o;
        let ro = length(dv);
        let phiO = atan2(dv.y, dv.x);
        let Rl = Ro + EC_MOUNT * ecLimb(phiO);
        let cover = smoothstep(Rl + px, Rl - px, ro);
        if (cover > 0.0) {
            let z = sqrt(max(1.0 - sq(ro / Ro), 0.0));
            let N = vec3<f32>(dv / Ro, z);
            let shine = saturate(dot(N, normalize(vec3<f32>(-0.9, -0.1, 0.4)))) * (0.6 + 0.5 * fbm(vec3<f32>(dv * 3.0, 4.0)));
            let night = planetCol * shine * 0.0035 * adapt * S.i.w * step(0.0, tp);
            sky = mix(sky, night, cover);
            col *= 1.0 - cover;
        }
        if ((length(o) < 1.0) && (abs(ro - Ro) < 0.5) && (r < 1.5)) {
            var glow = 0.0;
            for (var k = -6; k <= 6; k++) {
                let a = phiO + f32(k) * 0.022;
                let u2 = vec2<f32>(cos(a), sin(a));
                let b = dot(o, u2);
                let ts2 = -b + sqrt(max(b * b - dot(o, o) + 1.0, 0.0));
                let Rk = Ro + EC_MOUNT * ecLimb(a);
                let gap = ts2 - Rk;
                if (gap <= 0.0) {
                    continue;
                }
                let pt = o + u2 * (Rk + gap * 0.5);
                let dist2 = dot(d - pt, d - pt);
                glow += saturate(gap / 0.012) * smoothstep(0.07, 0.025, gap) * (exp(-dist2 / 0.0012) * 3.0 + pow(max(1.0 + dist2 / 0.0075, 0.0), -1.5) * 0.6);
            }
            sky += sunCol * glow * smoothstep(-5.6, -4.0, logE) * smoothstep(-2.0, -3.0, logE);
        }
    }
    col += sky * (1.0 - pHit);
    if (air && !hitG) {
        col = col * Tview + skyIn;
        if ((clouds > 0.0) && (rd.y > 0.0)) {
            let yy = max(rd.y, 0.035);
            let cpl = rd.xz / yy * 0.6 + vec2<f32>(T * 0.012, T * 0.005);
            let fpc = pixA * 0.6 / (yy * yy);
            let cdn = fbmLOD(vec3<f32>(cpl * 3.0, 2.0), fpc * 3.0);
            let cdn2 = fbmLOD(vec3<f32>(cpl * 9.0 + 4.0, 5.0 + T * 0.01), fpc * 9.0);
            var cov = smoothstep(0.62 - 0.32 * clouds, 0.9 - 0.2 * clouds, cdn + 0.25 * (cdn2 - 0.5));
            cov *= smoothstep(0.0, 0.1, rd.y) * clouds * 0.85;
            let cosS = dot(rd, sunD);
            let lit = sunLight * sunT * (0.3 + 1.6 * exp((cosS - 1.0) / 0.06)) * mix(vec3<f32>(1.0), airC, 0.15) + skyIn * 0.6 + gain * 0.008 * min(dens, 2.0) * shadeDeep * sunset * (0.3 + 0.7 * exp(-rd.y / 0.15));
            col = mix(col, lit * 0.8, cov);
        }
    }
    if (ground) {
        let dip = acos(1.0 / (1.0 + EC_HEIGHT));
        let el = asin(clamp(rd.y, -1.0, 1.0));
        let az = atan2(rd.x, rd.z);
        let relief = select(select(1.0, 0.6, world == 2), 0.5, world == 1);
        let sky_top = -dip + ecSkyline(az, relief);
        let edgeAA = pixA * 0.8;
        var _t9: f32;
        if (hitG) {
            _t9 = 0.0;
        } else {
            _t9 = smoothstep(sky_top + edgeAA, sky_top - edgeAA, el);
        }
        let ridge = _t9;
        let gcol = S.e.rgb;
        let Lpl = normalize(S.f.xyz + 0.6 * tp * normalize(sunD - S.f.xyz * dot(sunD, S.f.xyz)));
        let plI = select(0.0, S.i.w * 0.6 * adapt, tp > 0.0);
        let coI = 0.006 * S.g.w * adapt * select(1.0, 0.5, air);
        let resid = max(S.m.z - ecUncovered(length(o), Ro), 0.0);
        let bodyShare = S.m.w;
        let plCol = mix(planetCol, vec3<f32>(0.8, 0.9, 1.0), 0.25);
        let coCol = mix(vec3<f32>(1.0, 0.97, 0.94), S.c.rgb, 0.4);
        let skyAmb = select(vec3<f32>(0.0), sunLight * sunT * airC * 0.12 * min(dens, 2.0) + gain * 0.004 * min(dens, 2.0) * shadeDeep * sunset, air);
        let sunTint = sunCol * sunT;
        let sunAt = vec3<f32>(0.0);
        if (hitG) {
            let t = gs.x;
            let G = rd * t;
            let Ns = normalize(G - Cm);
            let mu = saturate(dot(Ns, -rd));
            let fp = pixA * t / max(mu, 0.04);
            let fps = fp / max(S.n.x, 1.0);
            let uv = G.xz;
            let sh2 = normalize(sunD.xz + 1e-5);
            let ph2 = normalize(Lpl.xz + 1e-5);
            let L1 = vec4<f32>(sh2, sunD.y / length(sunD.xz), ts * 0.7);
            let L2 = vec4<f32>(ph2, max(Lpl.y, 0.02) / length(Lpl.xz), tp * 0.5);
            var hgt = 0.0;
            var sS = 1.0;
            var sP = 1.0;
            var bright = 0.0;
            var occ = 0.0;
            var ej = 0.0;
            var grad = vec2<f32>(0.0);
            let depth = select(select(1.0, 0.35, world == 2), 0.45, world == 1);
            ecCraters(uv, 0.05, 1.0, fp, fps, depth, L1, L2, &hgt, &grad, &sS, &sP, &bright, &occ, &ej);
            if (world != 2) {
                ecCraters(uv, 0.016, 2.0, fp, fps, depth, L1, L2, &hgt, &grad, &sS, &sP, &bright, &occ, &ej);
            }
            if ((world == 0) || (world == 3)) {
                ecCraters(uv, 0.0055, 3.0, fp, fps, depth, L1, L2, &hgt, &grad, &sS, &sP, &bright, &occ, &ej);
                ecCraters(uv, 0.0018, 4.0, fp, fps, depth, L1, L2, &hgt, &grad, &sS, &sP, &bright, &occ, &ej);
            }
            let chance = select(select(select(0.05, 0.1, world == 1), 0.28, world == 3), 0.2, world == 0);
            ecBoulders(uv, 0.006, 5.0, fp, fps, chance, ej, L1, &grad, &sS, &bright);
            if (world != 2) {
                ecBoulders(uv, 0.0024, 6.0, fp, fps, chance, ej, L1, &grad, &sS, &bright);
            }
            grad += noise2(vec3<f32>(uv * 7.0, 11.0)) * select(0.18, 0.1, world == 1) + noise2(vec3<f32>(uv * 26.0, 12.0)) * select(0.1, 0.05, world == 1);
            let prov = fbmLOD(vec3<f32>(uv * 3.0, 13.0), fp * 3.0);
            let e2 = 0.0004;
            let n0 = fbmLOD(vec3<f32>(uv * 90.0, 1.0), fp * 90.0);
            let nx = fbmLOD(vec3<f32>((uv + vec2<f32>(e2, 0.0)) * 90.0, 1.0), fp * 90.0);
            let nz = fbmLOD(vec3<f32>((uv + vec2<f32>(0.0, e2)) * 90.0, 1.0), fp * 90.0);
            grad += vec2<f32>(nx - n0, nz - n0) / e2 * select(0.0012, 0.0005, world == 1);
            var alb = (0.72 + 0.5 * (n0 - 0.5) + 0.35 * (fbmLOD(vec3<f32>(uv * 14.0, 7.0), fp * 14.0) - 0.5)) * (1.0 + bright);
            alb *= 0.84 + 0.32 * smoothstep(0.3, 0.7, prov);
            var tintG = vec3<f32>(1.0);
            var glowG = vec3<f32>(0.0);
            var spec = 0.0;
            var sparkle = 0.0;
            if (world == 2) {
                let wd = normalize(vec2<f32>(0.8, 0.6));
                let kd = 6.2831853 / 0.009;
                let ph = dot(uv, wd) * kd + 5.0 * fbm(vec3<f32>(uv * 12.0, 3.0));
                let kf = smoothstep(0.7, 2.0, 0.009 / max(fp, 1e-6) / 2.0) * (0.5 + 0.5 * smoothstep(0.3, 0.6, prov));
                grad += wd * 0.00022 * kd * (cos(ph) + 0.45 * cos(2.0 * ph)) * kf;
                let kr = 6.2831853 / 0.0011;
                let phr = dot(uv, vec2<f32>(-0.5, 0.86)) * kr + 2.0 * noise3(vec3<f32>(uv * 300.0, 1.0));
                grad += vec2<f32>(-0.5, 0.86) * 0.00002 * kr * cos(phr) * smoothstep(0.7, 2.0, 0.0011 / max(fp, 1e-6) / 2.0);
                alb *= 0.93 + 0.12 * sin(ph + 0.8) * kf;
                tintG = mix(vec3<f32>(1.0), vec3<f32>(1.08, 0.92, 0.85), smoothstep(0.4, 0.7, n0));
                tintG *= mix(vec3<f32>(0.88, 0.8, 0.78), vec3<f32>(1.05, 1.0, 0.95), 0.5 + 0.5 * sin(ph + 0.8) * kf);
            } else if (world == 1) {
                let ce = ecCellEdge(uv * 70.0, 6.0);
                let ce2 = ecCellEdge(uv * 22.0, 9.0);
                let w1 = max(0.05, fp * 70.0 * 1.2);
                let w2 = max(0.03, fp * 22.0 * 1.2);
                let line = exp(-sq(ce / w1)) * (0.05 / w1) + exp(-sq(ce2 / w2)) * (0.03 / w2) * 1.3;
                let flank = exp(-sq((ce2 - 2.2 * w2) / (1.2 * w2))) * (0.03 / w2);
                tintG = mix(vec3<f32>(1.0), vec3<f32>(0.62, 0.36, 0.3), saturate(line) * 0.8);
                tintG *= mix(vec3<f32>(1.02, 0.97, 0.9), vec3<f32>(0.92, 0.98, 1.06), smoothstep(0.35, 0.65, prov));
                alb = (0.8 + 0.25 * (n0 - 0.5) + 0.12 * saturate(flank)) * (1.0 + bright);
                spec = 1.0;
                sparkle = smoothstep(0.9, 0.97, noise3(vec3<f32>(uv * 2500.0, 2.0))) * (1.0 - smoothstep(0.3, 0.8, fp * 2500.0));
            } else if (world == 3) {
                let wv = uv * 40.0 + 0.6 * vec2<f32>(fbm(vec3<f32>(uv * 20.0, 1.0)), fbm(vec3<f32>(uv * 20.0, 4.0)));
                let ce = ecCellEdge(wv, 12.0);
                let w = max(0.025, fp * 40.0 * 1.2);
                let crack = exp(-sq(ce / w)) * (0.025 / w) + 0.25 * exp(-sq(ce / (w * 2.5))) * (0.025 / w);
                let hot = smoothstep(0.45, 0.7, noise3(vec3<f32>(uv * 60.0, 8.0)));
                let flick = 0.7 + 0.3 * noise3(vec3<f32>(uv * 30.0, T * 0.3));
                glowG = vec3<f32>(1.0, 0.3, 0.05) * crack * hot * flick * 0.025 * adapt * (1.0 - smoothstep(0.0004, 0.0015, fp));
                alb *= 1.0 - 0.4 * saturate(crack);
                let fd = normalize(vec2<f32>(0.3, 1.0) + 1.5 * noise2(vec3<f32>(uv * 15.0, 5.0)));
                let kw = 6.2831853 / 0.0008;
                let phw = dot(uv, fd) * kw + 3.0 * noise3(vec3<f32>(uv * 500.0, 6.0));
                let lobe = smoothstep(0.35, 0.65, noise3(vec3<f32>(uv * 30.0, 9.0)));
                grad += fd * 0.00003 * kw * sin(phw) * lobe * smoothstep(0.7, 2.0, 0.0008 / max(fp, 1e-6) / 2.0);
                spec = 0.3;
            }
            let ex = normalize(vec3<f32>(1.0, 0.0, 0.0) - Ns * Ns.x);
            let ez = normalize(vec3<f32>(0.0, 0.0, 1.0) - Ns * Ns.z);
            let N = normalize(Ns - grad.x * ex - grad.y * ez);
            let muV = saturate(dot(N, -rd));
            let nlS = dot(N, sunD);
            let nlP = dot(N, Lpl);
            let ls = saturate(nlS) * (0.55 + 0.9 / (saturate(nlS) + muV + 0.3));
            let lp = saturate(nlP) * (0.55 + 0.9 / (saturate(nlP) + muV + 0.3));
            let oG = o - vec2<f32>(dot(G, sx), dot(G, sy)) * S.i.z;
            let frac = max(ecUncovered(length(oG), Ro) + resid, 0.0) * bodyShare;
            let rs = saturate(dot(reflect(rd, N), sunD));
            let glint = spec * (0.3 * pow(abs(rs), 12.0) + 2.5 * sparkle * pow(abs(rs), 60.0));
            let fill = 0.07 * (0.6 + 0.4 * Ns.y) * (1.0 - 0.35 * occ);
            let sub = select(vec3<f32>(0.0), vec3<f32>(0.45, 0.75, 1.1) * 0.06 * (1.0 - saturate(ls * sS)), world == 1);
            let light = sunTint * gain * frac * (ls * sS * 0.75 + fill + glint * sS + sub) + plCol * plI * lp * sP + coCol * coI * (0.4 + 0.6 * saturate(nlS + 0.3)) + skyAmb * (0.5 + 0.5 * N.y);
            var gc = gcol * tintG * alb * light + glowG;
            if (air) {
                let TG = exp(-dens * 0.3 * beta * t * 25.0);
                gc = gc * TG + skyIn * (1.0 - TG);
            }
            col = gc;
        } else if (ridge > 0.0) {
            let G = vec3<f32>(sin(az), 0.0, cos(az)) * sqrt(2.0 * EC_HEIGHT) + vec3<f32>(0.0, -EC_HEIGHT, 0.0);
            let oG = o - vec2<f32>(dot(G, sx), dot(G, sy)) * S.i.z;
            let frac = max(ecUncovered(length(oG), Ro) + resid, 0.0) * bodyShare;
            let below = sky_top - el;
            let crest = exp(-below / (pixA * 3.0 + 0.001));
            let face = 0.12 + 0.2 * fbm(vec3<f32>(az * 40.0, below * 400.0, 3.0));
            let sideP = saturate(dot(normalize(vec3<f32>(rd.x, 0.0, rd.z)), -normalize(vec3<f32>(Lpl.x, 0.0, Lpl.z))) * -1.0 + 0.4);
            let light = sunTint * gain * frac * (face * 0.25 + crest * 0.9) * smoothstep(-0.1, 0.4, dot(normalize(vec3<f32>(rd.x, 0.0, rd.z)), normalize(vec3<f32>(sunD.x, 0.0, sunD.z)))) + plCol * plI * (0.15 + 0.35 * sideP) + coCol * coI * 0.5 + skyAmb * 0.5;
            var rc2 = gcol * 0.8 * light;
            if (air) {
                let TG = exp(-dens * 0.3 * beta * 3.5);
                rc2 = rc2 * TG + skyIn * (1.0 - TG);
            }
            col = mix(col, rc2, ridge);
        }
    }
    if ((glareAmp > 0.0) && (sd > 0.0)) {
        let dg = d - S.j.xy;
        let g2 = dot(dg, dg);
        let size = 0.4 + 0.6 * smoothstep(-4.0, 0.0, logE);
        let diamond = 1.0 - smoothstep(-3.6, -2.4, logE);
        let gl = 0.8 * pow(max(1.0 + g2 / (0.025 * size), 0.0), -1.5) + 0.1 / (1.0 + g2 / (0.3 * size)) + 0.004 / (1.0 + g2 / (5.0 * size));
        let dg2 = diamond * smoothstep(-5.6, -4.0, logE) * (4.0 * pow(max(1.0 + g2 / 0.015, 0.0), -1.5) + 1.2 * pow(max(1.0 + g2 / 0.125, 0.0), -1.5) + 0.25 / (1.0 + g2 / 1.2));
        col += sunCol * sunT * (gl * glareAmp + dg2);
    }
    return col;
}

// eclipse.metal:796
@fragment
fn eclipseFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * eclipseScene(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// quasar.metal:20
fn qsrNoise(x: vec3<f32>, cell: vec3<f32>) -> f32 {
    let i = floor(x) + cell;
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

// quasar.metal:37
fn qsrTorus(P: vec3<f32>, n: vec3<f32>, e1: vec3<f32>, e2: vec3<f32>, time: f32) -> f32 {
    let h = dot(P, n);
    let pl = vec2<f32>(dot(P, e1), dot(P, e2));
    let rho = length(pl);
    let d2 = ((rho - QSR_TORUS_R) * (rho - QSR_TORUS_R) + h * h) / (QSR_TORUS_A * QSR_TORUS_A);
    if (d2 > 9.0) {
        return 0.0;
    }
    let a = atan2(pl.y, pl.x) - time * 0.06;
    let clump = noise3(vec3<f32>(cos(a) * 2.6, sin(a) * 2.6, h * 14.0) + vec3<f32>(rho * 18.0, 0.0, 0.0));
    return QSR_TORUS_K * exp(-d2) * (0.25 + 1.5 * clump * clump);
}

// quasar.metal:50
fn qsrJetPoint(z: f32, J: vec3<f32>, e1: vec3<f32>, e2: vec3<f32>, phase: f32, side: f32) -> vec3<f32> {
    let amp = 0.045 * smoothstep(0.3, 3.5, z) * (1.0 + 0.05 * z);
    let psi = z * 1.1 - phase + side * 1.3;
    return J * z + amp * (cos(psi) * e1 + sin(psi) * e2);
}

// quasar.metal:58
fn qsrLobe(X: vec3<f32>, J: vec3<f32>, L: f32, drift: f32, side: f32) -> f32 {
    let zl = dot(X, J) - 0.86 * L;
    let q = length(X - J * dot(X, J));
    let rad = L * (0.05 + 0.09 * smoothstep(-0.4 * L, 0.06 * L, zl));
    let shape = exp(-(zl * zl) / (0.03 * L * L) - q * q / (rad * rad));
    if (shape < 0.004) {
        return 0.0;
    }
    let w = X / L * 4.0 + vec3<f32>(side * 11.0, drift, -drift * 0.7);
    let warp = vec3<f32>(noise3(w * 0.8 + 5.0), noise3(w * 0.8 - 3.0), noise3(w * 0.8 + 9.0)) - 0.5;
    let tex = fbm(w + warp * 1.6);
    return shape * smoothstep(0.3, 0.85, tex) * (0.3 + 1.2 * tex);
}

// quasar.metal:70
fn quasarScene(in: VOut, T: f32, before: bool) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rd = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let ro = F.camPos.xyz;
    var col = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, rd, false, T);
    let n = S.a.xyz;
    let e1 = S.b.xyz;
    let e2 = cross(n, e1);
    let L = S.a.w;
    let jetCol = S.c.rgb;
    let lobeCol = S.d.rgb;
    let jetB = S.d.w;
    let galB = S.e.z;
    let coreBoost = S.f.x;
    let time = T;
    let R = QSR_GALAXY_R;
    let tClose = -dot(ro, rd);
    let dCore = length(ro + rd * tClose);
    let o2 = vec3<f32>(dot(ro, e1), dot(ro, e2), dot(ro, n) / 0.55);
    let d2 = normalize(vec3<f32>(dot(rd, e1), dot(rd, e2), dot(rd, n) / 0.55));
    let s = length(o2 + d2 * max(-dot(o2, d2), 0.0)) / (0.1 * R);
    let oldCol = vec3<f32>(1.0, 0.68, 0.4) * 0.75;
    let youngCol = vec3<f32>(0.45, 0.62, 1.0) * 0.8;
    let hiiCol = vec3<f32>(1.0, 0.3, 0.45) * 0.9;
    var bulge = oldCol * (exp(-3.2 * pow(max(s, 0.0), 0.65)) * 2.4 + exp(-s * 0.4) * 0.05) * galB;
    bulge *= mix(vec3<f32>(1.0), vec3<f32>(1.08, 0.95, 0.82), exp(-s * 1.5));
    col += oldCol * exp(-dCore / (0.45 * R)) * 0.03 * galB;
    let dn = dot(rd, n);
    let tD = -dot(ro, n) / dn;
    var emission = vec3<f32>(0.0);
    var dustOpacity = 0.0;
    var frontFrac = 1.0;
    var rDisk = 1e4;
    if (tD > 0.0) {
        let P = ro + rd * tD;
        let pl = vec2<f32>(dot(P, e1), dot(P, e2));
        rDisk = length(pl);
        let r = rDisk / R;
        frontFrac = smoothstep(-1.0, 1.0, clamp((tD - tClose) / (0.12 * R), -1.0, 1.0));
        if ((r < 1.2) && (galB > 0.0)) {
            let phi = atan2(pl.y, pl.x);
            let path = clamp(0.3 / abs(dn), 1.0, 4.0);
            let fp = F.pixelAngle * tD / (R * max(abs(dn), 0.08));
            let omega = 0.0131 * galaxyVelocity(r, true) / max(r, 0.01);
            let clumps = flowingDisk(r, phi, omega, time, 72.0, 9.0, fp * 9.0);
            let fine = flowingDisk(r, phi, omega, time, 72.0, 26.0, fp * 26.0);
            let smoothDisk = exp(-r / 0.3) * (1.0 - smoothstep(0.7, 1.1, r));
            let r0 = 0.12;
            let psi = 2.0 * (phi - S.e.w - log(max(r, 0.02) / r0) / 0.62);
            let env = smoothstep(r0 * 0.8, r0 * 1.4, r) * (1.0 - smoothstep(0.75, 1.2, r));
            let wave = 0.5 + 0.5 * cos(psi);
            let arm = (pow(max(wave, 0.0), 3.0) * 0.8 + pow(abs(wave), 12.0) * 0.5) * env * (0.55 + 0.75 * fine);
            let lane = pow(abs(0.5 + 0.5 * cos(psi + 0.6)), 10.0) * smoothstep(r0 * 0.3, r0 * 1.1, r) * (1.0 - smoothstep(0.7, 1.05, r));
            let knotsBand = pow(abs(0.5 + 0.5 * cos(psi + 0.25)), 6.0) * env;
            dustOpacity = lane * (0.3 + 0.7 * clumps) * (0.35 + 0.9 * fine) * 1.45 + smoothDisk * smoothstep(0.55, 0.8, fine) * 0.12 + exp(-r / 0.35) * (1.0 - smoothstep(0.6, 1.0, r)) * (0.05 + 0.08 * clumps);
            let knots = smoothstep(0.6, 0.8, clumps * 0.6 + fine * 0.4) * knotsBand;
            let armCol = mix(youngCol, mix(youngCol, vec3<f32>(1.0), 0.45), exp(-r / 0.25));
            emission = (oldCol * smoothDisk * (0.5 + 0.35 * clumps + 0.15 * fine) * 0.9 + armCol * arm * (0.3 + 0.8 * clumps) * exp(-r / 0.5) * 0.8 + hiiCol * knots * 1.1) * mix(1.0, path, 0.35) * galB;
            dustOpacity = saturate(dustOpacity * clamp(0.3 / abs(dn), 1.0, 7.0)) * saturate(galB * 2.0);
        }
    }
    let dusty = mix(vec3<f32>(1.0), vec3<f32>(0.12, 0.06, 0.03), dustOpacity);
    let edgeOn = (1.0 - smoothstep(0.06, 0.4, abs(dn))) * galB;
    if (edgeOn > 0.0) {
        let P0 = ro + rd * tClose;
        let h = abs(dot(P0, n)) / R;
        let rr = length(P0 - n * dot(P0, n)) / R;
        col += oldCol * exp(-rr / 0.32) * (exp(-h / 0.025) * 0.35 + exp(-h / 0.08) * 0.08) * edgeOn;
    }
    var tJet = array<f32, 2>(0.0, 0.0);
    var jetLight = array<vec3<f32>, 2>(vec3<f32>(0.0), vec3<f32>(0.0));
    for (var j = 0; j < 2; j++) {
        let side = select(-1.0, 1.0, j == 0);
        let J = n * side;
        let beam = select(S.e.y, S.e.x, j == 0);
        let travel = select(select(S.c.w, S.b.w, j == 0), select(S.h.y, S.h.x, j == 0), before);
        let cells = select(select(S.i.y, S.i.x, j == 0), select(S.j.y, S.j.x, j == 0), before);
        let b = dot(rd, J);
        let e = dot(J, ro);
        let dd = dot(rd, ro);
        let den = max(1.0 - b * b, 1e-4);
        let z = (e - b * dd) / den;
        var jl = vec3<f32>(0.0);
        var tc = 0.0;
        if ((z > -0.3) && (z < (L * 1.15))) {
            let zc = max(z, 0.0);
            let C = qsrJetPoint(zc, J, e1, e2, S.g.x, side);
            tc = dot(C - ro, rd);
            let dist = length(C - ro - rd * tc);
            let w = 0.022 + 0.02 * zc;
            if (dist < (w * 14.0)) {
                let u = (zc - travel) / QSR_KNOT_GAP;
                let cell = floor(u);
                var knot = 0.0;
                for (var k = -1; k <= 1; k++) {
                    let cl = cell + f32(k);
                    let ck = cl - cells;
                    let h = hash13(vec3<f32>(ck, side * 7.0, 3.0));
                    let c0 = cl + 0.15 + 0.7 * h;
                    let len = (0.1 + 0.025 * zc) / QSR_KNOT_GAP;
                    let g = (u - c0) / len;
                    let strength = 0.3 + 1.3 * hash13(vec3<f32>(ck, side * 7.0, 9.0));
                    knot += exp(-g * g) * strength * strength;
                }
                let zf = select(S.f.w, S.f.y, j == 0);
                if ((S.f.z > 0.0) && (zf > 0.0)) {
                    let g = (zc - zf) / (0.12 + 0.03 * zf);
                    knot += exp(-g * g) * S.f.z * 6.0;
                }
                let along = (exp(-zc / 1.1) * 2.2 + 0.5 * exp(-zc / (0.55 * L)) + 0.14) * smoothstep(-0.02, 0.25, z) * (1.0 - smoothstep(0.93 * L, 1.03 * L, zc)) * (1.0 + coreBoost * 0.4 * exp(-zc / 1.5));
                let ripple = 0.8 + 0.4 * qsrNoise(vec3<f32>(zc * 2.2 - travel * 2.2, dist / w, side * 5.0), vec3<f32>(-floor(cells * 3.08 + 0.5), 0.0, 0.0));
                let x = dist / w;
                let prof = exp(-x * x) + 0.35 * exp(-x * 1.1) + 0.08 * exp(-x * 0.3);
                let kprof = exp(-x * x * 0.7) + 0.25 * exp(-x * 1.4);
                let I = along * (0.4 * prof + 1.4 * knot * kprof) * ripple * beam * jetB;
                var c = mix(mix(jetCol, vec3<f32>(1.0), 0.55), jetCol, smoothstep(0.0, 3.0, zc));
                c = mix(c, mix(jetCol, lobeCol, 0.6), smoothstep(0.55 * L, L, zc));
                jl += c * I * 2.0;
            }
        }
        let H = qsrJetPoint(L, J, e1, e2, S.g.x, side);
        let th = dot(H - ro, rd);
        let dh = length(H - ro - rd * th);
        let hot = (exp(-(dh * dh) / 0.03) * 2.5 + exp(-dh / 0.45) * 0.35) * (1.0 + select(0.0, S.g.z, j == 0));
        jl += mix(jetCol, vec3<f32>(1.0), 0.4) * hot * jetB * select(0.8, 1.0, j == 0);
        let Lc = J * (0.86 * L);
        let tl = dot(Lc - ro, rd);
        let dl = length(Lc - ro - rd * tl);
        let span = 0.42 * L;
        if (dl < span) {
            let half_ = sqrt(span * span - dl * dl);
            var acc = 0.0;
            var head = 0.0;
            let N = 6;
            for (var k = 0; k < N; k++) {
                let tk = tl + half_ * ((f32(k) + 0.5) / f32(N) * 2.0 - 1.0);
                let X = ro + rd * tk;
                let d = qsrLobe(X, J, L, select(S.g.y, S.h.z, before), side);
                acc += d;
                head += d * smoothstep(0.55 * L, 0.98 * L, dot(X, J));
            }
            let scale = 2.0 * half_ / f32(N);
            acc *= scale;
            head *= scale;
            let old_ = mix(lobeCol, vec3<f32>(0.25, 0.4, 1.0), 0.55);
            let fresh = head / max(acc, 1e-4);
            let lc = mix(old_, mix(lobeCol, vec3<f32>(1.0), 0.2), fresh);
            jl += lc * acc * 0.6 * jetB * select(0.85, 1.0, j == 0);
        }
        jetLight[j] = jl;
        tJet[j] = tc;
    }
    let flicker = 1.0 + 0.18 * (noise3(vec3<f32>(time * 0.35, 1.0, 2.0)) - 0.5);
    let accretion = exp(-(rDisk * rDisk) / 0.012) * 1.6;
    let coreCol = vec3<f32>(0.85, 0.92, 1.1);
    let coreT = S.g.w;
    let coreSeen = coreCol * ((exp(-(dCore * dCore) / 0.0015) * 16.0 + exp(-dCore / 0.07) * 2.5 + accretion) * coreT + (exp(-dCore / 0.4) * 0.35 + exp(-dCore / 2.0) * 0.05) * mix(coreT, 1.0, 0.6)) * flicker * (1.0 + coreBoost);
    var torusGlow = vec3<f32>(0.0);
    var tauAll = 0.0;
    var tauA = 0.0;
    var tauR = 0.0;
    if (dCore < 1.2) {
        let M = 28;
        let seg = 1.2;
        let dt = 2.0 * seg / f32(M);
        for (var k = 0; k < M; k++) {
            let tk = tClose - seg + (f32(k) + 0.5) * dt;
            let X = ro + rd * tk;
            let dens = qsrTorus(X, n, e1, e2, time) * dt;
            if (dens <= 0.0) {
                continue;
            }
            let rho = length(X - n * dot(X, n));
            let lit = 0.25 + 1.6 * smoothstep(QSR_TORUS_R + 0.02, QSR_TORUS_R - QSR_TORUS_A, rho);
            torusGlow += vec3<f32>(1.0, 0.42, 0.18) * dens * lit * 0.22 * exp(-tauAll) * (1.0 + coreBoost * 0.5);
            tauAll += dens;
            if (tk < tJet[0]) {
                tauA += dens;
            }
            if (tk < tJet[1]) {
                tauR += dens;
            }
        }
    }
    let transAll = exp(-tauAll);
    let behind = col + bulge * (1.0 - frontFrac) + jetLight[1] * exp(-tauR);
    col = behind * dusty * transAll + emission * (1.0 - 0.8 * dustOpacity) * mix(1.0, transAll, 0.5) + bulge * frontFrac + jetLight[0] * exp(-tauA) + coreSeen + torusGlow;
    return col;
}

// quasar.metal:285
@fragment
fn quasarFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * quasarScene(in, clockTime(k), k == 1);
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// earthFromMoon.metal:67
fn emPeak(x: vec2<f32>) -> f32 {
    return 5.0 * exp(-sqrt(dot(x, x) + 0.0025) / 15.0);
}

// earthFromMoon.metal:108
fn emTerrainAt_auLut(x: vec2<f32>, scale: f32) -> vec4<f32> {
    return textureSampleLevel(auLut, linearClamp, x / scale * 0.5 + 0.5, 0.0);
}

// earthFromMoon.metal:116
fn emGroundFast_auLut(x: vec2<f32>) -> f32 {
    let m = max(abs(x.x), abs(x.y));
    var detail: f32;
    if (m < (EM_SCALE0 * 0.95)) {
        detail = emTerrainAt_auLut(x, EM_SCALE0).x;
        let w = smoothstep(EM_SCALE0 * 0.7, EM_SCALE0 * 0.95, m);
        if (w > 0.0) {
            detail = mix(detail, emTerrainAt_auLut(x, EM_SCALE1).y, w);
        }
    } else if (m < (EM_SCALE1 * 0.95)) {
        detail = emTerrainAt_auLut(x, EM_SCALE1).y;
        let w = smoothstep(EM_SCALE1 * 0.7, EM_SCALE1 * 0.95, m);
        if (w > 0.0) {
            detail = mix(detail, emTerrainAt_auLut(x, EM_SCALE2).z, w);
        }
    } else if (m < (EM_SCALE2 * 0.95)) {
        detail = emTerrainAt_auLut(x, EM_SCALE2).z;
        let w = smoothstep(EM_SCALE2 * 0.7, EM_SCALE2 * 0.95, m);
        if (w > 0.0) {
            detail = mix(detail, emTerrainAt_auLut(x, EM_SCALE3).w, w);
        }
    } else {
        detail = emTerrainAt_auLut(x, EM_SCALE3).w;
    }
    return emPeak(x) + detail - dot(x, x) / (2.0 * EM_MOON_R);
}

// earthFromMoon.metal:138
fn emTexel(x: vec2<f32>) -> f32 {
    let m = max(abs(x.x), abs(x.y));
    let scale = select(select(select(EM_SCALE3, EM_SCALE2, m < (EM_SCALE2 * 0.95)), EM_SCALE1, m < (EM_SCALE1 * 0.95)), EM_SCALE0, m < (EM_SCALE0 * 0.95));
    return scale / 512.0;
}

// earthFromMoon.metal:148
fn emSunVisible_auLut(p: vec3<f32>, sl: vec3<f32>) -> f32 {
    let SUN_R = 0.01;
    var worst = 1.0;
    var t = 0.05;
    for (var i = 0; i < 44; i++) {
        let q = p + sl * t;
        if ((q.z > 5.6) || (t > 260.0)) {
            break;
        }
        let h = q.z - emGroundFast_auLut(q.xy);
        worst = min(worst, h / t);
        if (worst < -SUN_R) {
            break;
        }
        t += clamp(h * 0.7, 0.05 + t * 0.02, 9.0);
    }
    return smoothstep(-SUN_R, SUN_R, worst);
}

// earthFromMoon.metal:166
fn emEarthCover(ro: vec3<f32>, s: vec3<f32>) -> f32 {
    let v = -ro;
    let dv = length(v);
    if (dot(v, s) < 0.0) {
        return 0.0;
    }
    let sep = asin(min(length(cross(v / dv, s)), 1.0));
    return 1.0 - smoothstep(1.0 / dv - LE_SUN_R, 1.0 / dv + LE_SUN_R, sep);
}

// earthFromMoon.metal:176
fn emSunlight(ro: vec3<f32>, s: vec3<f32>) -> vec3<f32> {
    let covered = emEarthCover(ro, s);
    return vec3<f32>(1.0) * (1.0 - covered) + vec3<f32>(1.0, 0.3, 0.1) * 0.035 * covered;
}

// earthFromMoon.metal:184
fn emSunsetRing(ro: vec3<f32>, rd: vec3<f32>, s: vec3<f32>, pixAng: f32) -> vec3<f32> {
    var toE = -ro;
    let dv = length(toE);
    toE /= dv;
    let along = dot(rd, toE);
    if ((along <= 0.0) || (dot(s, toE) <= 0.0)) {
        return vec3<f32>(0.0);
    }
    let ae = 1.0 / dv;
    let sep = asin(min(length(cross(toE, s)), 1.0));
    let behind = 1.0 - smoothstep(ae * 0.5, ae * 1.8, sep);
    if (behind <= 0.0) {
        return vec3<f32>(0.0);
    }
    let b = length(cross(rd, toE)) * dv;
    let w = max(0.006, 1.5 * pixAng * dv);
    let limb = normalize(rd - toE * along);
    let sunSide = s - toE * dot(s, toE);
    let side = select(1.0, 0.5 + 0.5 * dot(limb, normalize(sunSide)), length(sunSide) > 1e-6);
    let even = 1.0 - smoothstep(0.0, ae, sep);
    let weight = behind * mix(side, 1.0, even);
    let red = exp(-sq((b - 1.006) / w));
    let blue = exp(-sq((b - 1.006 - 1.4 * w) / (0.7 * w)));
    return (vec3<f32>(1.0, 0.32, 0.08) * red * 2.2 + vec3<f32>(0.35, 0.55, 1.0) * blue * 0.5) * weight;
}

// earthFromMoon.metal:206
fn earthFromMoonScene_earthLights_earthGround_auLut(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rdw = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let right = F.camRight.xyz;
    let up = F.camUp.xyz;
    let fwd = cross(right, up);
    let l = vec3<f32>(dot(rdw, right), dot(rdw, up), dot(rdw, fwd));
    let rd = normalize(l.x * S.b.xyz + l.y * S.c.xyz + l.z * S.d.xyz);
    let pixAng = F.pixelAngle * S.a.w;
    let ro = S.a.xyz;
    let s = S.e.xyz;
    let U = S.q.xyz;
    let N = S.r.xyz;
    let Ea = cross(N, U);
    let rl = vec3<f32>(dot(rd, Ea), dot(rd, N), dot(rd, U));
    let sl = vec3<f32>(dot(s, Ea), dot(s, N), dot(s, U));
    let toEarth = normalize(-ro);
    let el = vec3<f32>(dot(toEarth, Ea), dot(toEarth, N), dot(toEarth, U));
    let sunlight = emSunlight(ro, s);
    var glareVis = 0.0;
    let sunAng = acos(clamp(dot(rd, s), -1.0, 1.0));
    let eye = vec3<f32>(0.0, 0.0, emGroundFast_auLut(vec2<f32>(0.0)) + EM_EYE);
    if (sunAng < 0.9) {
        glareVis = emSunVisible_auLut(eye, sl) * smoothstep(0.9, 0.4, sunAng) * (1.0 - emEarthCover(ro, s));
    }
    var t = 0.05;
    var hit = false;
    let stretch = 1.0 / max(-rl.z + 0.03, 0.05);
    if (rl.z < 0.0) {
        var prev = t;
        for (var i = 0; i < 200; i++) {
            let q = eye + rl * t;
            let h = q.z - emGroundFast_auLut(q.xy);
            if (h < 0.0) {
                var a = prev;
                var b = t;
                for (var k = 0; k < 6; k++) {
                    let m = 0.5 * (a + b);
                    let qm = eye + rl * m;
                    if ((qm.z - emGroundFast_auLut(qm.xy)) < 0.0) {
                        b = m;
                    } else {
                        a = m;
                    }
                }
                t = 0.5 * (a + b);
                hit = true;
                break;
            }
            prev = t;
            t += max(h * 0.7, 0.03 * t);
            if (t > EM_FAR) {
                break;
            }
        }
    }
    if (!hit) {
        let sky = leView_earthLights_earthGround(in, ro, rd, rdw, pixAng, glareVis, glareVis * EM_GLARE, T);
        return sky + emSunsetRing(ro, rd, s, pixAng) * S.j.x;
    }
    let P = eye + rl * t;
    let fp = pixAng * t * stretch;
    let e = max(fp, emTexel(P.xy));
    let hx = emGroundFast_auLut(P.xy + vec2<f32>(e, 0.0)) - emGroundFast_auLut(P.xy - vec2<f32>(e, 0.0));
    let hy = emGroundFast_auLut(P.xy + vec2<f32>(0.0, e)) - emGroundFast_auLut(P.xy - vec2<f32>(0.0, e));
    let n = normalize(vec3<f32>(-hx, -hy, 2.0 * e));
    let tone = fbm(vec3<f32>(P.xy * 0.07, 5.0));
    let fresh = smoothstep(0.35, 0.8, 1.0 - n.z) * 0.35;
    let alb = 0.11 + 0.07 * tone + 0.05 * fresh;
    let albedo = alb * vec3<f32>(1.0, 0.96, 0.9);
    let v = -rl;
    let mu = max(dot(n, v), 0.02);
    let mu0 = dot(n, sl);
    var col = vec3<f32>(0.0);
    if (mu0 > 0.0) {
        let lit = emSunVisible_auLut(P + n * max(0.003, fp), sl);
        let brdf = (2.6 * mu0 / (mu0 + mu) + 0.4 * mu0) * smoothstep(0.0, 0.08, mu0);
        col += albedo * sunlight * brdf * lit * 1.1;
    }
    col += albedo * sunlight * 0.08 * smoothstep(-0.01, 0.03, sl.z) * (0.6 + 0.4 * n.z);
    let earthLit = 0.5 * (1.0 + dot(s, normalize(ro)));
    let mue = max(dot(n, el), 0.0);
    col += albedo * vec3<f32>(0.75, 0.85, 1.1) * (mue / (mue + mu)) * earthLit * S.q.w * 0.15;
    col += vec3<f32>(1.0, 0.96, 0.9) * (0.5 * exp(-sunAng / 0.012) + 0.08 * exp(-sunAng / 0.08)) * glareVis * EM_GLARE;
    return col;
}

// earthFromMoon.metal:311
@fragment
fn earthFromMoonFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * earthFromMoonScene_earthLights_earthGround_auLut(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

// liveMoon.metal:28
fn lmUV(n: vec3<f32>, X: vec3<f32>, Y: vec3<f32>, Z: vec3<f32>) -> vec2<f32> {
    let lat = asin(clamp(dot(n, Z), -1.0, 1.0));
    let lon = atan2(dot(n, Y), dot(n, X));
    return vec2<f32>(lon / (2.0 * 3.14159265358979) + 0.5, 0.5 - lat / 3.14159265358979);
}

// liveMoon.metal:35
fn lmHeight_cloudTex(uv: vec2<f32>, lod: f32) -> f32 {
    return (textureSampleLevel(cloudTex, mipRepeat, uv, lod).r - 0.5) * 2.0 * LM_RELIEF_KM;
}

// liveMoon.metal:44
fn lmSunSeen_cloudTex(n: vec3<f32>, s: vec3<f32>, h0: f32, lod: f32, X: vec3<f32>, Y: vec3<f32>, Z: vec3<f32>) -> f32 {
    let mu0 = dot(n, s);
    let T = normalize(s - n * mu0);
    let tanE = mu0 / max(sqrt(1.0 - mu0 * mu0), 1e-4);
    var seen = 1.0;
    var d = 2.0;
    for (var i = 0; i < 14; i++) {
        let a = d / LM_MOON_KM;
        let p = n * cos(a) + T * sin(a);
        let h = lmHeight_cloudTex(lmUV(p, X, Y, Z), lod);
        let clear = (h0 + d * tanE - d * d / (2.0 * LM_MOON_KM) - h) / d;
        seen = min(seen, clear / 0.00465);
        d *= 1.45;
    }
    return smoothstep(-1.0, 1.0, seen);
}

// liveMoon.metal:73
fn lmFaintStars(c: vec3<f32>, pixAng: f32) -> vec3<f32> {
    let a = abs(c);
    let axis = select(select(2, 1, a.y >= a.z), 0, (a.x >= a.y) && (a.x >= a.z));
    let q = select(select(c.zxy, c.yzx, axis == 1), c, axis == 0);
    let side = select(1.0, -1.0, q.x < 0.0);
    let cell = floor(q.yz / abs(q.x) * LM_STAR_GRID);
    let face = f32(axis) * 2.0 + select(0.0, 1.0, side > 0.0);
    let id = vec3<f32>(cell + LM_STAR_GRID + 1.0, face * 17.0 + 3.0);
    let at = (cell + 0.12 + 0.76 * vec2<f32>(hash13(id), hash13(id + 41.0))) / LM_STAR_GRID;
    let sf = normalize(vec3<f32>(side, at));
    let sd = select(select(sf.yzx, sf.zxy, axis == 1), sf, axis == 0);
    let off = sd - c;
    let d2 = dot(off, off);
    let sigma = pixAng * 0.75;
    if (d2 > sq(3.0 * sigma)) {
        return vec3<f32>(0.0);
    }
    let band = smoothstep(0.0, 0.05, dot(leMilkyWay_milkyTex(leSkyUV(sd)), vec3<f32>(0.3, 0.5, 0.2)));
    if (hash13(id + 83.0) > mix(0.45, 0.95, band)) {
        return vec3<f32>(0.0);
    }
    let mag = max(11.0 + 2.1 * 0.30103 * log2(max(hash13(id + 127.0), 1e-3)), 7.0);
    let tint = mix(vec3<f32>(1.0, 0.8, 0.6), vec3<f32>(0.7, 0.82, 1.0), hash13(id + 211.0));
    return tint * exp2(-0.9966 * mag) * exp(-d2 / sq(sigma));
}

// liveMoon.metal:100
fn lmSky(rd: vec3<f32>, pixAng: f32) -> vec3<f32> {
    let c = vec3<f32>(dot(S.k.xyz, rd), dot(S.l.xyz, rd), dot(S.m.xyz, rd));
    let uv = leSkyUV(c);
    var st = (leStars_starTex(c, uv, pixAng, 0.0) + lmFaintStars(c, pixAng)) * S.n.x * 4.0 * LM_STAR_LIGHT;
    st /= 1.0 + max(st.r, max(st.g, st.b)) / LM_STAR_MAX;
    return leMilkyWay_milkyTex(uv) * S.n.y * 0.06 + st;
}

// liveMoon.metal:109
fn liveMoonScene_cloudTex(in: VOut, T: f32) -> vec3<f32> {
    let p = vec2<u32>(in.pos.xy);
    let rdw = octDecode(textureLoad(dirTex, vec2<i32>(p), 0).xy);
    let right = F.camRight.xyz;
    let up = F.camUp.xyz;
    let fwd = cross(right, up);
    let l = vec3<f32>(dot(rdw, right), dot(rdw, up), dot(rdw, fwd));
    let rd = normalize(l.x * S.b.xyz + l.y * S.c.xyz + l.z * S.d.xyz);
    let pixAng = F.pixelAngle * S.a.w;
    let s = S.e.xyz;
    let mc = S.f.xyz;
    let R = S.f.w;
    let mapped = S.h.z > 0.5;
    var _t1: vec3<f32>;
    if (S.j.z > 0.5) {
        _t1 = lmSky(rd, pixAng);
    } else {
        _t1 = skyColor(textureLoad(skyTex, vec2<i32>(p), 0), textureLoad(idTex, vec2<i32>(p), 0).r, rdw, false, T);
    }
    var col = _t1;
    col = skyPlanets_skyP(col, rd, pixAng, i32(S.o.x), S.o.y);
    let sunAng = acos(clamp(dot(rd, s), -1.0, 1.0));
    if (sunAng < 0.2) {
        let disk = smoothstep(LE_SUN_R + pixAng, LE_SUN_R - pixAng * 0.5, sunAng);
        let corona = 0.6 * exp(-max(sunAng - LE_SUN_R, 0.0) / 0.0016) + 0.08 * exp(-sunAng / 0.012);
        col += vec3<f32>(1.0, 0.96, 0.9) * (disk * 40.0 + corona);
    }
    let hit = leSphere(vec3<f32>(0.0), rd, mc, R);
    if (!((hit.x < hit.y) && (hit.x > 0.0))) {
        return col;
    }
    let q = rd * hit.x;
    let n = normalize(q - mc);
    let X = S.q.xyz;
    let Y = S.r.xyz;
    let Z = cross(X, Y);
    let uv = lmUV(n, X, Y, Z);
    let mu = max(dot(n, -rd), 0.0);
    let fp = pixAng * hit.x / R / max(mu, 0.08);
    let lod = max(log2(fp / (2.0 * 3.14159265358979 / LM_MAP_W)), 0.0);
    var alb: f32;
    var nn = n;
    var h0 = 0.0;
    if (mapped) {
        alb = sq(textureSampleLevel(moonTex, mipRepeat, uv, lod).r);
        let lat = asin(clamp(dot(n, Z), -1.0, 1.0));
        let du = exp2(lod) / LM_MAP_W;
        let dv = 2.0 * du;
        h0 = lmHeight_cloudTex(uv, lod);
        let he = lmHeight_cloudTex(uv + vec2<f32>(du, 0.0), lod) - lmHeight_cloudTex(uv - vec2<f32>(du, 0.0), lod);
        let hn = lmHeight_cloudTex(uv - vec2<f32>(0.0, dv * 0.5), lod) - lmHeight_cloudTex(uv + vec2<f32>(0.0, dv * 0.5), lod);
        let sx = he / (2.0 * du * 2.0 * 3.14159265358979 * LM_MOON_KM * max(cos(lat), 0.05));
        let sy = hn / (dv * 3.14159265358979 * LM_MOON_KM);
        let E = normalize(cross(Z, n) + 1e-6);
        let N = cross(n, E);
        nn = normalize(n - (sx * E + sy * N) * LM_RELIEF_GAIN * S.r.w);
    } else {
        alb = 0.03 + 0.03 * noise3(n * 6.0);
    }
    let mu0 = dot(nn, s);
    let muv = max(dot(nn, -rd), 0.0);
    let lambertLS = 2.0 * max(mu0, 0.0) / (max(mu0, 0.0) + muv + 1e-3);
    var shade = mix(lambertLS, max(mu0, 0.0), 0.15) * smoothstep(-0.02, 0.04, dot(n, s));
    let phase = acos(clamp(dot(s, -rd), -1.0, 1.0));
    shade *= 1.0 + 0.35 * exp(-phase / 0.12);
    if (mapped && (dot(n, s) > -0.02) && (dot(n, s) < 0.3) && (S.r.w > 0.0)) {
        shade *= lmSunSeen_cloudTex(n, s, h0, lod, X, Y, Z);
    }
    var lit = vec3<f32>(1.0);
    let along = dot(q, -s);
    if (along > 0.0) {
        let off = length(q + s * along);
        let um = 1.02 - along * LE_SUN_R;
        let pen = 1.02 + along * LE_SUN_R;
        let f = smoothstep(um, pen, off);
        let inner = clamp(off / um, 0.0, 1.0);
        let red = vec3<f32>(0.1, 0.026, 0.007) * (0.3 + 0.7 * sq(inner));
        let rim = vec3<f32>(0.01, 0.03, 0.035) * exp(-sq((off - um) / 0.06));
        lit = mix(red, vec3<f32>(1.0), f * f) + rim;
    }
    let toEarth = normalize(-mc);
    let earthLit = 0.5 * (1.0 + dot(s, normalize(mc)));
    let earthshine = vec3<f32>(0.75, 0.85, 1.1) * max(dot(nn, toEarth), 0.0) * earthLit * S.q.w * 0.025;
    let c = vec3<f32>(1.0, 0.96, 0.9) * alb * (shade * 1.6 * lit + earthshine);
    let edge = smoothstep(0.0, 1.5, (R - length(cross(mc, rd))) / (pixAng * hit.x));
    return mix(col, c, edge);
}

// liveMoon.metal:212
@fragment
fn liveMoonFragment(in: VOut) -> @location(0) vec4<f32> {
    var col = vec3<f32>(0.0);
    for (var k = 0; k < clockPasses(); k++) {
        col += clockWeight(k) * liveMoonScene_cloudTex(in, clockTime(k));
    }
    return finalize(col, vec2<u32>(in.pos.xy));
}

