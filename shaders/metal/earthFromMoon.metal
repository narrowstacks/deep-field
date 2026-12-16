// ---------- per-frame: Earth from the Moon ----------
// Live Earth's Earth, seen from the top of Malapert Mountain near the Moon's south pole, over the
// gray hills and craters round it. The sky (Earth, its air, the sun, the real stars and planets)
// is Live Earth's leView, from the summit's place in Earth-fixed coordinates
// (crates/core/src/scenes/earth_from_moon.rs works out the place, the view and the framing). The
// ground is a height field in km round the summit, x east, y north, z up, made up for the
// look: the real peak's height and shape, with made-up craters.
//
// Live Earth's slots, as liveEarth.metal lists them, except:
// S.a = the summit (xyz, Earth radii), the view's field of view against the bake's (w)
// S.b, S.c = the view's right and up, scaled by S.a.w; S.d its forward
// S.e.w = 1, S.f.w = 0: the sun always draws (the ground hides it), the Moon doesn't
// S.q = the summit's up (xyz), earthshine (w)
// S.r = the summit's north (xyz)
//
// The ground never changes, so earthFromMoonTerrain works out its heights once into a texture
// (slot 23) that the marches read: four scales round the summit, one in each channel.

constant float EM_MOON_R = 1737.4;     // km
constant float EM_EYE = 0.002;         // the camera above the summit, km
constant float EM_FAR = 420.0;         // the ground stops here, well past the horizon, km
constant float EM_GLARE = 0.2;         // the sun's glow, against Live Earth's
// How far each of the terrain texture's channels reaches from the summit, km, east and north: each
// four times the last, its texels four times as wide (13 m to 820 m at 1024 texels).
constant float EM_SCALE0 = 6.5;
constant float EM_SCALE1 = 26.0;
constant float EM_SCALE2 = 105.0;
constant float EM_SCALE3 = 420.0;

static float2 emRotate(float2 x, float a) {
    float c = cos(a), s = sin(a);
    return float2(c * x.x - s * x.y, s * x.x + c * x.y);
}

static float emHash(float2 c, float seed) {
    return hash13(float3(c, seed));
}

// One size of craters: at most one per cell of `cell` km, each a bowl with a soft raised rim and a
// faint apron of ejecta. Older craters are shallower and softer. fp is the pixel's footprint, km:
// craters smaller than a few pixels fade out instead of shimmering.
static float emCraters(float2 x, float cell, float seed, float fp) {
    float2 q = emRotate(x, seed * 2.1) / cell;
    float2 c = floor(q);
    float2 f = q - c;
    float h0 = emHash(c, seed);
    if (h0 > 0.62) return 0.0;
    float r = 0.16 + 0.16 * emHash(c, seed + 1.7);
    float2 at = 0.5 + (float2(emHash(c, seed + 3.1), emHash(c, seed + 4.9)) - 0.5) * (1.0 - 2.6 * r);
    float d = length(f - at) / r;
    if (d > 1.9) return 0.0;
    float age = emHash(c, seed + 6.3);
    float depth = r * cell * mix(0.42, 0.12, age);
    float soft = mix(0.16, 0.34, age);
    float bowl = depth * (sq(min(d, 1.0)) - 1.0);
    float rim = depth * 0.32 * exp(-sq((d - 1.0) / soft));
    float apron = depth * 0.08 * exp(-max(d - 1.0, 0.0) * 2.5) * step(1.0, d);
    float fade = 1.0 - smoothstep(0.5, 2.0, fp / (r * cell));
    return (bowl + rim + apron) * fade;
}

// Height above the Moon's mean surface, km, at x (km from the summit) for a pixel footprint fp.
// The massif falls away from the 5 km peak, slow at first, then steeper, then out to the plains.
// Far hills rise round the horizon, kept low toward the north, where Earth hangs.
// The smooth shape of the peak: a peak, not a dome, so from the top the flanks fall away below the
// view, out to the plains.
static float emPeak(float2 x) {
    return 5.0 * exp(-sqrt(dot(x, x) + 0.0025) / 15.0);
}

