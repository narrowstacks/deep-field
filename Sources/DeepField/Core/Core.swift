import CDeepFieldCore
import Foundation

/// The Rust core (ffi/ in the repo), shared with the Windows port. Data crosses as JSON in the
/// saved config's format; each call here wraps one function of `deepfield_core.h`.
enum Core {
    static var version: String { String(cString: df_core_version()) }

    /// Panic lines the core logged (a site that repeats is logged at its 1st, 10th, 100th...
    /// time), for `--check-core`.
    private(set) static var panicsLogged = 0

    /// Sends the core's panic messages to the system log. A call that panicked returns its failure
    /// value (NULL, an empty buffer, -1) instead of taking the app down.
    static func startLogging() {
        df_set_log { message in
            Core.panicsLogged += 1
            NSLog("DeepField: %@", message.map { String(cString: $0) } ?? "core panic")
        }
    }

    /// The config as the core reads it: its saved JSON, loaded and written back out by Rust.
    static func normalized(_ configJSON: Data) -> Data? {
        call(configJSON, df_config_normalize)
    }

    /// The same for a config held in memory with some values changed: no old-color migration.
    static func normalizedLive(_ configJSON: Data) -> Data? {
        call(configJSON, df_config_normalize_live)
    }

    /// The default config, as saved JSON.
    static func defaultConfig() -> Data { take(df_config_default()) ?? Data() }

    /// The palette presets as the core lists them, JSON.
    static func paletteJSON() -> Data { take(df_palette_presets()) ?? Data() }

    /// The shared palette presets as picks, the default first.
    static let palettePresets: [(String, PaletteConfig)] = {
        struct Named: Decodable { let name: String; let palette: PaletteConfig }
        let list = (try? JSONDecoder().decode([Named].self, from: paletteJSON())) ?? []
        return list.map { ($0.name, $0.palette) }
    }()

    /// Each star type's swatch color, by StarType raw value.
    static let starColors: [String: RGB] =
        (try? JSONDecoder().decode([String: RGB].self, from: take(df_star_colors()) ?? Data())) ?? [:]

    /// The scene's color presets for a config, as JSON (`ColorPreset`).
    static func colorPresets(_ scene: String, _ configJSON: Data) -> Data? {
        guard let config = String(data: configJSON, encoding: .utf8) else { return nil }
        return scene.withCString { s in config.withCString { c in take(df_color_presets(s, c)) } }
    }

    /// The config with the scene's preset `name` applied; nil when there's no such preset.
    static func applyColorPreset(_ scene: String, _ name: String, _ configJSON: Data) -> Data? {
        guard let config = String(data: configJSON, encoding: .utf8) else { return nil }
        return scene.withCString { s in name.withCString { n in config.withCString { c in take(df_color_preset_apply(s, n, c)) } } }
    }

    /// Passes `input` as a C string and takes ownership of the string the core returns.
    private static func call(_ input: Data, _ f: (UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>?) -> Data? {
        guard let text = String(data: input, encoding: .utf8) else { return nil }
        return text.withCString { take(f($0)) }
    }

    /// Copies out a string the core returned and frees it.
    private static func take(_ out: UnsafeMutablePointer<CChar>?) -> Data? {
        guard let out else { return nil }
        defer { df_string_free(out) }
        return Data(bytes: out, count: strlen(out))
    }
}

extension SceneKind {
    /// How the scene bends light: 0 not at all, 1 black hole (with a shadow), 2 wormhole.
    var lensing: Float { rawValue.withCString { df_scene_lensing($0) } }
}

/// A config handed to the core for bakes and frames. The renderer asks for one each frame; the
/// last few made are reused while the config stays the same (a transition draws two each frame).
final class CoreConfig {
    let config: WallpaperConfig
    fileprivate let handle: OpaquePointer

    private init?(_ c: WallpaperConfig) {
        guard let data = try? JSONEncoder().encode(c), let json = String(data: data, encoding: .utf8),
              let h = json.withCString({ df_config_new($0) }) else { return nil }
        config = c
        handle = h
    }

    deinit { df_config_free(handle) }

    /// Whether a bake for this config traces the orbit shells (lensed scenes with planets).
    var needsShells: Bool { df_config_needs_shells(handle) }

    private static var recent: [CoreConfig] = []
    private static let lock = NSLock()

    static func `for`(_ c: WallpaperConfig) -> CoreConfig {
        lock.lock()
        defer { lock.unlock() }
        if let i = recent.firstIndex(where: { $0.config == c }) {
            let hit = recent.remove(at: i)
            recent.insert(hit, at: 0)
            return hit
        }
        // the config is Codable with no failing values, so the core always reads it (--check-core)
        guard let made = CoreConfig(c) else { fatalError("the core couldn't read the config") }
        recent.insert(made, at: 0)
        if recent.count > 4 { recent.removeLast() }
        return made
    }
}

/// The core's event schedule for one view: the same seed gives the same events as the Swift one.
final class CoreEvents {
    let seed: UInt64
    let enabled: Bool
    fileprivate let handle: OpaquePointer

    init(seed: UInt64, enabled: Bool) {
        self.seed = seed
        self.enabled = enabled
        handle = df_events_new(seed, enabled)
    }

    deinit { df_events_free(handle) }
}

/// A shader clock base shared by the views of one desktop (the core's DesktopClock), so screens
/// showing one scene stay in step; the core decides when it restarts. Each view reports whether
/// it shows, and the clock hears whether any does.
final class CoreClock {
    /// The wallpaper's, for every screen; the Customize preview keeps its own.
    static let desktop = CoreClock()

