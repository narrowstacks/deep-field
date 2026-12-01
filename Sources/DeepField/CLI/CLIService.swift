import AppKit
import CDeepFieldCore
import ServiceManagement

/// What a command prints and its exit status. Built the same way whether the command runs in
/// the app (sent over `CLIServer`'s port) or in the `deepfield` process (the app isn't running).
final class CLIOutput: Codable {
    var out = ""
    var err = ""
    var code: Int32 = 0

    func print(_ s: String) { out += s + "\n" }
    func warn(_ s: String) { err += s + "\n" }
    func fail(_ s: String, code: Int32 = 1) {
        err += "deepfield: \(s)\n"
        self.code = code
    }
}

/// The commands that read or change the wallpaper's state. `inApp` is true inside the running
/// app, where changes show at once (and can transition); otherwise they're saved for its next
/// launch, and commands that need the live wallpaper fail.
struct CLIService {
    let cwd: String
    let inApp: Bool
    let o = CLIOutput()

    static func run(_ argv: [String], cwd: String, inApp: Bool) -> CLIOutput {
        let s = CLIService(cwd: cwd, inApp: inApp)
        do {
            try s.dispatch(argv)
        } catch let e as CLIError {
            s.o.fail(e.message)
        } catch {
            s.o.fail(error.localizedDescription)
        }
        return s.o
    }

    private var store: ConfigStore { .shared }
    private var delegate: AppDelegate? { inApp ? NSApp.delegate as? AppDelegate : nil }

    private func dispatch(_ argv: [String]) throws {
        guard let name = argv.first else { return }
        let rest = Array(argv.dropFirst())
        switch name {
        case "on": try wallpaper(rest, on: true)
        case "off": try wallpaper(rest, on: false)
        case "toggle": try wallpaper(rest, on: !Settings.wallpaperEnabled)
        case "pause": try pause(rest, true)
        case "resume": try pause(rest, false)
        case "schedule": try schedule(rest)
        case "login": try login(rest)
        case "customize": try customize(rest)
        case "quit": try quit(rest)
        default: try core(name, rest)
        }
    }

    private func requireApp(_ what: String) throws {
        guard inApp else { throw CLIError("Deep Field isn't running, so there's nothing to \(what). Start it with `deepfield launch`.") }
    }

    private func savedNote() {
        if !inApp { o.warn("Deep Field isn't running; saved for its next launch.") }
    }

    // MARK: settings, presets and events

    /// The verbs the core runs (`core/src/cli/service.rs`, shared with Windows): `status`, `get`,
    /// `set`, `scene`, `reset`, `keys`, `scenes`, `presets`, `preset`, `events` and `event`. It
    /// works on what this side tells it and says what to change, which is done here. Both ways cross
    /// as JSON through JSONEncoder and JSONDecoder, which keep every digit of a number.
    private func core(_ name: String, _ args: [String]) throws {
        let context = ServiceContext(running: inApp, config: store.config, presets: PresetStore.shared.presets, cwd: cwd,
                                     home: NSHomeDirectory(), status: name == "status" ? status() : nil)
        guard let list = CLICore.list(args), let ctx = try? JSONEncoder().encode(context),
              let text = CoreCall.text(df_cli_service(name, list, String(decoding: ctx, as: UTF8.self))),
              let r = try? JSONDecoder().decode(ServiceAnswer.self, from: Data(text.utf8)) else {
            throw CLIError("the command line couldn't be read")
        }
        o.out += r.out
        o.err += r.err
        if r.code != 0 { o.code = r.code }
        if let c = r.commit {
            if inApp && c.fade > 0 {
                store.transition(to: c.config, seconds: c.fade, style: TransitionStyle(rawValue: c.style) ?? .dissolve)
            } else {
                store.config = c.config
                if !inApp { store.flush() }
            }
        }
        if let list = r.presets { PresetStore.shared.replace(list) }
        if let e = r.event {
            guard let kind = EventSchedule.named.first(where: { $0.kind.id == e.id })?.kind else {
                throw CLIError("no event with id \(e.id) here")
            }
            if let reason = store.hiddenReason(kind) { throw CLIError(reason) }
            if let note = e.note { o.warn(note) }
            store.demo(kind)
        }
    }

    /// What `status` shows that only the app knows.
    private func status() -> ServiceStatus {
        let schedule = ScheduleStore.shared.schedule
        let next = schedule.enabled ? schedule.slot(at: Date())?.next : nil
        return ServiceStatus(
            version: CLI.version, wallpaper: Settings.wallpaperEnabled, paused: delegate?.animationPaused,
            scheduleEnabled: schedule.enabled, scheduleRotating: schedule.mode == .rotate, scheduleEntries: schedule.entries.count,
            nextChange: next.map { [ISO8601DateFormatter().string(from: $0),
                                    DateFormatter.localizedString(from: $0, dateStyle: .none, timeStyle: .short)] },
            focusFilter: UserDefaults.standard.data(forKey: "focusRestoreConfig") != nil)
    }

