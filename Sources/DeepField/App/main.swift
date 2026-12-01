import AppKit
import DeepFieldKit

Core.startLogging()   // the core's panic messages, before anything calls it
_ = Settings.isFirstLaunch   // decided before anything below can save settings
DefaultsMigration.run()   // settings saved under the old bundle identifier

CLI.runIfRequested()   // `deepfield COMMAND`: runs the command and exits
DevCommands.rejectUnknownFlags()   // --help, and an unknown --option, exit instead of starting the app
LockScreenStillTest.runIfRequested()   // dev: --lockscreen-still-test
PickerCheck.runIfRequested()   // dev: --check-picker
DevCommands.runIfRequested()   // dev CLI (--snapshot, --benchmark, ...) exits before the app starts
Log.start()   // the log file for bug reports, for the app alone

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.accessory)
app.run()
