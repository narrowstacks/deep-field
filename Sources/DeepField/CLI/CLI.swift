import AppKit
import CDeepFieldCore

/// The `deepfield` command. It's the app's own executable: `deepfield install` links it onto
/// the PATH, and running it under that name (or with a command as the first argument) runs the
/// command and exits instead of starting the app. Commands that read or change the wallpaper go
/// to the running app over a local message port, so they show at once; when the app isn't
/// running they work on the saved settings instead.
enum CLI {
    static var version: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "dev"
    }

    /// Runs a command and exits when the executable was started as `deepfield` or its first
    /// argument is a command; otherwise returns, and the app (or a dev command) starts.
    static func runIfRequested() {
        let argv = CommandLine.arguments
        let invokedAs = URL(fileURLWithPath: argv.first ?? "").lastPathComponent
        let args = Array(argv.dropFirst())
        let named = invokedAs == "deepfield"
        guard named || args.first.map({ df_cli_is_command($0) }) == true else { return }
        // Started through the `deepfield` link, Foundation takes the link's folder for the bundle,
        // so settings would go to the wrong defaults domain. Run the real path instead, keeping
        // the name.
        if Bundle.main.bundleIdentifier == nil, let exe = Bundle.main.executableURL,
           case let real = exe.resolvingSymlinksInPath(), real != exe,
           real.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().pathExtension == "app" {
            var cargs = argv.map { strdup($0) } + [nil]
            execv(real.path, &cargs)
        }
        exit(run(args))
    }

    /// Help, the version, completion scripts and unknown commands are the core's (shared with
    /// Windows); the rest run here or, for the service commands, in the app.
    static func run(_ args: [String]) -> Int32 {
        guard let r = CLICore.object(CLICore.list(args).flatMap { CLICore.take(df_cli_route($0, version)) }) else {
            stderr("deepfield: the command line couldn't be read")
            return 1
        }
        guard let name = r["run"] as? String else { return emit(CLICore.output(r)) }
        let cwd = FileManager.default.currentDirectoryPath
        if r["service"] as? Bool == true {
            let out = CLIClient.send(args, cwd: cwd) ?? {
                if name == "customize" { return launch(["--customize"]) }
                let o = CLIService.run(args, cwd: cwd, inApp: false)
                UserDefaults.standard.synchronize()
                return o
            }()
            return emit(out)
        }
        do {
            switch name {
            case "render": return try RenderCommand.run(Array(args.dropFirst()), cwd: cwd)
            case "launch": return emit(launch(Array(args.dropFirst())))
            case "install": return try install(Array(args.dropFirst()))
            case "logs": return logs(Array(args.dropFirst()))
            default: return 2
            }
        } catch let e as CLIError {
            stderr("deepfield: \(e.message)")
            return 1
        } catch {
            stderr("deepfield: \(error.localizedDescription)")
            return 1
        }
    }

    static func stderr(_ s: String) { FileHandle.standardError.write(Data((s + "\n").utf8)) }

    static func emit(_ o: CLIOutput) -> Int32 {
        FileHandle.standardOutput.write(Data(o.out.utf8))
        FileHandle.standardError.write(Data(o.err.utf8))
        return o.code
    }

    /// `deepfield logs`: the core reads the log and prints it itself (with --follow, until stopped).
    private static func logs(_ args: [String]) -> Int32 {
        let config = (try? JSONEncoder().encode(ConfigStore.shared.config)).map { String(decoding: $0, as: UTF8.self) }
        guard let list = CLICore.list(args) else { return 1 }
        return df_cli_logs(list, config)
    }

    // MARK: launch

    /// The app bundle this executable is in, or the installed one.
    static var appURL: URL? {
        let exe = Bundle.main.executableURL?.resolvingSymlinksInPath()
        let bundle = exe?.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        if let bundle, bundle.pathExtension == "app" { return bundle }
        return NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.narrowstacks.DeepField")
    }

    private static func launch(_ args: [String]) -> CLIOutput {
        let o = CLIOutput()
        if CLIClient.isRunning {
            if args.contains("--customize") { return CLIClient.send(["customize"], cwd: "/") ?? o }
            o.print("Deep Field is already running")
            return o
        }
        guard let url = appURL else { o.fail("can't find Deep Field.app"); return o }
        let config = NSWorkspace.OpenConfiguration()
        config.arguments = args.contains("--customize") ? ["--customize"] : []
        config.activates = args.contains("--customize")
        let done = DispatchSemaphore(value: 0)
        var failure: Error?
        NSWorkspace.shared.openApplication(at: url, configuration: config) { _, error in
            failure = error
            done.signal()
        }
        done.wait()
        if let failure { o.fail("couldn't start Deep Field: \(failure.localizedDescription)"); return o }
        // wait for its port, so a command right after this one reaches it
        let deadline = Date().addingTimeInterval(20)
        while !CLIClient.isRunning && Date() < deadline { Thread.sleep(forTimeInterval: 0.1) }
        if !CLIClient.isRunning { o.warn("Deep Field started but isn't answering yet") }
        return o
    }

    // MARK: install

    private static func install(_ args: [String]) throws -> Int32 {
        let a = try ParsedArgs(args, values: ["--dir"], flags: ["--force"])
        guard let exe = Bundle.main.executableURL?.resolvingSymlinksInPath(),
              exe.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().pathExtension == "app" else {
            throw CLIError("run install from the app: \"/Applications/Deep Field.app/Contents/MacOS/DeepField\" install")
        }
        let fm = FileManager.default
        let home = fm.homeDirectoryForCurrentUser.path
        let dir: String
        if let d = a.value("--dir") {
            dir = (d as NSString).expandingTildeInPath
        } else {
            let candidates = ["/usr/local/bin", "/opt/homebrew/bin", "\(home)/.local/bin"]
            dir = candidates.first { fm.isWritableFile(atPath: $0) } ?? "\(home)/.local/bin"
        }
        try fm.createDirectory(atPath: dir, withIntermediateDirectories: true)
        let link = (dir as NSString).appendingPathComponent("deepfield")
        if let existing = try? fm.destinationOfSymbolicLink(atPath: link) {
            if URL(fileURLWithPath: existing).resolvingSymlinksInPath() != exe && !a.has("--force") {
                print("Replacing the link to \(existing)")
            }
            try fm.removeItem(atPath: link)
        } else if fm.fileExists(atPath: link) {
            guard a.has("--force") else { throw CLIError("\(link) exists and isn't a link; pass --force to replace it") }
            try fm.removeItem(atPath: link)
        }
        try fm.createSymbolicLink(atPath: link, withDestinationPath: exe.path)
        print("Linked \(link) -> \(exe.path)")
        let path = (ProcessInfo.processInfo.environment["PATH"] ?? "").split(separator: ":").map(String.init)
        if !path.contains(dir) {
            print("\(dir) isn't on your PATH; add it in your shell profile:\n  export PATH=\"\(dir):$PATH\"")
        }
        print("Shell completion: `deepfield completion --help`")
        return 0
    }
}

