import DeepFieldKit
import Foundation

/// `--check-schedule`: checks this app's side of the schedule, on plain schedules and a throwaway
/// defaults suite, without touching the saved settings. The rules themselves (rotation, edits,
/// timed starts, switching and the status line) are the core's tests (`crates/core/src/schedule.rs`);
/// these cover what reaches them from here: the calendar adapter through daylight saving, this
/// app's config model, the last switch as UserDefaults keeps it, and the pickers' names.
enum ScheduleCheck {
    static func run() -> Bool {
        var failures: [String] = []
        func expect(_ ok: Bool, _ what: String) { if !ok { failures.append(what) } }

        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "America/New_York")!
        func date(_ y: Int, _ m: Int, _ d: Int, _ h: Int, _ min: Int) -> Date {
            cal.date(from: DateComponents(year: y, month: m, day: d, hour: h, minute: min))!
        }
        let a = ScheduleEntry(target: .scene(.galaxy)), b = ScheduleEntry(target: .scene(.comet))

        // timed starts through the calendar: held across midnight, and 7:00 is still 7:00 local
        // across the March change
        var t = WallpaperSchedule()
        t.mode = .timed
        var morning = a, evening = b
        morning.minute = 7 * 60; evening.minute = 19 * 60 + 30
        t.entries = [morning, evening]
        expect(t.slot(at: date(2026, 11, 16, 6, 0), calendar: cal)?.entry.id == evening.id, "before 7 keeps last night's")
        expect(t.slot(at: date(2026, 11, 16, 12, 0), calendar: cal)?.next == date(2026, 11, 16, 19, 30), "timed next")
        expect(t.slot(at: date(2027, 3, 14, 7, 1), calendar: cal)?.entry.id == morning.id, "DST morning")

        // on the change days a time the clock skips moves forward by the gap (2:30 starts at 3:30)
        // and one it repeats takes the first pass, the rule the Linux and Windows calendars use too
        var la = Calendar(identifier: .gregorian)
        la.timeZone = TimeZone(identifier: "America/Los_Angeles")!
        func utc(_ y: Int, _ m: Int, _ d: Int, _ h: Int, _ min: Int) -> Date {
            var u = Calendar(identifier: .gregorian)
            u.timeZone = TimeZone(identifier: "UTC")!
            return u.date(from: DateComponents(year: y, month: m, day: d, hour: h, minute: min))!
        }
        var early = a, noonEntry = b
        noonEntry.minute = 12 * 60
        var dst = WallpaperSchedule()
        dst.mode = .timed
        early.minute = 2 * 60 + 30
        dst.entries = [early, noonEntry]
        // 2024-03-10, 2:00 PST jumps to 3:00 PDT: the 2:30 entry starts at 3:30 PDT (10:30 UTC)
        expect(dst.slot(at: utc(2024, 3, 10, 9, 0), calendar: la)?.next == utc(2024, 3, 10, 10, 30), "spring gap start")
        expect(dst.slot(at: utc(2024, 3, 10, 10, 15), calendar: la)?.entry.id == noonEntry.id, "before the moved start")
        expect(dst.slot(at: utc(2024, 3, 10, 10, 31), calendar: la)?.entry.id == early.id, "after the moved start")
        // 2024-11-03, 2:00 PDT falls back to 1:00 PST: 1:30 starts on the first pass (8:30 UTC)
        early.minute = 60 + 30
        dst.entries = [early, noonEntry]
        expect(dst.slot(at: utc(2024, 11, 3, 7, 30), calendar: la)?.next == utc(2024, 11, 3, 8, 30), "autumn overlap start")
        expect(dst.slot(at: utc(2024, 11, 3, 9, 0), calendar: la)?.entry.id == early.id, "held through the second pass")
        // zones whose jump isn't an hour or doesn't fall at 2:00 get the same rule: Lord Howe skips
        // 2:00 to 2:30 on 2024-10-06 (2:15 starts at 2:45), Nuuk skips 23:00 to 0:00 on 2024-03-30
        for (zone, y, m, d, minute, start, before) in [
            ("Australia/Lord_Howe", 2024, 10, 6, 2 * 60 + 15, utc(2024, 10, 5, 15, 45), utc(2024, 10, 5, 12, 0)),
            ("America/Nuuk", 2024, 3, 30, 23 * 60 + 30, utc(2024, 3, 31, 1, 30), utc(2024, 3, 30, 20, 0))] {
            var zc = Calendar(identifier: .gregorian)
            zc.timeZone = TimeZone(identifier: zone)!
            var e = a
            e.minute = minute
            var other = b
            other.minute = 12 * 60
            var z = WallpaperSchedule()
            z.mode = .timed
            z.entries = [e, other]
            expect(z.slot(at: before, calendar: zc)?.next == start, "\(zone) \(y)-\(m)-\(d) start")
        }
        expect(WallpaperSchedule().slot(at: Date()) == nil, "an empty schedule picks nothing")

