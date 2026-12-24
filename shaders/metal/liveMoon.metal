// ---------- per-frame: Live Moon ----------
// The Moon now, close up, from Earth's center, with the celestial north pole up (or south, from
// the southern hemisphere): its real phase and libration, the mountains and craters in the
// low light near the terminator, earthshine on the night side, and Earth's shadow in a lunar
// eclipse. Behind it, Live Earth's real stars, Milky Way and planets, and the sun when it is in
// view (a solar eclipse). crates/core/src/scenes/live_moon.rs works out the view.
//
// Live Earth's slots, as liveEarth.metal lists them, except:
// S.a = Earth's center (xyz, 0), the view's field of view against the bake's (w)
// S.b, S.c = the view's right and up, scaled by S.a.w; S.d its forward
// S.e.w = 1: the sun draws when in view
// S.f = the Moon's center (xyz, Earth radii), its true radius (w)
// S.h.z = the Moon maps are bound (0/1)
// S.q = the Moon's own x axis (xyz, toward 0 N 0 E on the Moon), earthshine (w)
// S.r = the Moon's own y axis (xyz, toward 0 N 90 E), relief (w)
//
// Textures: 15 the Moon's albedo, 16 its local relief (moon-relief.png: height less the
// average round it, 0 to 1 for -LM_RELIEF_KM to +LM_RELIEF_KM), 18 and 19 the star catalog and
// the Milky Way.

constant float LM_MOON_KM = 1737.4;
constant float LM_RELIEF_KM = 4.2;     // Design/Earth/make_earth_maps.py's MOON_RELIEF_KM
constant float LM_MAP_W = 2048.0;      // the maps' width, texels
// The maps' 5 km texels smooth the real slopes; this brings back about the steepness the eye
// expects of crater walls at Relief 1.
constant float LM_RELIEF_GAIN = 2.5;

static float2 lmUV(float3 n, float3 X, float3 Y, float3 Z) {
    float lat = asin(clamp(dot(n, Z), -1.0, 1.0));
    float lon = atan2(dot(n, Y), dot(n, X));
    return float2(lon / (2.0 * M_PI_F) + 0.5, 0.5 - lat / M_PI_F);
}

// The local relief at uv, km.
static float lmHeight(texture2d<float> reliefTex, float2 uv, float lod) {
    constexpr sampler sm(filter::linear, mip_filter::linear, s_address::repeat, t_address::clamp_to_edge);
    return (reliefTex.sample(sm, uv, level(lod)).r - 0.5) * 2.0 * LM_RELIEF_KM;
}

// How much of the sun's disk a point on the surface sees past the hills toward the sun (1 all,
// 0 none): steps over the ground toward the sun, and keeps the lowest clearance of the sun's
// center over the ground, as a fraction of the sun's own radius. Only low suns cast shadows long
// enough to matter, so the caller skips it elsewhere.
static float lmSunSeen(texture2d<float> reliefTex, float3 n, float3 s, float h0, float lod,
                       float3 X, float3 Y, float3 Z) {
    float mu0 = dot(n, s);
    float3 T = normalize(s - n * mu0);
    float tanE = mu0 / max(sqrt(1.0 - mu0 * mu0), 1e-4);
    float seen = 1.0;
    float d = 2.0;   // km
    for (int i = 0; i < 14; i++) {
        float a = d / LM_MOON_KM;
        float3 p = n * cos(a) + T * sin(a);
        float h = lmHeight(reliefTex, lmUV(p, X, Y, Z), lod);
        // the sun's center over that ground, seen from here: the sun's rise, less the ground's,
        // less the drop of the curved surface
        float clear = (h0 + d * tanE - d * d / (2.0 * LM_MOON_KM) - h) / d;
        seen = min(seen, clear / 0.00465);
        d *= 1.45;
    }
    return smoothstep(-1.0, 1.0, seen);
}

constant float LM_STAR_LIGHT = 40.0;   // the light a telescope gathers, against the eye alone
constant float LM_STAR_MAX = 0.6;      // as bright as a star gets, below where bloom would ring it
constant float LM_STAR_GRID = 450.0;   // cells from the middle of a cube's face to its edge, 0.13 degrees each