/// Options for one command, parsed by the core: `--name value` (or `--name=value`) for those in
/// `values`, bare flags for those in `flags`, and everything else positional. An option given more
/// than once keeps its last value in `options`, and every value in order in `allOptions`.
struct ParsedArgs {
    var positional: [String] = []
    var options: [String: String] = [:]
    var allOptions: [String: [String]] = [:]
    var flags: Set<String> = []

    init(_ args: [String], values: Set<String> = [], flags allowed: Set<String> = []) throws {
        let lists = (CLICore.list(args), CLICore.list(values.sorted()), CLICore.list(allowed.sorted()))
        guard let a = lists.0, let v = lists.1, let f = lists.2 else { throw CLIError("the command line couldn't be read") }
        let r = try CLICore.result(CLICore.take(df_cli_parse(a, v, f)))
        positional = r["positional"] as? [String] ?? []
        options = r["options"] as? [String: String] ?? [:]
        allOptions = r["all"] as? [String: [String]] ?? [:]
        flags = Set(r["flags"] as? [String] ?? [])
    }

    func has(_ flag: String) -> Bool { flags.contains(flag) }
    func value(_ option: String) -> String? { options[option] }
    /// Every value given for a repeatable option, in order.
    func values(_ option: String) -> [String] { allOptions[option] ?? [] }

