import AppKit
import DeepFieldKit
import SwiftUI

/// Changing the wallpaper over time: rotate through presets and scenes, or switch at set times
/// on chosen days, each switch moving into the next with a transition.
struct ScheduleTab: View {
    @ObservedObject private var schedules = ScheduleStore.shared
    @ObservedObject private var presets = PresetStore.shared
    // observed for the status line: switches, the clock and Focus filters, and changes by hand
    @ObservedObject private var scheduler = Scheduler.shared
    @ObservedObject private var store = ConfigStore.shared

    var body: some View {
        let s = $schedules.schedule
        let schedule = schedules.schedule
        Form {
            Section {
                Toggle(tr("schedule-enabled"), isOn: s.enabled)
                Picker(tr("mac-schedule-tab-mode"), selection: s.mode) {
                    ForEach(WallpaperSchedule.Mode.allCases) { Text($0.title).tag($0) }
                }
                .pickerStyle(.segmented)
                if schedule.mode == .rotate {
                    Picker(tr("schedule-every"), selection: s.intervalMinutes) {
                        ForEach(WallpaperSchedule.intervals.including(schedule.intervalMinutes), id: \.self) { Text(Self.interval($0)).tag($0) }
                    }
                    Toggle(tr("customize-shuffle"), isOn: s.shuffle)
                        .help(tr("schedule-shuffle.help"))
                }
                Picker(tr("schedule-transition"), selection: s.transition) {
                    ForEach(TransitionStyle.allCases) { style in
                        if style == .random { Divider() }
                        Text(style.title).tag(style)
                    }
                }
                .help(schedule.transition.help)
                Picker(tr("schedule-length"), selection: s.fadeSeconds) {
                    ForEach(WallpaperSchedule.fades.including(schedule.fadeSeconds), id: \.self) { Text(Self.length($0)).tag($0) }
                }
                .help(tr("schedule-length.help"))
            } header: {
                GroupHeader(title: tr("section-schedule"))
            } footer: {
                VStack(alignment: .leading, spacing: 6) {
                    GroupFooter(scheduler.status)
                    // a saved schedule that didn't load, where it was kept, or entries kept as they are
                    if let note = schedules.note {
                        GroupFooter(note)
                        if let file = schedules.keptCopy {
                            Button(tr("mac-schedule-tab-show-copy-in-finder")) { NSWorkspace.shared.activateFileViewerSelecting([file]) }
                        }
                    }
                }
            }

            Section {
                if schedule.entries.isEmpty {
                    Text(schedule.mode == .rotate ? tr("schedule-empty-rotate")
                                                  : tr("schedule-empty-timed"))
                        .foregroundStyle(.secondary)
                }
                ForEach(s.entries) { $entry in
                    EntryRow(entry: $entry, number: (schedule.entries.firstIndex { $0.id == entry.id } ?? 0) + 1,
                             mode: schedule.mode, presets: presets.presets,
                             canMoveUp: entry.id != schedule.entries.first?.id,
                             moveUp: { move(entry.id) }, delete: { schedules.schedule.entries.removeAll { $0.id == entry.id } })
                }
                HStack {
                    addMenu
                    Spacer()
                    if schedule.mode == .rotate && schedule.enabled && schedule.entries.count > 1 {
                        Button(tr("schedule-next-now")) { Scheduler.shared.skip() }
                            .help(tr("schedule-next-now.help"))
                    }
                }
            } header: {
                GroupHeader(title: schedule.mode == .rotate ? tr("schedule-rotation") : tr("schedule-times"))
            } footer: {
                GroupFooter(schedule.mode == .rotate
                    ? tr("schedule-rotation-note")
                    : tr("mac-schedule-tab-each-one-holds-until-the"))
            }
        }
        .formStyle(.grouped)
        .scrollContentBackground(.hidden)
    }

    private var addMenu: some View {
        Menu(tr("schedule-add")) {
            Section(tr("tray-presets")) {
                if presets.presets.isEmpty { Text(tr("tray-no-presets")) }
                ForEach(presets.presets) { p in Button(p.name) { add(.preset(p.id)) } }
            }
            Section(tr("customize-scenes")) {
                ForEach(SceneKind.listed) { k in Button(k.title) { add(.scene(k)) } }
            }
        }
        .fixedSize()
    }

