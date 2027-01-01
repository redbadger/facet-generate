// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Serde",
    products: [
        .library(
            name: "Serde",
            targets: ["Serde"]
        )
    ],
    targets: [
        .target(
            name: "Serde",
            dependencies: []
        ),
    ]
)
