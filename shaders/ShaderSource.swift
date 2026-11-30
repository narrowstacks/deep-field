// The Metal shaders, one area per file in metal/, compiled at runtime by the Mac app
// (`MTLDevice.makeLibrary(source:)`), so the build needs no Metal toolchain. SwiftPM embeds the
// files in the code (`embedInCode` in Package.swift); `full` joins them in dependency order (Metal
// needs declarations before use). The Windows port translates the same files to WGSL
// (windows/msl2wgsl reads this list for the order), so a new file goes in both places.
//
// Two stages:
//  1. Bake kernels (once per resize or bake-affecting setting) trace one light ray per pixel.
//     The camera never moves, so ray paths never change. They store where each ray crosses
//     the disk and the planet orbit shells, and which piece of sky it ends up seeing (as
//     scalars, so colors can be changed live without re-tracing). Then `skyPass` evaluates
//     the sky with detail filtered to each pixel's footprint.
//       bakeBlackHole: Schwarzschild geodesics (black hole, tidal disruption)
//       bakeWormhole:  Ellis wormhole geodesics (rays through the throat reach another universe)
//       bakeFlat:      straight rays (star systems, galaxy, pulsar, comet, star close-up)
//       bakeNebula:    ray-marched nebula volume (hidden nebula scene)
//  2. A fragment shader per frame reads those lookups, animates on top of them, applies the
//     palette, tone maps, and dithers: lensedFragment (black hole, tidal disruption, wormhole),
//     systemFragment, galaxyFragment, pulsarFragment, cometFragment, stellarFragment,
//     nebulaFragment, planetaryFragment, ringedFragment, auroraFragment, liveEarthFragment,
//     gasGiantFragment, protoDiskFragment, neutronMergerFragment, blackHoleMergerFragment, dysonFragment, rogueFragment.
//
// Texture slots (Renderer.Slot). A scene allocates only the ones it uses (Renderer.formats);
// the rest are bound to a 1x1 placeholder and never read or written.
//   0 hitA, 1 hitB  black hole: disk crossings (radius, angle, redshift, event index + 1), float32
//                   nebula: two baked slices (Ha, OIII, SII, transmittance), half
//   2 sky           star brightness, star tint (>1 = distant galaxy), nebula A, nebula B; half
//   3,4 / 5,6       planet shell 0 / 1 crossings (position, direction), lensed scenes with
//                   planets only; unorm16 / snorm16 (see recordShell)
//                   tidal disruption (no planets): 3 = stream, 5 = star, half (see bakeBlackHole)
//   7 dir           octahedral sky direction (the camera ray in flat scenes), snorm16
//   8 info          lensed scenes: closest approach (black hole) or side and impact parameter
//                   (wormhole), see the bake kernels; float32 (rgba for the tidal disruption's jets)
//   9 starId        star id for twinkles and pulsars, 1..4095 (0 = none), uint16
//   10, 11          aurora from orbit: the Earth maps (city lights, ground), see EarthMaps
//   12              aurora from orbit: the per-frame table of the curtains along the oval
//                   (8192x2, x = angle round the pole), filled by the auroraLUT kernel
//   10 to 19        live Earth: city lights, night ground, January and July surface, open water,
//                   the Moon (EarthMaps), the cloud map and the aurora forecast (LiveEarthFeeds),
//                   the star catalog and the Milky Way (EarthMaps.skyTextures)
//   20 to 22        live Earth, a past moment: the cloud cover frames either side of it and the
//                   motion between them (HistoricalClouds)
//
// Fragment buffer 8 (beyond FRAME_INPUTS): the real planets (SkyPlanetGPU), for scenes that draw
// the real sky; Live Earth binds it.

public enum ShaderSource {
    public static var full: String {
        [
            PackageResources.blueNoise_metal,
            PackageResources.common_metal,
            PackageResources.bake_metal,
            PackageResources.sky_metal,
            PackageResources.planets_metal,
            PackageResources.lensed_metal,
            PackageResources.stars_metal,
            PackageResources.galaxy_metal,
            PackageResources.pulsar_metal,
            PackageResources.comet_metal,
            PackageResources.nebula_metal,
            PackageResources.planetary_metal,
            PackageResources.ringed_metal,
            PackageResources.aurora_metal,
            PackageResources.skyPlanets_metal,
            PackageResources.liveEarth_metal,
            PackageResources.labels_metal,
            PackageResources.gasGiant_metal,
            PackageResources.protoDisk_metal,
            PackageResources.neutronMerger_metal,
            PackageResources.blackHoleMerger_metal,
            PackageResources.dyson_metal,
            PackageResources.roguePlanet_metal,
            PackageResources.eclipse_metal,
            PackageResources.quasar_metal,
        ]
        // each file ends with a newline, which the join's blank line already gives
        .map { String(decoding: $0, as: UTF8.self).dropLast() }
        .joined(separator: "\n\n")
    }
}
