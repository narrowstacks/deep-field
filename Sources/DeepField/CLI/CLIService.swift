import AppKit
import CDeepFieldCore
import DeepFieldKit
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

/// The commands that read or change the wallpaper's state. The core runs them
/// (`crates/core/src/cli/service.rs`, shared with Windows): their arguments, checks and messages are
/// its, and it asks this app, through `CLIApp`, for what only the app knows or can do. `inApp`
/// is true inside the running app, where changes show at once (and can transition); otherwise
/// they're saved for its next launch, and commands that need the live wallpaper fail.
enum CLIService {
    static func run(_ argv: [String], cwd: String, inApp: Bool) -> CLIOutput {
        guard let name = argv.first else { return CLIOutput() }
        let context = ServiceContext(running: inApp, config: ConfigStore.shared.config, presets: PresetStore.shared.presets,
                                     cwd: cwd, home: NSHomeDirectory())
        guard let list = CLICore.list(Array(argv.dropFirst())), let ctx = CoreCall.json(context),
              let r = CLICore.object(CLIApp(inApp: inApp).with { app in CLICore.service(name, list, context: ctx, app: app) }) else {
            let o = CLIOutput()
            o.fail("the command line couldn't be read")
            return o
        }
        return CLICore.output(r)
    }
}

/// This app as the core's commands see it (`service::App`): each request is JSON {"do": what,
/// ...}, answered as JSON, with {"error": message} for a change that failed.
private final class CLIApp {
    let inApp: Bool
    init(inApp: Bool) { self.inApp = inApp }

    private var store: ConfigStore { .shared }
    private var delegate: AppDelegate? { inApp ? NSApp.delegate as? AppDelegate : nil }

    /// Runs `body` with this app as the core's, kept alive for the call.
    func with<T>(_ body: (DFCliApp) -> T) -> T {
        let box = Unmanaged.passRetained(self)
        defer { box.release() }
        return body(DFCliApp(ctx: box.toOpaque(), call: CLIApp.call))
    }

    /// The answer, as a string from malloc for the core to free.
    private static let call: @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>? = { ctx, request in
        let app = Unmanaged<CLIApp>.fromOpaque(ctx!).takeUnretainedValue()
        let answer: Any
        if let request, let r = try? JSONDecoder().decode(Request.self, from: Data(bytes: request, count: strlen(request))) {
            do {
                answer = try app.answer(r)
            } catch let e as CLIError {
                answer = ["error": e.message]
            } catch {
                answer = ["error": error.localizedDescription]
            }
        } else {
            answer = ["error": "the request couldn't be read"]
        }
        let fallback = #"{"error":"the answer couldn't be written"}"#
        guard JSONSerialization.isValidJSONObject(answer), let data = try? JSONSerialization.data(withJSONObject: answer) else {
            return strdup(fallback)
        }
        return strdup(String(decoding: data, as: UTF8.self))
    }

    private func answer(_ r: Request) throws -> Any {
        switch r.action {
        case "status":
            var s: [String: Any] = ["version": CLI.version, "wallpaper": Settings.wallpaperEnabled,
                                    "focusFilter": UserDefaults.standard.data(forKey: "focusRestoreConfig") != nil]
            if let paused = delegate?.animationPaused { s["paused"] = paused }
            return s
        case "schedule":
            let s = ScheduleStore.shared.schedule
            var info: [String: Any] = ["enabled": s.enabled, "rotating": s.mode == .rotate, "entries": s.entries.count,
                                       "fadeSeconds": s.fadeSeconds, "transition": s.transition.rawValue]
            if s.enabled, let next = s.slot(at: Date())?.next {
                info["next"] = ["at": next.timeIntervalSinceReferenceDate,
                                "time": DateFormatter.localizedString(from: next, dateStyle: .none, timeStyle: .short),
                                "dateTime": DateFormatter.localizedString(from: next, dateStyle: .short, timeStyle: .short)]
            }
            if let note = ScheduleStore.shared.note { info["note"] = note }
            return info
        case "login":
            switch SMAppService.mainApp.status {
            case .enabled: return ["login": "on"]
            case .requiresApproval: return ["login": "pending"]
            default: return ["login": "off"]
            }
        case "commit":
            guard let c = r.config else { throw CLIError("no settings to show") }
            if let fade = r.fade, inApp && fade > 0 {
                store.transition(to: c, seconds: fade, style: r.style.flatMap(TransitionStyle.init(rawValue:)) ?? .dissolve)
            } else {
                store.config = c
                if !inApp { store.flush() }
            }
        case "savePresets":
            guard let list = r.list else { throw CLIError("no preset list to save") }
            try PresetStore.shared.replace(list)
        case "startEvent":
            guard let id = r.id, let kind = EventSchedule.named.first(where: { $0.kind.id == id })?.kind else {
                throw CLIError("no event with id \(r.id.map(String.init) ?? "?") here")
            }
            if let reason = store.hiddenReason(kind) { throw CLIError(reason) }
            store.demo(kind)
        case "setWallpaper":
            let on = r.on ?? !Settings.wallpaperEnabled
            if let d = delegate { d.setWallpaper(on) } else { Settings.wallpaperEnabled = on }
            return ["on": on]
        case "setPaused":
            delegate?.animationPaused = r.paused ?? false
        case "setSchedule":
            // the core refuses this already; here too, so a schedule that didn't read (and shows
            // as empty) is never replaced by a turned-on empty one without the user seeing why
            let schedules = ScheduleStore.shared
            if r.enabled == true && schedules.schedule.entries.isEmpty {
                throw CLIError(schedules.note ?? "nothing is scheduled yet; set it up in Customize > Schedule")
            }
            schedules.schedule.enabled = r.enabled ?? false
            if let problem = schedules.note, schedules.schedule.enabled != (r.enabled ?? false) { throw CLIError(problem) }
        case "skipSchedule":
            Scheduler.shared.skip()
        case "setLogin":
            if r.on == true { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
        case "openCustomize":
            if let name = r.section {
                guard let section = CustomizeSection.allCases.first(where: { "\($0)" == name }) else { throw CLIError("no section \(name)") }
                CustomizeWindowController.shared.show(section: section)
            } else {
                CustomizeWindowController.shared.show()
            }
        case "quit":
            guard inApp else { return ["quit": false] }
            // after the reply is on its way
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { NSApp.terminate(nil) }
            return ["quit": true]
        default:
            throw CLIError("no request \(r.action)")
        }
        return [String: Any]()
    }
}

// MARK: crossing to the core

private struct ServiceContext: Encodable {
    var running: Bool
    var config: WallpaperConfig
    var presets: [UserPreset]
    var cwd, home: String
}

/// One of the core's requests, with the fields any of them carries.
private struct Request: Decodable {
    var action: String
    var on, paused, enabled: Bool?
    var id: UInt64?
    var section, style: String?
    var fade: Double?
    var config: WallpaperConfig?
    var list: [UserPreset]?

    enum CodingKeys: String, CodingKey {
        case action = "do", on, paused, enabled, id, section, style, fade, config, list
    }
}
