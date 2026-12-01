import CDeepFieldCore
import Foundation

/// Rare sky events among the background stars, and each scene's own. The Rust core schedules
/// them (`core/src/events.rs`): time is split into fixed slots per kind, and each slot rolls a
/// seeded random number to decide whether an event happens in it, when, and where. No state, so
/// any moment can be evaluated directly (handy for snapshots).
struct EventSchedule {
    let seed: UInt64
    let enabled: Bool
    /// The core's schedule, which the renderer's frames read.
    let core: CoreEvents

    init(seed: UInt64, enabled: Bool = true) {
        self.seed = seed
        self.enabled = enabled
        core = CoreEvents(seed: seed, enabled: enabled)
    }

    /// An event kind. Ids are stable: `--demo id:start` and the Customize window's "Show me"
    /// buttons use them; the core holds each kind's timing.
    struct Kind: Hashable {
        let id: UInt64
    }

    static let supernova = Kind(id: 1)
    static let comet = Kind(id: 2)
    // wormhole scene
    static let farSupernova = Kind(id: 3)
    static let throatFlare = Kind(id: 4)
    static let infall = Kind(id: 5)
    static let emergence = Kind(id: 6)
    // comet scene
    static let cometOutburst = Kind(id: 7)
    static let tailDisconnect = Kind(id: 8)
    // star close-up scene
    static let stellarFlare = Kind(id: 9)
    static let coronalEjection = Kind(id: 10)
    static let prominenceEruption = Kind(id: 11)
    static let surge = Kind(id: 12)
    static let shellEjection = Kind(id: 13)       // planetary nebula
    static let whiteStorm = Kind(id: 14)          // ringed planet
    static let substorm = Kind(id: 15)            // aurora from orbit
    static let cometImpact = Kind(id: 17)         // gas giant storms (16 was the parked remnant's flare)
    static let accretionOutburst = Kind(id: 18)   // protoplanetary disk
    static let neutronMerger = Kind(id: 19)       // ends each of its scene's cycles, never scheduled
    static let quasarFlare = Kind(id: 20)
    static let swarmWave = Kind(id: 21)           // dyson swarm
    static let starGlint = Kind(id: 22)           // rogue planet
    static let eclipseEruption = Kind(id: 23)
    static let blackHoleMerger = Kind(id: 24)     // like the neutron star merger

    /// Every event kind by name, with the scene it belongs to (nil for the shared sky events), for
    /// the command line's `deepfield event`.
    static let named: [(name: String, kind: Kind, scene: SceneKind?)] = {
        struct Entry: Decodable { let name: String; let id: UInt64; let scene: String? }
        guard let s = df_event_kinds() else { return [] }
        defer { df_string_free(s) }
        let entries = (try? JSONDecoder().decode([Entry].self, from: Data(bytes: s, count: strlen(s)))) ?? []
        return entries.map { ($0.name, Kind(id: $0.id), $0.scene.flatMap(SceneKind.init(rawValue:))) }
    }()

    /// Why one of `named` can't appear in `scene`, if it's a shared sky event and the scene draws
    /// the real sky; otherwise nil.
    static func realSkyReason(_ e: (name: String, kind: Kind, scene: SceneKind?), in scene: SceneKind) -> String? {
        guard e.scene == nil, scene.drawsRealSky else { return nil }
        return "\(scene.title) draws the real sky, so the \(e.name) event can't appear there; switch scenes first (`deepfield scenes` lists them)"
    }

    /// Why a supernova or comet started at `t` couldn't be seen on a screen of any of `aspects`
    /// (something covers the open sky, or it's too bright), for Show Me; nil if it could.
    static func hiddenReason(_ k: Kind, config c: WallpaperConfig, aspects: [Double], at t: Double) -> String? {
        guard let json = try? JSONEncoder().encode(c), let text = String(data: json, encoding: .utf8) else { return nil }
        return text.withCString { cfg in
            var answered = false
            guard let s = df_event_hidden_reason(k.id, cfg, aspects, aspects.count, t, &answered), answered else { return nil }
            defer { df_string_free(s) }
            return String(cString: s)
        }
    }

    /// When each event kind (the sky's and each scene's own) starts in the first `minutes`, at the
    /// configured frequencies: (id, name, start seconds). The id is what `--demo` takes.
    func list(minutes: Double, config c: WallpaperConfig) -> [(id: UInt64, name: String, starts: [Int])] {
        guard let json = try? JSONEncoder().encode(c), let text = String(data: json, encoding: .utf8) else { return [] }
        let data: Data? = text.withCString { cfg in
            guard let s = df_events_list(seed, minutes, cfg) else { return nil }
            defer { df_string_free(s) }
            return Data(bytes: s, count: strlen(s))
        }
        guard let data, let rows = (try? JSONSerialization.jsonObject(with: data)) as? [[Any]] else { return [] }
        return rows.compactMap { row in
            guard row.count == 3, let id = (row[0] as? NSNumber)?.uint64Value, let name = row[1] as? String,
                  let starts = row[2] as? [NSNumber] else { return nil }
            return (id, name, starts.map(\.intValue))
        }
    }
}