    /// A new timed entry starts an hour after the last one, so two don't land on the same time.
    private func add(_ target: ScheduleTarget) {
        var e = ScheduleEntry(target: target)
        if let last = schedules.schedule.entries.last { e.minute = (last.minute + 60) % (24 * 60) }
        schedules.schedule.entries.append(e)
    }

    private func move(_ id: UUID) {
        guard let i = schedules.schedule.entries.firstIndex(where: { $0.id == id }), i > 0 else { return }
        schedules.schedule.entries.swapAt(i, i - 1)
    }

    static func interval(_ minutes: Double) -> String {
        switch minutes {
        case 60: tr("interval-hour")
        case 1440: tr("interval-day")
        case 120... where minutes.truncatingRemainder(dividingBy: 60) == 0: tr("interval-hours", ["count": minutes / 60])
        default: tr("interval-minutes", ["count": minutes])
        }
    }

    static func length(_ seconds: Double) -> String { seconds == 0 ? tr("length-instant") : tr("length-seconds", ["count": seconds]) }
}

private struct EntryRow: View {
    @Binding var entry: ScheduleEntry
    /// Its place in the list, which VoiceOver tells rows apart by: two can show the same look.
    let number: Int
    let mode: WallpaperSchedule.Mode
    let presets: [UserPreset]
    let canMoveUp: Bool
    let moveUp: () -> Void
    let delete: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                if mode == .timed {
                    DatePicker(tr("mac-entry-starts", ["number": number]), selection: time, displayedComponents: .hourAndMinute)
                        .labelsHidden()
                        .fixedSize()
                }
                Picker(tr("mac-entry-shows", ["number": number]), selection: $entry.target) {
                    if !presets.contains(where: { .preset($0.id) == entry.target }), case .preset = entry.target {
                        Text(tr("schedule-deleted-preset")).tag(entry.target)
                    }
                    Section(tr("tray-presets")) {
                        ForEach(presets) { Text($0.name).tag(ScheduleTarget.preset($0.id)) }
                    }
                    Section(tr("customize-scenes")) {
                        ForEach(SceneKind.listed) { Text($0.title).tag(ScheduleTarget.scene($0)) }
                    }
                }
                .labelsHidden()
                Menu {
                    if mode == .rotate { Button(tr("schedule-move-up"), action: moveUp).disabled(!canMoveUp) }
                    Button(tr("schedule-remove"), role: .destructive, action: delete)
                } label: {
                    Image(systemName: "ellipsis.circle").accessibilityLabel(tr("mac-entry-options", ["number": number]))
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
            }
            if mode == .timed { weekdays }
        }
    }

    /// Minutes after midnight as a time of day, for the time picker.
    private var time: Binding<Date> {
        Binding(get: {
            Calendar.current.date(bySettingHour: entry.minute / 60, minute: entry.minute % 60, second: 0, of: Date()) ?? Date()
        }, set: { d in
            let c = Calendar.current.dateComponents([.hour, .minute], from: d)
            entry.minute = (c.hour ?? 0) * 60 + (c.minute ?? 0)
        })
    }

    /// One toggle per day, starting on the locale's first weekday.
    private var weekdays: some View {
        let cal = Calendar.current
        let symbols = cal.veryShortWeekdaySymbols
        let days = (0..<7).map { (cal.firstWeekday - 1 + $0) % 7 + 1 }
        return HStack(spacing: 4) {
            ForEach(days, id: \.self) { day in
                let on = entry.weekdays.contains(day)
                let name: String = cal.weekdaySymbols[day - 1]
                // Voice Control: the day as said, the letter shown, then the entry to tell rows apart
                let spoken: [String] = [name, symbols[day - 1], tr("mac-entry-day-spoken", ["number": number, "day": name])]
                Button(symbols[day - 1]) {
                    if on { if entry.weekdays.count > 1 { entry.weekdays.remove(day) } } else { entry.weekdays.insert(day) }
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .tint(on ? .accentColor : nil)
                .opacity(on ? 1 : 0.45)
                .help(name)
                .accessibilityLabel(tr("mac-entry-day", ["number": number, "day": name]))
                .accessibilityHint("")   // the tooltip would repeat the day
                .accessibilityInputLabels(spoken)
                .accessibilityAddTraits(on ? [.isSelected] : [])
            }
        }
    }
}
