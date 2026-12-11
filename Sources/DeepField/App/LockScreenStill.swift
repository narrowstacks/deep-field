import AppKit
import DeepFieldKit

/// Opt-in (`WallpaperConfig.lockScreenStill`): keeps a full-color still of the current scene as
/// each screen's desktop picture, so the lock screen and the login screen, which show the
/// desktop picture instead of our window, match the animated wallpaper.
///
/// Before replacing a screen's picture it remembers the original (URL and options, keyed by
/// display UUID) and puts it back when the setting is turned off. The still is re-rendered,
/// debounced, when the look of the scene changes and when screens change; a screen whose
/// picture the user has since changed is left alone until they press "Set now". Quitting the
/// app leaves the still in place, which is the point.
final class LockScreenStill: ObservableObject {
    static let shared = LockScreenStill()

    /// For the System section: what was last done, or what went wrong.
    @Published private(set) var status = ""
    /// A render is in flight.
    @Published private(set) var busy = false

    static let folder = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        .appendingPathComponent("Deep Field/Lock Screen", isDirectory: true)

    private let defaults = UserDefaults.standard
    private let originalsKey = "lockScreenStillOriginals"   // display UUID -> archived picture
    private let currentKey = "lockScreenStillCurrent"       // display UUID -> path of our still
    private var observers: [NSObjectProtocol] = []
    private var refreshWork: DispatchWorkItem?
    private var generation = 0
    private var wasEnabled = false
    private var lastLook: WallpaperConfig?
    private var lastScreens: [String: [Int]] = [:]

    private var config: WallpaperConfig { ConfigStore.shared.config }
    var isEnabled: Bool { config.lockScreenStill }

    func start() {
        guard observers.isEmpty else { return }
        wasEnabled = isEnabled
        lastLook = Self.look(config)
        lastScreens = Self.screenSignature()
        observers.append(NotificationCenter.default.addObserver(
            forName: ConfigStore.changed, object: nil, queue: .main) { [weak self] _ in self?.configChanged() })
        observers.append(NotificationCenter.default.addObserver(
            forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main
        ) { [weak self] _ in self?.screensChanged() })
        // catch up with changes made while the app wasn't running (a new display, a new build)
        if isEnabled { scheduleRefresh(after: 2) } else { restore() }
    }

    /// "Set now": renders and applies to every screen, including ones whose picture the user
    /// changed since our last refresh.
    func setNow() { refresh(force: true) }

    // MARK: triggers

    private func configChanged() {
        let c = config
        if c.lockScreenStill != wasEnabled {
            wasEnabled = c.lockScreenStill
            lastLook = Self.look(c)
            if wasEnabled { refresh(force: true) } else { cancel(); restore() }
            return
        }
        // the look is a round trip through the core, so it's only asked for while the still is on
        guard wasEnabled else { return }
        let look = Self.look(c)
        guard look != lastLook else { return }
        lastLook = look
        scheduleRefresh(after: 3)
    }

    private func screensChanged() {
        let sig = Self.screenSignature()
        guard sig != lastScreens else { return }
        lastScreens = sig
        // when off, a display that was detached at the time gets its picture back now
        if isEnabled { scheduleRefresh(after: 3) } else { restore() }
    }

