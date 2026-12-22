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
        var _t3: f32;
        if (keep > 0.0) {
            _t3 = mix(0.5, noise3(p), keep);
        } else {
            _t3 = 0.5;
        }
        s += a * _t3;
        p = p * 2.03 + 17.1;
        f *= 2.03;
        a *= 0.5;
    }
    return s / 0.9375;
}

// common.metal:201
fn octEncode(n_in: vec3<f32>) -> vec2<f32> {
    var n = n_in;
    n /= abs(n.x) + abs(n.y) + abs(n.z);
    var e = n.xz;
    if (n.y < 0.0) {
        e = (1.0 - abs(e.yx)) * vec2<f32>(select(-1.0, 1.0, e.x >= 0.0), select(-1.0, 1.0, e.y >= 0.0));
    }
    return e;
}

// common.metal:208
fn octDecode(e: vec2<f32>) -> vec3<f32> {
    var n = vec3<f32>(e.x, 1.0 - abs(e.x) - abs(e.y), e.y);
    if (n.y < 0.0) {
        let _t4 = (1.0 - abs(n.zx)) * vec2<f32>(select(-1.0, 1.0, n.x >= 0.0), select(-1.0, 1.0, n.z >= 0.0));
        n = vec3<f32>(_t4.x, n.y, _t4.y);
    }
    return normalize(n);
}

// bake.metal:3
fn cameraRay(gid: vec2<u32>, camPos: ptr<function, vec3<f32>>) -> vec3<f32> {
    let aspect = P.width / P.height;
    var uv = (vec2<f32>(gid) + 0.5) / vec2<f32>(P.width, P.height) * 2.0 - 1.0;
    uv.y = -uv.y;
    uv.x *= aspect;
    let cr = cos(P.roll);
    let sr = sin(P.roll);
    uv = vec2<f32>(cr * uv.x - sr * uv.y, sr * uv.x + cr * uv.y);
    let ce = cos(P.camElev);
    let se = sin(P.camElev);
    (*camPos) = vec3<f32>(0.0, se, -ce) * P.camDist;
    let fwd = normalize(vec3<f32>(P.lookX, P.lookY, 0.0) - (*camPos));
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), fwd));
    let up = cross(fwd, right);
    return normalize(fwd + (uv.x * right + uv.y * up) * P.tanHalfFov);
}

// bake.metal:27
fn recordShell(s: ptr<function, ShellRec>, hp: vec3<f32>, hv: vec3<f32>, R: f32, ev: i32) {
    if ((*s).n >= 2) {
        return;
    }
    let nrm = hp / R;
    let theta = (acos(clamp(nrm.y, -1.0, 1.0)) + 4.0 * f32(min(ev, 5)) + 0.5) / 25.0;
    let phi = atan2(nrm.z, nrm.x) / 6.2831853 + 0.5;
    let d = octEncode(normalize(hv));
    if ((*s).n == 0) {
        let _t7 = vec2<f32>(theta, phi);
        (*s).pos = vec4<f32>(_t7.x, _t7.y, (*s).pos.z, (*s).pos.w);
        let _t8 = d;
        (*s).dir = vec4<f32>(_t8.x, _t8.y, (*s).dir.z, (*s).dir.w);
    } else {
        let _t9 = vec2<f32>(theta, phi);
        (*s).pos = vec4<f32>((*s).pos.x, (*s).pos.y, _t9.x, _t9.y);
        let _t10 = d;
        (*s).dir = vec4<f32>((*s).dir.x, (*s).dir.y, _t10.x, _t10.y);
    }
    (*s).n++;
}

// bake.metal:38
fn writeShells(s0: ShellRec, s1: ShellRec, gid: vec2<u32>) {
    if (P.shells < 0.5) {
        return;
    }
    textureStore(shell0P, vec2<i32>(gid), s0.pos);
    textureStore(shell0D, vec2<i32>(gid), s0.dir);
    textureStore(shell1P, vec2<i32>(gid), s1.pos);
    textureStore(shell1D, vec2<i32>(gid), s1.dir);
}

// bake.metal:52
fn accel(p: vec3<f32>, h2: f32) -> vec3<f32> {
    let r2 = dot(p, p);
    return -1.5 * h2 * p / (r2 * r2 * sqrt(r2));
}

// bake.metal:64
fn tdeStreamRadius(s: f32, drds: ptr<function, f32>) -> f32 {
    let r0 = T.c.x;
    let r1 = T.c.y;
    if (s < 1.0) {
        let k = 1.0 - s;
        (*drds) = -2.4 * (r0 - r1) * pow(max(max(k, 1e-4), 0.0), 1.4);
        return r1 + (r0 - r1) * pow(max(k, 0.0), 2.4);
    }
    (*drds) = -0.07 * r1;
    return r1 * (1.0 - 0.07 * (s - 1.0));
}

