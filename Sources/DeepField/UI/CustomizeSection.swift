import AppKit
import DeepFieldKit
import SwiftUI

/// The inspector's sections. The raw value is what `-captureTab N` selects.
enum CustomizeSection: Int, CaseIterable, Identifiable {
    case scene, sky, image, system, phone, schedule
    var id: Int { rawValue }

    var title: String {
        switch self {
        case .scene: tr("section-scene")
        case .sky: tr("section-sky")
        case .image: tr("section-image")
        case .system: tr("section-system")
        case .phone: tr("section-phone")
        case .schedule: tr("section-schedule")
        }
    }
}

/// The section picker. An `NSSegmentedControl` of its own rather than a segmented `Picker`: on
/// the macOS 26 SDK the `Picker` widens every segment to the widest label after a section change
/// and ignores the width it is given, so the end segments ran past the inspector.
struct SectionPicker: NSViewRepresentable {
    @Binding var selection: CustomizeSection

    func makeNSView(context: Context) -> NSSegmentedControl {
        let control = NSSegmentedControl(labels: CustomizeSection.allCases.map(\.title),
                                         trackingMode: .selectOne,
                                         target: context.coordinator,
                                         action: #selector(Coordinator.changed(_:)))
        control.segmentDistribution = .fillEqually
        control.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        control.setAccessibilityLabel(tr("customize-section"))
        return control
    }

    func updateNSView(_ control: NSSegmentedControl, context: Context) {
        context.coordinator.selection = $selection
        control.selectedSegment = selection.rawValue
    }

    /// Takes the width it is offered, so the segments share the inspector's width.
    func sizeThatFits(_ proposal: ProposedViewSize, nsView: NSSegmentedControl, context: Context) -> CGSize? {
        CGSize(width: proposal.width ?? nsView.intrinsicContentSize.width, height: nsView.intrinsicContentSize.height)
    }

    func makeCoordinator() -> Coordinator { Coordinator(selection: $selection) }

    final class Coordinator: NSObject {
        var selection: Binding<CustomizeSection>
        init(selection: Binding<CustomizeSection>) { self.selection = selection }
        @objc func changed(_ control: NSSegmentedControl) {
            if let s = CustomizeSection(rawValue: control.selectedSegment) { selection.wrappedValue = s }
        }
    }
}