static float emHeight(float2 x, float fp) {
    float d = sqrt(dot(x, x) + 0.0025);
    float massif = emPeak(x) * (0.88 + 0.12 * noise3(float3(x * 0.08, 1.3)));
    float az = atan2(x.x, x.y);
    float far = smoothstep(60.0, 180.0, d) * smoothstep(0.12, 0.45, abs(sin(az)));
    float hills = 2.6 * far * sq(noise3(float3(x * 0.018, 7.7))) + 0.9 * noise3(float3(x * 0.05, 3.1));
    float h = massif + hills;
    h += emCraters(x, 38.0, 1.0, fp);
    h += emCraters(x, 13.0, 2.0, fp);
    h += emCraters(x, 4.6, 3.0, fp);
    if (fp < 1.1) h += emCraters(x, 1.7, 4.0, fp);
    if (fp < 0.4) h += emCraters(x, 0.6, 5.0, fp);
    return h;
}


// One channel of the terrain texture: the ground's height above the smooth peak, km, worked out
// with craters too small for its texels faded out, so the texture doesn't alias.
static float emDetail(float2 uv, float scale, float n) {
    float2 x = uv * scale;
    return emHeight(x, 3.0 * scale / n) - emPeak(x);
}

// Fills the terrain texture once (1024x1024): at texel uv in [-1, 1], channel k holds the ground
// at uv times EM_SCALEk.
kernel void earthFromMoonTerrain(texture2d<float, access::write> dst [[texture(0)]],
                                 constant FrameParams& F [[buffer(0)]],
                                 constant SceneParams& S [[buffer(1)]],
                                 uint2 gid [[thread_position_in_grid]]) {
    float n = float(dst.get_width());
    if (gid.x >= dst.get_width() || gid.y >= dst.get_height()) return;
    float2 uv = (float2(gid) + 0.5) / n * 2.0 - 1.0;
    dst.write(float4(emDetail(uv, EM_SCALE0, n), emDetail(uv, EM_SCALE1, n),
                     emDetail(uv, EM_SCALE2, n), emDetail(uv, EM_SCALE3, n)), gid);
}

// One scale of the terrain texture at x, km.
static float4 emTerrainAt(texture2d<float> terrainTex, float2 x, float scale) {
    constexpr sampler s(filter::linear, address::clamp_to_edge);
    return terrainTex.sample(s, x / scale * 0.5 + 0.5, level(0.0));
}

// The ground's height at x as a ray sees it, from the terrain texture: the finest scale that
// reaches x, fading into the next across its outer edge so no seam shows. The Moon's surface
// curves away below the summit.
static float emGroundFast(texture2d<float> terrainTex, float2 x) {
    float m = max(abs(x.x), abs(x.y));
    float detail;
    if (m < EM_SCALE0 * 0.95) {
        detail = emTerrainAt(terrainTex, x, EM_SCALE0).x;
        float w = smoothstep(EM_SCALE0 * 0.7, EM_SCALE0 * 0.95, m);
        if (w > 0.0) detail = mix(detail, emTerrainAt(terrainTex, x, EM_SCALE1).y, w);
    } else if (m < EM_SCALE1 * 0.95) {
        detail = emTerrainAt(terrainTex, x, EM_SCALE1).y;
        float w = smoothstep(EM_SCALE1 * 0.7, EM_SCALE1 * 0.95, m);
        if (w > 0.0) detail = mix(detail, emTerrainAt(terrainTex, x, EM_SCALE2).z, w);
    } else if (m < EM_SCALE2 * 0.95) {
        detail = emTerrainAt(terrainTex, x, EM_SCALE2).z;
        float w = smoothstep(EM_SCALE2 * 0.7, EM_SCALE2 * 0.95, m);
        if (w > 0.0) detail = mix(detail, emTerrainAt(terrainTex, x, EM_SCALE3).w, w);
    } else {
        detail = emTerrainAt(terrainTex, x, EM_SCALE3).w;
    }
    return emPeak(x) + detail - dot(x, x) / (2.0 * EM_MOON_R);
}

