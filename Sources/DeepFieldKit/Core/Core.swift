import CDeepFieldCore
import Foundation

/// The Rust core (crates/ffi/ in the repo), shared with the Windows port. Data crosses as JSON in the
/// saved config's format, configs as `CoreConfig` handles, through `CoreCall`; each call here
/// wraps one function of `deepfield_core.h`.
package enum Core {
    package static var version: String { String(cString: df_core_version()) }

    /// Panic lines the core logged (a site that repeats is logged at its 1st, 10th, 100th...
    /// time), for `--check-core`.
    package private(set) static var panicsLogged = 0

    /// Sends the core's panic messages to the system log. A call that panicked returns its failure
    /// value (NULL, an empty buffer, -1) instead of taking the app down.
    package static func startLogging() {
        df_set_log { message in
            Core.panicsLogged += 1
            NSLog("DeepField: %@", message.map { String(cString: $0) } ?? "core panic")
        }
    }

    /// The config as the core reads it: its saved JSON, loaded and written back out by Rust; nil
    /// for bytes that aren't a config, which saved data can be.
    package static func normalized(_ configJSON: Data) -> Data? {
        CoreCall.answerData(String(decoding: configJSON, as: UTF8.self).withCString { df_config_normalize($0) })
    }

    /// The same for a config held in memory with some values changed: no old-color migration.
    static func normalizedLive(_ configJSON: Data) -> Data? {
        CoreCall.answerData(String(decoding: configJSON, as: UTF8.self).withCString { df_config_normalize_live($0) })
    }

    /// The default config, as saved JSON: every `WallpaperConfig()` starts from it.
    static func defaultConfig() -> Data { CoreCall.requiredData(df_config_default(), "default config") }

    /// The palette presets as the core lists them, JSON (for `--check-core`).
    package static func paletteJSON() -> Data? { CoreCall.optionalData(df_palette_presets(), "palette presets") }

    /// The shared palette presets as picks, the default first; none if the core couldn't list them.
    static let palettePresets: [(String, PaletteConfig)] = {
        struct Named: Decodable { let name: String; let palette: PaletteConfig }
        let list = CoreCall.optional([Named].self, df_palette_presets(), "palette presets", fallback: [])
        return list.map { ($0.name, $0.palette) }
    }()

    /// Each star type's swatch color, by StarType raw value; none (gray swatches) if the core
    /// couldn't give them.
    package static let starColors: [String: RGB] =
        CoreCall.optional([String: RGB].self, df_star_colors(), "star colors", fallback: [:])

    /// Panics inside the core, for `--check-core` to prove a panic comes back as the call's
    /// failure value: true when it did (NULL).
    package static func panicContained() -> Bool { CoreCall.answerText(df_panic_for_test()) == nil }

    /// Whether `name` is one of the `deepfield` commands.
    package static func isCommand(_ name: String) -> Bool { df_cli_is_command(name) }

    /// The sun's height in degrees at a place and moment, and the Moon's lit fraction.
    package static func sky(latitude: Double, longitude: Double, at date: Date) -> (sunUp: Double, moonLit: Double) {
        var sunUp = 0.0, moonLit = 0.0
        df_sky_at(latitude, longitude, date.timeIntervalSince1970, &sunUp, &moonLit)
        return (sunUp, moonLit)
    }

    /// Whether an image of this size may be decoded.
    static func imageSizeOK(width: UInt32, height: UInt32) -> Bool { df_image_size_ok(width, height) }

    /// The star map's width (a constant); it is half as tall.
    static let starMapWidth = Int(df_star_map_width())

    /// Runs `body` with the star catalog's bytes made into the RGBA star map (empty when they
    /// don't read), freed after it.
    static func withStarMap<R>(_ catalog: Data, _ body: (UnsafeRawBufferPointer) -> R) -> R {
        let b = catalog.withUnsafeBytes { df_star_map($0.bindMemory(to: UInt8.self).baseAddress, catalog.count) }
        defer { df_buffer_free(b) }
        return body(UnsafeRawBufferPointer(start: b.data, count: b.data == nil ? 0 : b.size))
    }

    // MARK: the log (Support/Log.swift)

    static func logSetVerbose(_ on: Bool) { df_log_set_verbose(on) }
    static func logEnabled(_ level: Int32) -> Bool { df_log_enabled(level) }
    static func log(_ level: Int32, site: String, _ text: String) { df_log(level, site, text) }

    /// The log folder, made if missing; nil when it can't be (the log then goes to stderr).
    static func logFolder() -> String? { CoreCall.answerText(df_log_dir()) }

    /// Starts the log file for `process`: its path, or nil when there's no log folder (messages
    /// then go to stderr, as before it started).
    package static func logStart(_ process: String, verbose: Bool) -> String? {
        CoreCall.answerText(df_log_start(process, verbose))
    }

    /// Copy Diagnostics' text from its info JSON; nil, logged, if the core couldn't make it.
    package static func logDiagnostics(_ infoJSON: String) -> String? {
        CoreCall.optionalText(df_log_diagnostics(infoJSON), "diagnostics")
    }
}

