import DeepFieldKit
import SwiftUI

struct SystemTab: View {
    @ObservedObject var store: ConfigStore
    @ObservedObject private var lockScreen = LockScreenStill.shared
    @State private var confirmReset = false
    @State private var displayRates = NSScreen.screens.map(\.maximumFramesPerSecond)
    @AppStorage(Settings.dockWhileCustomizingKey) private var dockWhileCustomizing = false
    @Environment(\.accessibilityReduceMotion) private var systemReduceMotion

    private var rates: [Int] { FrameRate.choices(displays: displayRates, current: store.config.fps) }

    private var ratePicker: some View {
        Picker(tr("customize-frame-rate"), selection: $store.config.fps) {
            ForEach(rates, id: \.self) { Text(tr("customize-fps", ["fps": $0])).tag($0) }
        }
    }

    /// Whether the system asks apps to reduce motion now, and what the wallpaper does about it, so
    /// a calmer wallpaper doesn't look like a bug.
    private var reduceMotionNote: String {
        let now: String
        switch (systemReduceMotion || RenderFlags.reduceMotion, store.config.reduceMotion) {
        case (false, _): now = tr("customize-reduce-motion-off")
        case (true, .calm): now = tr("customize-reduce-motion-calm")
        case (true, .still): now = tr("customize-reduce-motion-still")
        case (true, .ignore): now = tr("customize-reduce-motion-ignore")
        }
        return now + " " + tr("customize-reduce-motion-note", ["setting": tr("mac-reduce-motion-setting")])
    }

    var body: some View {
        Form {
            Section {
                // the row has room for the usual rates' segments and no more
                Group {
                    if rates.count > FrameRate.standard.count {
                        ratePicker.pickerStyle(.menu)
                    } else {
                        ratePicker.pickerStyle(.segmented)
                    }
                }
                .onReceive(NotificationCenter.default.publisher(for: NSApplication.didChangeScreenParametersNotification)) { _ in
                    displayRates = NSScreen.screens.map(\.maximumFramesPerSecond)
                }
            } header: {
                GroupHeader(title: tr("customize-performance"))
            } footer: {
                GroupFooter(tr("mac-system-tab-rendering-pauses-when-the-desktop"))
                    .help(tr("mac-system-tab-larger-pixels-and-lower-frame"))
            }
            Section {
                Picker(tr("customize-reduce-motion-picker"), selection: $store.config.reduceMotion) {
                    ForEach(ReduceMotion.allCases) { Text($0.title).tag($0) }
                }
                .pickerStyle(.segmented)
            } header: {
                GroupHeader(title: tr("mac-system-tab-reduce-motion"))
            } footer: {
                GroupFooter(reduceMotionNote)
            }
            Section {
                Toggle(tr("customize-lock-screen"), isOn: $store.config.lockScreenStill)
                if store.config.lockScreenStill {
                    Picker(tr("phone-style"), selection: $store.config.lockScreenSmooth) {
                        Text(tr("phone-dithered")).tag(false)
                        Text(tr("phone-smooth")).tag(true)
                    }
                    .pickerStyle(.segmented)
                    .help(tr("mac-system-tab-dithered-like-the-wallpaper-or"))
                    LabeledContent {
                        Button(tr("customize-lock-screen-set-now")) { lockScreen.setNow() }.disabled(lockScreen.busy)
                    } label: {
                        Text(lockScreen.busy ? tr("mac-system-tab-rendering") : lockScreen.status).foregroundStyle(.secondary)
                    }
                } else if !lockScreen.status.isEmpty {
                    Text(lockScreen.status).foregroundStyle(.secondary)
                }
            } header: {
                GroupHeader(title: tr("mac-system-tab-lock-screen"))
            } footer: {
                GroupFooter(tr("mac-system-tab-the-lock-and-login-screens"))
            }
            Section {
                Toggle(tr("mac-system-tab-show-in-the-dock-while"), isOn: $dockWhileCustomizing)
                    .onChange(of: dockWhileCustomizing) { _, _ in CustomizeWindowController.shared.updateDockIcon() }
            } header: {
                GroupHeader(title: tr("mac-system-tab-dock"))
            } footer: {
                GroupFooter(tr("mac-system-tab-deep-field-lives-in-the"))
            }
            Section {
                Button(tr("mac-system-tab-reset-all-settings"), role: .destructive) { confirmReset = true }
                    .confirmationDialog(tr("mac-system-tab-reset-every-setting-to-its"), isPresented: $confirmReset) {
                        Button(tr("customize-reset"), role: .destructive) { store.config = WallpaperConfig() }
                    }
            }
        }
        .formStyle(.grouped)
        .scrollContentBackground(.hidden)
    }
}