    private let handle: OpaquePointer?
    private var hidden: [ObjectIdentifier: Bool] = [:]

    init() { handle = df_clock_new() }

    deinit { if let handle { df_clock_free(handle) } }

    /// Where the look on screen counts its shader clock from.
    var base: Double { handle.map { df_clock_base($0) } ?? 0 }

    /// Whether `view` shows now, and whether the displays sleep or the session isn't active.
    func seen(_ view: AnyObject, onScreen: Bool, asleep: Bool, now: Double) {
        hidden[ObjectIdentifier(view)] = !onScreen
        guard let handle else { return }
        df_clock_seen(handle, now, hidden.values.contains(false), asleep)
    }

    /// `view` is gone, so it no longer counts as showing.
    func forget(_ view: AnyObject) { hidden[ObjectIdentifier(view)] = nil }

    /// `config`'s scene cutting in at `now`; nothing if the clock last restarted for that scene.
    func cut(now: Double, config: WallpaperConfig) {
        if let handle { df_clock_cut(handle, now, CoreConfig.for(config).handle) }
    }

    /// Transition `id` starting at `start`: the outgoing look's base and the incoming one's, the
    /// same for every view asking with the same id.
    func transition(id: Int, start: Double, to config: WallpaperConfig) -> (before: Double, after: Double) {
        guard let handle else { return (0, 0) }
        var before = 0.0
        let after = df_clock_transition(handle, UInt64(bitPattern: Int64(id)), start, CoreConfig.for(config).handle,
                                        &before)
        return (before, after)
    }
}

/// A bake's parameters from the core, and the camera it keeps for the frames drawn over it.
final class CoreBake {
    fileprivate let handle: OpaquePointer
    let params: BakeParams
    let scene: SceneParamsGPU
    let shells: Bool
    /// The last frame built over this bake, drawn again if the core fails a frame.
    fileprivate var lastFrame: FrameBuffers?
    fileprivate let lock = NSLock()

    /// nil if the core panicked making it.
    init?(_ c: CoreConfig, width: Int, height: Int) {
        guard let h = df_bake(c.handle, UInt32(max(width, 1)), UInt32(max(height, 1))) else { return nil }
        handle = h
        params = Core.value(df_bake_params(handle))
        scene = Core.value(df_bake_scene(handle))
        shells = df_bake_shells(handle)
    }

    deinit { df_bake_free(handle) }
}

extension Core {
    /// One buffer item, copied out of the core. The layouts are generated for both languages from
    /// shaders/gpu_layouts.def, so the fields always agree; Rust rounds each struct up to 16 bytes,
    /// so the core's copy can end in up to 12 bytes of padding that Swift's leaves off.
    static func value<T>(_ b: DFBytes) -> T {
        if b.size != coreStride(T.self) { fatalError("\(T.self): \(b.size) bytes from the core, \(coreStride(T.self)) expected") }
        return b.data!.loadUnaligned(as: T.self)
    }

    static func list<T>(_ b: DFBytes) -> [T] {
        let stride = coreStride(T.self)
        if b.size % stride != 0 { fatalError("\(T.self): \(b.size) bytes from the core, not a multiple of \(stride)") }
        guard b.size > 0, let data = b.data else { return [] }
        return (0..<b.size / stride).map { data.loadUnaligned(fromByteOffset: $0 * stride, as: T.self) }
    }

    /// The size of one `T` in the core: Swift's, rounded up to 16 bytes.
    static func coreStride<T>(_: T.Type) -> Int { (MemoryLayout<T>.stride + 15) / 16 * 16 }

    /// The frame's buffers from the core. If the core panics, the last frame built over `bake`
    /// is drawn again, so the wallpaper holds still rather than the app quitting; nil if there's
    /// none yet.
    static func frame(_ c: CoreConfig, elapsed: Double, clockBase: Double = 0, width: Int, height: Int, bake: CoreBake,
                      events: CoreEvents, demo: [UInt64: Double], orbitTime: Double?, bloomOn: Bool) -> FrameBuffers? {
        let ids = Array(demo.keys), starts = ids.map { demo[$0]! }
        let f = df_frame(c.handle, elapsed, clockBase, UInt32(max(width, 1)), UInt32(max(height, 1)), bake.handle, events.handle,
                         ids, starts, ids.count, orbitTime ?? -1, bloomOn)
        let built = f.map(buffers)
        if let f { df_frame_free(f) }
        bake.lock.lock()
        defer { bake.lock.unlock() }
        if let built { bake.lastFrame = built }
        return built ?? bake.lastFrame
    }

    private static func buffers(_ f: OpaquePointer) -> FrameBuffers {
        FrameBuffers(frame: value(df_frame_buffer(f, DFFrameParams.rawValue)),
                     palette: value(df_frame_buffer(f, DFFramePalette.rawValue)),
                     events: value(df_frame_buffer(f, DFFrameEvents.rawValue)),
                     galaxy: value(df_frame_buffer(f, DFFrameGalaxy.rawValue)),
                     scene: value(df_frame_buffer(f, DFFrameScene.rawValue)),
                     planets: list(df_frame_buffer(f, DFFramePlanets.rawValue)),
                     stars: list(df_frame_buffer(f, DFFrameStars.rawValue)),
                     lights: list(df_frame_buffer(f, DFFrameLights.rawValue)),
                     skyPlanets: list(df_frame_buffer(f, DFFrameSkyPlanets.rawValue)),
                     labels: list(df_frame_buffer(f, DFFrameLabels.rawValue)))
    }
}