// bake.metal:77
fn tdeStream(p: vec3<f32>, sOut: ptr<function, f32>, uOut: ptr<function, f32>) -> f32 {
    let rp = length(p.xz);
    var rel = atan2(p.z, p.x) - T.b.z;
    rel -= 6.2831853 * floor(rel / 6.2831853);
    var best = 0.0;
    for (var k = 0; k < 2; k++) {
        let s = (rel + 6.2831853 * f32(k)) / T.c.z;
        if (s > T.b.w) {
            break;
        }
        var drds: f32;
        let rc = tdeStreamRadius(s, &drds);
        let cosA = inverseSqrt(1.0 + pow(abs(drds / (T.c.z * rc)), 2.0));
        let w = mix(T.d.x, T.d.y, smoothstep(0.0, 1.0, s)) * (1.0 + 0.6 * max(s - 1.0, 0.0));
        let h = w * 0.55;
        let u = (rp - rc) * cosA / w;
        let q = u * u + pow(abs(p.y / h), 2.0);
        if (q > 9.0) {
            continue;
        }
        let along = smoothstep(0.0, 0.04, s) * (1.0 - smoothstep(T.b.w - 0.5, T.b.w, s));
        let d = exp(-q) * along / w;
        if (d > best) {
            best = d;
            (*sOut) = s;
            (*uOut) = u;
        }
    }
    return best;
}

// bake.metal:101
fn tdeJet(p: vec3<f32>, jetLen: f32) -> f32 {
    let ay = abs(p.y);
    let wj = 0.16 + 0.035 * ay;
    let ws = 0.45 + 0.12 * ay;
    let rho2 = dot(p.xz, p.xz);
    let d = exp(-rho2 / (wj * wj)) / wj + 0.35 * exp(-rho2 / (ws * ws)) / ws;
    return d * smoothstep(1.2, 2.6, ay) * exp(-ay / jetLen);
}

// bake.metal:112
fn tdeStarHit(o: vec3<f32>, d: vec3<f32>, len: f32, nOut: ptr<function, vec3<f32>>, mu: ptr<function, f32>) -> f32 {
    let C = T.a.xyz;
    let ax = normalize(-C);
    let ay = vec3<f32>(0.0, 1.0, 0.0);
    let az = cross(ax, ay);
    let lo = vec3<f32>(dot(o - C, ax), dot(o - C, ay), dot(o - C, az));
    let ld = vec3<f32>(dot(d, ax), dot(d, ay), dot(d, az));
    let b = T.a.w * 0.93;
    var bestT = -1.0;
    for (var side = 0; side < 2; side++) {
        let sc = vec3<f32>(select(T.b.y, T.b.x, side == 0), b, b);
        let so = lo / sc;
        let sd = ld / sc;
        let A = dot(sd, sd);
        let B = dot(so, sd);
        let Cc = dot(so, so) - 1.0;
        let disc = B * B - A * Cc;
        if (disc < 0.0) {
            continue;
        }
        let sq = sqrt(disc);
        for (var j = 0; j < 2; j++) {
            let t = (-B + select(sq, -sq, j == 0)) / A;
            if ((t < 0.0) || (t > len)) {
                continue;
            }
            let hp = lo + ld * t;
            if (i32(side == 0) != i32(hp.x >= 0.0)) {
                continue;
            }
            if ((bestT < 0.0) || (t < bestT)) {
                bestT = t;
                (*nOut) = normalize(hp / sc);
                (*mu) = saturate(-dot(normalize(hp / (sc * sc)), ld));
            }
        }
    }
    return bestT;
}

