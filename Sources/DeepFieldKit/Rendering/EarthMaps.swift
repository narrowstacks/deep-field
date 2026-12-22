import Foundation
import ImageIO
import Metal

/// The Earth maps, made by `Design/Earth/make_earth_maps.py`: NASA's Black Marble city lights
/// and the dim ground under them (Aurora from Orbit and Live Earth), and Live Earth's daytime
/// maps. Loaded on first use and kept, since they're the same for every screen (the night maps
/// take about 45 MB of GPU memory with mipmaps).
enum EarthMaps {
    struct Textures {
        let lights: MTLTexture
        let ground: MTLTexture
    }

    private static let lock = NSLock()
    private static var loaded: Textures?
    private static var tried = false

    /// nil when the map files can't be found (the scene then draws a made-up Earth).
    static func textures(_ device: MTLDevice, _ queue: MTLCommandQueue) -> Textures? {
        lock.lock()
        defer { lock.unlock() }
        if !tried {
            tried = true
            if let dir = directory(),
               let lights = load(dir.appendingPathComponent("night-lights.png"), device, queue),
               let ground = load(dir.appendingPathComponent("night-ground.png"), device, queue) {
                loaded = Textures(lights: lights, ground: ground)
            } else {
                Log.warning("Earth maps not found, the Aurora scene draws a made-up Earth")
            }
        }
        return loaded
    }

    /// In the app bundle's Resources, or, for a `swift build` binary, the repo's Resources
    /// folder found by walking up from the executable. It also holds the bundled copies of Live
    /// Earth's live layers.
    static func directory() -> URL? {
        ResourceLocator.directory(bundled: "Earth", repo: "Resources/Earth", marker: "night-lights.png")
    }

    /// Live Earth's daytime surface (January and July), open water and the Moon; loaded on first
    /// use like the night maps (about 47 MB of GPU memory with mipmaps).
    struct DayTextures {
        let january: MTLTexture, july: MTLTexture, water: MTLTexture, moon: MTLTexture
    }

    private static var day: DayTextures?
    private static var triedDay = false

    static func dayTextures(_ device: MTLDevice, _ queue: MTLCommandQueue) -> DayTextures? {
        lock.lock()
        defer { lock.unlock() }
        if !triedDay {
            triedDay = true
            if let dir = directory(),
               let jan = load(dir.appendingPathComponent("day-jan.jpg"), device, queue, color: true),
               let jul = load(dir.appendingPathComponent("day-jul.jpg"), device, queue, color: true),
               let water = load(dir.appendingPathComponent("water.png"), device, queue),
               let moon = load(dir.appendingPathComponent("moon.png"), device, queue) {
                day = DayTextures(january: jan, july: jul, water: water, moon: moon)
            } else {
                Log.warning("daytime Earth maps not found, Live Earth draws a made-up Earth")
            }
        }
        return day
    }

    /// Live Moon's maps: the Moon's albedo and its local relief (moon-relief.png); loaded on first
    /// use like the others (about 6 MB of GPU memory with mipmaps).
    struct MoonTextures {
        let albedo: MTLTexture, relief: MTLTexture
    }

    private static var moon: MoonTextures?
    private static var triedMoon = false

    static func moonTextures(_ device: MTLDevice, _ queue: MTLCommandQueue) -> MoonTextures? {
        lock.lock()
        defer { lock.unlock() }
        if !triedMoon {
            triedMoon = true
            if let dir = directory(),
               let albedo = load(dir.appendingPathComponent("moon.png"), device, queue),
               let relief = load(dir.appendingPathComponent("moon-relief.png"), device, queue) {
                moon = MoonTextures(albedo: albedo, relief: relief)
            } else {
                Log.warning("Moon maps not found, Live Moon draws a made-up Moon")
            }
        }
        return moon
    }

    /// The real sky for Live Earth: the bright star catalog splatted into an equirectangular map
    /// (column 0 at right ascension 0, increasing east; row 0 at declination +90), and the Milky
    /// Way's glow on the same grid.
    struct SkyTextures {
        let stars: MTLTexture, milkyWay: MTLTexture
    }

    private static var sky: SkyTextures?
    private static var triedSky = false
    /// The core makes the star map, so its size comes from there too.
    static let starMapWidth = Core.starMapWidth

    static func skyTextures(_ device: MTLDevice, _ queue: MTLCommandQueue) -> SkyTextures? {
        lock.lock()
        defer { lock.unlock() }
        if !triedSky {
            triedSky = true
            if let dir = directory(),
               let stars = starMap(dir.appendingPathComponent("stars.bin"), device, queue),
               let milky = load(dir.appendingPathComponent("milkyway.jpg"), device, queue, color: true) {
                sky = SkyTextures(stars: stars, milkyWay: milky)
            } else {
                Log.warning("star catalog not found, Live Earth shows the usual starfield")
            }
        }
        return sky
    }