    // The core says whether the text is a number (and words the error); Swift reads it, since a
    // number crossing as JSON would come back through Foundation, which rounds 17-digit values.
    func double(_ option: String) throws -> Double? {
        guard let s = try checked(option, whole: false) else { return nil }
        guard let x = Double(s), x.isFinite else { throw CLIError("\(option) takes a number, got \u{201C}\(s)\u{201D}") }
        return x
    }

    func int(_ option: String) throws -> Int? {
        guard let s = try checked(option, whole: true) else { return nil }
        guard let x = Int(s) else { throw CLIError("\(option) takes a whole number, got \u{201C}\(s)\u{201D}") }
        return x
    }

    /// The option's text, once the core has found it to be a number.
    private func checked(_ option: String, whole: Bool) throws -> String? {
        guard let s = options[option] else { return nil }
        _ = try CLICore.result(CLICore.take(df_cli_number(option, s, whole)))
        return s
    }
}

/// Calls into the core's command line, which crosses as JSON.
enum CLICore {
    static func take(_ s: UnsafeMutablePointer<CChar>?) -> String? {
        guard let s else { return nil }
        defer { df_string_free(s) }
        return String(cString: s)
    }

    static func list(_ items: [String]) -> String? {
        (try? JSONSerialization.data(withJSONObject: items)).map { String(decoding: $0, as: UTF8.self) }
    }

    static func object(_ text: String?) -> [String: Any]? {
        text.flatMap { try? JSONSerialization.jsonObject(with: Data($0.utf8)) as? [String: Any] }
    }

    /// The core's answer, or its error thrown.
    static func result(_ text: String?) throws -> [String: Any] {
        guard let r = object(text) else { throw CLIError("the command line couldn't be read") }
        if let e = r["error"] as? String { throw CLIError(e) }
        return r
    }

    static func output(_ r: [String: Any]) -> CLIOutput {
        let o = CLIOutput()
        o.out = r["out"] as? String ?? ""
        o.err = r["err"] as? String ?? ""
        o.code = Int32(r["code"] as? Int ?? 1)
        return o
    }
}

// MARK: message port

private let portName = "com.narrowstacks.DeepField.cli" as CFString

private struct CLIRequest: Codable {
    let args: [String]
    let cwd: String
}

/// The app's end: answers commands from `deepfield` on the main thread.
enum CLIServer {
    private static var port: CFMessagePort?

    static func start() {
        guard port == nil else { return }
        let callback: CFMessagePortCallBack = { _, _, data, _ in
            let reply: CLIOutput
            if let data = data as Data?, let req = try? JSONDecoder().decode(CLIRequest.self, from: data) {
                reply = CLIService.run(req.args, cwd: req.cwd, inApp: true)
            } else {
                reply = CLIOutput()
                reply.fail("bad request")
            }
            let out = (try? JSONEncoder().encode(reply)) ?? Data()
            return Unmanaged.passRetained(out as CFData)
        }
        var shouldFree: DarwinBoolean = false
        guard let p = CFMessagePortCreateLocal(nil, portName, callback, nil, &shouldFree) else {
            Log.warning("command line port is taken (another copy running?)")
            return
        }
        port = p
        CFRunLoopAddSource(CFRunLoopGetMain(), CFMessagePortCreateRunLoopSource(nil, p, 0), .commonModes)
    }
}

/// The command's end.
enum CLIClient {
    static var isRunning: Bool { CFMessagePortCreateRemote(nil, portName) != nil }

    /// The app's reply, or nil when it isn't running.
    static func send(_ args: [String], cwd: String) -> CLIOutput? {
        guard let remote = CFMessagePortCreateRemote(nil, portName),
              let body = try? JSONEncoder().encode(CLIRequest(args: args, cwd: cwd)) else { return nil }
        var reply: Unmanaged<CFData>?
        let status = CFMessagePortSendRequest(remote, 0, body as CFData, 5, 60, CFRunLoopMode.defaultMode.rawValue, &reply)
        guard status == kCFMessagePortSuccess, let data = reply?.takeRetainedValue() as Data?,
              let out = try? JSONDecoder().decode(CLIOutput.self, from: data) else {
            let o = CLIOutput()
            o.fail("Deep Field didn't answer (status \(status))")
            return o
        }
        return out
    }
}