// bake.metal:148
@compute @workgroup_size(8, 8)
fn bakeBlackHole(@builtin(global_invocation_id) gid3: vec3<u32>) {
    let gid = gid3.xy;
    if (gid.x >= u32(P.width) || gid.y >= u32(P.height)) { return; }
    if ((gid.x >= u32(P.width)) || (gid.y >= u32(P.height))) {
        return;
    }
    var camPos: vec3<f32>;
    let dir = cameraRay(gid, &camPos);
    var pos = camPos;
    var vel = dir;
    let h2 = dot(cross(pos, vel), cross(pos, vel));
    var A = vec4<f32>(0.0);
    var B = vec4<f32>(0.0);
    var hits = 0;
    var ev = 0;
    var s0: ShellRec;
    var s1: ShellRec;
    var minR = 1e9;
    var captured = false;
    let gCam = sqrt(1.0 - 1.0 / P.camDist);
    let shells = P.shells > 0.5;
    let tde = T.a.w > 0.0;
    var stream = vec2<f32>(0.0);
    var jets = vec2<f32>(0.0);
    var star = vec4<f32>(0.0, 0.0, -1e3, 0.0);
    var streamS = 0.0;
    var streamU = 0.0;
    var jetY = 0.0;
    let starReach = length(T.a.xyz) + T.b.x + 0.5;
    var hitStar = false;
    let maxSteps = select(1500, 2500, tde);
    for (var i = 0; i < maxSteps; i++) {
        let r = length(pos);
        minR = min(minR, r);
        if (r < 1.0) {
            captured = true;
            break;
        }
        if ((r > (P.camDist * 1.6)) && (dot(pos, vel) > 0.0)) {
            break;
        }
        let dt = clamp(0.03 * r, 0.004, select(1.0, 0.4, tde));
        let a0 = accel(pos, h2);
        let np = pos + vel * dt + 0.5 * a0 * dt * dt;
        let a1 = accel(np, h2);
        let nv = vel + 0.5 * (a0 + a1) * dt;
        let nr = length(np);
        if (tde) {
            let seg = length(np - pos);
            let sd = (np - pos) / seg;
            let toC = T.a.xyz - pos;
            let dc = length(toC - sd * clamp(dot(toC, sd), 0.0, seg));
            star.z = max(star.z, -dc / T.a.w);
            var len = seg;
            if (dc < (T.b.x + 0.05)) {
                var n: vec3<f32>;
                var mu: f32;
                let th = tdeStarHit(pos, sd, seg, &n, &mu);
                if (th >= 0.0) {
                    let _t11 = ev;
                    ev++;
                    star = vec4<f32>(octEncode(n), mu, f32(min(_t11, 5)) + 1.0);
                    hitStar = true;
                    len = th;
                }
            }
            let nearPlane = (min(abs(pos.y), abs(np.y)) < 2.0) || ((pos.y * np.y) < 0.0);
            let streamZone = nearPlane && (max(r, nr) > (T.c.y * 0.75 - 1.0)) && (min(r, nr) < starReach);
            let jetZone = min(length(pos.xz), length(np.xz)) < (2.5 + 0.06 * max(abs(pos.y), abs(np.y)));
            if (streamZone || jetZone) {
                let dl = len / 3.0;
                for (var k = 0; k < 3; k++) {
                    let q = pos + sd * (dl * (f32(k) + 0.5));
                    if (streamZone) {
                        var s = 0.0;
                        var u = 0.0;
                        let dens = tdeStream(q, &s, &u) * dl;
                        if (hits == 0) {
                            stream.x += dens;
                        } else {
                            stream.y += dens;
                        }
                        streamS += dens * s;
                        streamU += dens * u;
                    }
                    if (jetZone) {
                        let dens = tdeJet(q, 6.0) * dl;
                        if (hits == 0) {
                            jets.x += dens;
                        } else {
                            jets.y += dens;
                        }
                        jetY += dens * abs(q.y);
                    }
                }
            }
            if (hitStar) {
                break;
            }
        }
        if (shells && (((r - P.shellR0) * (nr - P.shellR0)) < 0.0)) {
            let t = (r - P.shellR0) / (r - nr);
            let _t12 = ev;
            ev++;
            recordShell(&s0, mix(pos, np, t), mix(vel, nv, t), P.shellR0, _t12);
        }
        if (shells && (((r - P.shellR1) * (nr - P.shellR1)) < 0.0)) {
            let t = (r - P.shellR1) / (r - nr);
            let _t13 = ev;
            ev++;
            recordShell(&s1, mix(pos, np, t), mix(vel, nv, t), P.shellR1, _t13);
        }
        if (((pos.y * np.y) < 0.0) && (hits < 2)) {
            let t = pos.y / (pos.y - np.y);
            let hp = mix(pos, np, t);
            let rh = length(hp.xz);
            if ((rh > (P.diskIn * 0.85)) && (rh < (P.diskOut * 1.1))) {
                let phi = atan2(hp.z, hp.x);
                let beta = min(sqrt(0.5 / max(rh - 1.0, 0.05)), 0.95);
                let gam = inverseSqrt(1.0 - beta * beta);
                let tang = vec3<f32>(-sin(phi), 0.0, cos(phi));
                var k = -normalize(mix(vel, nv, t));
                let dop = 1.0 / (gam * (1.0 - beta * dot(tang, k)));
                let g = dop * sqrt(max(1.0 - 1.0 / rh, 0.0)) / gCam;
                let _t14 = ev;
                ev++;
                let h = vec4<f32>(rh, phi, g, f32(_t14) + 1.0);
                if (hits == 0) {
                    A = h;
                } else {
                    B = h;
                }
                hits++;
            }
        }
        pos = np;
        vel = nv;
    }
    textureStore(hitA, vec2<i32>(gid), A);
    textureStore(hitB, vec2<i32>(gid), B);
    writeShells(s0, s1, gid);
    textureStore(dirTex, vec2<i32>(gid), vec4<f32>(octEncode(normalize(vel)), 0.0, 0.0));
    if (tde) {
        let sc = stream.x + stream.y;
        let jc = jets.x + jets.y;
        textureStore(shell0P, vec2<i32>(gid), vec4<f32>(stream, select(0.0, streamS / sc, sc > 0.0), select(0.0, streamU / sc, sc > 0.0)));
        textureStore(shell1P, vec2<i32>(gid), star);
        textureStore(infoTex, vec2<i32>(gid), vec4<f32>(select(select(minR, 0.0, captured), 0.5, hitStar), jets, select(0.0, jetY / jc, jc > 0.0)));
    } else {
        textureStore(infoTex, vec2<i32>(gid), vec4<f32>(select(minR, 0.0, captured)));
    }
}

