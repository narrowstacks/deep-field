import AppKit
import DeepFieldKit
import SwiftUI

/// The phone preview on the stage while the Phone section is selected, in place of the
/// landscape one. It owns the exporter's preview lifecycle.
struct PhoneStage: View {
    @ObservedObject var store: ConfigStore
    @ObservedObject private var phone = PhoneExporter.shared
    let showClock: Bool
    /// The preview's size, from `previewSize`. The stage needs it too, to lay out the gallery beside it.
    let fitted: CGSize

    static let gallerySpacing: CGFloat = 20
    private static let box = CGSize(width: 394, height: 676)
    private static let captionHeight: CGFloat = 30

    /// The preview's size on a stage this tall, which it shares with its caption.
    static func previewSize(_ options: MobileOptions, stageHeight: CGFloat) -> CGSize {
        // the exported size, which is what the preview renders
        let size = CGSize(width: MobileOptions.clampedSide(options.width), height: MobileOptions.clampedSide(options.height))
        // shrinks to fit short windows; capped so the gallery keeps its room in tall ones
        let boxHeight = min(box.height, max(stageHeight - captionHeight, 1))
        return Theme.fit(size, in: CGSize(width: box.width, height: boxHeight))
    }

    /// Two thumbnail columns beside the preview, or one where two and the scroller don't fit. Short
    /// by under half a Retina pixel still fits: layout rounds it away, and the default phone on a
    /// wide screen is that close.
    static func galleryColumns(thumbnail: CGFloat, preview: CGFloat, stage: CGFloat, scroller: CGFloat) -> Int {
        stage - preview - gallerySpacing >= thumbnail * 2 + 10 + scroller - 0.25 ? 2 : 1
    }

    /// The room a scroller takes from the gallery: none unless scroll bars are always shown, since
    /// otherwise it draws over the content.
    static var scrollerWidth: CGFloat {
        NSScroller.preferredScrollerStyle == .legacy ? NSScroller.scrollerWidth(for: .regular, scrollerStyle: .legacy) : 0
    }

    var body: some View {
        let options = phone.options
        let width = MobileOptions.clampedSide(options.width), height = MobileOptions.clampedSide(options.height)
        let w = fitted.width, h = fitted.height
        VStack(alignment: .leading, spacing: 0) {
            ZStack {
                Color.black
                if let image = phone.preview {
                    Image(decorative: image, scale: 1).resizable().interpolation(.high)
                } else if phone.previewFailed {
                    Text(tr("mac-phone-tab-no-preview")).font(.caption).foregroundStyle(.secondary)
                } else {
                    ProgressView()
                }
                if showClock { clockGuide(in: fitted) }
            }
            .frame(width: w, height: h)
            .clipShape(RoundedRectangle(cornerRadius: w * 0.12, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: w * 0.12, style: .continuous).stroke(.secondary.opacity(0.5)))
            .livePreviewElement(of: store.config.scene)
            Text(tr(options.smooth ? "phone-size-smooth" : "phone-size", ["width": width, "height": height]))
                .font(.caption)
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .fixedSize()   // a caption wider than its preview would shrink, and narrow the gallery too
                .frame(height: Self.captionHeight)
        }
        .onAppear { phone.appear() }
        .onDisappear { phone.disappear() }
    }

    /// Roughly where the Lock Screen puts the date and the time.
    private func clockGuide(in size: CGSize) -> some View {
        // the text follows the height, until a custom size narrower than any iPhone would cut it off
        let h = size.height, textScale = min(h, size.width * 2.2)
        return VStack(spacing: 0) {
            Text(Date.now.formatted(.dateTime.weekday(.wide).month(.wide).day()))
                .font(.system(size: textScale * 0.022, weight: .semibold))
                .padding(.top, h * 0.1)
            Text("9:41")
                .font(.system(size: textScale * 0.12, weight: .semibold, design: .rounded))
            Spacer()
        }
        .foregroundStyle(.white.opacity(0.85))
        .allowsHitTesting(false)
    }
}

/// iPhone wallpaper export: a portrait recomposition of the current scene as a still or a
/// Live Photo. Its preview is `PhoneStage`, on the stage.
struct PhoneTab: View {
    @ObservedObject var store: ConfigStore
    @ObservedObject private var phone = PhoneExporter.shared
    @Binding var showClock: Bool

    var body: some View {
        Form {
            deviceSection
            lookSection
            exportSection
        }
        .formStyle(.grouped)
        .scrollContentBackground(.hidden)
        .sliderVisibility(for: store.config)
    }

    private var deviceSection: some View {
        Section {
            Picker(tr("phone-model"), selection: $phone.model) {
                ForEach(PhoneModel.presets) { Text($0.name).tag($0.key) }
                Divider()
                Text(tr("phone-custom-size")).tag("custom")
            }
            if phone.model == "custom" {
                LabeledContent {
                    HStack {
                        // what Voice Control users say; only the row's title shows, so it names the first
                        PixelsField(title: tr("phone-width"), value: $phone.options.width)
                            .accessibilityInputLabels([tr("mac-phone-tab-width"), tr("phone-width"), tr("phone-size-in-pixels")])
                        Text("×").accessibilityHidden(true)
                        PixelsField(title: tr("phone-height"), value: $phone.options.height)
                            .accessibilityInputLabels([tr("mac-phone-tab-height"), tr("phone-height")])
                    }
                    .labelsHidden()
                } label: {
                    Text(tr("phone-size-in-pixels")).accessibilityHidden(true)   // each field says it
                }
            } else {
                LabeledContent(tr("phone-size-in-pixels"), value: tr("phone-size", ["width": phone.options.width, "height": phone.options.height]))
            }
        } header: {
            GroupHeader(title: "iPhone")
        }
    }