extension SceneKind {
    /// How the scene bends light: 0 not at all, 1 black hole (with a shadow), 2 wormhole.
    package var lensing: Float { traits.lensing }

    var traits: SceneTraits {
        guard let t = SceneTraits.all[self] else { fatalError("the core has no traits for \(rawValue)") }
        return t
    }

    /// How the scene is drawn (crates/core/src/render_recipe.rs), as the Windows port draws it too.
    package var recipe: RenderRecipe {
        guard let r = RenderRecipe.all[self] else { fatalError("the core has no render recipe for \(rawValue)") }
        return r
    }
}

/// What the app asks of a scene outside its frames (`SceneKind`'s traits), from the core's table.
package struct SceneTraits: Decodable {
    let listed: Bool
    let extraBloom: Double
    let drawsRealSky: Bool
    let showsLiveEarth: Bool
    let hasTilt: Bool
    let hasPlanets: Bool
    let lensing: Float

    /// Every scene's, by SceneKind raw value; a stop if the core's table doesn't read, since the
    /// scene lists and the renderer need it.
    package static let all: [SceneKind: SceneTraits] = {
        let byName = CoreCall.required([String: SceneTraits].self, df_scene_traits(), "scene traits")
        return Dictionary(uniqueKeysWithValues: byName.compactMap { k, v in SceneKind(rawValue: k).map { ($0, v) } })
    }()
}

/// A scene's fragment function, bake kernel and bake textures, from the core.
package struct RenderRecipe: Decodable {
    package let fragment: String
    package let bake: String
    /// Each bake slot's format (`Renderer.Slot` order, a Metal pixel format name), nil where the
    /// scene binds a placeholder; `shellSlots` for a bake that traces the orbit shells.
    package let slots: [String?]
    package let shellSlots: [String?]

    /// Every scene's, by SceneKind raw value; a stop if the core's list doesn't read, since
    /// nothing can be drawn without it.
    package static let all: [SceneKind: RenderRecipe] = {
        let byName = CoreCall.required([String: RenderRecipe].self, df_render_recipes(), "render recipes")
        let all = Dictionary(uniqueKeysWithValues: byName.compactMap { k, v in SceneKind(rawValue: k).map { ($0, v) } })
        let slots = Renderer.Slot.allCases.count
        if let bad = all.first(where: { $0.value.slots.count != slots || $0.value.shellSlots.count != slots }) {
            fatalError("the core's render recipe for \(bad.key.rawValue) doesn't have \(slots) bake slots")
        }
        return all
    }()
}