// The width of the terrain texture's texels at x, km: those of the finest scale that reaches it.
static float emTexel(float2 x) {
    float m = max(abs(x.x), abs(x.y));
    float scale = m < EM_SCALE0 * 0.95 ? EM_SCALE0 : m < EM_SCALE1 * 0.95 ? EM_SCALE1 : m < EM_SCALE2 * 0.95 ? EM_SCALE2 : EM_SCALE3;
    return scale / 512.0;
}

// How much of the sun shows from point p (km, local) toward local direction sl: 0 behind the hills,
// 1 clear, with a soft edge about twice as wide as the sun, so shadows don't end in a hard line. Steps grow with the distance; the ground never
// rises above the summit, so a ray that climbs past it is clear. It reads the same ground the
// march hit, or the ground would shadow itself at random.
static float emSunVisible(texture2d<float> terrainTex, float3 p, float3 sl) {
    const float SUN_R = 0.01;
    float worst = 1.0;
    float t = 0.05;
    for (int i = 0; i < 44; i++) {
        float3 q = p + sl * t;
        if (q.z > 5.6 || t > 260.0) break;
        float h = q.z - emGroundFast(terrainTex, q.xy);
        worst = min(worst, h / t);
        if (worst < -SUN_R) break;
        t += clamp(h * 0.7, 0.05 + t * 0.02, 9.0);
    }
    return smoothstep(-SUN_R, SUN_R, worst);
}

// How much of the sun Earth covers, seen from the Earth-fixed place ro: 1 during a lunar
// eclipse (a solar eclipse by Earth, seen from the Moon). Earth looks about 2 degrees wide from
// here, nearly four times the sun.
static float emEarthCover(float3 ro, float3 s) {
    float3 v = -ro;
    float dv = length(v);
    if (dot(v, s) < 0.0) return 0.0;
    float sep = asin(min(length(cross(v / dv, s)), 1.0));
    return 1.0 - smoothstep(1.0 / dv - LE_SUN_R, 1.0 / dv + LE_SUN_R, sep);
}

// The sunlight that reaches the ground: while Earth covers the sun, only the light bent through
// its air, reddened by every sunset round its edge, gets here.
static float3 emSunlight(float3 ro, float3 s) {
    float covered = emEarthCover(ro, s);
    return float3(1.0) * (1.0 - covered) + float3(1.0, 0.3, 0.1) * 0.035 * covered;
}

// That light as it shows on Earth's edge: a thin ring of sunset red with a blue rim above it,
// where ozone lets blue through, brightest on the side nearest the sun and all round it at
// mid-eclipse. Kept a few pixels wide so the ring shows at the scene's resolution.
static float3 emSunsetRing(float3 ro, float3 rd, float3 s, float pixAng) {
    float3 toE = -ro;
    float dv = length(toE);
    toE /= dv;
    float along = dot(rd, toE);
    if (along <= 0.0 || dot(s, toE) <= 0.0) return float3(0.0);
    float ae = 1.0 / dv;
    float sep = asin(min(length(cross(toE, s)), 1.0));
    // the sun near or behind Earth: the bent light only reaches us that close to the line
    float behind = 1.0 - smoothstep(ae * 0.5, ae * 1.8, sep);
    if (behind <= 0.0) return float3(0.0);
    float b = length(cross(rd, toE)) * dv;           // the ray's closest pass, Earth radii
    float w = max(0.006, 1.5 * pixAng * dv);
    float3 limb = normalize(rd - toE * along), sunSide = s - toE * dot(s, toE);
    float side = length(sunSide) > 1e-6 ? 0.5 + 0.5 * dot(limb, normalize(sunSide)) : 1.0;
    float even = 1.0 - smoothstep(0.0, ae, sep);
    float weight = behind * mix(side, 1.0, even);
    float red = exp(-sq((b - 1.006) / w));
    float blue = exp(-sq((b - 1.006 - 1.4 * w) / (0.7 * w)));
    return (float3(1.0, 0.32, 0.08) * red * 2.2 + float3(0.35, 0.55, 1.0) * blue * 0.5) * weight;
}