// bake.metal:281
@compute @workgroup_size(8, 8)
fn bakeWormhole(@builtin(global_invocation_id) gid3: vec3<u32>) {
    let gid = gid3.xy;
    if (gid.x >= u32(P.width) || gid.y >= u32(P.height)) { return; }
    if ((gid.x >= u32(P.width)) || (gid.y >= u32(P.height))) {
        return;
    }
    var camPos: vec3<f32>;
    let d = cameraRay(gid, &camPos);
    let b0 = P.throat;
    let D = P.camDist;
    let e1 = camPos / D;
    let cosA = dot(d, e1);
    let perp = d - e1 * cosA;
    let sinA = length(perp);
    let e2 = select(normalize(cross(e1, vec3<f32>(1.0, 0.0, 0.0))), perp / sinA, sinA > 1e-6);
    let B = D * sinA;
    var l = sqrt(max(D * D - b0 * b0, 0.0));
    var p = cosA;
    var phi = 0.0;
    var ev = 0;
    var s0: ShellRec;
    var s1: ShellRec;
    for (var i = 0; i < 2500; i++) {
        let r = sqrt(b0 * b0 + l * l);
        if ((abs(l) > (D * 3.0)) && ((l * p) > 0.0)) {
            break;
        }
        let ds = clamp(0.02 * r, 0.005, 1.0);
        let a0 = B * B * l / (r * r * r * r);
        let nl = l + p * ds + 0.5 * a0 * ds * ds;
        let nr = sqrt(b0 * b0 + nl * nl);
        let a1 = B * B * nl / (nr * nr * nr * nr);
        let np = p + 0.5 * (a0 + a1) * ds;
        let nphi = phi + 0.5 * (B / (r * r) + B / (nr * nr)) * ds;
        if ((P.shells > 0.5) && (l > 0.0) && (nl > 0.0)) {
            for (var k = 0; k < 2; k++) {
                let R = select(P.shellR1, P.shellR0, k == 0);
                if (((r - R) * (nr - R)) < 0.0) {
                    let t = (r - R) / (r - nr);
                    let lt = mix(l, nl, t);
                    let pt = mix(p, np, t);
                    let ph = mix(phi, nphi, t);
                    let radial = cos(ph) * e1 + sin(ph) * e2;
                    let tang = -sin(ph) * e1 + cos(ph) * e2;
                    let hv = lt / R * pt * radial + B / R * tang;
                    if (k == 0) {
                        let _t5 = ev;
                        ev++;
                        recordShell(&s0, R * radial, hv, R, _t5);
                    } else {
                        let _t6 = ev;
                        ev++;
                        recordShell(&s1, R * radial, hv, R, _t6);
                    }
                }
            }
        }
        l = nl;
        p = np;
        phi = nphi;
    }
    let r = sqrt(b0 * b0 + l * l);
    let radial = cos(phi) * e1 + sin(phi) * e2;
    let tang = -sin(phi) * e1 + cos(phi) * e2;
    let outDir = normalize(l / r * p * radial + B / r * tang);
    let far = l < 0.0;
    writeShells(s0, s1, gid);
    textureStore(dirTex, vec2<i32>(gid), vec4<f32>(octEncode(outDir), 0.0, 0.0));
    textureStore(infoTex, vec2<i32>(gid), vec4<f32>(select(1.0, -1.0, far) * (B / b0 + 0.001)));
}

// bake.metal:342
@compute @workgroup_size(8, 8)
fn bakeFlat(@builtin(global_invocation_id) gid3: vec3<u32>) {
    let gid = gid3.xy;
    if (gid.x >= u32(P.width) || gid.y >= u32(P.height)) { return; }
    if ((gid.x >= u32(P.width)) || (gid.y >= u32(P.height))) {
        return;
    }
    var camPos: vec3<f32>;
    let d = cameraRay(gid, &camPos);
    textureStore(dirTex, vec2<i32>(gid), vec4<f32>(octEncode(d), 0.0, 0.0));
}

// sky.metal:9
fn seededSky(d: vec3<f32>, s: f32) -> vec3<f32> {
    if (s == 0.0) {
        return d;
    }
    let q = vec3<f32>(s * 0.0137, s * 0.0291 + 3.1, 7.7);
    let h = vec3<f32>(hash13(q), hash13(q + 19.1), hash13(q + 37.3));
    let axis = normalize(h - 0.5 + vec3<f32>(1e-3, 0.0, 0.0));
    let a = 0.6 + 5.0 * fract(h.x * 7.13 + h.y * 3.71);
    let c = cos(a);
    let sn = sin(a);
    return d * c + cross(axis, d) * sn + axis * dot(axis, d) * (1.0 - c);
}