/// A config handed to the core, for bakes, frames and the settings' questions about it. The
/// renderer asks for one each frame and the settings on each redraw; the last few made are reused
/// while the config stays the same (a transition draws two each frame), so a config is encoded
/// once per change.
package final class CoreConfig {
    let config: WallpaperConfig
    let handle: OpaquePointer
    /// The core couldn't read `config`, so `handle` holds the default config, for drawing only.
    let fallback: Bool
    /// The config `handle` holds: `config`, or the default one in a fallback. The renderer draws
    /// this one whole (its scene's pipelines, bloom and textures), so the buffers fit the shaders.
    let drawn: WallpaperConfig

    /// `c` in the core, kept under `key` (normally `c` itself).
    private init?(_ c: WallpaperConfig, key: WallpaperConfig? = nil) {
        guard let json = CoreCall.json(c), let h = json.withCString({ df_config_new($0) }) else { return nil }
        config = key ?? c
        drawn = c
        handle = h
        fallback = key != nil
    }

    deinit { df_config_free(handle) }

    /// Whether a bake for this config traces the orbit shells (lensed scenes with planets).
    package var needsShells: Bool { df_config_needs_shells(handle) }

    /// The camera's elevation for `c`'s scene; `fallback`, logged, if the core couldn't read `c`.
    static func cameraTilt(_ c: WallpaperConfig, fallback: Double) -> Double {
        with(c) { h in h.map { CoreCall.optionalNumber(df_config_camera_tilt($0), "camera tilt", fallback: fallback) } } ?? fallback
    }

    /// The moment Live Earth shows at `elapsed` on the scene's clock (the frames' formula);
    /// `now` if the core couldn't read `c`.
    static func liveEarthDate(_ c: WallpaperConfig, elapsed: Double, now: Double, timeLapse: Double) -> Double {
        with(c) { df_live_earth_date($0, elapsed, now, timeLapse) }
    }

    /// Where `c`'s scene looks at Earth from at `date`: the unit point below the camera and the
    /// distance from Earth's center, in Earth radii (Live Earth's place, or the Moon's).
    package static func liveEarthViewpoint(_ c: WallpaperConfig, date: Double) -> (point: SIMD3<Double>, distance: Double) {
        var p = [0.0, 0.0, 1.0]
        let d = with(c) { df_live_earth_viewpoint($0, date, &p) }
        return (SIMD3(p[0], p[1], p[2]), d)
    }

    /// The Time footer for `c`'s scene (Live Earth, Earth from the Moon or Live Moon) at `now`.
    package static func liveEarthSkyNote(_ c: WallpaperConfig, now: Date) -> String {
        CoreCall.optionalText(with(c) { df_live_earth_sky_note($0, now.timeIntervalSince1970) }, "sky note", fallback: "")
    }

    private static var recent: [CoreConfig] = []
    private static let lock = NSLock()

    package static func `for`(_ c: WallpaperConfig) -> CoreConfig {
        lock.lock()
        defer { lock.unlock() }
        if let i = recent.firstIndex(where: { $0.config == c }) {
            let hit = recent.remove(at: i)
            recent.insert(hit, at: 0)
            return hit
        }
        // The config is Codable with no failing values, so the core always reads it (--check-core).
        // If it ever doesn't, the default look keeps the wallpaper drawing; stopping is only for a
        // core that can't read even the default, when nothing can be drawn.
        var made = CoreConfig(c)
        if made == nil {
            Log.error("the core couldn't read the config; drawing the default look")
            made = CoreConfig(WallpaperConfig(), key: c)
        }
        guard let made else { fatalError("the core couldn't read the default config") }
        recent.insert(made, at: 0)
        if recent.count > 4 { recent.removeLast() }
        return made
    }

    /// Runs `body` with the core's handle for `c`, kept alive for the call: another thread can
    /// push it out of the cache meanwhile. The handle is nil when the core couldn't read `c`, so a
    /// question about it fails (and its caller keeps `c`) rather than answering for the default
    /// config, whose answers would replace the user's settings.
    package static func with<R>(_ c: WallpaperConfig, _ body: (OpaquePointer?) -> R) -> R {
        let made = self.for(c)
        return withExtendedLifetime(made) { body(made.fallback ? nil : made.handle) }
    }
}

/// What the wallpaper does about the system's reduce motion setting now (`Motion` in
/// crates/core/src/motion.rs): the scene clock's rate, whether frames are calmed (no sudden
/// brightenings, twinkles or blinking pulsars, and transitions dissolve) and whether it holds a
/// still.
package struct ReducedMotion: Equatable {
    package var rate: Double
    package var calm: Bool
    package var still: Bool

    package static let full = ReducedMotion(rate: 1, calm: false, still: false)

    /// For `c` while the system's setting is `systemReduceMotion`; full motion if the core
    /// couldn't read `c`.
    package static func effective(_ c: WallpaperConfig, systemReduceMotion: Bool) -> ReducedMotion {
        CoreConfig.with(c) { h in
            guard let h else { return .full }
            let m = df_motion(h, systemReduceMotion)
            return ReducedMotion(rate: m.rate, calm: m.calm, still: m.still)
        }
    }

    /// Whether anything is changed, for the Customize window's note.
    package var inEffect: Bool { self != .full }

    /// A transition of `seconds` real seconds on the slowed clock (`Motion::transition_seconds`).
    package func transitionSeconds(_ seconds: Double) -> Double { seconds * rate }
}

