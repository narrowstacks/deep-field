import AppKit
import DeepFieldKit
import ServiceManagement

/// Menu bar item, one wallpaper window per screen, and pausing when nobody can see them.
final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate, NSMenuItemValidation {
    private var windows: [WallpaperWindow] = []
    private var statusItem: NSStatusItem!
    private var userPaused = false
    private var screensAsleep = false
    private var sessionInactive = false

    func applicationWillTerminate(_ notification: Notification) {
        ConfigStore.shared.flush()
        Log.event("quit")
    }

    /// Clicking the Dock icon (or opening the app again from Finder) opens Customize.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if !Settings.capturingUI { showCustomize() }
        return false
    }

    /// A `.deepfield` preset opened from Finder (Info.plist declares the type): shown first, as
    /// Import shows one.
    func application(_ application: NSApplication, open urls: [URL]) {
        guard !Settings.capturingUI else { return }
        let presets = urls.filter { $0.pathExtension.caseInsensitiveCompare(PresetStore.fileExtension) == .orderedSame }
        guard !presets.isEmpty else { return }
        // after launching finishes when this opened the app, so the menu bar item is there first
        DispatchQueue.main.async { PresetStore.shared.open(presets) }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        // a UI capture never touches desktop pictures or the network
        if !Settings.capturingUI { Updater.start() }
        let args = CommandLine.arguments
        // On a first launch the desktop stays as it was until the welcome guide says otherwise.
        let welcome = Settings.isFirstLaunch && !Settings.capturingUI && !args.contains("--customize")
        if welcome { Settings.wallpaperEnabled = false }
        buildWindows()
        buildStatusItem()
        NSApp.mainMenu = MainMenu.build(target: self)
        if !Settings.capturingUI {
            CLIServer.start()
            LockScreenStill.shared.start()
            Scheduler.shared.observeWake()
            Scheduler.shared.start()
            LocationProvider.shared.start()
        } else {
            LiveEarthFeeds.shared.allowNetwork = false
        }
        if let i = args.firstIndex(of: "--capture-ui"), i + 1 < args.count {
            CustomizeWindowController.shared.captureForDebug(to: args[i + 1])
        } else if let i = args.firstIndex(of: "--capture-welcome"), i + 1 < args.count {
            WelcomeWindowController.shared.captureForDebug(to: args[i + 1], step: Settings.welcomeStep)
        } else if args.contains("--customize") {
            CustomizeWindowController.shared.show()
        } else if welcome || args.contains("--welcome") {
            showWelcome()
        }

        let ws = NSWorkspace.shared.notificationCenter
        // System Settings > Accessibility > Display > Reduce motion, which the config's Reduce
        // Motion choice meets (calmed, a still, or ignored)
        Renderer.shared.systemReduceMotion = Self.systemReduceMotion
        ws.addObserver(forName: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil, queue: .main) { _ in
            Renderer.shared.systemReduceMotion = Self.systemReduceMotion
        }
        ws.addObserver(forName: NSWorkspace.screensDidSleepNotification, object: nil, queue: .main) { [weak self] _ in
            self?.screensAsleep = true; self?.applyPause()
        }
        ws.addObserver(forName: NSWorkspace.screensDidWakeNotification, object: nil, queue: .main) { [weak self] _ in
            self?.screensAsleep = false; self?.applyPause()
        }
        ws.addObserver(forName: NSWorkspace.sessionDidResignActiveNotification, object: nil, queue: .main) { [weak self] _ in
            self?.sessionInactive = true; self?.applyPause()
        }
        ws.addObserver(forName: NSWorkspace.sessionDidBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
            self?.sessionInactive = false; self?.applyPause()
        }
        ws.addObserver(forName: NSWorkspace.activeSpaceDidChangeNotification, object: nil, queue: .main) { [weak self] _ in
            self?.windows.forEach { $0.wallpaper.systemStateChanged() }
        }

        let nc = NotificationCenter.default
        nc.addObserver(forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main) { [weak self] _ in
            self?.buildWindows()
        }
        for name in [Notification.Name.NSProcessInfoPowerStateDidChange, ProcessInfo.thermalStateDidChangeNotification] {
            nc.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                self?.windows.forEach { $0.wallpaper.systemStateChanged() }
            }
        }
    }

    /// One window per screen. Windows of screens that are still attached are kept (and moved if
    /// the arrangement changed), so a screen change doesn't re-bake every display; only windows
    /// of screens that went away are torn down.
    private func buildWindows() {
        var old = windows
        let screens = Settings.wallpaperEnabled || Settings.capturingUI ? NSScreen.screens : []
        windows = screens.map { screen in
            if let id = WallpaperWindow.displayID(of: screen), let i = old.firstIndex(where: { $0.displayID == id }) {
                let w = old.remove(at: i)
                w.place(on: screen)
                return w
            }
            let w = WallpaperWindow(screen: screen)
            w.orderFrontRegardless()   // the desktop window level keeps it beneath everything
            return w
        }
        old.forEach { $0.tearDown() }
        applyPause()
    }

    /// The system's Reduce motion setting, or the `reduceMotion` testing default standing in for it.
    private static var systemReduceMotion: Bool {
        NSWorkspace.shared.accessibilityDisplayShouldReduceMotion || RenderFlags.reduceMotion
    }

    private func applyPause() {
        windows.forEach {
            $0.wallpaper.displayHidden = screensAsleep || sessionInactive
            $0.wallpaper.userPaused = userPaused
        }
    }

    // MARK: welcome guide

    @objc private func showWelcome() {
        UserDefaults.standard.set(true, forKey: "welcomeShown")
        WelcomeWindowController.shared.show { [weak self] setWallpaper in
            if setWallpaper { self?.setWallpaper(true) }
        }
    }

    func setWallpaper(_ on: Bool) {
        if on != Settings.wallpaperEnabled { Log.event("Show on Desktop \(on ? "on" : "off")") }
        Settings.wallpaperEnabled = on
        buildWindows()
    }

    @objc private func toggleWallpaper() { setWallpaper(!Settings.wallpaperEnabled) }

    // MARK: menu bar

    private func buildStatusItem() {
        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        statusItem.button?.image = NSImage(systemSymbolName: "circle.circle", accessibilityDescription: "Deep Field")
        let menu = NSMenu()
        menu.delegate = self
        // saved settings that didn't load or save, shown while it's so (menuNeedsUpdate)
        settingsNoteItem.target = self
        settingsNoteItem.image = NSImage(systemSymbolName: "exclamationmark.triangle", accessibilityDescription: nil)
        menu.addItem(settingsNoteItem)
        pauseItem.target = self
        wallpaperItem.target = self
        menu.addItem(wallpaperItem)
        menu.addItem(pauseItem)
        let customize = NSMenuItem(title: tr("mac-app-delegate-customize"), action: #selector(showCustomize), keyEquivalent: ",")
        customize.target = self
        menu.addItem(customize)
        presetsItem.submenu = NSMenu()
        menu.addItem(presetsItem)
        scheduleItem.target = self
        menu.addItem(scheduleItem)
        skipItem.target = self
        menu.addItem(skipItem)
        menu.addItem(.separator())
        lockScreenItem.target = self
        menu.addItem(lockScreenItem)
        loginItem.target = self
        menu.addItem(loginItem)
        menu.addItem(.separator())
        let guide = NSMenuItem(title: tr("mac-app-delegate-welcome-guide"), action: #selector(showWelcome), keyEquivalent: "")
        guide.target = self
        menu.addItem(guide)
        let about = NSMenuItem(title: tr("mac-app-delegate-about-deep-field"), action: #selector(showAbout), keyEquivalent: "")
        about.target = self
        menu.addItem(about)
        if Updater.isAvailable {
            let update = NSMenuItem(title: tr("mac-app-delegate-check-for-updates"), action: #selector(checkForUpdates), keyEquivalent: "")
            update.target = self
            menu.addItem(update)
        }
        let troubleshooting = NSMenu()
        for (title, action) in [(tr("tray-show-logs"), #selector(showLogs)), (tr("tray-verbose"), #selector(toggleVerbose)),
                                (tr("tray-copy-diagnostics"), #selector(copyDiagnostics))] {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            troubleshooting.addItem(item)
        }
        verboseItem = troubleshooting.items[1]
        let troubleshootingItem = NSMenuItem(title: tr("tray-troubleshooting"), action: nil, keyEquivalent: "")
        troubleshootingItem.submenu = troubleshooting
        menu.addItem(troubleshootingItem)
        menu.addItem(.separator())
        menu.addItem(NSMenuItem(title: tr("tray-quit"), action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q"))
        statusItem.menu = menu
    }

    @objc func showAbout() {
        NSApp.unhide(nil)
        NSApp.activate(ignoringOtherApps: true)
        NSApp.orderFrontStandardAboutPanel(options: [
            .credits: NSAttributedString(string: tr("mac-about-credits") + "\ngithub.com/narrowstacks/deep-field",
                                         attributes: [.font: NSFont.systemFont(ofSize: NSFont.smallSystemFontSize),
                                                      .foregroundColor: NSColor.secondaryLabelColor]),
        ])
    }

    @objc func checkForUpdates() { Updater.checkForUpdates() }

    private let settingsNoteItem = NSMenuItem(title: "", action: #selector(showKeptSettings), keyEquivalent: "")
    private let presetsItem = NSMenuItem(title: tr("tray-presets"), action: nil, keyEquivalent: "")
    private let wallpaperItem = NSMenuItem(title: tr("tray-show-on-desktop"), action: #selector(toggleWallpaper), keyEquivalent: "")
    private let pauseItem = NSMenuItem(title: tr("tray-pause"), action: #selector(togglePause), keyEquivalent: "")
    private let scheduleItem = NSMenuItem(title: tr("tray-schedule"), action: #selector(toggleSchedule), keyEquivalent: "")
    private let skipItem = NSMenuItem(title: tr("tray-skip"), action: #selector(skipSchedule), keyEquivalent: "")
    private let lockScreenItem = NSMenuItem(title: tr("tray-lock-screen"), action: #selector(toggleLockScreen), keyEquivalent: "")
    private let loginItem = NSMenuItem(title: tr("mac-app-delegate-launch-at-login"), action: #selector(toggleLogin), keyEquivalent: "")
    private var verboseItem: NSMenuItem?

    /// Refreshed on every open, since the login item can also be changed in System Settings.
    func menuNeedsUpdate(_ menu: NSMenu) {
        rebuildPresetsMenu()
        let store = ConfigStore.shared
        settingsNoteItem.title = store.note ?? ""
        settingsNoteItem.isHidden = store.note == nil
        settingsNoteItem.toolTip = store.keptCopy == nil ? nil : tr("mac-app-delegate-show-the-copy-in-finder")
        wallpaperItem.state = Settings.wallpaperEnabled ? .on : .off
        pauseItem.title = userPaused ? tr("tray-resume") : tr("tray-pause")
        pauseItem.isHidden = !Settings.wallpaperEnabled
        lockScreenItem.state = ConfigStore.shared.config.lockScreenStill ? .on : .off
        verboseItem?.state = Log.verbose ? .on : .off
        let schedule = ScheduleStore.shared.schedule
        scheduleItem.state = schedule.enabled ? .on : .off
        // with nothing scheduled yet, the item opens Customize to set it up
        scheduleItem.title = schedule.entries.isEmpty ? tr("mac-app-delegate-set-up-schedule") : tr("tray-schedule")
        // the Schedule section says it in full; here, for someone who only uses the menu
        scheduleItem.toolTip = ScheduleStore.shared.note
        skipItem.isHidden = !(schedule.enabled && schedule.mode == .rotate && schedule.entries.count > 1)
        switch SMAppService.mainApp.status {
        case .enabled: loginItem.state = .on
        case .requiresApproval: loginItem.state = .mixed   // registered, waiting for approval in System Settings
        default: loginItem.state = .off
        }
    }

    // MARK: presets

    private func rebuildPresetsMenu() {
        guard let sub = presetsItem.submenu else { return }
        sub.removeAllItems()
        let store = PresetStore.shared
        let current = store.current
        if store.presets.isEmpty {
            let empty = NSMenuItem(title: tr("tray-no-presets"), action: nil, keyEquivalent: "")
            empty.isEnabled = false
            sub.addItem(empty)
        }
        for preset in store.presets {
            let item = NSMenuItem(title: preset.name, action: #selector(applyPreset(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = preset.id
            item.state = preset.id == current?.id ? .on : .off
            sub.addItem(item)
        }
        // entries or a whole list that didn't load, which saving leaves as they are, or a failed save
        if let note = store.note {
            let line = NSMenuItem(title: note, action: nil, keyEquivalent: "")
            line.isEnabled = false
            sub.addItem(line)
        }
        sub.addItem(.separator())
        for (title, action) in [(tr("preset-save-current"), #selector(savePreset)),
                                (tr("preset-import"), #selector(importPreset)),
                                (tr("mac-app-delegate-export-current-settings"), #selector(exportPreset))] {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            sub.addItem(item)
        }
    }

    @objc private func showKeptSettings() {
        if let file = ConfigStore.shared.keptCopy { NSWorkspace.shared.activateFileViewerSelecting([file]) }
    }

    /// The settings note is enabled only when clicking it shows a kept copy; every other item this
    /// targets stays enabled, as it was before this validated anything.
    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        item == settingsNoteItem ? ConfigStore.shared.keptCopy != nil : true
    }

    @objc private func applyPreset(_ item: NSMenuItem) {
        guard let id = item.representedObject as? UUID,
              let preset = PresetStore.shared.presets.first(where: { $0.id == id }) else { return }
        PresetStore.shared.apply(preset)
    }
    @objc private func savePreset() { PresetStore.shared.promptToSave() }
    @objc private func importPreset() { PresetStore.shared.promptToImport() }
    @objc private func exportPreset() { PresetStore.shared.promptToExport(nil) }

    @objc private func toggleSchedule() {
        if ScheduleStore.shared.schedule.entries.isEmpty {
            CustomizeWindowController.shared.show(section: .schedule)
        } else {
            ScheduleStore.shared.schedule.enabled.toggle()
        }
    }
    @objc private func skipSchedule() { Scheduler.shared.skip() }
    @objc private func togglePause() { userPaused.toggle(); applyPause() }

    /// The menu bar's Pause Animation, for the command line.
    var animationPaused: Bool {
        get { userPaused }
        set { userPaused = newValue; applyPause() }
    }
    @objc func showCustomize() { CustomizeWindowController.shared.show() }
    @objc private func toggleLockScreen() { ConfigStore.shared.config.lockScreenStill.toggle() }

    // MARK: troubleshooting

    @objc private func showLogs() { Log.show() }
    @objc private func toggleVerbose() { Log.verbose.toggle() }

    @objc private func copyDiagnostics() {
        let yes = { (b: Bool) in b ? "yes" : "no" }
        let login: String
        switch SMAppService.mainApp.status {
        case .enabled: login = "yes"
        case .requiresApproval: login = "waiting for approval"
        default: login = "no"
        }
        let schedule = ScheduleStore.shared.schedule
        let screens = NSScreen.screens.map { s in
            "\(Int(s.frame.width * s.backingScaleFactor))x\(Int(s.frame.height * s.backingScaleFactor))"
        }
        Log.copyDiagnostics(facts: [
            ("Show on Desktop", yes(Settings.wallpaperEnabled)),
            ("Paused", yes(userPaused)),
            ("Change on Schedule", schedule.enabled ? "yes, \(schedule.entries.count) entries" : "no"),
            ("Launch at Login", login),
            ("Displays", screens.joined(separator: ", ")),
            ("Verbose logging", yes(Log.verbose)),
        ], config: ConfigStore.shared.config)
    }

    @objc private func toggleLogin() {
        let service = SMAppService.mainApp
        do {
            switch service.status {
            case .enabled: try service.unregister()
            case .requiresApproval: SMAppService.openSystemSettingsLoginItems()
            default:
                try service.register()
                if service.status == .requiresApproval { SMAppService.openSystemSettingsLoginItems() }
            }
        } catch {
            Log.error("login item change failed: \(error)")
        }
    }
}
