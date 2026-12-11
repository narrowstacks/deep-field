import CDeepFieldCore
import DeepFieldKit
import Foundation

/// The core's command line (`crates/core/src/cli/`, shared with Windows) crosses as JSON; these make the
/// calls and read and write it. A call the core can't answer is logged by `CoreCall` and comes
/// back nil, which each command reports as a command line that couldn't be read.
enum CLICore {
    /// `deepfield ARGS`'s first step: {"out", "err", "code"}, or {"run", "service"}.
    static func route(_ args: String, version: String) -> String? {
        CoreCall.optionalText(df_cli_route(args, version), "command's route")
    }

    /// `deepfield logs`, which the core prints itself; its exit status.
    static func logs(_ args: String, config: String?) -> Int32 { df_cli_logs(args, config) }

    /// One command's options, or {"error"}.
    static func parse(_ args: String, values: String, flags: String) -> String? {
        CoreCall.optionalText(df_cli_parse(args, values, flags), "command's options")
    }

    /// {} if an option's value is a number, else {"error"}.
    static func number(_ option: String, _ text: String, whole: Bool) -> String? {
        CoreCall.optionalText(df_cli_number(option, text, whole), "check of \(option)")
    }

    /// `deepfield render`'s plan: {"notes", "plan"} or {"notes", "error"}.
    static func renderPlan(_ args: String, context: String) -> String? {
        CoreCall.optionalText(df_cli_render_plan(args, context), "render plan")
    }

    /// A verb that reads or changes the wallpaper, asking `app` for what only the app knows.
    static func service(_ name: String, _ args: String, context: String, app: DFCliApp) -> String? {
        CoreCall.optionalText(df_cli_service(name, args, context, app), "\(name) command's output")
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
