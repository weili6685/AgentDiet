import AppKit
import SwiftUI

struct DietTab: View {
    @Bindable var state: AppState
    @State private var showApplyConfirm = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                providerPicker
                tierCards
                guardToggles
                if state.mode == .archive {
                    archiveDirRow
                }
                projectionCard
                actionButtons
            }
            .padding(14)
        }
        .onChange(of: state.provider) { _, _ in state.refreshDemoProjection() }
        .onChange(of: state.mode) { _, _ in state.refreshDemoProjection() }
        .onChange(of: state.skipRecent14Days) { _, _ in state.refreshDemoProjection() }
        .alert("Apply Lossless Session Diet?", isPresented: $showApplyConfirm) {
            Button("Cancel", role: .cancel) {}
            Button("Apply Now", role: .destructive) {
                Task { await state.runCompact(apply: true) }
            }
        } message: {
            Text(
                "Make sure \(state.provider.displayName) is closed first.\n\n100% of conversation text is SHA-256 verified, and full SHA-256 restore manifests are saved automatically."
            )
        }
    }

    private var providerPicker: some View {
        Picker("Target Agent", selection: $state.provider) {
            ForEach(CompactProvider.allCases) { p in
                Text(p.displayName).tag(p)
            }
        }
        .pickerStyle(.segmented)
        .labelsHidden()
    }

    private var tierCards: some View {
        VStack(spacing: 7) {
            ForEach(CompactTierMode.allCases) { tier in
                let selected = state.mode == tier
                Button {
                    withAnimation(.snappy(duration: 0.16)) {
                        state.mode = tier
                    }
                } label: {
                    HStack(spacing: 10) {
                        Image(systemName: selected ? "checkmark.circle.fill" : "circle")
                            .font(.system(size: 14))
                            .foregroundStyle(selected ? Color.accentColor : Color.secondary)
                        VStack(alignment: .leading, spacing: 2) {
                            HStack(spacing: 6) {
                                Text(tier.title)
                                    .font(.system(size: 12, weight: .semibold))
                                Text(tier.badge)
                                    .font(.system(size: 9.5, weight: .semibold))
                                    .padding(.horizontal, 6)
                                    .padding(.vertical, 1.5)
                                    .background(
                                        Capsule().fill(
                                            (selected ? Color.accentColor : Color.secondary).opacity(0.15)
                                        )
                                    )
                                    .foregroundStyle(selected ? Color.accentColor : Color.secondary)
                            }
                            Text(tier.subtitle)
                                .font(.system(size: 10))
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                    }
                    .padding(9)
                    .background(
                        RoundedRectangle(cornerRadius: 9, style: .continuous)
                            .fill(selected ? Color.accentColor.opacity(0.10) : Color.primary.opacity(0.03))
                            .overlay(
                                RoundedRectangle(cornerRadius: 9, style: .continuous)
                                    .stroke(selected ? Color.accentColor.opacity(0.55) : Color.clear, lineWidth: 1.2)
                            )
                    )
                }
                .buttonStyle(.plain)
            }
        }
    }

    private var guardToggles: some View {
        VStack(spacing: 6) {
            Toggle(isOn: $state.preserveUserImages) {
                HStack(spacing: 5) {
                    Image(systemName: "photo.badge.checkmark")
                        .foregroundStyle(.blue)
                        .font(.system(size: 11))
                    Text("Keep my pasted screenshots 100% original")
                        .font(.system(size: 11))
                }
            }
            .toggleStyle(.switch)
            .controlSize(.mini)

            Toggle(isOn: $state.skipRecent14Days) {
                HStack(spacing: 5) {
                    Image(systemName: "calendar.badge.clock")
                        .foregroundStyle(.orange)
                        .font(.system(size: 11))
                    Text("Skip active threads from last 14 days")
                        .font(.system(size: 11))
                }
            }
            .toggleStyle(.switch)
            .controlSize(.mini)

            if state.provider == .codex {
                Toggle(isOn: $state.includeSqlite) {
                    HStack(spacing: 5) {
                        Image(systemName: "cylinder.split.1x2")
                            .foregroundStyle(.purple)
                            .font(.system(size: 11))
                        Text("Compact thread_history_1.sqlite + VACUUM")
                            .font(.system(size: 11))
                    }
                }
                .toggleStyle(.switch)
                .controlSize(.mini)
            }
        }
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: 9, style: .continuous)
                .fill(Color.primary.opacity(0.035))
        )
    }

    private var archiveDirRow: some View {
        HStack(spacing: 8) {
            Image(systemName: "externaldrive.fill")
                .foregroundStyle(.indigo)
                .font(.system(size: 11))
            Text(state.customArchiveDir.isEmpty ? "Default: ~/.agentdiet-archive/" : state.customArchiveDir)
                .font(.system(size: 10.5))
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer()
            Button("Choose...") {
                let panel = NSOpenPanel()
                panel.canChooseDirectories = true
                panel.canChooseFiles = false
                panel.canCreateDirectories = true
                if panel.runModal() == .OK, let url = panel.url {
                    state.customArchiveDir = url.path
                }
            }
            .controlSize(.mini)
        }
        .padding(9)
        .background(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(Color.indigo.opacity(0.08))
        )
    }

    private var projectionCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            if state.isCompacting {
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        ProgressView()
                            .controlSize(.small)
                        Text("Running SHA-256 verified \(state.mode.title) diet...")
                            .font(.system(size: 11.5, weight: .medium))
                    }
                    if state.isDemoMode {
                        ProgressView(value: state.demoProgress)
                            .tint(.green)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.vertical, 8)
            } else if let rep = state.compactReport {
                HStack(alignment: .firstTextBaseline) {
                    Text(formatBytes(rep.originalBytes))
                        .font(.system(size: 16, weight: .semibold).monospacedDigit())
                        .foregroundStyle(.secondary)
                        .strikethrough(rep.bytesSaved > 0, color: .secondary.opacity(0.6))
                    Image(systemName: "arrow.right")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundStyle(.secondary)
                    Text(formatBytes(rep.compactedBytes))
                        .font(.system(size: 20, weight: .bold).monospacedDigit())
                        .foregroundStyle(.primary)
                        .contentTransition(.numericText())
                    Spacer()
                    Text(String(format: "-%.1f%%", rep.reductionPercent))
                        .font(.system(size: 12, weight: .bold).monospacedDigit())
                        .foregroundStyle(.green)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(Capsule().fill(Color.green.opacity(0.16)))
                }

                Text(
                    rep.dryRun
                        ? "Projected savings: \(formatBytes(rep.bytesSaved)) across \(rep.filesModified) sessions (Dry-Run)"
                        : "Freed \(formatBytes(rep.bytesSaved)) across \(rep.filesModified) sessions — 100% text verified"
                )
                .font(.system(size: 10.5))
                .foregroundStyle(rep.dryRun ? Color.secondary : Color.green)

                HStack(spacing: 6) {
                    pillTag("User Kept: \(rep.userImagesPreserved)", color: .blue)
                    pillTag("Dupes 1×1: \(rep.compactedImagesStripped)", color: .purple)
                    pillTag("Agent: \(rep.agentImagesCompacted)", color: .orange)
                }
            } else {
                Text("Click Preview (Dry-Run) to calculate exact lossless savings without touching disk.")
                    .font(.system(size: 11))
                    .foregroundStyle(.secondary)
            }
        }
        .padding(11)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(Color.primary.opacity(0.045))
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .stroke(Color.green.opacity(state.compactReport?.bytesSaved ?? 0 > 0 ? 0.35 : 0.0), lineWidth: 1)
                )
        )
    }

    private func pillTag(_ text: String, color: Color) -> some View {
        Text(text)
            .font(.system(size: 9.5, weight: .semibold).monospacedDigit())
            .foregroundStyle(color)
            .padding(.horizontal, 6)
            .padding(.vertical, 2.5)
            .background(Capsule().fill(color.opacity(0.12)))
    }

    private var actionButtons: some View {
        HStack(spacing: 8) {
            Button {
                Task { await state.runCompact(apply: false) }
            } label: {
                Label("Preview (Dry-Run)", systemImage: "magnifyingglass")
                    .font(.system(size: 11.5, weight: .semibold))
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 4)
            }
            .buttonStyle(.bordered)
            .disabled(state.isCompacting)

            Button {
                if state.isDemoMode {
                    Task { await state.runCompact(apply: true) }
                } else {
                    showApplyConfirm = true
                }
            } label: {
                Label("Run Diet (Apply)", systemImage: "sparkles")
                    .font(.system(size: 11.5, weight: .semibold))
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 4)
            }
            .buttonStyle(.borderedProminent)
            .tint(.blue)
            .disabled(state.isCompacting)
        }
    }
}
