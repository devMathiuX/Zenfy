// swift-tools-version:5.3

import PackageDescription

let package = Package(
  name: "tauri-plugin-zenfy-ios",
  platforms: [
    .macOS(.v10_13),
    .iOS(.v13),
  ],
  products: [
    .library(
      name: "tauri-plugin-zenfy-ios",
      type: .static,
      targets: ["tauri-plugin-zenfy-ios"])
  ],
  dependencies: [
    // Copied here by tauri-plugin's build script (git-ignored).
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    .target(
      name: "tauri-plugin-zenfy-ios",
      dependencies: [
        .byName(name: "Tauri")
      ],
      path: "Sources")
  ]
)