// The faint stars a telescope adds, about magnitude 7 to 11, in the star catalog's direction c.
// The catalog stops at magnitude 6.5, about the faintest the eye sees, which leaves this view (a
// square degree or so) empty most nights. These are made up, but fixed on the sky, so the Moon
// moves past them, and about as many as there really are: a few tens in each square degree, more
// along the Milky Way.
static float3 lmFaintStars(float3 c, float pixAng, texture2d<float> milkyTex) {
    // the cube's face c points through, and where on it
    float3 a = abs(c);
    int axis = a.x >= a.y && a.x >= a.z ? 0 : (a.y >= a.z ? 1 : 2);
    float3 q = axis == 0 ? c : (axis == 1 ? c.yzx : c.zxy);
    float side = q.x < 0.0 ? -1.0 : 1.0;
    float2 cell = floor(q.yz / abs(q.x) * LM_STAR_GRID);
    float face = float(axis) * 2.0 + (side > 0.0 ? 1.0 : 0.0);
    float3 id = float3(cell + LM_STAR_GRID + 1.0, face * 17.0 + 3.0);
    // one star at most in each cell, clear of its edges so it's never cut off
    float2 at = (cell + 0.12 + 0.76 * float2(hash13(id), hash13(id + 41.0))) / LM_STAR_GRID;
    float3 sf = normalize(float3(side, at));
    float3 sd = axis == 0 ? sf : (axis == 1 ? sf.zxy : sf.yzx);
    float3 off = sd - c;
    float d2 = dot(off, off);
    float sigma = pixAng * 0.75;
    if (d2 > sq(3.0 * sigma)) return float3(0.0);
    float band = smoothstep(0.0, 0.05, dot(leMilkyWay(leSkyUV(sd), milkyTex), float3(0.3, 0.5, 0.2)));
    if (hash13(id + 83.0) > mix(0.45, 0.95, band)) return float3(0.0);
    // about three times as many stars at each fainter magnitude (a tenth as many 2.1 brighter)
    float mag = max(11.0 + 2.1 * 0.30103 * log2(max(hash13(id + 127.0), 1e-3)), 7.0);
    float3 tint = mix(float3(1.0, 0.8, 0.6), float3(0.7, 0.82, 1.0), hash13(id + 211.0));
    return tint * exp2(-0.9966 * mag) * exp(-d2 / sq(sigma));
}

// The sky behind the Moon: the Milky Way, the catalog's stars and the faint ones between them, with
// the brightest held down so none grows a ring of bloom.
static float3 lmSky(float3 rd, constant SceneParams& S, float pixAng, texture2d<float> starTex,
                    texture2d<float> milkyTex) {
    float3 c = float3(dot(S.k.xyz, rd), dot(S.l.xyz, rd), dot(S.m.xyz, rd));
    float2 uv = leSkyUV(c);
    float3 st = (leStars(c, uv, pixAng, 0.0, starTex) + lmFaintStars(c, pixAng, milkyTex)) * S.n.x * 4.0 * LM_STAR_LIGHT;
    st /= 1.0 + max(st.r, max(st.g, st.b)) / LM_STAR_MAX;
    return leMilkyWay(uv, milkyTex) * S.n.y * 0.06 + st;
}

