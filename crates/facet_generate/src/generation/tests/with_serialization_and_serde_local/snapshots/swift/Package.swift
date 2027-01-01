// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Example",
    products: [
        .library(
            name: "Example",
            targets: ["Example"]
        )
    ],
    dependencies: [
        .package(
            path: "../Serde"
        )
    ],
    targets: [
        .target(
            name: "Example",
            dependencies: ["Serde"]
        ),
    ]
)
