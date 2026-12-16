// swift-tools-version: 5.10
import PackageDescription

let package = Package(
    name: "AgentDietMenuBar",
    platforms: [
        .macOS(.v14),
    ],
    products: [
        .executable(name: "AgentDietMenuBar", targets: ["AgentDietMenuBar"]),
    ],
    targets: [
        .executableTarget(
            name: "AgentDietMenuBar",
            path: "Sources/AgentDietMenuBar"
        ),
    ]
)
