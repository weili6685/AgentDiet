import AppKit
import SwiftUI

struct PopoverRootView: View {
    @Bindable var state: AppState
    private var l: L10n { state.l10n }

    var body: some View {
        VStack(spacing: 0) {
            headerBar
            Divider()

            if let err = state.errorMessage {
                bannerView(text: err, color: .red, icon: "exclamationmark.triangle.fill") {
                    state.errorMessage = nil
                }
            } else if let ok = state.statusBanner {
                bannerView(text: ok, color: .green, icon: "checkmark.seal.fill") {
                    state.statusBanner = nil
                }
            }

            Group {
                switch state.selectedTab {
                case .overview:
                    OverviewTab(state: state)
                case .diet:
                    DietTab(state: state)
                case .restore:
                    RestoreTab(state: state)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)

            Divider()
            footerBar
        }
        .background(.regularMaterial)
        .task {
            if !state.isDemoMode && state.auditReport == nil && !state.isAuditing {
                await state.refreshAudit()
            }
        }
    }

    private func tabTitle(_ tab: MainTab) -> String {
        switch tab {
        case .overview: return l.tabOverview
        case .diet: return l.tabDiet
        case .restore: return l.tabRestore
        }
    }

    private var headerBar: some View {
        VStack(spacing: 10) {
            HStack(spacing: 8) {
                if let iconURL = Bundle.main.url(forResource: "AppIcon", withExtension: "icns"),
                   let nsImg = NSImage(contentsOf: iconURL) {
                    Image(nsImage: nsImg)
                        .resizable()
                        .interpolation(.high)
                        .frame(width: 30, height: 30)
                } else {
                    ZStack {
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .fill(
                                LinearGradient(
                                    colors: [Color.blue, Color.cyan],
                                    startPoint: .topLeading,
                                    endPoint: .bottomTrailing
                                )
                            )
                            .frame(width: 28, height: 28)
                        Image(systemName: "scalemass.fill")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundStyle(.white)
                    }
                }

                VStack(alignment: .leading, spacing: 1) {
                    Text("AgentDiet")
                        .font(.system(size: 14, weight: .semibold))
                    Text(l.tagline)
                        .font(.system(size: 10.5))
                        .foregroundStyle(.secondary)
                }

                Spacer()

                Button {
                    withAnimation(.snappy(duration: 0.15)) {
                        state.toggleLanguage()
                    }
                } label: {
                    Text(state.language.toggleLabel)
                        .font(.system(size: 10.5, weight: .semibold))
                        .padding(.horizontal, 7)
                        .padding(.vertical, 4)
                        .background(
                            Capsule().fill(Color.primary.opacity(0.08))
                        )
                }
                .buttonStyle(.plain)
                .help("Switch Chinese / English")

                Button {
                    state.toggleDemoMode()
                } label: {
                    HStack(spacing: 4) {
                        Circle()
                            .fill(state.isDemoMode ? Color.purple : Color.green)
                            .frame(width: 6, height: 6)
                        Text(state.isDemoMode ? l.demoLabel : l.liveLabel)
                            .font(.system(size: 10.5, weight: .medium))
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .background(
                        Capsule()
                            .fill((state.isDemoMode ? Color.purple : Color.green).opacity(0.14))
                    )
                }
                .buttonStyle(.plain)
                .help("Toggle privacy-safe Demo Mode for video recording & screenshots")

                Button {
                    Task { await state.refreshAudit() }
                } label: {
                    Image(systemName: "arrow.clockwise")
                        .font(.system(size: 12, weight: .medium))
                        .rotationEffect(.degrees(state.isAuditing ? 360 : 0))
                        .animation(
                            state.isAuditing ? .linear(duration: 0.9).repeatForever(autoreverses: false) : .default,
                            value: state.isAuditing
                        )
                }
                .buttonStyle(.plain)
                .disabled(state.isAuditing)
                .help("Re-scan AI Agent storage")
            }

            HStack(spacing: 6) {
                ForEach(MainTab.allCases) { tab in
                    Button {
                        withAnimation(.snappy(duration: 0.18)) {
                            state.selectedTab = tab
                        }
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: tab.icon)
                                .font(.system(size: 11, weight: .semibold))
                            Text(tabTitle(tab))
                                .font(.system(size: 11.5, weight: .medium))
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 6)
                        .background(
                            RoundedRectangle(cornerRadius: 7, style: .continuous)
                                .fill(state.selectedTab == tab ? Color.accentColor.opacity(0.16) : Color.clear)
                        )
                        .foregroundStyle(state.selectedTab == tab ? Color.accentColor : Color.secondary)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(3)
            .background(
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .fill(Color.primary.opacity(0.05))
            )
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
    }

    private func bannerView(text: String, color: Color, icon: String, onDismiss: @escaping () -> Void) -> some View {
        HStack(spacing: 8) {
            Image(systemName: icon)
                .font(.system(size: 12))
                .foregroundStyle(color)
            Text(text)
                .font(.system(size: 11))
                .lineLimit(2)
            Spacer()
            Button(action: onDismiss) {
                Image(systemName: "xmark")
                    .font(.system(size: 10, weight: .bold))
                    .foregroundStyle(.secondary)
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 7)
        .background(color.opacity(0.12))
    }

    private var footerBar: some View {
        HStack {
            HStack(spacing: 4) {
                Image(systemName: "lock.shield.fill")
                    .font(.system(size: 10))
                    .foregroundStyle(.blue)
                Text(l.guardActive)
                    .font(.system(size: 10.5))
                    .foregroundStyle(.secondary)
            }
            Spacer()
            HStack(spacing: 12) {
                Menu {
                    Button {
                        state.toggleLaunchAtLogin()
                    } label: {
                        HStack {
                            Text(l.launchAtLoginLabel)
                            if state.launchAtLogin {
                                Image(systemName: "checkmark")
                            }
                        }
                    }
                    Button {
                        Task { await state.openCustomProvidersConfig() }
                    } label: {
                        Label(l.customConfigLabel, systemImage: "doc.badge.gearshape")
                    }
                } label: {
                    Image(systemName: "gearshape")
                        .font(.system(size: 11.5))
                        .foregroundStyle(.secondary)
                }
                .menuStyle(.borderlessButton)
                .fixedSize()

                Button(l.quit) {
                    NSApplication.shared.terminate(nil)
                }
                .buttonStyle(.plain)
                .font(.system(size: 11, weight: .medium))
                .foregroundStyle(.secondary)
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
    }
}