// sky.metal:19
fn skyScalars(d0: vec3<f32>, fp: f32, seed: f32, id: ptr<function, f32>) -> vec4<f32> {
    let d = seededSky(d0, P.skySeed);
    let pixelAngle = 2.0 * P.tanHalfFov / P.height;
    let k = max(fp / pixelAngle, 1.0);
    let cells = 0.9 / pixelAngle;
    let p = d * cells;
    let c = floor(p) + seed * 131.0;
    let h = hash13(c);
    var band = 0.0;
    var dust = 0.0;
    if ((P.milkyWay > 0.5) && (seed == 0.0)) {
        let lat = dot(d0, normalize(vec3<f32>(0.42, 0.9, 0.08)));
        let wobble = 0.05 * (fbmLOD(d * 3.0 + 11.0, fp * 3.0) - 0.5);
        band = exp(-pow(abs((lat + wobble) / 0.09), 2.0));
        dust = smoothstep(0.42, 0.72, fbmLOD(d * 7.0 + 4.0, fp * 7.0)) * exp(-pow(abs((lat + wobble * 1.5) / 0.035), 2.0));
    }
    let density = P.starDensity * select(1.0, 3.0, seed > 0.0);
    let thresh = 1.0 - 0.01 * density * (1.0 + 4.0 * band * (1.0 - dust));
    var bright = 0.0;
    var tint = 0.0;
    (*id) = 0.0;
    if (h > thresh) {
        let center = floor(p) + 0.5 + (vec3<f32>(hash13(c + 3.1), hash13(c + 7.7), hash13(c + 11.3)) - 0.5) * 0.5;
        if (distance(p, center) < 0.42) {
            let b = (h - thresh) / (1.0 - thresh);
            bright = (0.12 + 1.3 * b * b * b) / (k * k);
            tint = hash13(c + 17.0);
            (*id) = 0.001 + 0.999 * hash13(c + 29.0);
        }
    }
    bright += 0.0015 * P.starDensity * smoothstep(1.5, 4.0, k);
    if ((P.galaxies > 0.5) && ((*id) == 0.0) && (k < 2.0)) {
        let gcells = cells / 30.0;
        let g = floor(d * gcells);
        let gh = hash13(g + 71.0 + seed);
        if (gh > 0.992) {
            let gc = normalize(g + 0.5 + (vec3<f32>(hash13(g + 1.0), hash13(g + 2.0), hash13(g + 3.0)) - 0.5) * 0.6);
            let t1 = normalize(cross(gc, vec3<f32>(0.3, 1.0, 0.1)));
            let t2 = cross(gc, t1);
            var q = vec2<f32>(dot(d, t1), dot(d, t2)) / (pixelAngle * (2.0 + 3.0 * hash13(g + 5.0)));
            let ang = hash13(g + 6.0) * 6.283;
            q = vec2<f32>(cos(ang) * q.x - sin(ang) * q.y, sin(ang) * q.x + cos(ang) * q.y);
            q.y /= 0.35 + 0.6 * hash13(g + 7.0);
            let r = length(q);
            let arms = 0.6 + 0.4 * cos(2.0 * (atan2(q.y, q.x) - log(r + 0.05) * 2.5));
            let gal = exp(-r * r * 2.0) * (0.35 + 0.65 * arms * smoothstep(0.1, 0.6, r)) + exp(-r * r * 30.0) * 0.6;
            if ((gal > 0.02) && (dot(d, gc) > 0.0)) {
                bright = gal * (0.2 + 0.25 * gh);
                tint = 1.0 + hash13(g + 9.0);
            }
        }
    }
    var nA = smoothstep(0.50, 0.90, fbmLOD(d * 2.2 + 5.0 + seed * 7.0, fp * 2.2));
    var nB = smoothstep(0.65, 0.95, fbmLOD(d * 4.5 - 3.0 + seed * 7.0, fp * 4.5));
    let clouds = 0.55 + 0.45 * fbmLOD(d * 9.0 - 2.0, fp * 9.0);
    nA += band * clouds * (1.0 - dust) * 0.35;
    nB += band * band * clouds * (1.0 - dust) * 0.6;
    bright *= 1.0 - 0.8 * dust;
    return vec4<f32>(bright, tint, nA, nB);
}

// sky.metal:81
fn farSkyScalars(d: vec3<f32>, fp: f32, galaxyDir: vec3<f32>, id: ptr<function, f32>) -> vec4<f32> {
    var s = skyScalars(d, fp, 3.0, id);
    let t1 = normalize(cross(galaxyDir, vec3<f32>(0.2, 1.0, 0.0)));
    let t2 = cross(galaxyDir, t1);
    var q = vec2<f32>(dot(d, t1), dot(d, t2)) / 0.55;
    q = vec2<f32>(0.8 * q.x - 0.6 * q.y, 0.6 * q.x + 0.8 * q.y);
    q.y /= 0.38;
    let fq = fp / 0.55 / 0.38;
    let r = length(q);
    let th = atan2(q.y, q.x);
    var arms = smoothstep(0.1, 1.0, cos(2.0 * (th - log(r + 0.02) * 1.3)));
    arms = mix(0.35, arms, 1.0 - smoothstep(0.3, 1.0, fq * 6.0 / (r + 0.05)));
    let clumps = fbmLOD(vec3<f32>(q * 4.0, 1.0), fq * 4.0);
    let gal = select(0.0, 1.0, dot(d, galaxyDir) > 0.0);
    let core = exp(-r * r * 14.0) * 3.0 * gal;
    let lane = 1.0 - 0.75 * smoothstep(0.55, 0.8, fbmLOD(vec3<f32>(q * 2.5, 7.0), fq * 2.5)) * exp(-pow(abs(q.y * 3.0), 2.0));
    let armDensity = exp(-r * 1.1) * arms * (0.3 + clumps) * gal * smoothstep(3.5, 2.0, r) * lane;
    s.z = saturate(s.z * 0.7 + 0.08 * fbmLOD(d * 1.3, fp * 1.3)) + armDensity * 0.5;
    s.w = saturate(s.w * 0.9) + armDensity * 0.7;
    let glowAmt = core * 0.6 + armDensity * 0.12;
    if (glowAmt > s.x) {
        s.x = glowAmt;
        s.y = 1.0;
    }
    return s;
}

// sky.metal:107
fn hasSky(info: f32) -> bool {
    return (P.lensing < 0.5) || (P.lensing > 1.5) || (info >= 1.0);
}

// sky.metal:108
fn sameSide(a: f32, b: f32) -> bool {
    return i32(a < 0.0) == i32(b < 0.0);
}

// sky.metal:112
fn skyDir_skyDirIn(g: vec2<u32>) -> vec3<f32> {
    if (P.lensing < 0.5) {
        var camPos: vec3<f32>;
        return cameraRay(g, &camPos);
    }
    return octDecode(textureLoad(skyDirIn, vec2<i32>(g), 0).xy);
}

