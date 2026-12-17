import AppKit
import SwiftUI

struct RestoreTab: View {
    @Bindable var state: AppState
    @State private var pendingPurge: ManifestRecord?
    private var l: L10n { state.l10n }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(l.tmTitle)
                            .font(.system(size: 13, weight: .semibold))
                        Text(l.tmSubtitle)
                            .font(.system(size: 10.5))
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                }

                if state.manifests.isEmpty {
                    VStack(spacing: 8) {
                        Image(systemName: "clock.badge.checkmark")
                            .font(.system(size: 28))
                            .foregroundStyle(.secondary)
                        Text(l.tmEmptyTitle)
                            .font(.system(size: 12, weight: .medium))
                        Text(l.tmEmptyBody)
                            .font(.system(size: 10.5))
                            .foregroundStyle(.secondary)
                            .multilineTextAlignment(.center)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 40)
                } else {
                    ForEach(state.manifests) { m in
                        HStack(spacing: 10) {
                            Image(systemName: m.kind == .pixelArchive ? "externaldrive.badge.checkmark" : "arrow.uturn.backward.circle.fill")
                                .font(.system(size: 18))
                                .foregroundStyle(m.kind == .pixelArchive ? .indigo : .blue)
                            VStack(alignment: .leading, spacing: 2) {
                                HStack(spacing: 6) {
                                    Text(m.provider.capitalized)
                                        .font(.system(size: 12, weight: .semibold))
                                    Text(l.kindLabel(m.kind))
                                        .font(.system(size: 9.5, weight: .semibold))
                                        .padding(.horizontal, 5)
                                        .padding(.vertical, 1)
                                        .background(Capsule().fill(Color.accentColor.opacity(0.14)))
                                        .foregroundStyle(Color.accentColor)
                                }
                                Text("\(m.createdAt) · \(m.fileCount) files\(m.backupDiskBytes > 0 ? " · \(l.backupFootprintLabel(formatBytes(m.backupDiskBytes)))" : "")")
                                    .font(.system(size: 10))
                                    .foregroundStyle(.secondary)
                            }
                            Spacer()
                            HStack(spacing: 5) {
                                Button(l.restoreBtn) {
                                    Task { await state.restore(manifest: m) }
                                }
                                .buttonStyle(.borderedProminent)
                                .controlSize(.small)
                                .disabled(state.isRestoring)

                                Button {
                                    pendingPurge = m
                                } label: {
                                    Image(systemName: "trash")
                                        .font(.system(size: 11))
                                }
                                .buttonStyle(.bordered)
                                .tint(.red)
                                .controlSize(.small)
                                .help(l.purgeBtn)
                                .disabled(state.isRestoring)
                            }
                        }
                        .padding(10)
                        .background(
                            RoundedRectangle(cornerRadius: 9, style: .continuous)
                                .fill(Color.primary.opacity(0.04))
                        )
                    }
                }

                Divider()

                Button {
                    let panel = NSOpenPanel()
                    panel.canChooseFiles = true
                    panel.canChooseDirectories = false
                    panel.allowedContentTypes = [.json]
                    if panel.runModal() == .OK, let url = panel.url {
                        let rec = ManifestRecord(
                            id: url.path,
                            path: url.path,
                            provider: "external",
                            createdAt: "Selected file",
                            kind: url.lastPathComponent.contains("archive") ? .pixelArchive : .backup,
                            fileCount: 0,
                            savedBytes: 0,
                            backupDiskBytes: 0,
                            isDemo: false
                        )
                        Task { await state.restore(manifest: rec) }
                    }
                } label: {
                    Label(l.restoreExternalBtn, systemImage: "folder")
                        .font(.system(size: 11.5, weight: .medium))
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 4)
                }
                .buttonStyle(.bordered)
                .disabled(state.isRestoring)
            }
            .padding(14)
        }
        .alert(
            l.purgeAlertTitle,
            isPresented: Binding(
                get: { pendingPurge != nil },
                set: { if !$0 { pendingPurge = nil } }
            ),
            presenting: pendingPurge
        ) { target in
            Button(l.cancelBtn, role: .cancel) { pendingPurge = nil }
            Button(l.confirmPurgeBtn, role: .destructive) {
                pendingPurge = nil
                Task { await state.purgeBackup(manifest: target) }
            }
        } message: { target in
            Text(l.purgeAlertBody(
                provider: target.provider.capitalized,
                size: formatBytes(target.backupDiskBytes > 0 ? target.backupDiskBytes : target.savedBytes)
            ))
        }
    }
}
