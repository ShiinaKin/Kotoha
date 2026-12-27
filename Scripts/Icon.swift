// Run with "swift Scripts/Icon.swift" on a Mac to regenerate both platforms' assets.
import AppKit

private let rgb = CGColorSpace(name: CGColorSpace.sRGB)!
private func color(_ hex: Int, _ alpha: CGFloat = 1) -> CGColor {
    let channels = [16, 8, 0].map { CGFloat((hex >> $0) & 255) / 255 }
    return CGColor(colorSpace: rgb, components: channels + [alpha])!
}

private func icon(_ pixels: Int, windows: Bool = false) -> Data {
    // Render small sizes with extra samples so the vein and corners stay crisp.
    let size = max(pixels, 512)
    func bitmap(_ side: Int) -> CGContext {
        CGContext(data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0,
                  space: rgb, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    }
    let c = bitmap(size)
    let scale = CGFloat(size) / (windows ? 878 : 1024)
    c.translateBy(x: CGFloat(size) / 2, y: CGFloat(size) / 2)
    c.scaleBy(x: scale, y: -scale)
    c.translateBy(x: -512, y: -512)
    func gradient(_ colors: [CGColor]) -> CGGradient {
        CGGradient(colorsSpace: rgb, colors: colors as CFArray, locations: nil)!
    }
    func wash(_ colors: [CGColor], from: CGPoint, to: CGPoint) {
        c.drawLinearGradient(gradient(colors), start: from, end: to,
                             options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
    }
    func glow(_ center: CGPoint, _ radius: CGFloat, _ ink: Int, _ opacity: CGFloat) {
        c.drawRadialGradient(gradient([color(ink, opacity), color(ink, 0)]),
                             startCenter: center, startRadius: 0, endCenter: center,
                             endRadius: radius, options: [])
    }
    func shadow(_ path: CGPath, _ ink: Int, _ alpha: CGFloat, _ offset: CGFloat, _ blur: CGFloat) {
        c.saveGState()
        c.setShadow(offset: CGSize(width: 0, height: -offset * scale),
                    blur: blur * scale, color: color(ink, alpha))
        c.addPath(path)
        c.setFillColor(color(ink))
        c.fillPath()
        c.restoreGState()
    }

    let tile = CGMutablePath()
    tile.move(to: CGPoint(x: 400, y: 100))
    let quarter = CGAffineTransform(a: 0, b: 1, c: -1, d: 0, tx: 1024, ty: 0)
    var t = CGAffineTransform.identity
    for _ in 0..<4 {
        tile.addLine(to: CGPoint(x: 624, y: 100), transform: t)
        tile.addCurve(to: CGPoint(x: 865, y: 159), control1: CGPoint(x: 756, y: 100),
                      control2: CGPoint(x: 818, y: 112), transform: t)
        tile.addCurve(to: CGPoint(x: 924, y: 400), control1: CGPoint(x: 912, y: 206),
                      control2: CGPoint(x: 924, y: 268), transform: t)
        t = t.concatenating(quarter)
    }
    tile.closeSubpath()
    if !windows { shadow(tile, 0x001C23, 0.29, 15, 25) }
    c.addPath(tile)
    c.clip()
    wash([color(0x26C790), color(0x019B83), color(0x005672)],
         from: CGPoint(x: 295, y: 100), to: CGPoint(x: 685, y: 923))
    glow(CGPoint(x: 322, y: 83), 566, 0xA6FFE1, 0.38)
    glow(CGPoint(x: 914, y: 444), 483, 0x00DEE2, 0.24)
    glow(CGPoint(x: 111, y: 948), 538, 0x005676, 0.47)
    c.saveGState()
    c.addPath(tile)
    c.setLineWidth(17)
    c.replacePathWithStrokedPath()
    c.clip()
    wash([color(0xFFFFFF, 0.60), color(0xB6FFEC, 0.12), color(0x012B42, 0.35)],
         from: CGPoint(x: 500, y: 99), to: CGPoint(x: 500, y: 923))
    c.restoreGState()

    // Two folded leaves form the arms of a K.
    let stem = CGPath(roundedRect: CGRect(x: 255, y: 256, width: 123, height: 512),
                      cornerWidth: 61.5, cornerHeight: 61.5, transform: nil)
    let leaf = CGMutablePath()
    leaf.move(to: CGPoint(x: 423, y: 486))
    leaf.addCurve(to: CGPoint(x: 741, y: 242), control1: CGPoint(x: 431, y: 345),
                  control2: CGPoint(x: 540, y: 242))
    leaf.addQuadCurve(to: CGPoint(x: 766, y: 269), control: CGPoint(x: 769, y: 241))
    leaf.addCurve(to: CGPoint(x: 423, y: 486), control1: CGPoint(x: 746, y: 420),
                  control2: CGPoint(x: 611, y: 492))
    leaf.closeSubpath()
    let fold = CGMutablePath()
    fold.move(to: CGPoint(x: 423, y: 486))
    fold.addQuadCurve(to: CGPoint(x: 769, y: 241), control: CGPoint(x: 585, y: 327))
    fold.addLine(to: CGPoint(x: 775, y: 505))
    fold.closeSubpath()
    let mirrored = CGAffineTransform(a: 1, b: 0, c: 0, d: -1, tx: 0, ty: 1024)
    for transform in [CGAffineTransform.identity, mirrored] {
        c.saveGState()
        c.concatenate(transform)
        shadow(leaf, 0x00394A, 0.34, 12, 22)
        c.addPath(leaf)
        c.clip()
        wash([color(0xFFFFFF), color(0xE7FFFA)], from: CGPoint(x: 689, y: 202),
             to: CGPoint(x: 559, y: 480))
        c.addPath(fold)
        c.clip()
        wash([color(0x91E9DA), color(0xEFFFF9)], from: CGPoint(x: 466, y: 473),
             to: CGPoint(x: 732, y: 262))
        c.restoreGState()
    }
    shadow(stem, 0x00394A, 0.34, 12, 22)
    c.addPath(stem)
    c.clip()
    wash([color(0xFFFFFF), color(0xF6FFFD), color(0xCAFAF0)], from: CGPoint(x: 275, y: 256),
         to: CGPoint(x: 377, y: 770))

    let out = bitmap(pixels)
    out.interpolationQuality = .high
    out.draw(c.makeImage()!, in: CGRect(x: 0, y: 0, width: pixels, height: pixels))
    return NSBitmapImageRep(cgImage: out.makeImage()!).representation(using: .png, properties: [:])!
}

private func windowsIcon(_ frames: [(Int, Data)]) -> Data {
    var directory = Data([0, 0, 1, 0, UInt8(frames.count), 0])
    var images = Data()
    for (size, png) in frames {
        let width = UInt8(truncatingIfNeeded: size) // ICO stores 256 as 0.
        let offset = 6 + frames.count * 16 + images.count
        directory.append(contentsOf: [width, width, 0, 0, 1, 0, 32, 0])
        for number in [png.count, offset] {
            withUnsafeBytes(of: UInt32(number).littleEndian) { directory.append(contentsOf: $0) }
        }
        images.append(png)
    }
    return directory + images
}

let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
let frames = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256].map { ($0, icon($0, windows: true)) }
try windowsIcon(frames).write(to: root.appendingPathComponent("windows/Kotoha.ico"))
try frames.first { $0.0 == 32 }!.1.write(to: root.appendingPathComponent("windows/tray.png"))

// Each PNG-backed ICNS entry has a four-letter type and a big-endian length.
private func chunk(_ tag: String, _ data: Data) -> Data {
    let count = withUnsafeBytes(of: UInt32(data.count + 8).bigEndian) { Data($0) }
    return Data(tag.utf8) + count + data
}

var entries = Data()
for (size, single, retina) in [(16, "icp4", "ic11"), (32, "icp5", "ic12"),
                               (128, "ic07", "ic13"), (256, "ic08", "ic14"),
                               (512, "ic09", "ic10")] {
    entries += chunk(single, icon(size))
    entries += chunk(retina, icon(size * 2))
}
try chunk("icns", entries).write(to: root.appendingPathComponent("macos/Resources/Kotoha.icns"))
