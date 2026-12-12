// swift-tools-version: 6.0
import Foundation
import PackageDescription

// With only the Command Line Tools (no Xcode), the Swift Testing macro plugin sits in a folder
// the compiler doesn't search; point it there so `swift test` works.
let cltTestingPlugins = "/Library/Developer/CommandLineTools/usr/lib/swift/host/plugins/testing"
let testSettings: [SwiftSetting] = FileManager.default.fileExists(atPath: cltTestingPlugins)
    ? [.unsafeFlags(["-plugin-path", cltTestingPlugins])] : []

let package = Package(
    name: "VoltCAD",
    platforms: [.macOS(.v14)],
    products: [.library(name: "VoltCADCore", targets: ["VoltCADCore"])],
    targets: [
        // The solver runs tens of thousands of steps in tests; optimise it even in debug builds.
        .target(name: "VoltCADCore", swiftSettings: [.unsafeFlags(["-O"])]),
        .testTarget(name: "VoltCADCoreTests", dependencies: ["VoltCADCore"], swiftSettings: testSettings),
    ]
)