    // MARK: app state

    private func wallpaper(_ args: [String], on: Bool) throws {
        _ = try ParsedArgs(args)
        if let d = delegate { d.setWallpaper(on) } else { Settings.wallpaperEnabled = on; savedNote() }
        o.print(on ? "Shown on the desktop" : "Hidden from the desktop")
    }

    private func pause(_ args: [String], _ paused: Bool) throws {
        _ = try ParsedArgs(args)
        try requireApp(paused ? "pause" : "resume")
        delegate?.animationPaused = paused
    }

    private func schedule(_ args: [String]) throws {
        let a = try ParsedArgs(args, flags: ["--json"])
        let st = ScheduleStore.shared
        switch a.positional.first ?? "status" {
        case "on", "off":
            guard !st.schedule.entries.isEmpty else { throw CLIError("nothing is scheduled yet; set it up in Customize > Schedule") }
            st.schedule.enabled = a.positional[0] == "on"
            savedNote()
        case "next", "skip":
            guard st.schedule.enabled, st.schedule.mode == .rotate, st.schedule.entries.count > 1 else {
                throw CLIError("skipping ahead needs a rotating schedule with more than one entry, turned on")
            }
            Scheduler.shared.skip()
            savedNote()
        case "status":
            let s = st.schedule
            let next = s.enabled ? s.slot(at: Date())?.next : nil
            if a.has("--json") {
                var info: [String: Any] = ["enabled": s.enabled, "mode": s.mode == .rotate ? "rotate" : "timed",
                                           "entries": s.entries.count, "fadeSeconds": s.fadeSeconds, "transition": s.transition.rawValue]
                if let next { info["next"] = ISO8601DateFormatter().string(from: next) }
                o.print(ConfigKeys.json(info, pretty: true))
                return
            }
            o.print("Schedule \(s.enabled ? "on" : "off"): \(s.mode == .rotate ? "rotating" : "timed"), \(s.entries.count) entries, \(s.transition.title.lowercased()) over \(ConfigKeys.number(s.fadeSeconds)) s")
            if let next { o.print("Next change at \(DateFormatter.localizedString(from: next, dateStyle: .short, timeStyle: .short))") }
        default:
            throw CLIError("usage: deepfield schedule [status|on|off|next]")
        }
    }

    private func login(_ args: [String]) throws {
        let a = try ParsedArgs(args)
        let service = SMAppService.mainApp
        switch a.positional.first ?? "status" {
        case "on": try service.register()
        case "off": try service.unregister()
        case "status": break
        default: throw CLIError("usage: deepfield login [status|on|off]")
        }
        switch service.status {
        case .enabled: o.print("Launches at login")
        case .requiresApproval: o.print("Waiting for approval in System Settings > General > Login Items")
        default: o.print("Doesn't launch at login")
        }
    }

    private func customize(_ args: [String]) throws {
        let a = try ParsedArgs(args, values: ["--section"])
        try requireApp("open")
        if let name = a.value("--section") {
            guard let section = CustomizeSection.allCases.first(where: { "\($0)".caseInsensitiveCompare(name) == .orderedSame }) else {
                throw CLIError("no section \u{201C}\(name)\u{201D} (choose from \(CustomizeSection.allCases.map { "\($0)" }.joined(separator: ", ")))")
            }
            CustomizeWindowController.shared.show(section: section)
        } else {
            CustomizeWindowController.shared.show()
        }
    }

    private func quit(_ args: [String]) throws {
        _ = try ParsedArgs(args)
        guard inApp else { o.print("Deep Field isn't running"); return }
        // after the reply is on its way
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { NSApp.terminate(nil) }
    }
}

// MARK: crossing to the core

private struct ServiceStatus: Encodable {
    var version: String
    var wallpaper: Bool
    var paused: Bool?
    var scheduleEnabled, scheduleRotating: Bool
    var scheduleEntries: Int
    /// ISO 8601, then local time for people
    var nextChange: [String]?
    var focusFilter: Bool
}

private struct ServiceContext: Encodable {
    var running: Bool
    var config: WallpaperConfig
    var presets: [UserPreset]
    var cwd, home: String
    var status: ServiceStatus?
}

private struct ServiceAnswer: Decodable {
    struct Commit: Decodable {
        var config: WallpaperConfig
        var fade: Double
        var style: String
    }
    struct Event: Decodable {
        var id: UInt64
        var note: String?
    }
    var out, err: String
    var code: Int32
    var commit: Commit?
    var presets: [UserPreset]?
    var event: Event?
}
