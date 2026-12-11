import AppKit
import DeepFieldKit
import UniformTypeIdentifiers

/// Drives the Phone section: keeps a preview of the phone wallpaper up to date with the current
/// scene and the tab's options, and runs the exports one at a time off the main thread.
final class PhoneExporter: ObservableObject {
    static let shared = PhoneExporter()

    @Published var options = MobileOptions() { didSet { if options != oldValue { schedulePreview() } } }
    /// A `PhoneModel.key`, or "custom".
    @Published var model = PhoneModel.presets[0].key {
        didSet {
            guard let m = PhoneModel.presets.first(where: { $0.key == model }) else { return }
            options.width = m.width
            options.height = m.height
        }
    }
    @Published var stillFormat = MobileExport.StillFormat.png
    @Published private(set) var preview: CGImage?
    /// The core couldn't plan the export, so no preview is coming (not a load in progress).
    @Published private(set) var previewFailed = false
    @Published private(set) var busy = false
    @Published private(set) var progress: Double?
    @Published private(set) var status = ""

    private let queue = DispatchQueue(label: "local.deepfield.phone-export", qos: .userInitiated)
    /// Apart from the exports', so a Live Photo doesn't hold up the preview. Rendering both at once
    /// is safe: frames are encoded one at a time on the main thread, as the live views' are.
    private let previewQueue = DispatchQueue(label: "local.deepfield.phone-preview", qos: .userInitiated)
    private var observer: NSObjectProtocol?
    private var previewWork: DispatchWorkItem?
    private var previewRender: DispatchWorkItem?
    private var previewGeneration = 0

    private var lastPlan: (config: WallpaperConfig, options: MobileOptions, plan: MobileExport.Plan)?

    /// The core's plan for the current settings, made again only when they change (main thread).
    /// Nil if the core couldn't make one; the Phone section then says so.
    private var plan: MobileExport.Plan? {
        let c = ConfigStore.shared.config
        if let last = lastPlan, last.config == c, last.options == options { return last.plan }
        guard let p = MobileExport.plan(c, options) else { return nil }
        lastPlan = (c, options, p)
        return p
    }

    private static let noPlan = tr("mac-phone-exporter-couldn-t-plan-the-export")

    /// The plan, or nil with the error note up (unless an export is running and owns the status).
    private func planOrNote() -> MobileExport.Plan? {
        if let p = plan {
            if status == Self.noPlan { status = "" }
            return p
        }
        if !busy { status = Self.noPlan }
        return nil
    }

    // MARK: preview

    func appear() {
        if observer == nil {
            observer = NotificationCenter.default.addObserver(forName: ConfigStore.changed, object: nil, queue: .main) {
                [weak self] _ in self?.schedulePreview()
            }
        }
        schedulePreview(after: 0)
    }

    func disappear() {
        if let observer { NotificationCenter.default.removeObserver(observer) }
        observer = nil
        previewWork?.cancel()
    }

    private func schedulePreview(after delay: TimeInterval = 0.3) {
        guard observer != nil else { return }
        previewWork?.cancel()
        let work = DispatchWorkItem { [weak self] in self?.renderPreview() }
        previewWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: work)
    }

    private func renderPreview() {
        previewGeneration += 1
        let gen = previewGeneration
        guard let plan = planOrNote() else {
            previewRender?.cancel()
            preview = nil
            previewFailed = true
            return
        }
        previewFailed = false
        // only a render that hasn't started can be cancelled, so at most one waits its turn
        previewRender?.cancel()
        let render = DispatchWorkItem {
            let image = MobileExport.renderStill(plan)
            DispatchQueue.main.async { if gen == self.previewGeneration { self.preview = image } }
        }
        previewRender = render
        previewQueue.async(execute: render)
    }

    // MARK: exports

    func saveStill() {
        guard let plan = planOrNote() else { return }
        let format = stillFormat
        let panel = NSSavePanel()
        panel.allowedContentTypes = [format == .png ? .png : .heic]
        panel.nameFieldStringValue = plan.baseName + (format == .png ? ".png" : ".heic")
        guard panel.runModal() == .OK, let url = panel.url else { return }
        run(tr("mac-phone-exporter-rendering-the-still")) { _ in
            guard let image = MobileExport.renderStill(plan) else { throw MobileExport.ExportError.render }
            try MobileExport.writeStill(image, to: url, format: format)
            return (tr("phone-saved", ["file": url.lastPathComponent]), url)
        }
    }

    /// The HEIC and MOV pair into a folder the user picks (to AirDrop, say).
    func saveLivePhotoFiles() {
        guard let plan = planOrNote() else { return }
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.canCreateDirectories = true
        panel.prompt = tr("mac-phone-exporter-save-here")
        panel.message = tr("mac-phone-exporter-choose-a-folder-for-the")
        guard panel.runModal() == .OK, let folder = panel.url else { return }
        run(tr("mac-phone-exporter-rendering-the-live-photo")) { progress in
            let files = try MobileExport.writeLivePhoto(plan, folder: folder, baseName: plan.baseName,
                                                        progress: progress)
            return (tr("mac-saved-pair", ["still": files.still.lastPathComponent, "movie": files.movie.lastPathComponent]), files.still)
        }
    }

    /// Renders the pair to a temporary folder and adds it to the Photos library as one Live Photo.
    func addLivePhotoToPhotos() {
        guard let plan = planOrNote() else { return }
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Deep Field \(UUID().uuidString)")
        busy = true
        progress = 0
        status = tr("mac-phone-exporter-rendering-the-live-photo")
        queue.async {
            do {
                let files = try MobileExport.writeLivePhoto(plan, folder: folder, baseName: plan.baseName) { p in
                    DispatchQueue.main.async { self.progress = p }
                }
                DispatchQueue.main.async {
                    self.status = tr("mac-phone-exporter-adding-to-photos")
                    LivePhotoLibrary.save(files) { error in
                        try? FileManager.default.removeItem(at: folder)
                        self.finish(error.map { $0.localizedDescription } ?? tr("mac-phone-exporter-added-to-photos-with-icloud"))
                    }
                }
            } catch {
                try? FileManager.default.removeItem(at: folder)
                DispatchQueue.main.async { self.finish(error.localizedDescription) }
            }
        }
    }

    /// Runs `work` on the export queue with progress, then shows its message and reveals its file.
    private func run(_ message: String, _ work: @escaping (@escaping (Double) -> Void) throws -> (String, URL)) {
        busy = true
        progress = nil
        status = message
        queue.async {
            do {
                let (done, url) = try work { p in DispatchQueue.main.async { self.progress = p } }
                DispatchQueue.main.async {
                    self.finish(done)
                    NSWorkspace.shared.activateFileViewerSelecting([url])
                }
            } catch {
                DispatchQueue.main.async { self.finish(error.localizedDescription) }
            }
        }
    }

    private func finish(_ message: String) {
        busy = false
        progress = nil
        status = message
    }
}
