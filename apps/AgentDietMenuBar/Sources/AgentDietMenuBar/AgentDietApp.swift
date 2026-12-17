import AppKit
import SwiftUI

@main
struct AgentDietMenuBarApp: App {
    @State private var state = AppState()

    init() {
        // Keep app strictly as a clean menu-bar accessory (no Dock icon clutter).
        NSApplication.shared.setActivationPolicy(.accessory)
    }

    var body: some Scene {
        MenuBarExtra {
            PopoverRootView(state: state)
                .frame(width: 420, height: 600)
        } label: {
            HStack(spacing: 4) {
                Image(systemName: "scalemass.fill")
                if !state.menuBarLabel.isEmpty {
                    Text(state.menuBarLabel)
                        .font(.system(size: 11, weight: .medium).monospacedDigit())
                }
            }
        }
        .menuBarExtraStyle(.window)
    }
}