// sky.metal:120
@compute @workgroup_size(8, 8)
fn skyPass(@builtin(global_invocation_id) gid3: vec3<u32>) {
    let gid = gid3.xy;
    let W = u32(P.width);
    let H = u32(P.height);
    if ((gid.x >= W) || (gid.y >= H)) {
        return;
    }
    let lensed = P.lensing > 0.5;
    var _t1: f32;
    if (lensed) {
        _t1 = textureLoad(skyInfoIn, vec2<i32>(gid), 0).x;
    } else {
        _t1 = 1000.0;
    }
    let info = _t1;
    if (!hasSky(info)) {
        textureStore(skyOut, vec2<i32>(gid), vec4<f32>(0.0));
        textureStore(idOut, vec2<i32>(gid), vec4<u32>(0u));
        return;
    }
    let d = skyDir_skyDirIn(gid);
    let pixelAngle = 2.0 * P.tanHalfFov / P.height;
    var fp = pixelAngle;
    var nb = array<vec2<u32>, 4>(vec2<u32>(min(gid.x + 1u, W - 1u), gid.y), vec2<u32>(select(0u, gid.x - 1u, gid.x > 0u), gid.y), vec2<u32>(gid.x, min(gid.y + 1u, H - 1u)), vec2<u32>(gid.x, select(0u, gid.y - 1u, gid.y > 0u)));
    for (var i = 0; i < 4; i++) {
        var _t2: f32;
        if (lensed) {
            _t2 = textureLoad(skyInfoIn, vec2<i32>(nb[i]), 0).x;
        } else {
            _t2 = 1000.0;
        }
        let infoN = _t2;
        if (!hasSky(infoN) || !sameSide(info, infoN)) {
            continue;
        }
        fp = max(fp, length(skyDir_skyDirIn(nb[i]) - d));
    }
    var id = 0.0;
    var sky: vec4<f32>;
    if ((P.lensing > 1.5) && (info < 0.0)) {
        let ce = cos(P.camElev);
        let se = sin(P.camElev);
        let e1 = vec3<f32>(0.0, se, -ce);
        sky = farSkyScalars(d, fp, normalize(e1 + vec3<f32>(0.06, 0.08, 0.0)), &id);
    } else {
        sky = skyScalars(d, fp, 0.0, &id);
    }
    textureStore(skyOut, vec2<i32>(gid), sky);
    textureStore(idOut, vec2<i32>(gid), vec4<u32>(select(0u, 1u + u32(floor(id * 4094.0)), id > 0.0)));
}

// nebula.metal:3
fn fbmN(p_in: vec3<f32>, octaves: i32) -> f32 {
    var p = p_in;
    var sum = 0.0;
    var amp = 0.5;
    var norm = 0.0;
    for (var i = 0; i < octaves; i++) {
        sum += amp * noise3(p);
        norm += amp;
        p = p * 2.03 + 17.1;
        amp *= 0.5;
    }
    return sum / norm;
}

// nebula.metal:14
fn sdCapsule(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = saturate(dot(pa, ba) / dot(ba, ba));
    return length(pa - ba * h) - r;
}

// nebula.metal:20
fn sdEllipse(p: vec2<f32>, c: vec2<f32>, radii: vec2<f32>, angle: f32) -> f32 {
    var d = p - c;
    let cs = cos(angle);
    let sn = sin(angle);
    d = vec2<f32>(cs * d.x + sn * d.y, -sn * d.x + cs * d.y);
    return (length(d / radii) - 1.0) * min(radii.x, radii.y);
}

