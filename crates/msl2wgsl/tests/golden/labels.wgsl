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

var<private> LB_GLYPH: array<array<u32, 7>, 14> = array<array<u32, 7>, 14>(array<u32, 7>(14u, 17u, 17u, 31u, 17u, 17u, 17u), array<u32, 7>(14u, 17u, 16u, 16u, 16u, 17u, 14u), array<u32, 7>(31u, 16u, 16u, 30u, 16u, 16u, 31u), array<u32, 7>(7u, 2u, 2u, 2u, 2u, 2u, 7u), array<u32, 7>(7u, 2u, 2u, 2u, 2u, 18u, 12u), array<u32, 7>(17u, 27u, 21u, 21u, 17u, 17u, 17u), array<u32, 7>(17u, 17u, 25u, 21u, 19u, 17u, 17u), array<u32, 7>(30u, 17u, 17u, 30u, 16u, 16u, 16u), array<u32, 7>(30u, 17u, 17u, 30u, 20u, 18u, 17u), array<u32, 7>(15u, 16u, 16u, 14u, 1u, 1u, 30u), array<u32, 7>(31u, 4u, 4u, 4u, 4u, 4u, 4u), array<u32, 7>(17u, 17u, 17u, 17u, 17u, 17u, 14u), array<u32, 7>(17u, 17u, 17u, 17u, 17u, 10u, 4u), array<u32, 7>(17u, 17u, 10u, 4u, 4u, 4u, 4u));
var<private> LB_WIDTH: array<u32, 14> = array<u32, 14>(5u, 5u, 5u, 3u, 5u, 5u, 5u, 5u, 5u, 5u, 5u, 5u, 5u, 5u);
var<private> LB_NAME: array<array<u32, 8>, 7> = array<array<u32, 8>, 7>(array<u32, 8>(5u, 2u, 8u, 1u, 11u, 8u, 13u, 255u), array<u32, 8>(12u, 2u, 6u, 11u, 9u, 255u, 255u, 255u), array<u32, 8>(5u, 0u, 8u, 9u, 255u, 255u, 255u, 255u), array<u32, 8>(4u, 11u, 7u, 3u, 10u, 2u, 8u, 255u), array<u32, 8>(9u, 0u, 10u, 11u, 8u, 6u, 255u, 255u), array<u32, 8>(11u, 8u, 0u, 6u, 11u, 9u, 255u, 255u), array<u32, 8>(6u, 2u, 7u, 10u, 11u, 6u, 2u, 255u));

// common.metal:232
@vertex
fn fullscreenVertex(@builtin(vertex_index) vid: u32) -> VOut {
    let p = vec2<f32>(f32((vid << 1u) & 2u), f32(vid & 2u));
    var o: VOut;
    o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

// labels.metal:21
fn lbPixel(name: i32, x: i32, y: i32) -> bool {
    if ((y < 0) || (y > 6) || (x < 0) || (name < 0) || (name > 6)) {
        return false;
    }
    var cursor = 0;
    for (var k = 0; k < 8; k++) {
        let c = LB_NAME[name][k];
        if (c == 255u) {
            return false;
        }
        let w = i32(LB_WIDTH[c]);
        if (x < (cursor + w)) {
            return ((LB_GLYPH[c][y] >> u32(w - 1 - (x - cursor))) & 1u) != 0u;
        }
        cursor += w + 1;
    }
    return false;
}

// labels.metal:36
@fragment
fn labelFragment(in: VOut) -> @location(0) vec4<f32> {
    let p = in.pos.xy;
    var shadow = 0.0;
    for (var i = 0; i < i32(info.x); i++) {
        let L = labels[i];
        let k = L.w;
        let x = i32(floor((p.x - L.x) / k));
        let y = i32(floor((p.y - (L.y - 3.5 * k)) / k));
        if (lbPixel(i32(L.z), x, y)) {
            return vec4<f32>(vec3<f32>(info.y), 1.0);
        }
        if (lbPixel(i32(L.z), x - 1, y - 1)) {
            shadow = info.z;
        }
    }
    if (shadow <= 0.0) {
        discard;
    }
    return vec4<f32>(0.0, 0.0, 0.0, shadow);
}

