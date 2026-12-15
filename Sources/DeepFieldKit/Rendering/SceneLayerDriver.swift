import CoreGraphics
import Foundation
import Metal
import QuartzCore

/// What a platform's view tells the driver about itself. The driver asks each time it needs a
/// value, so a host answers from its window as it is now.
package protocol SceneLayerHost: AnyObject {
    /// The view's size in points and its pixels per point, or nil while it isn't in a window.
    var layerGeometry: (size: CGSize, scale: CGFloat)? { get }
    /// Whether any of the window shows (occlusion). Only asked while `layerGeometry` isn't nil.
    var windowVisible: Bool { get }
    /// Names the screen in log lines.
    var debugName: String { get }
    /// Whether the frame ticks (the display link) are paused, or nil while there are none.
    /// Setting it starts or stops them.
    var ticksPaused: Bool? { get set }
    /// The rate the ticks should run at, from the driver's preferred fps.
    func preferFrameRate(_ fps: Double)
    /// Places the layer after a layout, for a host that positions it itself (the preview's fit
    /// and 1:1 modes). The wallpaper's layer the driver places.
    func placeLayer()
}

/// Renders the scene at (screen pixels / pixelSize) into a CAMetalLayer and lets the compositor
/// upscale it with nearest-neighbor filtering, so the GPU shades a fraction of the pixels.
/// Drives each screen's wallpaper and, with `previewOf` set, the customize window's preview; the
/// platform's view hosts the layer and feeds it size, visibility and display link ticks.
package final class SceneLayerDriver {
    /// The layer the scene draws into; the host adds it to its own layer tree.
    package let layer = CAMetalLayer()
    package weak var host: SceneLayerHost?

    private var baked: Baked?
    private var bakedSize = (0, 0)
    private var pacer = FramePacer()
    private var observers: [NSObjectProtocol] = []
    private var rebakeWork: DispatchWorkItem?
    private var lastRebake: CFTimeInterval = 0
    private let events = EventSchedule(seed: UInt64.random(in: 0...UInt64.max))
    /// The host's coordinates start at the top left (UIKit) instead of AppKit's bottom left, which
    /// decides which edge the wallpaper's overhang hangs off.
    private let originAtTop: Bool

    /// A transition in progress: the look being left, drawn from its own bake and transitioned
    /// into the new one, plus the two frames' render targets.
    private struct Fade {
        var baked: Baked
        let config: WallpaperConfig
        /// the outgoing look keeps its own shader clock while it shows
        let clockBase: Double
        let start: Double, duration: Double
        let seed: Float
        let style: TransitionStyle
        var targets: (MTLTexture, MTLTexture)?
    }
    private var fade: Fade?
    private var seenTransition = 0
    private var layoutPending = false
    /// Where the look's shader clock counts from, shared by the desktop's screens so they stay in
    /// step (a preview keeps its own). The core restarts it only where nobody sees the jump.
    private let clock: CoreClock

    /// Preview mode: render exactly what a screen of this pixel size would show, scaled down to fit.
    package var previewOf: CGSize? {
        didSet {
            guard previewOf != oldValue else { return }
            layoutDrawable()
        }
    }

    // debug counters
    private var framesSinceLog = 0
    private var lastLog = CACurrentMediaTime()

    /// Pause Animation: the window can still be seen, so it has to hold a finished frame.
    package var userPaused = false { didSet { updateRunning() } }
    /// The display is asleep or another user's session is on it. Kept apart from `userPaused`
    /// because no frame drawn now would be seen.
    package var displayHidden = false { didSet { updateRunning() } }

    /// Dev only (`--check-picker`): called with the config each preview frame was drawn with.
    package static var debugRenderHook: ((WallpaperConfig) -> Void)?

    private var config: WallpaperConfig { ConfigStore.shared.config }

    package init(previewOf: CGSize? = nil, originAtTop: Bool) {
        self.previewOf = previewOf
        self.originAtTop = originAtTop
        clock = previewOf == nil ? .desktop : CoreClock()

        layer.device = Renderer.shared.device
        layer.pixelFormat = .bgra8Unorm
        layer.framebufferOnly = true
        layer.isOpaque = true
        layer.magnificationFilter = .nearest
        layer.minificationFilter = previewOf == nil ? .nearest : .linear
        layer.colorspace = CGColorSpace(name: CGColorSpace.sRGB)
        layer.maximumDrawableCount = 2
        layer.anchorPoint = .zero
        layer.contentsGravity = .resize

        observers.append(NotificationCenter.default.addObserver(
            forName: ConfigStore.changed, object: nil, queue: .main) { [weak self] _ in self?.configChanged() })
        // reduced motion changed: a still stops the ticks, and a frame is drawn (calmed) at once
        observers.append(NotificationCenter.default.addObserver(
            forName: Renderer.motionChanged, object: nil, queue: .main) { [weak self] _ in
                self?.updateRunning()
                self?.layoutDrawable()
            })
    }

    deinit {
        clock.forget(self, now: Renderer.shared.elapsed)
        observers.forEach(NotificationCenter.default.removeObserver)
    }

    /// The host's size changed. The preview renders at the screen's resolution whatever its size,
    /// so resizing the window only moves the layer: the compositor rescales the last frame, with
    /// no re-bake and no extra frame per step of a live resize.
    package func sizeChanged() {
        if previewOf != nil, host?.layerGeometry != nil, bakedSize != (0, 0) {
            host?.placeLayer()
        } else {
            layoutDrawable()
        }
    }

    /// Power or thermal state changed (frame rate caps), or the active Space changed.
    package func systemStateChanged() {
        layoutDrawable()
        updateRunning()
    }

    private func configChanged() {
        // the config's Reduce Motion choice decides what the system's setting does
        Renderer.shared.updateMotion()
        updateRunning()
        if let t = ConfigStore.shared.transition, t.id != seenTransition {
            seenTransition = t.id
            startFade(t)
            return
        }
        // a new scene can't draw from the old scene's bake, so that one re-bakes right away
        if let baked, !baked.matches(config), baked.key.scene == CoreConfig.for(config).drawn.scene {
            // Re-trace as a slider moves, so a tilt turns smoothly: every change for the flat
            // scenes (a bake is about a millisecond), at most every 0.1 s for the lensed ones
            // (tens of ms), plus once more when the slider stops.
            rebakeWork?.cancel()
            let gap = config.scene.lensing > 0 ? 0.1 : 0.0
            let wait = gap - (CACurrentMediaTime() - lastRebake)
            let work = DispatchWorkItem { [weak self] in
                self?.lastRebake = CACurrentMediaTime()
                self?.bakedSize = (0, 0)
                self?.layoutDrawable()
            }
            if wait <= 0 {
                work.perform()
            } else {
                rebakeWork = work
                DispatchQueue.main.asyncAfter(deadline: .now() + wait, execute: work)
            }
        } else {
            rebakeWork?.cancel()
            layoutDrawable()
        }
    }

    /// Keeps the bake on screen as the outgoing frame. The new look gets a bake of its own (no
    /// texture reuse, which would overwrite the old one), unless both share the same bake.
    /// With the display link stopped only one frame gets drawn, so that cuts to the new look
    /// instead of holding the transition's first frame, which is the old one.
    private func startFade(_ t: ConfigStore.Transition) {
        rebakeWork?.cancel()
        // the incoming look starts on a fresh clock, which the switch itself hides
        let clocks = clock.transition(id: t.id, start: t.start, to: config)
        if let old = baked, old.matches(t.from), shouldRun {
            fade = Fade(baked: old, config: t.from, clockBase: clocks.before, start: t.start, duration: t.duration,
                        seed: Float.random(in: 0..<100), style: t.style, targets: nil)
            if !old.matches(config) { baked = nil }
        } else {
            fade = nil   // stopped, or nothing of the old look on screen yet, so just switch
        }
        layoutDrawable()
    }

    /// Sizes the drawable for the host (and the wallpaper's layer), bakes again if the size or
    /// the look changed, and draws a frame.
    package func layoutDrawable() {
        guard let host, let geometry = host.layerGeometry, geometry.size.width > 0 else { return }
        #if os(macOS)
        // Settings and Space changes can request layout even with the display link stopped.
        // Leave the old drawable intact and apply only the latest settings on reveal.
        if previewOf == nil && !isOnScreen {
            layoutPending = true
            return
        }
        #endif
        layoutPending = false
        let scale = geometry.scale
        let px = CGFloat(config.pixelSize)
        let w: Int, h: Int
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if let ref = previewOf {
            w = Int((ref.width / px).rounded(.up))
            h = Int((ref.height / px).rounded(.up))
            layer.contentsScale = scale
        } else {
            // Round up and let the layer overhang the window edge, so every dither cell is
            // exactly px*px device pixels (no uneven columns from rescaling). The overhang goes
            // off the bottom edge, so the top left cell lines up with the screen's corner.
            w = Int((geometry.size.width * scale / px).rounded(.up))
            h = Int((geometry.size.height * scale / px).rounded(.up))
            layer.contentsScale = scale
            let height = CGFloat(h) * px / scale
            layer.frame = CGRect(x: 0, y: originAtTop ? 0 : geometry.size.height - height,
                                 width: CGFloat(w) * px / scale, height: height)
        }
        layer.drawableSize = CGSize(width: w, height: h)
        CATransaction.commit()
        host.placeLayer()

        if var f = fade, f.baked.size != (w, h) {
            // a different pixel size (or a resize) needs the outgoing look traced at the new size
            if let b = Renderer.shared.bake(width: w, height: h, config: f.config, wait: false) {
                f.baked = b
                f.targets = nil
                fade = f
            } else {
                fade = nil
            }
        }
        if bakedSize != (w, h) || !(baked?.matches(config) ?? false) {
            // a new scene cuts in on a fresh clock (a transition has restarted it already); the
            // clock ignores a screen baking again for the scene the others already show
            if fade == nil, baked?.key.scene != CoreConfig.for(config).drawn.scene { clock.cut(now: Renderer.shared.elapsed, config: config) }
            let t0 = CACurrentMediaTime()
            // while fading, the outgoing frame may still be drawing from the current textures
            baked = Renderer.shared.bake(width: w, height: h, config: config, wait: RenderFlags.debug,
                                         reusing: fade == nil ? baked : nil)
            bakedSize = (w, h)
            Log.detail(String(format: "baked %@ %dx%d in %.1f ms, %.1f MB", config.scene.rawValue, w, h,
                              (CACurrentMediaTime() - t0) * 1000, Double(baked?.bytes ?? 0) / 1_048_576))
        }
        render()
    }

    private var isOnScreen: Bool {
        guard let host, host.layerGeometry != nil, !displayHidden else { return false }
        return host.windowVisible || RenderFlags.ignoreOcclusion
    }

    /// Paused, or the wallpaper holding a still for reduced motion. The preview keeps animating,
    /// calmed, since it has to show the settings.
    private var held: Bool { userPaused || (previewOf == nil && Renderer.shared.motion.still) }

    private var shouldRun: Bool { isOnScreen && !held }

    /// Starts or stops the host's ticks for what can be seen now, at the preferred frame rate.
    package func updateRunning() {
        guard let host, let ticksPaused = host.ticksPaused else { return }
        let fps = RenderFlags.effectiveFPS
        host.preferFrameRate(fps)
        // With two drawables, `nextDrawable` waits about 2 ms on the compositor every frame, too much
        // of the 6 ms there is at 165 fps.
        let drawables = fps > 60 ? 3 : 2
        if layer.maximumDrawableCount != drawables { layer.maximumDrawableCount = drawables }
        let shouldRun = shouldRun
        clock.seen(self, onScreen: isOnScreen, asleep: displayHidden, now: Renderer.shared.elapsed)
        let applyLayout = layoutPending && isOnScreen
        if ticksPaused == shouldRun {
            host.ticksPaused = !shouldRun
            Log.detail(String(format: "%@ rendering on %@ (occlusion visible=%d, paused=%d)",
                              shouldRun ? "resume" : "stop", host.debugName,
                              isOnScreen ? 1 : 0, held ? 1 : 0))
            if shouldRun {
                pacer.reset()
                if !applyLayout { render() }
            }
        }
        // A paused wallpaper also needs one fresh still when uncovered.
        if applyLayout {
            if held { fade = nil }
            layoutDrawable()
            return
        }
        // Paused partway through a transition: end on the new look. Out of sight this waits until
        // the window shows again, so nothing is drawn that can't be seen.
        if held, isOnScreen, fade != nil {
            fade = nil
            render()
        }
    }

    /// A display link tick at `timestamp`, the link ticking every `period` seconds: draws a frame
    /// if one is due at the frame rate.
    package func tick(timestamp now: CFTimeInterval, period: CFTimeInterval) {
        guard pacer.isDue(at: now, fps: RenderFlags.effectiveFPS, tickPeriod: period) else { return }
        render()
    }

    /// Eased progress of a fade, or nil once it's over.
    private func fadeProgress(_ f: Fade, now: Double) -> Double? {
        let u = (now - f.start) / max(f.duration, 0.001)
        guard u < 1 else { return nil }
        let x = max(u, 0)
        return x * x * (3 - 2 * x)
    }

    /// The two frames' targets, at the drawable's size, made once per fade.
    private func fadeTargets(for drawable: MTLTexture) -> (MTLTexture, MTLTexture)? {
        guard var f = fade else { return nil }
        if let t = f.targets, t.0.width == drawable.width, t.0.height == drawable.height { return t }
        let r = Renderer.shared, usage: MTLTextureUsage = [.renderTarget, .shaderRead]
        guard let a = r.makeTexture(.bgra8Unorm, drawable.width, drawable.height, usage: usage),
              let b = r.makeTexture(.bgra8Unorm, drawable.width, drawable.height, usage: usage) else { return nil }
        f.targets = (a, b)
        fade = f
        return (a, b)
    }

    private func render() {
        guard let baked, layer.drawableSize.width > 0 else { return }
        let r = Renderer.shared
        guard let drawable = layer.nextDrawable(), let cb = r.queue.makeCommandBuffer() else { return }
        let now = r.elapsed
        let calm = r.motion.calm
        // a frame the core failed with nothing to fall back on draws nothing: the screen keeps
        // what it showed rather than an unwritten drawable
        if let f = fade, let progress = fadeProgress(f, now: now), let (a, b) = fadeTargets(for: drawable.texture) {
            // one clock read, so both looks show Live Earth at the same moment
            let wall = Date().timeIntervalSince1970
            guard r.encodeFrame(cb, target: a, baked: f.baked, elapsed: now, clockBase: f.clockBase, config: f.config,
                                events: events, wallClock: wall, calm: calm),
                  r.encodeFrame(cb, target: b, baked: baked, elapsed: now, clockBase: clock.base, config: config,
                                events: events, wallClock: wall, calm: calm) else { return }
            r.encodeTransition(cb, target: drawable.texture, from: a, to: b, progress: progress, seed: f.seed,
                               style: f.style, fromConfig: f.config, toConfig: config)
        } else {
            fade = nil
            guard r.encodeFrame(cb, target: drawable.texture, baked: baked, elapsed: now, clockBase: clock.base,
                                config: config, events: events, calm: calm) else { return }
        }
        cb.present(drawable)
        cb.commit()
        if previewOf != nil { Self.debugRenderHook?(config) }

        if previewOf == nil && Log.isOn(.detail) {
            framesSinceLog += 1
            let now = CACurrentMediaTime()
            if now - lastLog > 10 {
                Log.detail(String(format: "%.1f fps on %@", Double(framesSinceLog) / (now - lastLog),
                                  host?.debugName ?? "?"))
                framesSinceLog = 0
                lastLog = now
            }
        }
    }
}
