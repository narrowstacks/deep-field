import Foundation
import simd

/// Dev: records every uniform and storage buffer the renderer binds for one snapshot
/// (`--snapshot out.png --uniforms out.json`), as plain floats per element, with field names from
/// the Swift structs. The Windows port writes the same file, and `scripts/parity/compare.py`
/// diffs the two, so a change to the scene physics made on one side only shows up.
package final class UniformTap {
    /// Set only by the dev command; the renderer's `record` calls do nothing otherwise.
    package static var shared: UniformTap?

    private var buffers: [String: [[Float]]] = [:]
    private var names: [String: [String]] = [:]
    private let lock = NSLock()

    package init() {}

    /// Checks `shared` first: the renderer calls this several times a frame, and the array would
    /// be allocated for nothing.
    static func record<T>(_ key: String, _ value: T) {
        guard shared != nil else { return }
        record(key, [value])
    }

    static func record<T>(_ key: String, _ items: [T]) {
        guard let tap = shared else { return }
        let floats = MemoryLayout<T>.stride / MemoryLayout<Float>.stride
        let rows = items.map { item in
            withUnsafeBytes(of: item) { Array($0.bindMemory(to: Float.self).prefix(floats)) }
        }
        tap.lock.lock()
        defer { tap.lock.unlock() }
        tap.buffers[key] = rows
        if tap.names[key] == nil, !items.isEmpty {
            var n = fieldNames(of: items.first, type: T.self)
            while n.count < floats { n.append("pad\(n.count)") }
            tap.names[key] = n
        }
    }

    /// One name per float: "time", "camPos.x". SIMD fields take x, y, z, w; Swift pads a struct
    /// only at its end here, since every field is a Float or a 16-byte-aligned SIMD4 that follows
    /// a multiple of four Floats.
    static func fieldNames<T>(of value: T?, type: T.Type) -> [String] {
        guard let value else { return [] }
        if value is SIMD4<Float> { return ["x", "y", "z", "w"] }
        var out: [String] = []
        for child in Mirror(reflecting: value).children {
            let label = child.label ?? "?"
            if child.value is SIMD4<Float> {
                out += ["x", "y", "z", "w"].map { "\(label).\($0)" }
            } else {
                out.append(label)
            }
        }
        return out
    }

    package func write(to path: String) throws {
        lock.lock()
        defer { lock.unlock() }
        let json: [String: Any] = ["names": names, "buffers": buffers.mapValues { $0.map { $0.map(Double.init) } }]
        let data = try JSONSerialization.data(withJSONObject: json, options: [.sortedKeys])
        try data.write(to: URL(fileURLWithPath: path))
    }
}