static float3 liveMoonScene(FRAME_ARGS, texture2d<float> moonTex, texture2d<float> reliefTex,
                            texture2d<float> starTex, texture2d<float> milkyTex, constant SkyPlanet* skyP, float T)
{
    constexpr sampler sm(filter::linear, mip_filter::linear, s_address::repeat, t_address::clamp_to_edge);
    uint2 p = uint2(in.pos.xy);
    float3 rdw = octDecode(dirTex.read(p).xy);
    float3 right = F.camRight.xyz, up = F.camUp.xyz, fwd = cross(right, up);
    float3 l = float3(dot(rdw, right), dot(rdw, up), dot(rdw, fwd));
    float3 rd = normalize(l.x * S.b.xyz + l.y * S.c.xyz + l.z * S.d.xyz);
    float pixAng = F.pixelAngle * S.a.w;
    float3 s = S.e.xyz;
    float3 mc = S.f.xyz;
    float R = S.f.w;
    bool mapped = S.h.z > 0.5;

    // the sky behind: the real stars and planets, and the sun with a little of its glow. Each star
    // is a point at the center of its star map texel (within about 3 arcminutes of where it
    // really is), not spread over the texel as in Live Earth's wide view, where that hides the
    // grid.
    float3 col = S.j.z > 0.5 ? lmSky(rd, S, pixAng, starTex, milkyTex) : SKY(p, rdw, false);
    col = skyPlanets(col, rd, pixAng, skyP, int(S.o.x), S.o.y);
    float sunAng = acos(clamp(dot(rd, s), -1.0, 1.0));
    if (sunAng < 0.2) {
        float disk = smoothstep(LE_SUN_R + pixAng, LE_SUN_R - pixAng * 0.5, sunAng);
        // the corona's soft glow, which shows only with the disk hidden behind the Moon
        float corona = 0.6 * exp(-max(sunAng - LE_SUN_R, 0.0) / 0.0016) + 0.08 * exp(-sunAng / 0.012);
        col += float3(1.0, 0.96, 0.9) * (disk * 40.0 + corona);
    }

    float2 hit = leSphere(float3(0.0), rd, mc, R);
    if (!(hit.x < hit.y && hit.x > 0.0)) return col;
    float3 q = rd * hit.x;
    float3 n = normalize(q - mc);
    float3 X = S.q.xyz, Y = S.r.xyz, Z = cross(X, Y);
    float2 uv = lmUV(n, X, Y, Z);
    float mu = max(dot(n, -rd), 0.0);
    // one pixel on the surface, as an angle round the Moon's center, and the maps' level for it
    float fp = pixAng * hit.x / R / max(mu, 0.08);
    float lod = max(log2(fp / (2.0 * M_PI_F / LM_MAP_W)), 0.0);

    float alb;
    float3 nn = n;
    float h0 = 0.0;
    if (mapped) {
        alb = sq(moonTex.sample(sm, uv, level(lod)).r);
        // the slope from the relief, over at least a texel: east and north, km per km
        float lat = asin(clamp(dot(n, Z), -1.0, 1.0));
        float du = exp2(lod) / LM_MAP_W, dv = 2.0 * du;
        h0 = lmHeight(reliefTex, uv, lod);
        float he = lmHeight(reliefTex, uv + float2(du, 0.0), lod) - lmHeight(reliefTex, uv - float2(du, 0.0), lod);
        float hn = lmHeight(reliefTex, uv - float2(0.0, dv * 0.5), lod) - lmHeight(reliefTex, uv + float2(0.0, dv * 0.5), lod);
        float sx = he / (2.0 * du * 2.0 * M_PI_F * LM_MOON_KM * max(cos(lat), 0.05));
        float sy = hn / (dv * M_PI_F * LM_MOON_KM);
        float3 E = normalize(cross(Z, n) + 1e-6);
        float3 N = cross(n, E);
        nn = normalize(n - (sx * E + sy * N) * LM_RELIEF_GAIN * S.r.w);
    } else {
        alb = 0.03 + 0.03 * noise3(n * 6.0);
    }

    // Sunlight. The Moon's dust scatters light back toward the sun, so its disk is about equally
    // bright to the edge when full and doesn't darken toward the limb as a matte ball does: the
    // Lommel-Seeliger law, mu0 / (mu0 + mu), mixed with a little Lambert. Near full, the shadows
    // between grains vanish and it brightens by a third more (the opposition surge).
    float mu0 = dot(nn, s);
    float muv = max(dot(nn, -rd), 0.0);
    float lambertLS = 2.0 * max(mu0, 0.0) / (max(mu0, 0.0) + muv + 1e-3);
    float shade = mix(lambertLS, max(mu0, 0.0), 0.15) * smoothstep(-0.02, 0.04, dot(n, s));
    float phase = acos(clamp(dot(s, -rd), -1.0, 1.0));
    shade *= 1.0 + 0.35 * exp(-phase / 0.12);
    // the long shadows of the hills, near the terminator
    if (mapped && dot(n, s) > -0.02 && dot(n, s) < 0.3 && S.r.w > 0.0) {
        shade *= lmSunSeen(reliefTex, n, s, h0, lod, X, Y, Z);
    }

    // Earth's shadow (a lunar eclipse): the umbra narrows to about 0.73 Earth radii at the
    // Moon's distance and the penumbra widens to about 1.27, both about 2% wider for the air.
    // Inside the umbra only sunlight bent through Earth's air gets in: red, from all of Earth's
    // sunsets and sunrises at once, brightest near the edge, with a blue-green rim where it
    // passed high through the ozone.
    float3 lit = float3(1.0);
    float along = dot(q, -s);
    if (along > 0.0) {
        float off = length(q + s * along);
        float um = 1.02 - along * LE_SUN_R, pen = 1.02 + along * LE_SUN_R;
        float f = smoothstep(um, pen, off);
        float inner = clamp(off / um, 0.0, 1.0);
        float3 red = float3(0.1, 0.026, 0.007) * (0.3 + 0.7 * sq(inner));
        float3 rim = float3(0.01, 0.03, 0.035) * exp(-sq((off - um) / 0.06));
        lit = mix(red, float3(1.0), f * f) + rim;
    }

    // earthshine: sunlight off Earth's day side, brightest while Earth is full (the Moon new)
    float3 toEarth = normalize(-mc);
    float earthLit = 0.5 * (1.0 + dot(s, normalize(mc)));
    float3 earthshine = float3(0.75, 0.85, 1.1) * max(dot(nn, toEarth), 0.0) * earthLit * S.q.w * 0.025;

    float3 c = float3(1.0, 0.96, 0.9) * alb * (shade * 1.6 * lit + earthshine);
    // a soft edge a pixel wide
    float edge = smoothstep(0.0, 1.5, (R - length(cross(mc, rd))) / (pixAng * hit.x));
    return mix(col, c, edge);
}

fragment float4 liveMoonFragment(FRAME_INPUTS,
                                 texture2d<float> moonTex [[texture(15)]],
                                 texture2d<float> reliefTex [[texture(16)]],
                                 texture2d<float> starTex [[texture(18)]],
                                 texture2d<float> milkyTex [[texture(19)]],
                                 constant SkyPlanet* skyP [[buffer(8)]])
{
    float3 col = float3(0.0);
    for (int k = 0; k < clockPasses(F); k++)
        col += clockWeight(F, k) * liveMoonScene(FRAME_PASS, moonTex, reliefTex, starTex, milkyTex, skyP, clockTime(F, k));
    return finalize(col, uint2(in.pos.xy), F);
}
