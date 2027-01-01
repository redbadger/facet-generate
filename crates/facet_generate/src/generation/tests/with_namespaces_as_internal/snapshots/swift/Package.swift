// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Example",
    products: [
        .library(
            name: "Example",
            targets: ["Example", "Other"]
        )
    ],
    targets: [
        .target(
            name: "Example",
            dependencies: ["Other"]
        ),
        .target(
            name: "Other",
            dependencies: []
        ),
    ]
)