    private func scheduleRefresh(after delay: TimeInterval) {
        refreshWork?.cancel()
        let work = DispatchWorkItem { [weak self] in self?.refresh(force: false) }
        refreshWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: work)
    }

    private func cancel() {
        refreshWork?.cancel()
        generation += 1   // drops renders still in flight
        busy = false
        status = ""       // it was about the still; restoring sets its own
    }

    // MARK: rendering

    /// What the still depends on (from the core, `crates/core/src/still.rs`): equal looks need no new still.
    static func look(_ c: WallpaperConfig) -> WallpaperConfig { StillCore.lockLook(c) }

    private static let leftAlone = tr("mac-lock-screen-still-not-updated-you-chose-another")

    private struct Target { let key: String; let width: Int; let height: Int }

    /// What became of one display in an update. A failure carries its status line and the reason
    /// alone, for a summary.
    private enum Outcome: Equatable { case set, failed(status: String, why: String), disconnected, kept }

    private struct Tally {
        var set = 0, disconnected = 0
        var kept = 0   // left with a picture the user chose
        var failures: [(status: String, why: String)] = []

        mutating func add(_ outcome: Outcome) {
            switch outcome {
            case .set: set += 1
            case let .failed(status, why): failures.append((status, why))
            case .disconnected: disconnected += 1
            case .kept: kept += 1
            }
        }

        /// The different failure lines, in display order.
        private var reasons: [(status: String, why: String)] {
            var seen = Set<String>()
            return failures.filter { seen.insert($0.status).inserted }
        }

        /// The status of an update that set no display but had failures: every different reason,
        /// so one display's failure doesn't hide another's.
        var failureStatus: String {
            let r = reasons
            return r.count == 1 ? r[0].status : r.map { Self.sentence($0.status) }.joined(separator: " ")
        }

        /// The status of an update that set at least one display. The failures stay one short
        /// clause: their reason when they share one, else just that they differ.
        var summary: String {
            let when = DateFormatter.localizedString(from: Date(), dateStyle: .none, timeStyle: .short)
            var s = tr("mac-lock-set-on", ["count": set, "time": when])
            let r = reasons
            if !r.isEmpty {
                s += " " + (r.count == 1 ? tr("mac-lock-not-updated-one", ["count": failures.count, "reason": Self.sentence(r[0].why)])
                                         : tr("mac-lock-not-updated-mixed", ["count": failures.count]))
            }
            if disconnected > 0 { s += " " + tr("mac-lock-skipped", ["count": disconnected]) }
            if kept > 0 { s += " " + tr("mac-lock-left", ["count": kept]) }
            return s
        }

        private static func sentence(_ s: String) -> String { s.hasSuffix(".") ? s : s + "." }   // a system error may end with its own
    }

    private func refresh(force: Bool) {
        refreshWork?.cancel()
        guard isEnabled else { return }
        generation += 1
        let gen = generation
        let originals = loadOriginals()
        var tally = Tally()
        let targets: [Target] = NSScreen.screens.compactMap { screen in
            guard let key = Self.displayKey(screen) else { return nil }
            // the user picked another picture since we last set ours: leave it unless forced
            if !force, originals[key] != nil, !isOurs(NSWorkspace.shared.desktopImageURL(for: screen)) {
                tally.add(.kept)
                return nil
            }
            let (w, h) = Self.nativePixelSize(screen)
            return Target(key: key, width: w, height: h)
        }
        if targets.isEmpty {
            // the new generation dropped any render in flight, so nothing else will end it
            busy = false
            status = tally.kept > 0 ? Self.leftAlone : tr("mac-lock-screen-still-not-updated-no-display-is")
            return
        }
        busy = true
        status = ""   // this run's own outcome from here on
        render(targets[...], config: config, force: force, generation: gen, tally: tally)
    }

    /// One screen at a time, so only one full-resolution bake is alive at once.
    private func render(_ targets: ArraySlice<Target>, config c: WallpaperConfig, force: Bool, generation gen: Int,
                        tally: Tally) {
        guard let t = targets.first else {
            busy = false
            cleanUp()
            if tally.set > 0 {
                status = tally.summary
            } else if !tally.failures.isEmpty {
                status = tally.failureStatus
            }   // else it already says why nothing was set
            return
        }
        // the config is Codable with no failing values, so a nil plan is a core bug (--check-core),
        // logged by CoreCall; this display fails like any other and the rest still get theirs
        guard let plan = StillCore.lockPlan(c, width: t.width, height: t.height) else {
            let why = "the core couldn't plan it"
            let status = tr("lock-screen-make-failed", ["error": why])
            if self.status.isEmpty { self.status = status }
            var tally = tally
            tally.add(.failed(status: status, why: why))
            render(targets.dropFirst(), config: c, force: force, generation: gen, tally: tally)
            return
        }
        let factor = plan.factor
        let w = (t.width + factor - 1) / factor, h = (t.height + factor - 1) / factor
        let url = Self.folder.appendingPathComponent("\(t.key)-\(Int(Date().timeIntervalSince1970 * 1000)).png")
        let t0 = CFAbsoluteTimeGetCurrent()
        FrameCapture.render(config: plan.config, width: w, height: h, time: plan.time, eventsEnabled: false, demo: [:]) { frame in
            DispatchQueue.global(qos: .utility).async {
                var error: String?
                if let frame, let image = FrameCapture.upscaled(frame, factor: factor, width: t.width, height: t.height, nearest: plan.nearest) {
                    do {
                        try FileManager.default.createDirectory(at: Self.folder, withIntermediateDirectories: true)
                        try FrameCapture.writePNG(image, to: url)
                    } catch let e { error = e.localizedDescription }
                } else {
                    error = "rendering failed"
                }
                DispatchQueue.main.async {
                    guard gen == self.generation, self.isEnabled else {
                        try? FileManager.default.removeItem(at: url)
                        return
                    }
                    Log.detail(String(format: "lock screen still %dx%d (shaded %dx%d) in %.0f ms", t.width, t.height, w, h,
                                      (CFAbsoluteTimeGetCurrent() - t0) * 1000))
                    let outcome: Outcome
                    if let error {
                        self.status = tr("lock-screen-make-failed", ["error": error])
                        outcome = .failed(status: self.status, why: error)
                    } else {
                        outcome = self.apply(url, to: t.key, force: force)
                    }
                    if outcome != .set { try? FileManager.default.removeItem(at: url) }
                    var tally = tally
                    tally.add(outcome)
                    self.render(targets.dropFirst(), config: c, force: force, generation: gen, tally: tally)
                }
            }
        }
    }

    // MARK: desktop pictures

    private static let stillOptions: [NSWorkspace.DesktopImageOptionKey: Any] = [
        .imageScaling: NSImageScaling.scaleProportionallyUpOrDown.rawValue,
        .allowClipping: true,
        .fillColor: NSColor.black,
    ]

    /// Sets our still on the display `key`, first remembering the picture it replaces.
    private func apply(_ url: URL, to key: String, force: Bool) -> Outcome {
        guard let screen = Self.screen(for: key) else {
            if status.isEmpty { status = tr("mac-lock-screen-still-not-updated-the-display-was") }   // keeps an earlier failure
            return .disconnected
        }
        let ws = NSWorkspace.shared
        var originals = loadOriginals()
        let previous = ws.desktopImageURL(for: screen)
        var recorded = false
        if !isOurs(previous) {
            if originals[key] != nil && !force {   // changed by the user mid-render
                if status.isEmpty { status = Self.leftAlone }
                return .kept
            }
            originals[key] = Picture(url: previous, options: ws.desktopImageOptions(for: screen) ?? [:])
            saveOriginals(originals)
            recorded = true
        }
        do {
            try ws.setDesktopImageURL(url, for: screen, options: Self.stillOptions)
        } catch {
            if recorded { originals[key] = nil; saveOriginals(originals) }
            status = tr("mac-lock-set-failed", ["error": error.localizedDescription])
            return .failed(status: status, why: error.localizedDescription)
        }
        var current = defaults.dictionary(forKey: currentKey) as? [String: String] ?? [:]
        current[key] = url.path
        defaults.set(current, forKey: currentKey)
        return .set
    }

    /// Puts back the remembered pictures of attached displays. Displays that aren't attached
    /// keep their records and are restored when they come back (while the setting is off).
    private func restore() {
        var originals = loadOriginals()
        var current = defaults.dictionary(forKey: currentKey) as? [String: String] ?? [:]
        guard !originals.isEmpty || !current.isEmpty else { return }
        let ws = NSWorkspace.shared
        var restored = 0
        var problems: [String] = []
        for (key, original) in originals {
            guard let screen = Self.screen(for: key) else { continue }
            if isOurs(ws.desktopImageURL(for: screen)) {
                // the original may have been deleted or be on a disk that isn't mounted
                let target = original.url.flatMap { FileManager.default.isReadableFile(atPath: $0.path) ? $0 : nil }
                    ?? Self.defaultDesktopPicture
                guard let target else {   // reported below, from what the display shows
                    originals[key] = nil
                    continue   // keeps current[key], so the still's file isn't deleted from under it
                }
                do {
                    try ws.setDesktopImageURL(target, for: screen, options: target == original.url ? original.options : [:])
                    if target == original.url {
                        restored += 1
                    } else {
                        problems.append(tr("mac-lock-original-gone-default", ["display": screen.localizedName]))
                    }
                } catch {
                    problems.append("\(screen.localizedName): \(error.localizedDescription)")
                    continue
                }
            }
            // if the picture isn't ours any more, the user replaced it: nothing to restore
            originals[key] = nil
            current[key] = nil
        }
        // still files of displays that have no record left and aren't attached are dropped too
        for key in current.keys where originals[key] == nil && Self.screen(for: key) == nil { current[key] = nil }
        saveOriginals(originals)
        defaults.set(current, forKey: currentKey)
        cleanUp()
        // A still with no record left has nothing to go back to. Checking this on every restore,
        // not only when the record is dropped, keeps the line up for as long as the still shows.
        for key in current.keys.sorted() where originals[key] == nil {
            guard let screen = Self.screen(for: key), isOurs(ws.desktopImageURL(for: screen)) else { continue }
            problems.append(tr("mac-lock-original-gone-kept", ["display": screen.localizedName]))
        }
        // empty when nothing was put back or went wrong, so an earlier status doesn't look current
        var lines = problems.map { $0.hasSuffix(".") ? $0 : $0 + "." }   // a system error may end with its own
        if restored > 0 { lines.insert(tr("mac-lock-restored", ["count": restored]), at: 0) }
        status = lines.joined(separator: " ")
    }

    /// Deletes stills no display uses any more.
    private func cleanUp() {
        let current = defaults.dictionary(forKey: currentKey) as? [String: String] ?? [:]
        let keep = Set(current.values.map { URL(fileURLWithPath: $0).standardizedFileURL.path })
        let fm = FileManager.default
        guard let files = try? fm.contentsOfDirectory(at: Self.folder, includingPropertiesForKeys: nil) else { return }
        for f in files where f.pathExtension == "png" && !keep.contains(f.standardizedFileURL.path) {
            try? fm.removeItem(at: f)
        }
    }

    private func isOurs(_ url: URL?) -> Bool {
        guard let url, url.isFileURL else { return false }
        return url.standardizedFileURL.deletingLastPathComponent().path == Self.folder.standardizedFileURL.path
    }

    private static let defaultDesktopPicture: URL? = ["/System/Library/CoreServices/DefaultDesktop.heic",
                                                      "/System/Library/CoreServices/DefaultDesktop.jpg"]
        .first { FileManager.default.fileExists(atPath: $0) }
        .map { URL(fileURLWithPath: $0) }

    // MARK: persistence

    struct Picture {
        var url: URL?
        var options: [NSWorkspace.DesktopImageOptionKey: Any]
    }

    func loadOriginals() -> [String: Picture] {
        guard let saved = defaults.dictionary(forKey: originalsKey) as? [String: Data] else { return [:] }
        let classes = [NSDictionary.self, NSString.self, NSNumber.self, NSColor.self, NSURL.self]
        return saved.compactMapValues { data in
            guard let d = try? NSKeyedUnarchiver.unarchivedObject(ofClasses: classes, from: data) as? [String: Any] else { return nil }
            let opts = (d["options"] as? [String: Any] ?? [:])
            return Picture(url: (d["url"] as? String).flatMap(URL.init(string:)),
                           options: Dictionary(uniqueKeysWithValues: opts.map { (NSWorkspace.DesktopImageOptionKey(rawValue: $0.key), $0.value) }))
        }
    }

    private func saveOriginals(_ originals: [String: Picture]) {
        let saved = originals.compactMapValues { p -> Data? in
            var d: [String: Any] = ["options": Dictionary(uniqueKeysWithValues: p.options.map { ($0.key.rawValue, $0.value) })]
            if let url = p.url { d["url"] = url.absoluteString }
            return try? NSKeyedArchiver.archivedData(withRootObject: d as NSDictionary, requiringSecureCoding: true)
        }
        defaults.set(saved, forKey: originalsKey)
    }

    // MARK: displays

    /// Stable across reboots and ports, unlike the CGDirectDisplayID.
    static func displayKey(_ screen: NSScreen) -> String? {
        guard let id = WallpaperWindow.displayID(of: screen),
              let uuid = CGDisplayCreateUUIDFromDisplayID(id)?.takeRetainedValue() else { return nil }
        return CFUUIDCreateString(nil, uuid) as String
    }

    static func screen(for key: String) -> NSScreen? {
        NSScreen.screens.first { displayKey($0) == key }
    }

    private static func screenSignature() -> [String: [Int]] {
        var sig: [String: [Int]] = [:]
        for s in NSScreen.screens {
            if let key = displayKey(s) { let (w, h) = nativePixelSize(s); sig[key] = [w, h] }
        }
        return sig
    }

    /// The panel's native pixel size when the current mode has the same shape (it may be a
    /// scaled "looks like" mode), else the backing size.
    static func nativePixelSize(_ screen: NSScreen) -> (Int, Int) {
        let backing = (Int((screen.frame.width * screen.backingScaleFactor).rounded()),
                       Int((screen.frame.height * screen.backingScaleFactor).rounded()))
        let nativeFlag: UInt32 = 0x0200_0000   // kDisplayModeNativeFlag
        guard let id = WallpaperWindow.displayID(of: screen),
              let modes = CGDisplayCopyAllDisplayModes(id, [kCGDisplayShowDuplicateLowResolutionModes: kCFBooleanTrue] as CFDictionary)
                as? [CGDisplayMode],
              let native = modes.filter({ $0.ioFlags & nativeFlag != 0 }).max(by: { $0.pixelWidth < $1.pixelWidth })
        else { return backing }
        let aspect = Double(backing.0) / Double(backing.1)
        let nativeAspect = Double(native.pixelWidth) / Double(native.pixelHeight)
        return abs(aspect - nativeAspect) < 0.01 ? (native.pixelWidth, native.pixelHeight) : backing
    }
}
