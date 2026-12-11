import AppKit
import DeepFieldKit
import QuartzCore

/// Hosts the scene's layer (DeepFieldKit's SceneLayerDriver, which does the drawing) in AppKit:
/// the window's occlusion, the display link, backing changes, and the preview's 1:1 pan.
/// Used for each screen's wallpaper and, with `previewOf` set, for the customize window's preview.
final class WallpaperView: NSView, SceneLayerHost {
    private let driver: SceneLayerDriver
    private var link: CADisplayLink?
    private var observers: [NSObjectProtocol] = []

    /// Preview mode: render exactly what a screen of this pixel size would show, scaled down to fit.
    /// A new size re-centers 1:1, since the old pan points at another part of the scene.
    var previewOf: CGSize? {
        get { driver.previewOf }
        set {
            guard newValue != driver.previewOf else { return }
            pan = .zero
            driver.previewOf = newValue
        }
    }

    /// Pause Animation: the window can still be seen, so it has to hold a finished frame.
    var userPaused: Bool {
        get { driver.userPaused }
        set { driver.userPaused = newValue }
    }
    /// The display is asleep or another user's session is on it. Kept apart from `userPaused`
    /// because no frame drawn now would be seen.
    var displayHidden: Bool {
        get { driver.displayHidden }
        set { driver.displayHidden = newValue }
    }

    /// Preview only: show the drawable at the wallpaper's real cell size, centered and cropped,
    /// instead of scaled to fit, so pixel size, levels and dither can be judged.
    var actualPixels = false {
        didSet {
            guard actualPixels != oldValue else { return }
            pan = .zero
            driver.layoutDrawable()
            window?.invalidateCursorRects(for: self)
        }
    }

    /// Preview at 1:1: how far the view has been dragged from centered, in points.
    private var pan = CGPoint.zero

    // Dragging the 1:1 preview pans it; it only moves the layer, so nothing redraws.
    override var mouseDownCanMoveWindow: Bool { !(previewOf != nil && actualPixels) }

    override func mouseDragged(with event: NSEvent) {
        guard previewOf != nil, actualPixels else { return super.mouseDragged(with: event) }
        pan.x += event.deltaX
        pan.y -= event.deltaY
        placeLayer()
    }

    override func mouseDown(with event: NSEvent) {
        guard previewOf != nil, actualPixels else { return super.mouseDown(with: event) }
        NSCursor.closedHand.push()
    }

    override func mouseUp(with event: NSEvent) {
        guard previewOf != nil, actualPixels else { return super.mouseUp(with: event) }
        NSCursor.pop()
    }

    override func resetCursorRects() {
        if previewOf != nil, actualPixels { addCursorRect(bounds, cursor: .openHand) }
    }

    init(frame: NSRect, previewOf: CGSize? = nil) {
        driver = SceneLayerDriver(previewOf: previewOf, originAtTop: false)
        super.init(frame: frame)
        driver.host = self
        layer = CALayer()
        wantsLayer = true
        layer?.backgroundColor = NSColor.black.cgColor
        if previewOf != nil { layer?.masksToBounds = true }
        layer?.addSublayer(driver.layer)
    }

    required init?(coder: NSCoder) { fatalError() }

    deinit {
        observers.forEach(NotificationCenter.default.removeObserver)
        link?.invalidate()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        link?.invalidate()
        link = nil
        guard let window else { return }
        observers.append(NotificationCenter.default.addObserver(
            forName: NSWindow.didChangeOcclusionStateNotification, object: window, queue: .main
        ) { [weak self] _ in self?.driver.updateRunning() })

        let l = displayLink(target: self, selector: #selector(tick(_:)))
        l.add(to: .main, forMode: .common)
        link = l
        driver.layoutDrawable()
        driver.updateRunning()
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        driver.sizeChanged()
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        driver.layoutDrawable()
    }

    /// Power or thermal state changed (frame rate caps), or the active Space changed.
    func systemStateChanged() { driver.systemStateChanged() }

    @objc private func tick(_ l: CADisplayLink) { driver.tick(timestamp: l.timestamp, period: l.targetTimestamp - l.timestamp) }

    // MARK: SceneLayerHost

    var layerGeometry: (size: CGSize, scale: CGFloat)? {
        guard let window else { return nil }
        return (bounds.size, window.backingScaleFactor)
    }

    var windowVisible: Bool { window?.occlusionState.contains(.visible) ?? false }

    var debugName: String { window?.screen?.localizedName ?? "?" }

    var ticksPaused: Bool? {
        get { link?.isPaused }
        set { if let newValue { link?.isPaused = newValue } }
    }

    func preferFrameRate(_ fps: Double) {
        let hz = Double(window?.screen?.maximumFramesPerSecond ?? 60)
        let rate = Float(FrameRate.linkRate(fps: fps, displayHz: hz))
        link?.preferredFrameRateRange = CAFrameRateRange(minimum: min(rate, 10), maximum: rate, preferred: rate)
    }

    /// Fits the preview's layer to the view: the whole frame, or centered at true pixel size.
    func placeLayer() {
        guard let ref = previewOf, let window else { return }
        let metalLayer = driver.layer
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if actualPixels {
            let px = CGFloat(ConfigStore.shared.config.pixelSize), scale = window.backingScaleFactor
            let fw = (ref.width / px).rounded(.up) * px / scale, fh = (ref.height / px).rounded(.up) * px / scale
            // Centered, then shifted by the drag, but never so far that an edge comes into view.
            func axis(_ view: CGFloat, _ layer: CGFloat, _ pan: inout CGFloat) -> CGFloat {
                let slack = max((layer - view) / 2, 0)
                pan = min(max(pan, -slack), slack)
                return (view - layer) / 2 + pan
            }
            metalLayer.frame = CGRect(x: axis(bounds.width, fw, &pan.x), y: axis(bounds.height, fh, &pan.y),
                                      width: fw, height: fh)
        } else {
            metalLayer.frame = bounds
        }
        CATransaction.commit()
    }
}
