import AppKit
import SwiftUI

struct DietTab: View {
    @Bindable var state: AppState
    @State private var showApplyConfirm = false
    private var l: L10n { state.l10n }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 11) {
                providerPicker
                if state.provider.isVscodeVacuum {
                    cursorInfoCard
                } else {
                    tierCards
                    guardToggles
                    if state.mode == .archive {
                        archiveDirRow
                    }
                }
                projectionCard
                actionButtons
                if let rep = state.compactReport, rep.bytesSaved > 0 {
                    shareCardBar
                }
            }
            .padding(14)
        }
        .onChange(of: state.provider) { _, _ in state.refreshDemoProjection() }
        .onChange(of: state.mode) { _, _ in state.refreshDemoProjection() }
        .onChange(of: state.skipRecent14Days) { _, _ in state.refreshDemoProjection() }
        .alert(l.applyAlertTitle, isPresented: $showApplyConfirm) {
            Button(l.cancelBtn, role: .cancel) {}
            Button(l.confirmApplyBtn, role: .destructive) {
                Task { await state.runCompact(apply: true) }
            }
        } message: {
            Text(l.applyAlertMessage(state.provider.displayName))
        }
    }

    private var providerPicker: some View {
        HStack(spacing: 6) {
            Picker("Target Agent", selection: Binding(
                get: { CompactProvider.primaryCases.contains(state.provider) ? state.provider : .cursor },
                set: { state.provider = $0 }
            )) {
                ForEach(CompactProvider.primaryCases) { p in
                    Text(p.shortName).tag(p)
                }
            }
            .pickerStyle(.segmented)
            .labelsHidden()

            Menu {
                ForEach(CompactProvider.extraIdeCases) { p in
                    Button {
                        state.provider = p
                    } label: {
                        HStack {
                            Text(p.displayName)
                            if state.provider == p {
                                Image(systemName: "checkmark")
                            }
                        }
                    }
                }
            } label: {
                HStack(spacing: 3) {
                    Text(CompactProvider.extraIdeCases.contains(state.provider) ? state.provider.shortName : "IDE")
                        .font(.system(size: 10.5, weight: .semibold))
                    Image(systemName: "chevron.down")
                        .font(.system(size: 8.5, weight: .bold))
                }
                .padding(.horizontal, 7)
                .padding(.vertical, 4.5)
                .background(
                    RoundedRectangle(cornerRadius: 6, style: .continuous)
                        .fill(CompactProvider.extraIdeCases.contains(state.provider) ? Color.accentColor.opacity(0.18) : Color.primary.opacity(0.06))
                )
            }
            .menuStyle(.borderlessButton)
            .fixedSize()
            .help(l.moreIdesLabel)
        }
    }

    private var cursorInfoCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .top, spacing: 10) {
                Image(systemName: "cylinder.split.1x2.fill")
                    .font(.system(size: 18))
                    .foregroundStyle(.blue)
                VStack(alignment: .leading, spacing: 4) {
                    Text(l.vscodeExplainerTitle(state.provider.displayName))
                        .font(.system(size: 12, weight: .semibold))
                    Text(l.cursorExplainerBody)
                        .font(.system(size: 10.5))
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            if state.allowWhileRunning || (state.errorMessage?.contains("PROCESS BLOCK") == true) {
                Toggle(isOn: $state.allowWhileRunning) {
                    Text(l.toggleAllowRunning)
                        .font(.system(size: 10.5))
                        .foregroundStyle(.secondary)
                }
                .toggleStyle(.switch)
                .controlSize(.mini)
            }
        }
        .padding(11)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(Color.blue.opacity(0.08))
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .stroke(Color.blue.opacity(0.24), lineWidth: 1)
                )
        )
    }

    private var tierCards: some View {
        VStack(spacing: 6) {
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
                                Text(l.tierTitle(tier))
                                    .font(.system(size: 12, weight: .semibold))
                                Text(l.tierBadge(tier))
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
                            Text(l.tierSubtitle(tier))
                                .font(.system(size: 10))
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                    }
                    .padding(8.5)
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
                    Text(l.togglePreserveUser)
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
                    Text(l.toggleSkip14d)
                        .font(.system(size: 11))
                }
            }
            .toggleStyle(.switch)
            .controlSize(.mini)

            if state.provider == .codex || state.provider == .antigravity {
                Toggle(isOn: $state.includeSqlite) {
                    HStack(spacing: 5) {
                        Image(systemName: "cylinder.split.1x2")
                            .foregroundStyle(.purple)
                            .font(.system(size: 11))
                        Text(l.toggleSqlite(for: state.provider))
                            .font(.system(size: 11))
                    }
                }
                .toggleStyle(.switch)
                .controlSize(.mini)
            }

            if state.allowWhileRunning || (state.errorMessage?.contains("PROCESS BLOCK") == true) {
                Toggle(isOn: $state.allowWhileRunning) {
                    HStack(spacing: 5) {
                        Image(systemName: "exclamationmark.shield")
                            .foregroundStyle(.red)
                            .font(.system(size: 11))
                        Text(l.toggleAllowRunning)
                            .font(.system(size: 10.5))
                    }
                }
                .toggleStyle(.switch)
                .controlSize(.mini)
            }
        }
        .padding(9.5)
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
            Text(state.customArchiveDir.isEmpty ? l.defaultArchiveHint : state.customArchiveDir)
                .font(.system(size: 10.5))
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer()
            Button(l.chooseFolder) {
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
                        Text(l.runningDietText(state.provider.isVscodeVacuum ? "VACUUM" : l.tierTitle(state.mode)))
                            .font(.system(size: 11.5, weight: .medium))
                    }
                    if state.isDemoMode {
                        ProgressView(value: state.demoProgress)
                            .tint(.green)
                    } else if state.liveProgress > 0 {
                        ProgressView(value: state.liveProgress)
                            .tint(.blue)
                        if !state.liveProgressLabel.isEmpty {
                            Text(state.liveProgressLabel)
                                .font(.system(size: 9.5, design: .monospaced))
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                                .truncationMode(.middle)
                        }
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

                Text(l.projectedLine(saved: formatBytes(rep.bytesSaved), files: rep.filesModified, dryRun: rep.dryRun))
                    .font(.system(size: 10.5))
                    .foregroundStyle(rep.dryRun ? Color.secondary : Color.green)

                if !["cursor", "windsurf", "trae", "kiro"].contains(rep.provider) {
                    HStack(spacing: 6) {
                        pillTag(l.userKeptPill(rep.userImagesPreserved), color: .blue)
                        pillTag(l.dupesStrippedPill(rep.compactedImagesStripped), color: .purple)
                        pillTag(l.agentMediaPill(rep.agentImagesCompacted), color: .orange)
                    }
                }
            } else {
                Text(l.emptyProjectionHint)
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
                Label(l.previewBtn, systemImage: "magnifyingglass")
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
                Label(l.applyBtn, systemImage: "sparkles")
                    .font(.system(size: 11.5, weight: .semibold))
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 4)
            }
            .buttonStyle(.borderedProminent)
            .tint(.blue)
            .disabled(state.isCompacting)
        }
    }

    private var shareCardBar: some View {
        HStack(spacing: 8) {
            Button {
                state.copyShareCard()
            } label: {
                Label(l.copyShareCardBtn, systemImage: "photo.on.rectangle.angled")
                    .font(.system(size: 11, weight: .semibold))
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 3)
            }
            .buttonStyle(.bordered)
            .tint(.cyan)

            Button {
                state.saveShareCard()
            } label: {
                Label(l.saveShareCardBtn, systemImage: "square.and.arrow.down")
                    .font(.system(size: 11, weight: .medium))
                    .padding(.horizontal, 10)
                    .padding(.vertical, 3)
            }
            .buttonStyle(.bordered)
        }
    }
}
