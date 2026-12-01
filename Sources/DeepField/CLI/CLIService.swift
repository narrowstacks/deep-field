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
    /// works on what this side tells it and says what to change, which is done here.
    private func core(_ name: String, _ args: [String]) throws {
        var context: [String: Any] = ["running": inApp, "cwd": cwd, "home": NSHomeDirectory()]
        context["config"] = try? JSONSerialization.jsonObject(with: JSONEncoder().encode(store.config))
        context["presets"] = try? JSONSerialization.jsonObject(with: JSONEncoder().encode(PresetStore.shared.presets))
        if name == "status" { context["status"] = status() }
        guard let list = CLICore.list(args), let ctx = try? JSONSerialization.data(withJSONObject: context),
              let r = CLICore.object(CLICore.take(df_cli_service(name, list, String(decoding: ctx, as: UTF8.self)))) else {
            throw CLIError("the command line couldn't be read")
        }
        o.out += r["out"] as? String ?? ""
        o.err += r["err"] as? String ?? ""
        if let code = r["code"] as? Int, code != 0 { o.code = Int32(code) }
        if let c = r["commit"] as? [String: Any] {
            guard let cj = c["config"], let cd = try? JSONSerialization.data(withJSONObject: cj),
                  let new = try? JSONDecoder().decode(WallpaperConfig.self, from: cd) else { throw CLIError("the settings couldn't be read") }
            let fade = c["fade"] as? Double ?? 0
            if inApp && fade > 0 {
                store.transition(to: new, seconds: fade, style: TransitionStyle(rawValue: c["style"] as? String ?? "") ?? .dissolve)
            } else {
                store.config = new
                if !inApp { store.flush() }
            }
        }
        if let p = r["presets"] {
            guard let pd = try? JSONSerialization.data(withJSONObject: p),
                  let list = try? JSONDecoder().decode([UserPreset].self, from: pd) else { throw CLIError("the presets couldn't be read") }
            PresetStore.shared.replace(list)
        }
        if let e = r["event"] as? [String: Any], let id = e["id"] as? UInt64,
           let kind = EventSchedule.named.first(where: { $0.kind.id == id })?.kind {
            if let reason = store.hiddenReason(kind) { throw CLIError(reason) }
            if let note = e["note"] as? String { o.warn(note) }
            store.demo(kind)
        }
    }

    /// What `status` shows that only the app knows.
    private func status() -> [String: Any] {
        let schedule = ScheduleStore.shared.schedule
        var info: [String: Any] = [
            "version": CLI.version,
            "wallpaper": Settings.wallpaperEnabled,
            "scheduleEnabled": schedule.enabled,
            "scheduleRotating": schedule.mode == .rotate,
            "scheduleEntries": schedule.entries.count,
            "focusFilter": UserDefaults.standard.data(forKey: "focusRestoreConfig") != nil,
        ]
        if let d = delegate { info["paused"] = d.animationPaused }
        if schedule.enabled, let next = schedule.slot(at: Date())?.next {
            info["nextChange"] = [ISO8601DateFormatter().string(from: next),
                                  DateFormatter.localizedString(from: next, dateStyle: .none, timeStyle: .short)]
        }
        return info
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
