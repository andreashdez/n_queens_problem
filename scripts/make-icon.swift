#!/usr/bin/env swift
// Draws the app icon, a black queen on a 2x2 chessboard rounded square in the
// app's board colors, and writes it as assets/AppIcon.icns.
//
// Run from any directory with the Command Line Tools installed:
//
//     swift scripts/make-icon.swift
//
// Every size is drawn from the vector design rather than downscaled, so small
// sizes stay sharp. The intermediate .iconset lives in a temporary directory.

import CoreGraphics
import CoreText
import Foundation
import ImageIO
import UniformTypeIdentifiers

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data("error: \(message)\n".utf8))
    exit(1)
}

func color(_ hex: UInt32, alpha: CGFloat = 1) -> CGColor {
    CGColor(
        srgbRed: CGFloat((hex >> 16) & 0xff) / 255,
        green: CGFloat((hex >> 8) & 0xff) / 255,
        blue: CGFloat(hex & 0xff) / 255,
        alpha: alpha
    )
}

// Board colors from the app.
let light = color(0xf0d9b5)
let dark = color(0xb58863)
let queen = color(0x1a1a1a)

// The design is laid out on a 1024-point canvas, following the macOS icon grid:
// an 824-point rounded square centered with a 100-point margin.
let canvas: CGFloat = 1024
let margin: CGFloat = 100
let tile = CGRect(x: margin, y: margin, width: canvas - 2 * margin, height: canvas - 2 * margin)
let cornerRadius: CGFloat = 185

let queenFont = CTFontCreateWithName("Apple Symbols" as CFString, 620, nil)
var queenGlyph: CGGlyph = 0
var queenChar: UniChar = 0x265B  // BLACK CHESS QUEEN
guard CTFontGetGlyphsForCharacters(queenFont, &queenChar, &queenGlyph, 1), queenGlyph != 0,
    let queenPath = CTFontCreatePathForGlyph(queenFont, queenGlyph, nil)
else {
    fail("the Apple Symbols font has no glyph for U+265B")
}

func render(pixels: Int) -> CGImage {
    guard
        let context = CGContext(
            data: nil, width: pixels, height: pixels, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpace(name: CGColorSpace.sRGB)!,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
    else { fail("cannot create a \(pixels)x\(pixels) bitmap context") }
    let scale = CGFloat(pixels) / canvas
    context.scaleBy(x: scale, y: scale)

    // Rounded square with a soft drop shadow, filled with the light color.
    let tilePath = CGPath(
        roundedRect: tile, cornerWidth: cornerRadius, cornerHeight: cornerRadius, transform: nil)
    context.saveGState()
    context.setShadow(offset: CGSize(width: 0, height: -12), blur: 28, color: color(0, alpha: 0.35))
    context.addPath(tilePath)
    context.setFillColor(light)
    context.fillPath()
    context.restoreGState()

    // Dark squares bottom-left and top-right, as on a real board.
    let half = tile.width / 2
    context.saveGState()
    context.addPath(tilePath)
    context.clip()
    context.setFillColor(dark)
    context.fill(CGRect(x: tile.minX, y: tile.minY, width: half, height: half))
    context.fill(CGRect(x: tile.midX, y: tile.midY, width: half, height: half))
    context.restoreGState()

    // Queen centered on the board, with a light halo so it reads on both colors.
    let bounds = queenPath.boundingBoxOfPath
    var placement = CGAffineTransform(
        translationX: tile.midX - bounds.midX, y: tile.midY - bounds.midY)
    guard let placed = queenPath.copy(using: &placement) else { fail("cannot place the queen") }
    context.saveGState()
    context.addPath(placed)
    context.setLineJoin(.round)
    context.setLineWidth(28)
    context.setStrokeColor(light)
    context.strokePath()
    context.restoreGState()
    context.addPath(placed)
    context.setFillColor(queen)
    context.fillPath()

    guard let image = context.makeImage() else { fail("cannot render \(pixels)x\(pixels)") }
    return image
}

func writePNG(_ image: CGImage, to url: URL) {
    guard
        let destination = CGImageDestinationCreateWithURL(
            url as CFURL, UTType.png.identifier as CFString, 1, nil)
    else { fail("cannot write \(url.path)") }
    CGImageDestinationAddImage(destination, image, nil)
    guard CGImageDestinationFinalize(destination) else { fail("cannot write \(url.path)") }
}

let scriptURL = URL(fileURLWithPath: CommandLine.arguments[0]).standardizedFileURL
let repoRoot = scriptURL.deletingLastPathComponent().deletingLastPathComponent()
let assets = repoRoot.appendingPathComponent("assets")
let output = assets.appendingPathComponent("AppIcon.icns")

let fileManager = FileManager.default
let workDir = fileManager.temporaryDirectory.appendingPathComponent(
    "n-queens-icon-\(ProcessInfo.processInfo.processIdentifier)")
let iconset = workDir.appendingPathComponent("AppIcon.iconset")
defer { try? fileManager.removeItem(at: workDir) }

do {
    try fileManager.createDirectory(at: iconset, withIntermediateDirectories: true)
    try fileManager.createDirectory(at: assets, withIntermediateDirectories: true)
} catch {
    fail("cannot create directories: \(error)")
}

for points in [16, 32, 128, 256, 512] {
    writePNG(render(pixels: points), to: iconset.appendingPathComponent("icon_\(points)x\(points).png"))
    writePNG(
        render(pixels: points * 2),
        to: iconset.appendingPathComponent("icon_\(points)x\(points)@2x.png"))
}

let iconutil = Process()
iconutil.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
iconutil.arguments = ["-c", "icns", iconset.path, "-o", output.path]
do {
    try iconutil.run()
} catch {
    fail("cannot run iconutil: \(error)")
}
iconutil.waitUntilExit()
guard iconutil.terminationStatus == 0 else {
    fail("iconutil exited with status \(iconutil.terminationStatus)")
}
print("Wrote \(output.path)")