/// The core's event schedule for one view: the same seed gives the same events as the Swift one.
package final class CoreEvents {
    let seed: UInt64
    let enabled: Bool
    fileprivate let handle: OpaquePointer

    init(seed: UInt64, enabled: Bool) {
        self.seed = seed
        self.enabled = enabled
        handle = df_events_new(seed, enabled)
    }

    deinit { df_events_free(handle) }

    /// Every event kind by name, as the core lists them (`EventSchedule.Kind.named`).
    struct Named: Decodable { let name: String; let id: UInt64; let scene: String? }

    /// None, logged, if the core couldn't list them.
    static func kinds() -> [Named] { CoreCall.optional([Named].self, df_event_kinds(), "event kinds", fallback: []) }

    /// Why event `id` started at `t` couldn't be seen on a screen of any of `aspects`; nil if it
    /// could, or (logged) if the core couldn't tell.
    static func hiddenReason(_ id: UInt64, config c: WallpaperConfig, aspects: [Double], at t: Double) -> String? {
        var answered = false
        // NULL is an answer here (it could be seen) unless `answered` says the call failed
        let reason = CoreCall.answerText(CoreConfig.with(c) { df_event_hidden_reason(id, $0, aspects, aspects.count, t, &answered) })
        guard answered else {
            Log.error("the core couldn't tell whether event \(id) would be seen")
            return nil
        }
        return reason
    }

    /// When each event kind starts in the first `minutes`, as JSON [[id, name, [seconds]]]; nil,
    /// logged, if the core couldn't list them.
    static func list(seed: UInt64, minutes: Double, config c: WallpaperConfig) -> Data? {
        CoreCall.optionalData(CoreConfig.with(c) { df_events_list(seed, minutes, $0) }, "event list")
    }
}

/// A shader clock base shared by the views of one desktop (the core's DesktopClock), so screens
/// showing one scene stay in step; the core decides when it restarts. Each view reports whether
/// it shows, and the clock hears whether any does.
package final class CoreClock {
    /// The wallpaper's, for every screen; the Customize preview keeps its own.
    package static let desktop = CoreClock()

    private let handle: OpaquePointer?
    private var hidden: [ObjectIdentifier: Bool] = [:]

    package init() { handle = df_clock_new() }

    deinit { if let handle { df_clock_free(handle) } }

    /// Where the look on screen counts its shader clock from.
    package var base: Double { handle.map { df_clock_base($0) } ?? 0 }

    /// Whether `view` shows now, and whether the displays sleep or the session isn't active.
    package func seen(_ view: AnyObject, onScreen: Bool, asleep: Bool, now: Double) {
        hidden[ObjectIdentifier(view)] = !onScreen
        guard let handle else { return }
        df_clock_seen(handle, now, hidden.values.contains(false), asleep)
    }

    /// `view` is gone, so it no longer counts as showing. The clock hears it too: with every view
    /// gone (Show on Desktop off) it counts as unseen, so it restarts when one shows again later.
    package func forget(_ view: AnyObject, now: Double) {
        hidden[ObjectIdentifier(view)] = nil
        guard let handle else { return }
        df_clock_seen(handle, now, hidden.values.contains(false), false)
    }

    /// `config`'s scene cutting in at `now`; nothing if the clock last restarted for that scene.
    package func cut(now: Double, config: WallpaperConfig) {
        guard let handle else { return }
        // the drawn handle (the default look's, if the core couldn't read `config`), so the clock
        // follows what's on screen
        let c = CoreConfig.for(config)
        withExtendedLifetime(c) { df_clock_cut(handle, now, c.handle) }
    }

    /// Transition `id` starting at `start`: the outgoing look's base and the incoming one's, the
    /// same for every view asking with the same id.
    package func transition(id: Int, start: Double, to config: WallpaperConfig) -> (before: Double, after: Double) {
        guard let handle else { return (0, 0) }
        var before = 0.0
        let c = CoreConfig.for(config)   // the drawn handle, as in `cut`
        let after = withExtendedLifetime(c) { df_clock_transition(handle, UInt64(bitPattern: Int64(id)), start, c.handle, &before) }
        return (before, after)
    }
}

/// A bake's parameters from the core, and the camera it keeps for the frames drawn over it.
package final class CoreBake {
    fileprivate let handle: OpaquePointer
    package let params: BakeParams
    package let scene: SceneParamsGPU
    package let shells: Bool
    /// The last frame built over this bake, drawn again if the core fails a frame.
    fileprivate var lastFrame: FrameBuffers?
    fileprivate var frameFailureLogged = false
    fileprivate let lock = NSLock()

    /// nil if the core panicked making it.
    package init?(_ c: CoreConfig, width: Int, height: Int) {
        guard let h = df_bake(c.handle, UInt32(max(width, 1)), UInt32(max(height, 1))) else { return nil }
        guard let params: BakeParams = Core.value(df_bake_params(h)), let scene: SceneParamsGPU = Core.value(df_bake_scene(h)) else {
            // an empty buffer means a panic, which the core has logged already
            df_bake_free(h)
            return nil
        }
        handle = h
        self.params = params
        self.scene = scene
        shells = df_bake_shells(handle)
    }

    deinit { df_bake_free(handle) }
}