static float3 earthFromMoonScene(FRAME_ARGS, texture2d<float> lightsTex, texture2d<float> groundTex, texture2d<float> dayJan, texture2d<float> dayJul, texture2d<float> waterTex, texture2d<float> moonTex, texture2d<float> cloudTex, texture2d<float> auroraTex, texture2d<float> starTex, texture2d<float> milkyTex, texture2d<float> pastA, texture2d<float> pastB, texture2d<float> pastFlow, texture2d<float> terrainTex, constant SkyPlanet* skyP, float T)
{
    uint2 p = uint2(in.pos.xy);
    float3 rdw = octDecode(dirTex.read(p).xy);
    float3 right = F.camRight.xyz, up = F.camUp.xyz, fwd = cross(right, up);
    float3 l = float3(dot(rdw, right), dot(rdw, up), dot(rdw, fwd));
    float3 rd = normalize(l.x * S.b.xyz + l.y * S.c.xyz + l.z * S.d.xyz);
    float pixAng = F.pixelAngle * S.a.w;
    float3 ro = S.a.xyz;
    float3 s = S.e.xyz;
    // the summit's own axes: the ray, the sun and Earth in km round the peak
    float3 U = S.q.xyz, N = S.r.xyz, Ea = cross(N, U);
    float3 rl = float3(dot(rd, Ea), dot(rd, N), dot(rd, U));
    float3 sl = float3(dot(s, Ea), dot(s, N), dot(s, U));
    float3 toEarth = normalize(-ro);
    float3 el = float3(dot(toEarth, Ea), dot(toEarth, N), dot(toEarth, U));
    float3 sunlight = emSunlight(ro, s);
    // the summit's own view of the sun, for the glare: only worth finding near the sun
    float glareVis = 0.0;
    float sunAng = acos(clamp(dot(rd, s), -1.0, 1.0));
    float3 eye = float3(0.0, 0.0, emGroundFast(terrainTex, float2(0.0)) + EM_EYE);
    // the glow round the sun fades out by 20 degrees, so nothing beyond needs the march
    // (Earth hides it too, during a lunar eclipse)
    if (sunAng < 0.9) glareVis = emSunVisible(terrainTex, eye, sl) * smoothstep(0.9, 0.4, sunAng) * (1.0 - emEarthCover(ro, s));

    // March the height field. Rays that start level or upward clear everything: the ground falls
    // away from the summit in every direction.
    float t = 0.05;
    bool hit = false;
    // Seen this low, a pixel's footprint on the ground stretches along the ray by about one over
    // the angle it meets the ground at, so detail fades by that longer footprint.
    float stretch = 1.0 / max(-rl.z + 0.03, 0.05);
    if (rl.z < 0.0) {
        float prev = t;
        for (int i = 0; i < 200; i++) {
            float3 q = eye + rl * t;
            float h = q.z - emGroundFast(terrainTex, q.xy);
            if (h < 0.0) {
                // between the last step above and this one below: settle on the crossing
                float a = prev, b = t;
                for (int k = 0; k < 6; k++) {
                    float m = 0.5 * (a + b);
                    float3 qm = eye + rl * m;
                    if (qm.z - emGroundFast(terrainTex, qm.xy) < 0.0) b = m; else a = m;
                }
                t = 0.5 * (a + b);
                hit = true;
                break;
            }
            prev = t;
            // From the peak, a ray falling toward the flanks runs close above them all the way
            // down, so the steps also grow with the distance, though only by 3%: longer ones step
            // over thin far ridges and leave gaps in them.
            t += max(h * 0.7, 0.03 * t);
            if (t > EM_FAR) break;
        }
    }

    if (!hit) {
        // The sky: Earth, the sun (only where the summit sees it) and the stars. Without air the
        // sky stays black right up to the sun: its glow is only the light the eye or lens
        // scatters, a faint one.
        float3 sky = leView(FRAME_PASS, ro, rd, rdw, pixAng, glareVis, glareVis * EM_GLARE, lightsTex, groundTex, dayJan, dayJul, waterTex, moonTex, cloudTex, auroraTex, starTex, milkyTex, pastA, pastB, pastFlow, skyP, T);
        return sky + emSunsetRing(ro, rd, s, pixAng) * S.j.x;
    }

    float3 P = eye + rl * t;
    float fp = pixAng * t * stretch;
    // The slope from the heights round the point, a pixel apart and at least a texel: the same
    // ground the march hit, so lit rims and slopes sit where the shapes are.
    float e = max(fp, emTexel(P.xy));
    float hx = emGroundFast(terrainTex, P.xy + float2(e, 0.0)) - emGroundFast(terrainTex, P.xy - float2(e, 0.0));
    float hy = emGroundFast(terrainTex, P.xy + float2(0.0, e)) - emGroundFast(terrainTex, P.xy - float2(0.0, e));
    float3 n = normalize(float3(-hx, -hy, 2.0 * e));
    // Regolith: mostly gray with a hint of warmth, lighter on fresh slopes and crater rims,
    // darker in patches of older, smoother ground.
    float tone = fbm(float3(P.xy * 0.07, 5.0));
    float fresh = smoothstep(0.35, 0.8, 1.0 - n.z) * 0.35;
    float alb = 0.11 + 0.07 * tone + 0.05 * fresh;
    float3 albedo = alb * float3(1.0, 0.96, 0.9);
    float3 v = -rl;
    float mu = max(dot(n, v), 0.02);
    // Lunar dust scatters light back toward the sun (Lommel-Seeliger): a slope looks about as
    // bright head-on as at a glance, so the ground reads flat in full sun and crisp at low sun.
    float mu0 = dot(n, sl);
    float3 col = float3(0.0);
    if (mu0 > 0.0) {
        float lit = emSunVisible(terrainTex, P + n * max(0.003, fp), sl);
        // faded in over the first few degrees, so slopes turning from the sun shade off softly
        float brdf = (2.6 * mu0 / (mu0 + mu) + 0.4 * mu0) * smoothstep(0.0, 0.08, mu0);
        col += albedo * sunlight * brdf * lit * 1.1;
    }
    // Light back from the sunlit ground round about: shadows stay a dark gray instead of the
    // sky's black, so the far hills don't break up against it. Tuned for looks.
    col += albedo * sunlight * 0.08 * smoothstep(-0.01, 0.03, sl.z) * (0.6 + 0.4 * n.z);
    // Earthshine: the lit part of Earth lights the ground faintly blue, brightest while Earth is
    // full, which is when the sun is down here.
    float earthLit = 0.5 * (1.0 + dot(s, normalize(ro)));
    float mue = max(dot(n, el), 0.0);
    col += albedo * float3(0.75, 0.85, 1.1) * (mue / (mue + mu)) * earthLit * S.q.w * 0.15;
    // the glare spills over the hills it sits behind, a little
    col += float3(1.0, 0.96, 0.9) * (0.5 * exp(-sunAng / 0.012) + 0.08 * exp(-sunAng / 0.08)) * glareVis * EM_GLARE;
    return col;
}

