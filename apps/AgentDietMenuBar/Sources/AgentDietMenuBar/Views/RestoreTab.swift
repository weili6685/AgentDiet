import AppKit
import SwiftUI

struct RestoreTab: View {
    @Bindable var state: AppState

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("SHA-256 Time Machine")
                            .font(.system(size: 13, weight: .semibold))
                        Text("Restore byte-exact backups or re-hydrate 100% original pixels from cold archives.")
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
                        Text("No backups or archives yet")
                            .font(.system(size: 12, weight: .medium))
                        Text("Every `Apply` run automatically writes a SHA-256 verified manifest here.")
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
                                    Text(m.kind.rawValue)
                                        .font(.system(size: 9.5, weight: .semibold))
                                        .padding(.horizontal, 5)
                                        .padding(.vertical, 1)
                                        .background(Capsule().fill(Color.accentColor.opacity(0.14)))
                                        .foregroundStyle(Color.accentColor)
                                }
                                Text("\(m.createdAt) · \(m.fileCount) files\(m.savedBytes > 0 ? " · saved \(formatBytes(m.savedBytes))" : "")")
                                    .font(.system(size: 10))
                                    .foregroundStyle(.secondary)
                            }
                            Spacer()
                            Button("Restore") {
                                Task { await state.restore(manifest: m) }
                            }
                            .buttonStyle(.borderedProminent)
                            .controlSize(.small)
                            .disabled(state.isRestoring)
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
                            isDemo: false
                        )
                        Task { await state.restore(manifest: rec) }
                    }
                } label: {
                    Label("Restore from External Manifest JSON...", systemImage: "folder")
                        .font(.system(size: 11.5, weight: .medium))
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 4)
                }
                .buttonStyle(.bordered)
                .disabled(state.isRestoring)
            }
            .padding(14)
        }
    }
}