extension Core {
    /// One buffer item, copied out of the core. The layouts are generated for both languages from
    /// shaders/gpu_layouts.def, so the fields always agree; Rust rounds each struct up to 16 bytes,
    /// so the core's copy can end in up to 12 bytes of padding that Swift's leaves off. nil when
    /// empty, after a panic in the core, so the caller draws its last frame. Any other size is a
    /// layout bug, which stops the app: drawing on would freeze the wallpaper without a word.
    static func value<T>(_ b: DFBytes) -> T? {
        guard b.size > 0, let data = b.data else { return nil }
        if b.size != coreStride(T.self) { fatalError("\(T.self): \(b.size) bytes from the core, \(coreStride(T.self)) expected") }
        return data.loadUnaligned(as: T.self)
    }

    /// Empty after a panic, like a list with nothing in it; a size that isn't whole items is a
    /// layout bug, as in `value`.
    package static func list<T>(_ b: DFBytes) -> [T] {
        let stride = coreStride(T.self)
        if b.size % stride != 0 { fatalError("\(T.self): \(b.size) bytes from the core, not a multiple of \(stride)") }
        guard b.size > 0, let data = b.data else { return [] }
        return (0..<b.size / stride).map { data.loadUnaligned(fromByteOffset: $0 * stride, as: T.self) }
    }

    /// The size of one `T` in the core: Swift's, rounded up to 16 bytes.
    static func coreStride<T>(_: T.Type) -> Int { (MemoryLayout<T>.stride + 15) / 16 * 16 }

    /// The frame's buffers from the core. If the core panics, the last frame built over `bake`
    /// is drawn again, so the wallpaper holds still rather than the app quitting; nil if there's
    /// none yet. `wallClock` is now (Unix seconds), read once for the frame; `earthTimeLapse` is
    /// Live Earth's Earth seconds per scene second (0: real time); `calm` is reduced motion's
    /// (`ReducedMotion.calm`).
    package static func frame(_ c: CoreConfig, elapsed: Double, clockBase: Double = 0, width: Int, height: Int, bake: CoreBake,
                              events: CoreEvents, demo: [UInt64: Double], orbitTime: Double?, bloomOn: Bool,
                              wallClock: Double, earthTimeLapse: Double, calm: Bool = false) -> FrameBuffers? {
        let ids = Array(demo.keys), starts = ids.map { demo[$0]! }
        let f = ids.withUnsafeBufferPointer { idp in
            starts.withUnsafeBufferPointer { sp in
                // stride, not size: the core's sizeof includes the tail padding after bloom_on
                var input = DFFrameInput(size: MemoryLayout<DFFrameInput>.stride, elapsed: elapsed, clock_base: clockBase,
                                         width: UInt32(max(width, 1)), height: UInt32(max(height, 1)), events: events.handle,
                                         demo_ids: idp.baseAddress, demo_starts: sp.baseAddress, demo_count: ids.count,
                                         orbit_time: orbitTime ?? -1, wall_clock: wallClock,
                                         earth_time_lapse: earthTimeLapse, bloom_on: bloomOn, calm: calm)
                return df_frame(c.handle, bake.handle, &input)
            }
        }
        let built = f.flatMap(buffers)
        if let f { df_frame_free(f) }
        bake.lock.lock()
        defer { bake.lock.unlock() }
        if let built {
            bake.lastFrame = built
        } else if !bake.frameFailureLogged {
            // once per bake: a failing frame repeats every frame
            bake.frameFailureLogged = true
            Log.error("the core failed a frame; drawing the last one")
        }
        return built ?? bake.lastFrame
    }

    /// nil if a buffer came back empty.
    private static func buffers(_ f: OpaquePointer) -> FrameBuffers? {
        func one<T>(_ b: DFFrameBuffer) -> T? { value(df_frame_buffer(f, b.rawValue)) }
        func many<T>(_ b: DFFrameBuffer) -> [T] { list(df_frame_buffer(f, b.rawValue)) }
        guard let frame: FrameParams = one(DFFrameParams), let palette: PaletteGPU = one(DFFramePalette),
              let events: EventsGPU = one(DFFrameEvents), let galaxy: GalaxyGPU = one(DFFrameGalaxy),
              let scene: SceneParamsGPU = one(DFFrameScene) else { return nil }
        return FrameBuffers(frame: frame, palette: palette, events: events, galaxy: galaxy, scene: scene,
                            planets: many(DFFramePlanets), stars: many(DFFrameStars), lights: many(DFFrameLights),
                            skyPlanets: many(DFFrameSkyPlanets), labels: many(DFFrameLabels))
    }
}
