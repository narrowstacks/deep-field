import Foundation

/// Rare sky events among the background stars, and each scene's own. The Rust core schedules
/// them (`crates/core/src/events.rs`): time is split into fixed slots per kind, and each slot rolls a
/// seeded random number to decide whether an event happens in it, when, and where. No state, so
/// any moment can be evaluated directly (handy for snapshots).
package struct EventSchedule {
    let seed: UInt64
    let enabled: Bool
    /// The core's schedule, which the renderer's frames read.
    package let core: CoreEvents

    package init(seed: UInt64, enabled: Bool = true) {
        self.seed = seed
        self.enabled = enabled
        core = CoreEvents(seed: seed, enabled: enabled)
    }

    /// An event kind. Ids are stable: `--demo id:start` and the Customize window's "Show me"
    /// buttons use them. The core holds each kind's id, name and timing (`df_event_kinds`), so
    /// the kinds below are looked up there by name rather than numbered again here.
    package struct Kind: Hashable {
        package let id: UInt64

        /// The core's kind with this name. One the core doesn't list (a misspelled name, or the
        /// core failing to list them) gets id 0, which no event has, so it shows nothing; it's
        /// logged, and `--check-core` fails on it.
        init(named name: String) {
            if let found = EventSchedule.named.first(where: { $0.name == name }) {
                id = found.kind.id
            } else {
                Log.error("the core lists no event kind named \(name)")
                id = 0
            }
        }

        init(id: UInt64) { self.id = id }
    }

    package static let supernova = Kind(named: "supernova")
    package static let comet = Kind(named: "comet")
    // wormhole scene
    package static let farSupernova = Kind(named: "farSupernova")
    package static let throatFlare = Kind(named: "throatFlare")
    package static let infall = Kind(named: "infall")
    package static let emergence = Kind(named: "emergence")
    // comet scene
    package static let cometOutburst = Kind(named: "cometOutburst")
    package static let tailDisconnect = Kind(named: "tailDisconnect")
    // star close-up scene
    package static let stellarFlare = Kind(named: "stellarFlare")
    package static let coronalEjection = Kind(named: "coronalEjection")
    package static let prominenceEruption = Kind(named: "prominenceEruption")
    package static let surge = Kind(named: "surge")
    package static let shellEjection = Kind(named: "shellEjection")             // planetary nebula
    package static let whiteStorm = Kind(named: "whiteStorm")                   // ringed planet
    package static let substorm = Kind(named: "substorm")                       // aurora from orbit
    package static let cometImpact = Kind(named: "cometImpact")                 // gas giant storms
    package static let accretionOutburst = Kind(named: "accretionOutburst")     // protoplanetary disk
    package static let neutronMerger = Kind(named: "neutronMerger")             // ends each of its scene's cycles, never scheduled
    package static let quasarFlare = Kind(named: "quasarFlare")
    package static let swarmWave = Kind(named: "swarmWave")                     // dyson swarm
    package static let starGlint = Kind(named: "starGlint")                     // rogue planet
    package static let eclipseEruption = Kind(named: "eclipseEruption")
    package static let blackHoleMerger = Kind(named: "blackHoleMerger")         // like the neutron star merger

    /// Every event kind by name, with the scene it belongs to (nil for the shared sky events), for
    /// the command line's `deepfield event`.
    package static let named: [(name: String, kind: Kind, scene: SceneKind?)] = {
        CoreEvents.kinds().map { ($0.name, Kind(id: $0.id), $0.scene.flatMap(SceneKind.init(rawValue:))) }
    }()

    /// Why one of `named` can't appear in `scene`, if it's a shared sky event and the scene draws
    /// the real sky; otherwise nil.
    package static func realSkyReason(_ e: (name: String, kind: Kind, scene: SceneKind?), in scene: SceneKind) -> String? {
        guard e.scene == nil, scene.drawsRealSky else { return nil }
        return "\(scene.title) draws the real sky, so the \(e.name) event can't appear there; switch scenes first (`deepfield scenes` lists them)"
    }

    /// Why a supernova or comet started at `t` couldn't be seen on a screen of any of `aspects`
    /// (something covers the open sky, or it's too bright), for Show Me; nil if it could, or
    /// (logged) if the core couldn't tell.
    package static func hiddenReason(_ k: Kind, config c: WallpaperConfig, aspects: [Double], at t: Double) -> String? {
        CoreEvents.hiddenReason(k.id, config: c, aspects: aspects, at: t)
    }

    /// When each event kind (the sky's and each scene's own) starts in the first `minutes`, at the
    /// configured frequencies: (id, name, start seconds). The id is what `--demo` takes.
    package func list(minutes: Double, config c: WallpaperConfig) -> [(id: UInt64, name: String, starts: [Int])] {
        guard let data = CoreEvents.list(seed: seed, minutes: minutes, config: c) else { return [] }
        guard let rows = (try? JSONSerialization.jsonObject(with: data)) as? [[Any]] else {
            Log.error("the core's event list didn't decode")
            return []
        }
        return rows.compactMap { row in
            guard row.count == 3, let id = (row[0] as? NSNumber)?.uint64Value, let name = row[1] as? String,
                  let starts = row[2] as? [NSNumber] else { return nil }
            return (id, name, starts.map(\.intValue))
        }
    }
}