fragment float4 earthFromMoonFragment(FRAME_INPUTS,
                                      texture2d<float> lightsTex [[texture(10)]],
                                      texture2d<float> groundTex [[texture(11)]],
                                      texture2d<float> dayJan [[texture(12)]],
                                      texture2d<float> dayJul [[texture(13)]],
                                      texture2d<float> waterTex [[texture(14)]],
                                      texture2d<float> moonTex [[texture(15)]],
                                      texture2d<float> cloudTex [[texture(16)]],
                                      texture2d<float> auroraTex [[texture(17)]],
                                      texture2d<float> starTex [[texture(18)]],
                                      texture2d<float> milkyTex [[texture(19)]],
                                      texture2d<float> pastA [[texture(20)]],
                                      texture2d<float> pastB [[texture(21)]],
                                      texture2d<float> pastFlow [[texture(22)]],
                                      texture2d<float> terrainTex [[texture(23)]],
                                      constant SkyPlanet* skyP [[buffer(8)]])
{
    float3 col = float3(0.0);
    for (int k = 0; k < clockPasses(F); k++)
        col += clockWeight(F, k) * earthFromMoonScene(FRAME_PASS, lightsTex, groundTex, dayJan, dayJul, waterTex, moonTex, cloudTex, auroraTex, starTex, milkyTex, pastA, pastB, pastFlow, terrainTex, skyP, clockTime(F, k));
    return finalize(col, uint2(in.pos.xy), F);
}
