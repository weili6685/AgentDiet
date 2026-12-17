import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// High-contrast 16:9 dark-glass Bento report card rendered at 2x Retina (1200x676)
/// for effortless sharing on X / Xiaohongshu / Bilibili / Jike / GitHub.
struct ShareCardView: View {
    let report: CompactReport
    let lang: AppLanguage

    private var l: L10n { L10n(lang: lang) }
    private var isCursor: Bool {
        ["cursor", "windsurf", "trae", "kiro"].contains(report.provider)
    }

    var body: some View {
        ZStack {
            // Deep midnight-indigo ambient gradient background
            LinearGradient(
                colors: [
                    Color(red: 0.05, green: 0.08, blue: 0.16),
                    Color(red: 0.08, green: 0.13, blue: 0.27),
                    Color(red: 0.04, green: 0.07, blue: 0.14),
                ],
                startPoint: .topLeading,
                endPoint: .bottomTrailing
            )

            // Ambient glowing orbs
            Circle()
                .fill(Color.cyan.opacity(0.18))
                .frame(width: 260, height: 260)
                .blur(radius: 65)
                .offset(x: 190, y: -110)

            Circle()
                .fill(Color.blue.opacity(0.22))
                .frame(width: 240, height: 240)
                .blur(radius: 70)
                .offset(x: -200, y: 120)

            VStack(alignment: .leading, spacing: 18) {
                // Top brand row
                HStack(spacing: 10) {
                    if let iconURL = Bundle.main.url(forResource: "AppIcon", withExtension: "icns"),
                       let nsImg = NSImage(contentsOf: iconURL) {
                        Image(nsImage: nsImg)
                            .resizable()
                            .interpolation(.high)
                            .frame(width: 36, height: 36)
                    } else {
                        ZStack {
                            RoundedRectangle(cornerRadius: 9, style: .continuous)
                                .fill(
                                    LinearGradient(
                                        colors: [Color.blue, Color.cyan],
                                        startPoint: .topLeading,
                                        endPoint: .bottomTrailing
                                    )
                                )
                                .frame(width: 34, height: 34)
                            Image(systemName: "scalemass.fill")
                                .font(.system(size: 16, weight: .bold))
                                .foregroundStyle(.white)
                        }
                    }
                    VStack(alignment: .leading, spacing: 1) {
                        Text("AgentDiet")
                            .font(.system(size: 17, weight: .bold))
                            .foregroundStyle(.white)
                        Text(l.shareHeaderSub)
                            .font(.system(size: 10.5, weight: .medium))
                            .foregroundStyle(.white.opacity(0.68))
                    }
                    Spacer()
                    Text(providerBadgeTitle)
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(.cyan)
                        .padding(.horizontal, 11)
                        .padding(.vertical, 5)
                        .background(
                            Capsule()
                                .fill(Color.cyan.opacity(0.14))
                                .overlay(Capsule().stroke(Color.cyan.opacity(0.38), lineWidth: 1))
                        )
                }

                // Hero freed metric
                HStack(alignment: .lastTextBaseline, spacing: 14) {
                    Text("-\(formatBytes(report.bytesSaved))")
                        .font(.system(size: 54, weight: .heavy, design: .rounded).monospacedDigit())
                        .foregroundStyle(
                            LinearGradient(
                                colors: [Color.white, Color(red: 0.42, green: 0.96, blue: 0.78)],
                                startPoint: .leading,
                                endPoint: .trailing
                            )
                        )
                    VStack(alignment: .leading, spacing: 4) {
                        Text(l.shareFreed)
                            .font(.system(size: 11, weight: .bold))
                            .tracking(0.8)
                            .foregroundStyle(Color(red: 0.42, green: 0.96, blue: 0.78))
                        HStack(spacing: 6) {
                            Text(formatBytes(report.originalBytes))
                                .strikethrough()
                                .foregroundStyle(.white.opacity(0.55))
                            Text("→")
                                .foregroundStyle(.white.opacity(0.55))
                            Text(formatBytes(report.compactedBytes))
                                .foregroundStyle(.white)
                                .fontWeight(.bold)
                            Text(String(format: "(-%.1f%%)", report.reductionPercent))
                                .foregroundStyle(Color(red: 0.42, green: 0.96, blue: 0.78))
                                .fontWeight(.bold)
                        }
                        .font(.system(size: 12.5).monospacedDigit())
                    }
                }

                // Bottom 3 proof pills
                HStack(spacing: 10) {
                    if isCursor {
                        statBox(value: "100%", label: l.shareCursorRows, accent: .blue)
                        statBox(value: "\(report.sqliteRowsCompacted)", label: l.shareCursorPages, accent: .cyan)
                        statBox(value: "SHA-256", label: "VACUUM + Backup", accent: .green)
                    } else {
                        statBox(value: "0", label: l.shareWordsDeleted, accent: .green)
                        statBox(
                            value: formattedCount(report.userImagesPreserved),
                            label: l.shareOriginalsKept,
                            accent: .blue
                        )
                        statBox(
                            value: formattedCount(report.compactedImagesStripped + report.agentImagesCompacted),
                            label: l.shareMachineDieted,
                            accent: .orange
                        )
                    }
                }

                Spacer(minLength: 0)

                // Footer watermark
                HStack {
                    HStack(spacing: 5) {
                        Image(systemName: "lock.shield.fill")
                            .font(.system(size: 10))
                            .foregroundStyle(.cyan)
                        Text("github.com/weili6685/AgentDiet")
                            .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                            .foregroundStyle(.white.opacity(0.82))
                    }
                    Spacer()
                    Text(l.shareFooterRight)
                        .font(.system(size: 10, weight: .medium))
                        .foregroundStyle(.white.opacity(0.55))
                }
            }
            .padding(26)
        }
        .frame(width: 600, height: 338)
        .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 20, style: .continuous)
                .stroke(Color.white.opacity(0.14), lineWidth: 1)
        )
    }

    private var providerBadgeTitle: String {
        switch report.provider {
        case "claude": return "Claude Code · \(report.mode)"
        case "antigravity": return "Antigravity · \(report.mode)"
        case "cursor": return "Cursor · VACUUM"
        case "windsurf": return "Windsurf · VACUUM"
        case "trae": return "Trae · VACUUM"
        case "kiro": return "Kiro · VACUUM"
        default: return "Codex · \(report.mode)"
        }
    }

    private func statBox(value: String, label: String, accent: Color) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(value)
                .font(.system(size: 20, weight: .bold, design: .rounded).monospacedDigit())
                .foregroundStyle(.white)
            Text(label)
                .font(.system(size: 10, weight: .medium))
                .foregroundStyle(accent.opacity(0.95))
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
        .background(
            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .fill(Color.white.opacity(0.06))
                .overlay(
                    RoundedRectangle(cornerRadius: 11, style: .continuous)
                        .stroke(accent.opacity(0.28), lineWidth: 1)
                )
        )
    }

    private func formattedCount(_ n: Int) -> String {
        let f = NumberFormatter()
        f.numberStyle = .decimal
        return f.string(from: NSNumber(value: n)) ?? "\(n)"
    }
}

@MainActor
enum ShareCardExporter {
    static func renderPNGData(report: CompactReport, lang: AppLanguage) -> Data? {
        let renderer = ImageRenderer(content: ShareCardView(report: report, lang: lang))
        renderer.scale = 2.0
        guard let nsImage = renderer.nsImage,
              let tiff = nsImage.tiffRepresentation,
              let rep = NSBitmapImageRep(data: tiff)
        else { return nil }
        return rep.representation(using: .png, properties: [:])
    }

    static func copyToPasteboard(report: CompactReport, lang: AppLanguage) -> Bool {
        guard let pngData = renderPNGData(report: report, lang: lang) else { return false }
        let pb = NSPasteboard.general
        pb.clearContents()
        return pb.setData(pngData, forType: .png)
    }

    static func saveToDisk(report: CompactReport, lang: AppLanguage) -> URL? {
        guard let pngData = renderPNGData(report: report, lang: lang) else { return nil }
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.png]
        panel.nameFieldStringValue = "agentdiet-\(report.provider)-report.png"
        panel.canCreateDirectories = true
        guard panel.runModal() == .OK, let url = panel.url else { return nil }
        do {
            try pngData.write(to: url)
            return url
        } catch {
            return nil
        }
    }
}