    private var lookSection: some View {
        Section {
            Picker(tr("phone-style"), selection: $phone.options.smooth) {
                Text(tr("phone-dithered")).tag(false)
                Text(tr("phone-smooth")).tag(true)
            }
            .pickerStyle(.segmented)
            if !phone.options.smooth {
                Picker(tr("phone-pixel-size"), selection: $phone.options.pixelSize) {
                    Text(tr("phone-pixel-auto", ["size": MobileOptions.autoPixelSize(desktop: store.config.pixelSize)])).tag(0)
                    ForEach([2, 3, 4, 5, 6, 8], id: \.self) { Text(tr("tray-pixels", ["size": $0])).tag($0) }
                }
            }
            SliderRow("framing.zoom", value: $phone.options.framing.zoom)
            // hidden where the real sky is drawn: it moves the camera's aim, which that scene doesn't use
            SliderRow("framing.shift", value: $phone.options.framing.shift)
            HStack {
                Toggle(tr("phone-clock"), isOn: $showClock)
                Spacer()
                let reset = phone.options.framing.reset(in: store.config.scene)
                Button(tr("phone-reset-framing")) { phone.options.framing = reset }
                    .disabled(phone.options.framing == reset)
            }
        } header: {
            GroupHeader(title: tr("phone-look"))
        } footer: {
            GroupFooter(tr("phone-look-note"))
        }
    }

    private var exportSection: some View {
        Section {
            LabeledContent {
                HStack {
                    Picker(tr("mac-phone-tab-still-format"), selection: $phone.stillFormat) {
                        Text(tr("mac-phone-tab-png")).tag(MobileExport.StillFormat.png)
                        Text(tr("mac-phone-tab-heic")).tag(MobileExport.StillFormat.heic)
                    }
                    .labelsHidden()
                    .accessibilityInputLabels([tr("mac-phone-tab-still"), tr("mac-phone-tab-still-format"), tr("mac-phone-tab-format")])   // the row's shown title first, for Voice Control
                    .frame(width: 80)
                    Button(tr("mac-phone-tab-save-still")) { phone.saveStill() }
                }
            } label: {
                Text(tr("mac-phone-tab-still")).accessibilityHidden(true)   // both controls say it
            }
            Picker(tr("mac-phone-tab-live-photo-motion"), selection: $phone.options.motionSpeed) {
                Text("1×").tag(1.0)
                Text("2×").tag(2.0)
                Text("4×").tag(4.0)
            }
            .help(tr("phone-loop-motion.help"))
            LabeledContent(tr("mac-phone-tab-live-photo")) {
                HStack {
                    Button(tr("mac-phone-tab-save-files")) { phone.saveLivePhotoFiles() }
                    Button(tr("mac-phone-tab-add-to-photos")) { phone.addLivePhotoToPhotos() }
                        .help(tr("mac-phone-tab-reaches-your-iphone-through-icloud"))
                }
            }
            .help(tr("mac-phone-tab-press-and-hold-it-in"))
            if phone.busy || !phone.status.isEmpty {
                HStack {
                    if phone.busy {
                        if let p = phone.progress { ProgressView(value: p).frame(width: 80) } else { ProgressView().controlSize(.small) }
                    }
                    Text(phone.status).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
        } header: {
            GroupHeader(title: tr("preset-export"))
        } footer: {
            GroupFooter(tr("mac-phone-tab-the-live-photo-is-a"))
                .help(tr("mac-phone-tab-orbits-are-held-still-in"))
        }
        .disabled(phone.busy)
    }
}

/// One side of a custom size. The setting follows the typing, always in range; the text stays as
/// typed until Return or leaving the field, since clamping it sooner would break up "1320" at "1".
private struct PixelsField: View {
    let title: String
    @Binding var value: Int

    /// The text being typed, shown while the setting still has the value it gave.
    @State private var draft: (text: String, value: Int)?
    @FocusState private var focused: Bool

    private static let format = IntegerFormatStyle<Int>.number.grouping(.never)

    private var text: Binding<String> {
        Binding(get: {
            if let draft, draft.value == value { return draft.text }
            return value.formatted(Self.format)
        }, set: { new in
            // also called without a change, as when the field takes focus
            guard new != self.text.wrappedValue else { return }
            let v = (try? Self.format.parseStrategy.parse(new)).map(MobileOptions.clampedSide) ?? value
            draft = (new, v)
            if v != value { value = v }
        })
    }

    var body: some View {
        TextField(title, text: text)
            .frame(width: 70)
            .focused($focused)
            .onSubmit { draft = nil }
            .onChange(of: focused) { if !focused { draft = nil } }
    }
}
