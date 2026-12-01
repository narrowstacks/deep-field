import DeepFieldKit

extension SceneKind {
    /// One line under the scene's name in the Customize window.
    var blurb: String { UICatalog.shared.scene(self).blurb }

    /// The longer story behind a scene, shown as the tooltip on its name.
    var details: String? { UICatalog.shared.scene(self).details }
}