        // the schedule and this app's config, saved and read back
        var r = WallpaperSchedule()
        r.entries = [a, b]
        r.intervalMinutes = 30
        r.anchor = date(2026, 11, 16, 9, 0)
        r.removed = .init(entry: ScheduleEntry(target: .scene(.pulsar)), step: 3)
        let saved = try? JSONDecoder().decode(WallpaperSchedule.self, from: JSONEncoder().encode(r))
        expect(saved == r, "saving and loading changed the schedule")
        let older = try? JSONDecoder().decode(WallpaperSchedule.self, from: Data(#"{"enabled": true, "anchor": 0}"#.utf8))
        expect(older?.enabled == true && older?.shift == 0 && older?.removed == nil
               && older?.anchor == Date(timeIntervalSinceReferenceDate: 0), "an older save")

        failures += running(r, at: r.anchor.addingTimeInterval(60), calendar: cal)

        // the status line on looks this app's config model makes (the rest of its rules are core tests)
        let preset = UserPreset(name: "Dusk", config: WallpaperConfig())
        let p = ScheduleEntry(target: .preset(preset.id))
        var plan = WallpaperSchedule()
        plan.enabled = true
        plan.entries = [a, p]
        plan.intervalMinutes = 1440
        plan.anchor = r.anchor
        func statusCheck(_ what: String, _ begins: String, entry: Int = 0, _ change: (inout ScheduleStatus) -> Void) {
            let at = plan.anchor.addingTimeInterval(Double(entry) * 86400 + 60)
            var look = WallpaperConfig()
            look.sceneImage["comet"] = ImageSettings(look)
            look.scene = entry == 0 ? .galaxy : .blackHole
            var s = ScheduleStatus(schedule: plan, config: look, presets: [preset],
                                   lastSlot: plan.slot(at: at)!.key, lastLook: look)
            change(&s)
            let text = s.text(at: at)
            expect(text.hasPrefix(begins) && text.contains("Next switch"), "status, \(what): \(text)")
        }
        let byHand = "You changed the look after the last switch. Next switch: "
        statusCheck("scene", "Now: Galaxy. Next switch: ") { _ in }
        statusCheck("another scene", byHand) { $0.config.scene = .comet }
        statusCheck("after a relaunch", "Now: Galaxy.") {
            var c = $0.config
            c.saturation = 1.0 / 3
            c.nebula = 0.1 + 0.2
            c.galaxyPitch = .pi
            c.levels = 1    // clamped when read back
            $0.lastLook = c
            $0.config = (try? JSONEncoder().encode(c)).flatMap(WallpaperConfig.decode) ?? WallpaperConfig()
        }
        statusCheck("a color that saving migrates", "Now: Dusk.", entry: 1) {
            $0.config.scene = .comet
            $0.config.cometIonColor = RGB(0.3, 0.6, 1.0)   // the ion tail's tuned light, an old saved value
            $0.lastLook = (try? JSONEncoder().encode($0.config)).flatMap(WallpaperConfig.decode)
        }
        // tilt: its own scene's only, and the same look in a save from when all scenes shared one
        func tilt(_ scene: SceneKind, _ x: Double) -> (inout ScheduleStatus) -> Void {
            { s in
                let active = s.config.scene
                s.config.scene = scene
                s.config.tilt = x
                s.config.scene = active
            }
        }
        statusCheck("the scene's tilt", byHand, entry: 1, tilt(.blackHole, 20))
        statusCheck("another scene's tilt", "Now: Dusk.", entry: 1, tilt(.comet, 20))
        statusCheck("another scene's tilt on one without", "Now: Galaxy.", tilt(.comet, 20))
        for kind in SceneKind.listed {
            let old = { (x: Double) in
                (try? JSONSerialization.data(withJSONObject: TiltCheck.oldSave(kind, tilt: x))).flatMap(WallpaperConfig.decode) ?? WallpaperConfig()
            }
            statusCheck("upgrading on \(kind)", "Now: Galaxy.") { $0.lastLook = old(20); $0.config = old(20) }
            statusCheck("upgrading on \(kind), then saving", "Now: Galaxy.") {
                $0.lastLook = old(20)
                $0.config = (try? JSONEncoder().encode(old(20))).flatMap(WallpaperConfig.decode) ?? WallpaperConfig()
                if kind != .comet { tilt(.comet, 9)(&$0) }
            }
            statusCheck("a tilt changed before upgrading on \(kind)", kind.hasTilt ? byHand : "Now: Galaxy.") { $0.lastLook = old(20); $0.config = old(8) }
            // a scheduled switch is the look picking the scene makes here: it brings the scene's own
            // tilt, and leaves the last scene's to come back to
            var c = old(20)
            c.scene = .comet
            c.tilt = 9
            guard let there = switched(to: kind, over: c), let back = switched(to: .comet, over: there) else {
                failures.append("a scheduled switch to \(kind) and back didn't happen")
                continue
            }
            expect(there == picking(kind, over: c), "a scheduled \(kind) isn't the look picking it makes")
            expect(there.tilt == (kind == .comet ? 9 : 20) && there.scene == kind, "a scheduled \(kind) shows another scene's tilt")
            expect(back == c, "a scheduled switch to \(kind) and back changed a tilt")
        }

        // intervals and lengths the pickers don't list are added to them, under names of their own
        expect(WallpaperSchedule.intervals.including(90) == [1, 5, 15, 30, 60, 90, 120, 240, 480, 1440], "a 90 minute interval isn't listed")
        expect(WallpaperSchedule.fades.including(2.5) == [0, 2, 2.5, 4, 8, 15, 30, 60], "a 2.5 s length isn't listed")
        expect([0.5, 45, 90, 2880].map(ScheduleTab.interval) == ["0.5 min", "45 min", "90 min", "48 hours"], "interval names")
        expect(WallpaperSchedule.intervals.map(ScheduleTab.interval)
               == ["1 min", "5 min", "15 min", "30 min", "Hour", "2 hours", "4 hours", "8 hours", "Day"], "usual interval names")
        expect([0, 2, 2.5, 60].map(ScheduleTab.length) == ["Instant", "2 s", "2.5 s", "60 s"], "length names")

        if failures.isEmpty { print("schedule OK") } else { failures.forEach { print("FAIL:", $0) } }
        return failures.isEmpty
    }

    private static func picking(_ kind: SceneKind, over c: WallpaperConfig) -> WallpaperConfig {
        var c = c
        c.scene = kind
        return c
    }

    /// What a schedule of one entry for `kind` leaves on screen over `c`: its switch, or `c` when
    /// that's showing already; nil if the core couldn't answer.
    private static func switched(to kind: SceneKind, over c: WallpaperConfig) -> WallpaperConfig? {
        var one = WallpaperSchedule()
        one.enabled = true
        one.entries = [ScheduleEntry(target: .scene(kind))]
        return one.evaluate(at: Date(), config: c, presets: [], state: ScheduleState(), fade: true).map { $0.switch?.config ?? c }
    }

    /// Running the schedule through the core, with the last switch kept in a throwaway defaults
    /// suite as 0.4.10 kept it, so an upgrade neither repeats a switch nor loses the look.
    private static func running(_ schedule: WallpaperSchedule, at now: Date, calendar: Calendar) -> [String] {
        let suite = "deepfield.check.schedule"
        guard let d = UserDefaults(suiteName: suite) else { return ["running: no throwaway defaults suite"] }
        d.removePersistentDomain(forName: suite)
        defer { d.removePersistentDomain(forName: suite) }
        var failures: [String] = []
        func expect(_ ok: Bool, _ what: String) { if !ok { failures.append("running: \(what)") } }
        let memory = ScheduleMemory(defaults: d)

        var s = schedule
        s.enabled = true
        s.removed = nil
        s.fadeSeconds = 4
        s.transition = .warp
        let start = WallpaperConfig()
        guard let slot = s.slot(at: now, calendar: calendar),
              let first = s.evaluate(at: now, config: start, presets: [], state: memory.state, fade: true, calendar: calendar),
              let sw = first.switch else { return ["running: the first look doesn't switch"] }
        expect(sw.config == picking(.galaxy, over: start), "the switch isn't the entry's look")
        expect(sw.seconds == 4 && sw.style == .warp, "the switch's fade or style")
        expect(abs(first.next!.timeIntervalSince(slot.next!) - 0.2) < 0.001, "the next look isn't just after the next switch")
        expect(s.evaluate(at: now, config: start, presets: [], state: memory.state, fade: false, calendar: calendar)?.switch?.seconds == 0,
               "the first look at launch fades")

        // kept under 0.4.10's keys, in its format
        memory.state = first.state
        expect(d.string(forKey: "scheduleLastSlot") == slot.key, "the last slot's key")
        let look = d.dictionary(forKey: "scheduleLastLook")
        expect(look?["slot"] as? String == slot.key && (look?["config"] as? Data).flatMap(WallpaperConfig.decode) == sw.config,
               "the last look")
        expect(memory.state == first.state, "the state doesn't read back")

        // as 0.4.10 left it: the same slot, changed by hand since, neither switches again nor
        // forgets the look it's compared with
        d.removePersistentDomain(forName: suite)
        var shown = start
        shown.scene = .galaxy
        d.set(slot.key, forKey: "scheduleLastSlot")
        d.set(["slot": slot.key, "config": (try? JSONEncoder().encode(shown)) ?? Data()] as [String: Any], forKey: "scheduleLastLook")
        let upgraded = memory.state
        expect(upgraded == ScheduleState(lastSlot: slot.key, lastLook: .init(slot: slot.key, config: shown)), "0.4.10's state doesn't read")
        var byHand = shown
        byHand.scene = .comet
        let again = s.evaluate(at: now.addingTimeInterval(600), config: byHand, presets: [], state: upgraded, fade: false, calendar: calendar)
        expect(again != nil && again?.switch == nil && again?.state == upgraded, "upgrading repeats the switch")
        let line = ScheduleStatus(schedule: s, config: byHand, presets: [], lastSlot: upgraded.lastSlot,
                                  lastLook: upgraded.lastLook?.config).text(at: now, calendar: calendar)
        expect(line.hasPrefix("You changed the look"), "upgrading forgets the look: \(line)")
        // a switch by a version before the look was kept: the slot alone
        d.removeObject(forKey: "scheduleLastLook")
        expect(memory.state == ScheduleState(lastSlot: slot.key), "a state without a look")

        // turning the schedule on forgets the slot (the core's rule), so the current entry shows again
        var off = s
        off.enabled = false
        expect(memory.state.changed(from: s, to: off) == memory.state, "turning the schedule off forgets the slot")
        memory.state = memory.state.changed(from: off, to: s)
        expect(memory.state.lastSlot == nil, "turning the schedule on doesn't forget the slot")
        expect(s.evaluate(at: now, config: shown, presets: [], state: memory.state, fade: true, calendar: calendar)?.state.lastSlot == slot.key,
               "a forgotten slot isn't recorded again")
        return failures
    }
}