// nebula.metal:28
fn dustShape(xy: vec2<f32>, type_: i32, seed: f32) -> f32 {
    if (type_ == 3) {
        var d = 1e3;
        let count = 2 + i32(hash13(vec3<f32>(seed, 0.0, 9.0)) * 2.99);
        for (var i = 0; i < 4; i++) {
            if (i >= count) {
                break;
            }
            let fi = f32(i);
            let cx = -9.0 + 18.0 * (fi + 0.5) / f32(count) + (hash13(vec3<f32>(seed, fi, 1.0)) - 0.5) * 3.0;
            let top = -1.0 + 7.5 * hash13(vec3<f32>(seed, fi, 2.0));
            let lean = (hash13(vec3<f32>(seed, fi, 3.0)) - 0.5) * 0.35;
            let w0 = 1.6 + 1.1 * hash13(vec3<f32>(seed, fi, 4.0));
            let base = vec2<f32>(cx - lean * 14.0, -14.0);
            let tip = vec2<f32>(cx, top);
            let h = saturate((xy.y - base.y) / (tip.y - base.y));
            var col = sdCapsule(xy, base, tip, mix(w0, w0 * 0.45, h));
            for (var k = 0; k < 2; k++) {
                let fk = f32(k);
                let fbase = mix(base, tip, 0.75 + 0.1 * fk) + vec2<f32>((fk - 0.5) * w0 * 0.7, 0.0);
                let ftip = fbase + vec2<f32>((hash13(vec3<f32>(seed, fi, 5.0 + fk)) - 0.5) * 2.0, 1.5 + 1.5 * hash13(vec3<f32>(seed, fi, 7.0 + fk)));
                col = min(col, sdCapsule(xy, fbase, ftip, 0.25 + 0.15 * hash13(vec3<f32>(seed, fi, 9.0 + fk))));
            }
            d = min(d, col);
        }
        return d;
    }
    let bank = xy.y - (-4.0 + 1.6 * (fbmN(vec3<f32>(xy.x * 0.12, 0.0, seed), 4) - 0.5) * 2.0);
    let hx = (hash13(vec3<f32>(seed, 1.0, 1.0)) - 0.5) * 8.0;
    let dir = select(1.0, -1.0, hash13(vec3<f32>(seed, 2.0, 1.0)) < 0.5);
    let hy = 1.5 + 2.5 * hash13(vec3<f32>(seed, 3.0, 1.0));
    let neck = sdCapsule(xy, vec2<f32>(hx - dir * 0.6, -4.5), vec2<f32>(hx + dir * 0.4, hy - 1.0), 1.15);
    let head = sdEllipse(xy, vec2<f32>(hx + dir * 1.1, hy), vec2<f32>(1.9, 1.2), dir * 0.35);
    let snout = sdEllipse(xy, vec2<f32>(hx + dir * 2.7, hy - 0.9), vec2<f32>(1.0, 0.75), dir * 0.9);
    let ear = sdCapsule(xy, vec2<f32>(hx + dir * 0.2, hy + 0.6), vec2<f32>(hx - dir * 0.3, hy + 1.9), 0.3);
    var k = 0.6;
    var d = neck;
    for (var i = 0; i < 3; i++) {
        let o = select(select(ear, snout, i == 1), head, i == 0);
        let hh = saturate(0.5 + 0.5 * (o - d) / k);
        d = mix(o, d, hh) - k * hh * (1.0 - hh);
    }
    return min(min(d, bank), 1e3);
}

// nebula.metal:75
fn nebulaSample(p: vec3<f32>, type_: i32, seed: f32, k: f32, em: ptr<function, vec3<f32>>, dust: ptr<function, f32>) {
    let sd = vec3<f32>(seed * 17.3, seed * 5.1, seed * 11.7);
    let r = length(p);
    (*em) = vec3<f32>(0.0);
    (*dust) = 0.0;
    if (type_ == 0) {
        let q = p * 0.11 + sd;
        let warp = vec3<f32>(fbmN(q, 4), fbmN(q + 5.2, 4), fbmN(q - 3.7, 4)) - 0.5;
        let qf = q + vec3<f32>(0.0, 0.0, k * 0.25);
        let env = exp(-dot(p, p) / 60.0) * smoothstep(12.0, 7.0, r);
        let ridge = 1.0 - abs(2.0 * fbmN(qf * 1.6 + warp * 1.6, 6) - 1.0);
        let glow = fbmN(qf * 1.2 + warp, 5);
        (*em).x = (pow(abs(ridge), 4.0) * 2.5 + smoothstep(0.45, 0.8, glow) * 1.2) * env;
        (*em).y = smoothstep(0.5, 0.85, fbmN(qf * 2.0 + 4.0 + warp, 5)) * exp(-dot(p, p) / 25.0) * 2.4;
        (*em).z = pow(abs(1.0 - abs(2.0 * fbmN(qf * 2.4 - 2.0 + warp, 6) - 1.0)), 6.0) * env * 2.0;
        let lanes = fbmN(q * 2.2 + 9.0 + warp * 1.2, 6);
        (*dust) = smoothstep(0.54, 0.58, lanes) * env * 6.0;
        (*em).x += exp(-pow(abs((lanes - 0.54) / 0.02), 2.0)) * env * 2.5;
    } else if (type_ == 1) {
        let axis = normalize(vec3<f32>(0.35 + 0.3 * hash13(sd), 1.0, 0.25));
        let ct = dot(p / max(r, 1e-3), axis);
        let R = 4.2 * (1.0 + 0.9 * pow(abs(abs(ct)), 4.0)) * (0.9 + 0.2 * hash13(sd + 2.0));
        let fil = 0.45 + 0.9 * fbm(p * 0.65 + sd + vec3<f32>(k * 0.3, 0.0, 0.0));
        let shell = exp(-pow(abs((r - R) / 0.85), 2.0));
        (*em).x = shell * fil * 1.4 + exp(-r / 5.5) * 0.04 * smoothstep(12.0, 8.0, r);
        (*em).y = exp(-pow(abs(r / (R * 0.8)), 2.0)) * 0.55 * (0.6 + 0.6 * fil);
        (*em).z = exp(-pow(abs((r - R * 1.08) / 0.5), 2.0)) * fil * 0.7;
        (*dust) = smoothstep(0.72, 0.86, fbm(p * 1.4 + sd + 4.0)) * shell * 3.0;
    } else if (type_ == 2) {
        let shellR = 7.0 + (fbm(p * 0.18 + sd) - 0.5) * 3.5;
        let shell = exp(-pow(abs((r - shellR) / 0.7), 2.0));
        let ridge = 1.0 - abs(2.0 * fbm(p * 0.38 + sd + vec3<f32>(0.0, k * 0.25, 0.0)) - 1.0);
        let ridge2 = 1.0 - abs(2.0 * fbm(p * 0.55 + sd + 3.0) - 1.0);
        (*em).x = shell * pow(abs(ridge), 4.0) * 2.2;
        (*em).y = shell * pow(max(ridge2, 0.0), 5.0) * 1.8;
        (*em).z = shell * pow(abs(ridge), 6.0) * 0.8;
    }
}

