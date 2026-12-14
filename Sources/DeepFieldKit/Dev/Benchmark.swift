import Foundation
import Metal
import QuartzCore

/// `--benchmark`: for each scene, the GPU time of a bake (ray trace plus sky pass) and of an
/// average frame, measured from MTLCommandBuffer GPU timestamps. Each command buffer is waited
/// on before the next is committed, so GPU times don't overlap. Also reports the CPU time spent
/// encoding a frame (scene state, events, uniforms), since some scenes do real work there, and
/// that scene-state work alone in microseconds (repeated per frame to rise above timer noise).
/// One run is noisy (another app on the GPU or a clock change moves it by more than most shader
/// edits), so builds are compared with scripts/bench/ab.py, which interleaves runs and reads each
/// one's frames from `samplesPath` (`--bench-out`).
package enum Benchmark {
    package static func run(config base: WallpaperConfig, scenes: [SceneKind], size: (width: Int, height: Int),
                    startTime: Double, frames: Int, warmUp: Int = 10, eventsEnabled: Bool,
                    samplesPath: String? = nil) {
        let r = Renderer.shared
        let px = base.pixelSize
        let w = (size.width + px - 1) / px, h = (size.height + px - 1) / px
        print("Deep Field benchmark on \(r.device.name): \(size.width)x\(size.height) at pixel size \(px) "
              + "(\(w)x\(h) shaded), \(frames) frames from t = \(startTime) s, events \(eventsEnabled ? "on" : "off")")
        var runs: [[String: Any]] = []
        print(pad("scene", 16) + pad("bake ms", 10) + pad("frame GPU ms", 14) + pad("max ms", 9) + pad("encode CPU ms", 15)
              + "scene state us")

        for scene in scenes {
            var c = base
            c.scene = scene
            guard let target = r.makeTexture(.bgra8Unorm, w, h, usage: [.renderTarget, .shaderRead]) else { exit(1) }

            // bake: one warm-up, then the mean of three
            var baked: Baked?
            var bakeTimes: [Double] = []
            for i in 0..<4 {
                guard let cb = r.queue.makeCommandBuffer(),
                      let b = r.encodeBake(cb, width: w, height: h, config: c) else { exit(1) }
                cb.commit()
                cb.waitUntilCompleted()
                if i > 0 { bakeTimes.append(gpuMilliseconds(cb)) }
                baked = b
            }
            guard let baked else { exit(1) }

            let events = EventSchedule(seed: 1, enabled: eventsEnabled)
            var gpuTimes: [Double] = [], cpuTimes: [Double] = []
            for i in 0..<(warmUp + frames) {
                let t = startTime + Double(i) / 24
                let t0 = CACurrentMediaTime()
                guard let cb = r.queue.makeCommandBuffer() else { exit(1) }
                r.encodeFrame(cb, target: target, baked: baked, elapsed: t, config: c, events: events)
                let encode = (CACurrentMediaTime() - t0) * 1000
                cb.commit()
                cb.waitUntilCompleted()
                if i >= warmUp {
                    gpuTimes.append(gpuMilliseconds(cb))
                    cpuTimes.append(encode)
                }
            }
            // the scene-state part of encoding on its own, repeated so microseconds don't drown in noise
            let reps = 20
            var stateTimes: [Double] = []
            for i in 0..<frames {
                let t = startTime + Double(i) / 24
                let s0 = CACurrentMediaTime()
                for _ in 0..<reps { sceneState(c, elapsed: t, width: w, height: h, baked: baked, events: events) }
                stateTimes.append((CACurrentMediaTime() - s0) * 1000 / Double(reps))
            }
            let stateMicros = mean(stateTimes) * 1000
            runs.append(["scene": scene.rawValue, "size": [size.width, size.height], "shaded": [w, h],
                         "time": startTime, "warmup": warmUp, "bake_ms": mean(bakeTimes),
                         "gpu_ms": gpuTimes, "wall_ms": cpuTimes, "state_ms": stateTimes])
            print(pad(scene.rawValue, 16)
                  + pad(String(format: "%.2f", mean(bakeTimes)), 10)
                  + pad(String(format: "%.3f", mean(gpuTimes)), 14)
                  + pad(String(format: "%.3f", gpuTimes.max() ?? 0), 9)
                  + pad(String(format: "%.3f", mean(cpuTimes)), 15)
                  + String(format: "%.2f", stateMicros))
        }
        if let samplesPath {
            // wall_ms is the encode time here: the GPU times are the ones to compare
            let out: [String: Any] = ["app": "metal", "device": r.device.name, "backend": "Metal",
                                      "shaders": ShaderSource.origin, "runs": runs]
            guard let data = try? JSONSerialization.data(withJSONObject: out),
                  (try? data.write(to: URL(fileURLWithPath: samplesPath))) != nil else {
                print("could not write \(samplesPath)")
                exit(1)
            }
        }
    }

    /// The CPU scene work `Renderer.encodeFrame` does each frame, without the Metal calls: the
    /// core building the frame's buffers.
    private static func sceneState(_ c: WallpaperConfig, elapsed: Double, width: Int, height: Int, baked: Baked,
                                   events: EventSchedule) {
        sink(Core.frame(CoreConfig.for(c), elapsed: elapsed, width: width, height: height, bake: baked.core,
                        events: events.core, demo: [:], orbitTime: nil, bloomOn: false,
                        wallClock: Date().timeIntervalSince1970, earthTimeLapse: LiveEarthClock.timeLapse))
    }

    @inline(never) private static func sink<T>(_ x: T) { withExtendedLifetime(x) {} }

    private static func gpuMilliseconds(_ cb: MTLCommandBuffer) -> Double {
        (cb.gpuEndTime - cb.gpuStartTime) * 1000
    }

    private static func mean(_ xs: [Double]) -> Double { xs.isEmpty ? 0 : xs.reduce(0, +) / Double(xs.count) }

    private static func pad(_ s: String, _ width: Int) -> String {
        s.count >= width ? s + " " : s + String(repeating: " ", count: width - s.count)
    }
}