    /// The star catalog as the core's star map (deepfield_core::star_map): each star in the texel
    /// holding its position, colored by its B-V index, its magnitude in alpha.
    private static func starMap(_ url: URL, _ device: MTLDevice, _ queue: MTLCommandQueue) -> MTLTexture? {
        guard let data = try? Data(contentsOf: url) else { return nil }
        let w = starMapWidth, h = w / 2
        let up = Core.withStarMap(data) { pixels -> MTLBuffer? in
            guard let base = pixels.baseAddress, pixels.count == w * h * 4 else { return nil }
            return device.makeBuffer(bytes: base, length: pixels.count, options: .storageModeShared)
        }
        guard let up else { return nil }
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rgba8Unorm, width: w, height: h, mipmapped: false)
        d.usage = .shaderRead
        d.storageMode = .private
        guard let tex = device.makeTexture(descriptor: d),
              let cb = queue.makeCommandBuffer(), let blit = cb.makeBlitCommandEncoder() else { return nil }
        blit.copy(from: up, sourceOffset: 0, sourceBytesPerRow: w * 4, sourceBytesPerImage: w * h * 4,
                  sourceSize: MTLSize(width: w, height: h, depth: 1), to: tex, destinationSlice: 0,
                  destinationLevel: 0, destinationOrigin: MTLOrigin(x: 0, y: 0, z: 0))
        blit.endEncoding()
        cb.commit()
        cb.waitUntilCompleted()
        return tex
    }

    /// Whether the image's header says a size the core lets us decode (read before any pixels
    /// are, so a forged header can't size an allocation).
    static func sizeAllowed(_ src: CGImageSource) -> Bool {
        guard let props = CGImageSourceCopyPropertiesAtIndex(src, 0, nil) as? [CFString: Any],
              let w = props[kCGImagePropertyPixelWidth] as? Int, let h = props[kCGImagePropertyPixelHeight] as? Int,
              w > 0, h > 0, w <= Int(UInt32.max), h <= Int(UInt32.max) else { return false }
        return Core.imageSizeOK(width: UInt32(w), height: UInt32(h))
    }

    /// An 8-bit image file into a texture with a full mip chain: grayscale into r8, or color into
    /// sRGB rgba8 (so sampling returns linear light).
    static func load(_ url: URL, _ device: MTLDevice, _ queue: MTLCommandQueue, color: Bool = false) -> MTLTexture? {
        guard let src = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        return load(src, device, queue, color: color)
    }

    /// `load` for an image file's bytes (Live Earth's live layers, which the core's store hands
    /// over).
    static func load(_ data: Data, _ device: MTLDevice, _ queue: MTLCommandQueue, color: Bool = false) -> MTLTexture? {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
        return load(src, device, queue, color: color)
    }

    private static func load(_ src: CGImageSource, _ device: MTLDevice, _ queue: MTLCommandQueue, color: Bool) -> MTLTexture? {
        guard let (pixels, w, h) = decode(src, color: color) else { return nil }
        return pixels.withUnsafeBytes { upload($0, width: w, height: h, color: color, device, queue) }
    }

    /// Whether an image file's bytes decode as `load` decodes them, with no GPU
    /// (`--fetch-live-earth` checks a fetched map with this before it is saved).
    static func decodes(_ data: Data, color: Bool = false) -> Bool {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil) else { return false }
        return decode(src, color: color) != nil
    }

    /// The image's 8-bit pixels (gray, or sRGB RGBA with `color`) and size.
    private static func decode(_ src: CGImageSource, color: Bool) -> (pixels: [UInt8], width: Int, height: Int)? {
        guard sizeAllowed(src), let image = CGImageSourceCreateImageAtIndex(src, 0, nil) else { return nil }
        let w = image.width, h = image.height, bpp = color ? 4 : 1
        var pixels = [UInt8](repeating: 0, count: w * h * bpp)
        let drawn = pixels.withUnsafeMutableBytes { buf -> Bool in
            let space = color ? CGColorSpace(name: CGColorSpace.sRGB)! : CGColorSpaceCreateDeviceGray()
            let info = color ? CGImageAlphaInfo.noneSkipLast.rawValue : CGImageAlphaInfo.none.rawValue
            guard let ctx = CGContext(data: buf.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * bpp,
                                      space: space, bitmapInfo: info)
            else { return false }
            ctx.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
            return true
        }
        return drawn ? (pixels, w, h) : nil
    }

    /// 8-bit pixels (gray, or sRGB RGBA with `color`; rows top down, no padding) into a texture
    /// with a full mip chain, as `load` makes.
    static func upload(_ pixels: UnsafeRawBufferPointer, width w: Int, height h: Int, color: Bool,
                       _ device: MTLDevice, _ queue: MTLCommandQueue) -> MTLTexture? {
        let bpp = color ? 4 : 1
        guard let base = pixels.baseAddress, pixels.count == w * h * bpp else { return nil }
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: color ? .rgba8Unorm_srgb : .r8Unorm,
                                                         width: w, height: h, mipmapped: true)
        d.usage = .shaderRead
        d.storageMode = .private
        guard let tex = device.makeTexture(descriptor: d),
              let up = device.makeBuffer(bytes: base, length: pixels.count, options: .storageModeShared),
              let cb = queue.makeCommandBuffer(), let blit = cb.makeBlitCommandEncoder() else { return nil }
        blit.copy(from: up, sourceOffset: 0, sourceBytesPerRow: w * bpp, sourceBytesPerImage: w * h * bpp,
                  sourceSize: MTLSize(width: w, height: h, depth: 1), to: tex, destinationSlice: 0,
                  destinationLevel: 0, destinationOrigin: MTLOrigin(x: 0, y: 0, z: 0))
        blit.generateMipmaps(for: tex)
        blit.endEncoding()
        cb.commit()
        cb.waitUntilCompleted()
        return tex
    }
}
