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

// common.metal:386
fn brightPart(col: vec3<f32>) -> vec3<f32> {
    var x = max(col, vec3<f32>(0.0)) * F.exposure;
    let l = dot(x, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (l > 2.5) {
        x *= 2.5 / l;
    }
    let lum = 1.0 - exp(-min(l, 2.5));
    return x * smoothstep(F.bloom.y, F.bloom.y + 0.3, lum);
}

// common.metal:397
@compute @workgroup_size(8, 8)
fn bloomBright(@builtin(global_invocation_id) gid3: vec3<u32>) {
    let gid = gid3.xy;
    if ((gid.x >= textureDimensions(dst).x) || (gid.y >= textureDimensions(dst).y)) {
        return;
    }
    let size = vec2<u32>(textureDimensions(hdr).x, textureDimensions(hdr).y);
    var sum = vec3<f32>(0.0);
    var wsum = 0.0;
    for (var y = 0u; y < 4u; y++) {
        for (var x = 0u; x < 4u; x++) {
            let q = min(gid * 4u + vec2<u32>(x, y), size - 1u);
            let b = brightPart(textureLoad(hdr, vec2<i32>(q), 0).rgb);
            let w = 1.0 / (1.0 + dot(b, vec3<f32>(0.2126, 0.7152, 0.0722)));
            sum += b * w;
            wsum += w;
        }
    }
    textureStore(dst, vec2<i32>(gid), vec4<f32>(sum / wsum, 1.0));
}

// common.metal:420
@compute @workgroup_size(8, 8)
fn bloomDown(@builtin(global_invocation_id) gid3: vec3<u32>) {
    let gid = gid3.xy;
    if ((gid.x >= textureDimensions(dst).x) || (gid.y >= textureDimensions(dst).y)) {
        return;
    }
    let c = vec2<f32>(gid) * 2.0 + 1.0;
    let sum = textureSampleLevel(src, linearClamp, (c + vec2<f32>(-1.0, -1.0)) / vec2<f32>(textureDimensions(src)), 0.0).rgb + textureSampleLevel(src, linearClamp, (c + vec2<f32>(1.0, -1.0)) / vec2<f32>(textureDimensions(src)), 0.0).rgb + textureSampleLevel(src, linearClamp, (c + vec2<f32>(-1.0, 1.0)) / vec2<f32>(textureDimensions(src)), 0.0).rgb + textureSampleLevel(src, linearClamp, (c + vec2<f32>(1.0, 1.0)) / vec2<f32>(textureDimensions(src)), 0.0).rgb;
    textureStore(dst, vec2<i32>(gid), vec4<f32>(sum * 0.25, 1.0));
}

// common.metal:433
@compute @workgroup_size(8, 8)
fn bloomBlur(@builtin(global_invocation_id) gid3: vec3<u32>) {
    let gid = gid3.xy;
    if ((gid.x >= textureDimensions(dst).x) || (gid.y >= textureDimensions(dst).y)) {
        return;
    }
    let sigma = max(B.z, 0.5);
    let step_ = sigma / 3.0;
    let c = vec2<f32>(gid) + 0.5;
    var sum = vec3<f32>(0.0);
    var wsum = 0.0;
    for (var i = -8; i <= 8; i++) {
        let o = f32(i) * step_;
        let w = exp(-0.5 * o * o / (sigma * sigma));
        sum += textureSampleLevel(src, linearClamp, (c + B.xy * o) / vec2<f32>(textureDimensions(src)), 0.0).rgb * w;
        wsum += w;
    }
    textureStore(dst, vec2<i32>(gid), vec4<f32>(sum / wsum, 1.0));
}

// common.metal:456
fn smoothGlow_glow(pos: vec2<f32>) -> vec3<f32> {
    let tc = pos - 0.5;
    let i = floor(tc);
    let f = tc - i;
    let w0 = (1.0 - f) * (1.0 - f) * (1.0 - f) / 6.0;
    let w1 = (4.0 - 6.0 * f * f + 3.0 * f * f * f) / 6.0;
    let w3 = f * f * f / 6.0;
    let w2 = 1.0 - w0 - w1 - w3;
    let g0 = w0 + w1;
    let g1 = w2 + w3;
    let p0 = i - 0.5 + w1 / g0;
    let p1 = i + 1.5 + w3 / g1;
    return g0.y * (g0.x * textureSampleLevel(glow, linearClamp, vec2<f32>(p0.x, p0.y) / vec2<f32>(textureDimensions(glow)), 0.0).rgb + g1.x * textureSampleLevel(glow, linearClamp, vec2<f32>(p1.x, p0.y) / vec2<f32>(textureDimensions(glow)), 0.0).rgb) + g1.y * (g0.x * textureSampleLevel(glow, linearClamp, vec2<f32>(p0.x, p1.y) / vec2<f32>(textureDimensions(glow)), 0.0).rgb + g1.x * textureSampleLevel(glow, linearClamp, vec2<f32>(p1.x, p1.y) / vec2<f32>(textureDimensions(glow)), 0.0).rgb);
}

// common.metal:470
@fragment
fn imageFragment(in: VOut) -> @location(0) vec4<f32> {
    let p = vec2<u32>(in.pos.xy);
    let x = max(textureLoad(hdr, vec2<i32>(p), 0).rgb, vec3<f32>(0.0)) * F.exposure + smoothGlow_glow((vec2<f32>(p) + 0.5) * F.bloom.w) * F.bloom.x;
    return quantized(toneMapped(x, p), p);
}

