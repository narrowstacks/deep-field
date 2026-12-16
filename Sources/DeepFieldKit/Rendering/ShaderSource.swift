// The Metal shaders, plain files in the repo's shaders/metal, compiled at runtime
// (`MTLDevice.makeLibrary(source:)`), so the build needs no Metal toolchain. scripts/build-app.sh
// copies them into the app's Resources/Shaders; a `swift build` binary finds the repo's copy by
// walking up from its own path, like the Earth maps. `full` joins them in the order
// shaders/metal/order.txt lists (Metal needs declarations before use), the same order the Windows
// port translates them in.
//
// They aren't in a SwiftPM target: Xcode's build system compiles any .metal file in a target with
// the Metal toolchain, which the app doesn't need and CI's runners don't have.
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
//     gasGiantFragment, protoDiskFragment, neutronMergerFragment, blackHoleMergerFragment, dysonFragment, rogueFragment, earthFromMoonFragment,
//     liveMoonFragment.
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
//   10 to 19        live Earth and Earth from the Moon: city lights, night ground, January and July surface, open water,
//                   the Moon (EarthMaps), the cloud map and the aurora forecast (LiveEarthFeeds),
//                   the star catalog and the Milky Way (EarthMaps.skyTextures)
//   20 to 22        live Earth and Earth from the Moon, a past moment: the cloud cover frames either side of it and the
//                   motion between them (HistoricalClouds)
//
// Fragment buffer 8 (beyond FRAME_INPUTS): the real planets (SkyPlanetGPU), for scenes that draw
// the real sky; Live Earth and Earth from the Moon bind it.

import Foundation

enum ShaderSource {
    /// The joined Metal source; stops the app if the shader files aren't there.
    static var full: String {
        guard let dir = directory(),
              let order = try? String(contentsOf: dir.appendingPathComponent("order.txt"), encoding: .utf8) else {
            fatalError("Deep Field's shaders weren't found (Resources/Shaders in the app, shaders/metal in the repo)")
        }
        let files = order.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty && !$0.hasPrefix("#") }
        return files.map { name -> String in
            guard let text = try? String(contentsOf: dir.appendingPathComponent(name), encoding: .utf8) else {
                fatalError("shader file \(name) is missing from \(dir.path)")
            }
            // each file ends with a newline, which the join's blank line already gives
            return String(text.dropLast(text.hasSuffix("\n") ? 1 : 0))
        }.joined(separator: "\n\n")
    }

    /// Where `full` reads the shaders from, for `--benchmark --bench-out`: scripts/bench/ab.py checks
    /// that each side of a comparison ran the shaders it was given.
    static var origin: String {
        guard let dir = directory() else { return "missing" }
        return metalOverride != nil ? "DEEPFIELD_METAL=\(dir.deletingLastPathComponent().path)" : dir.path
    }

    /// DEEPFIELD_METAL names a repo's `shaders` folder to read the Metal from instead (as in the
    /// Windows port's dev-shaders builds), so scripts/bench/ab.py can time one binary with two
    /// versions of the shaders. Only a folder holding metal/order.txt counts.
    private static var metalOverride: URL? {
        guard let path = ProcessInfo.processInfo.environment["DEEPFIELD_METAL"], !path.isEmpty else { return nil }
        let dir = URL(fileURLWithPath: path).appendingPathComponent("metal")
        return FileManager.default.fileExists(atPath: dir.appendingPathComponent("order.txt").path) ? dir : nil
    }

    /// DEEPFIELD_METAL's folder, the app bundle's Resources/Shaders, or, for a `swift build` binary,
    /// the repo's shaders/metal found by walking up from the executable.
    private static func directory() -> URL? {
        metalOverride ?? ResourceLocator.directory(bundled: "Shaders", repo: "shaders/metal", marker: "order.txt")
    }
}