// nebula.metal:118
fn nebulaLayers(camPos: vec3<f32>, d: vec3<f32>, type_: i32, seed: f32, k: f32) -> vec4<f32> {
    let sd = vec3<f32>(seed * 17.3, seed * 5.1, seed * 11.7);
    let tw = (8.0 - camPos.z) / d.z;
    let w = (camPos + d * tw).xy;
    let qw = vec3<f32>(w.x * 0.22, w.y * select(0.12, 0.05, type_ == 4), seed) + sd + vec3<f32>(0.0, k * 0.15, 0.0);
    let clouds = fbmN(qw, 7);
    let wisps = pow(abs(1.0 - abs(2.0 * fbmN(qw * 1.8 + 3.0, 7) - 1.0)), 6.0);
    let topLight = smoothstep(-16.0, 10.0, w.y);
    var wall: vec3<f32>;
    wall.x = (0.05 + 1.3 * pow(abs(smoothstep(0.42, 0.82, clouds)), 2.0) + 0.12 * wisps) * (0.12 + 1.1 * topLight * topLight);
    wall.y = pow(max(smoothstep(0.45, 0.8, fbmN(qw * 1.3 + 6.0, 6)), 0.0), 1.4) * pow(abs(topLight), 2.0) * select(0.6, 2.0, type_ == 3);
    wall.z = wisps * 0.12 + pow(abs(smoothstep(0.55, 0.85, clouds)), 2.0) * 0.35;
    let wallT = 1.0 - saturate(dot(wall, vec3<f32>(0.5)));
    let t0 = -camPos.z / d.z;
    let xy = (camPos + d * t0).xy;
    let edgeNoise = (fbmN(vec3<f32>(xy * 0.9, seed) + sd, 7) - 0.5) * 1.0 + (fbmN(vec3<f32>(xy * 4.0, seed + 3.0), 5) - 0.5) * 0.3;
    let sdf = dustShape(xy, type_, seed) + edgeNoise;
    let alpha = smoothstep(0.06, -0.06, sdf);
    let up = dustShape(xy + vec2<f32>(0.0, 0.4), type_, seed) + edgeNoise;
    let lit = saturate((up - sdf) * 2.5 + 0.15);
    let rim = exp(-pow(abs(sdf / 0.1), 2.0)) * lit;
    let haze = exp(-max(sdf, 0.0) / 0.5) * step(0.0, sdf) * 0.12;
    let seep = exp(min(sdf, 0.0) / 0.5) * step(sdf, 0.0) * lit * 0.12 * (0.6 + 0.8 * fbmN(vec3<f32>(xy * 1.5, seed + 9.0), 5));
    var em = wall * (1.0 - alpha) * 0.4;
    em += vec3<f32>(1.6, select(0.35, 1.2, type_ == 3), 0.3) * rim + vec3<f32>(1.0, 0.4, 0.2) * haze + vec3<f32>(1.0, 0.3, 0.2) * seep;
    return vec4<f32>(em, wallT * (1.0 - alpha));
}

// nebula.metal:153
@compute @workgroup_size(8, 8)
fn bakeNebula(@builtin(global_invocation_id) gid3: vec3<u32>) {
    let gid = gid3.xy;
    if (gid.x >= u32(P.width) || gid.y >= u32(P.height)) { return; }
    if ((gid.x >= u32(P.width)) || (gid.y >= u32(P.height))) {
        return;
    }
    var camPos: vec3<f32>;
    let d = cameraRay(gid, &camPos);
    let type_ = i32(P.nebulaType);
    let seed = P.nebulaSeed;
    let tc = -dot(camPos, d);
    let dmin = length(camPos + d * tc);
    let Rv = select(13.0, 1e4, type_ >= 3);
    var outs = array<vec4<f32>, 2>(vec4<f32>(0.0, 0.0, 0.0, 1.0), vec4<f32>(0.0, 0.0, 0.0, 1.0));
    if (dmin < Rv) {
        let half_ = sqrt(Rv * Rv - dmin * dmin);
        let N = 88;
        let dt = 2.0 * half_ / f32(N);
        for (var k = 0; k < 2; k++) {
            if (type_ >= 3) {
                outs[k] = nebulaLayers(camPos, d, type_, seed, f32(k));
                continue;
            }
            var col = vec3<f32>(0.0);
            var T = 1.0;
            let jitter = hash13(vec3<f32>(vec2<f32>(gid), 3.0));
            for (var i = 0; i < N; i++) {
                let x = camPos + d * (tc - half_ + (f32(i) + jitter) * dt);
                var em: vec3<f32>;
                var dust: f32;
                nebulaSample(x, type_, seed, f32(k), &em, &dust);
                col += T * em * dt * 0.08;
                T *= exp(-dust * dt * 0.35);
                if (T < 0.01) {
                    break;
                }
            }
            outs[k] = vec4<f32>(col, T);
        }
    }
    textureStore(hitA, vec2<i32>(gid), outs[0]);
    textureStore(hitB, vec2<i32>(gid), outs[1]);
    textureStore(dirTex, vec2<i32>(gid), vec4<f32>(octEncode(d), 0.0, 0.0));
}

