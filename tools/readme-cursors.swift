// Writes the macOS cursors the README demo shows, at 2x, with their hot
// spots in pixels. Names match egui's CursorIcon, which the demo records.
// Usage: swift tools/readme-cursors.swift <directory>
import AppKit

_ = NSApplication.shared
let directory = URL(fileURLWithPath: CommandLine.arguments[1])
let cursors: [(String, NSCursor)] = [
    ("Default", .arrow),
    ("PointingHand", .pointingHand),
    ("Crosshair", .crosshair),
    ("Text", .iBeam),
]
var hotSpots = ""
for (name, cursor) in cursors {
    let width = Int(cursor.image.size.width) * 2
    guard
        let image = cursor.image.representations
            .compactMap({ $0 as? NSBitmapImageRep })
            .first(where: { $0.pixelsWide == width }),
        let png = image.representation(using: .png, properties: [:])
    else {
        fatalError("no 2x image for the \(name) cursor")
    }
    try png.write(to: directory.appendingPathComponent("\(name).png"))
    hotSpots += "\(name) \(Int(cursor.hotSpot.x) * 2) \(Int(cursor.hotSpot.y) * 2)\n"
}
try hotSpots.write(
    to: directory.appendingPathComponent("hotspots.txt"), atomically: true, encoding: .utf8)
