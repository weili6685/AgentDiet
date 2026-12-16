import Foundation
import Observation
import SwiftUI

enum MainTab: String, CaseIterable, Identifiable {
    case overview = "Overview"
    case diet = "Diet"
    case restore = "Time Machine"

    var id: String { rawValue }
    var icon: String {
        switch self {
        case .overview: return "gauge.with.dots.needle.33percent"
        case .diet: return "sparkles"
        case .restore: return "clock.arrow.circlepath"
        }
    }
}

@MainActor
@Observable
final class AppState {
    var selectedTab: MainTab = .overview
    var language: AppLanguage = .systemDefault
    var isDemoMode: Bool = ProcessInfo.processInfo.environment["AGENTDIET_DEMO"] == "1"

    var l10n: L10n { L10n(lang: language) }

    func toggleLanguage() {
        language = (language == .zh) ? .en : .zh
    }

    // Audit state
    var auditReport: AuditReport?
    var isAuditing: Bool = false

    // Diet (compact) options & state
    var provider: CompactProvider = .codex
    var mode: CompactTierMode = .smart
    var preserveUserImages: Bool = true
    var skipRecent14Days: Bool = false
    var includeSqlite: Bool = true
    var customArchiveDir: String = ""
    var compactReport: CompactReport?
    var isCompacting: Bool = false
    var demoProgress: Double = 0
    var demoApplied: Bool = false

    // Restore manifests
    var manifests: [ManifestRecord] = []
    var isRestoring: Bool = false

    // Status feedback
    var statusBanner: String?
    var errorMessage: String?

    init() {
        if isDemoMode {
            loadDemoState()
        } else {
            manifests = CLIRunner.discoverLocalManifests()
        }
    }

    var menuBarLabel: String {
        if isDemoMode {
            return demoApplied ? "6.0 GB" : "31 GB+"
        }
        if let report = compactReport, report.bytesSaved > 0 {
            return formatBytes(report.bytesSaved)
        }
        if let audit = auditReport, audit.totalProtectedBytes > 0 {
            return formatBytes(audit.totalProtectedBytes)
        }
        return ""
    }

    func toggleDemoMode() {
        isDemoMode.toggle()
        errorMessage = nil
        statusBanner = nil
        if isDemoMode {
            demoApplied = false
            loadDemoState()
        } else {
            auditReport = nil
            compactReport = nil
            manifests = CLIRunner.discoverLocalManifests()
            Task { await refreshAudit() }
        }
    }

    func loadDemoState() {
        auditReport = DemoFixtures.auditReport(afterDiet: demoApplied)
        compactReport = DemoFixtures.compactReport(
            provider: provider,
            mode: mode,
            olderThan14d: skipRecent14Days,
            dryRun: !demoApplied
        )
        manifests = DemoFixtures.manifests
    }

    func refreshDemoProjection() {
        guard isDemoMode else { return }
        compactReport = DemoFixtures.compactReport(
            provider: provider,
            mode: mode,
            olderThan14d: skipRecent14Days,
            dryRun: !demoApplied
        )
    }

    func refreshAudit() async {
        errorMessage = nil
        if isDemoMode {
            loadDemoState()
            return
        }
        isAuditing = true
        defer { isAuditing = false }
        do {
            auditReport = try await CLIRunner.runAudit()
            manifests = CLIRunner.discoverLocalManifests()
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    func runCompact(apply: Bool) async {
        errorMessage = nil
        statusBanner = nil
        if isDemoMode {
            isCompacting = true
            demoProgress = 0.05
            for step in 1...12 {
                try? await Task.sleep(nanoseconds: apply ? 90_000_000 : 35_000_000)
                withAnimation(.easeOut(duration: 0.12)) {
                    demoProgress = Double(step) / 12.0
                }
            }
            if apply {
                demoApplied = true
                auditReport = DemoFixtures.auditReport(afterDiet: true)
                statusBanner = language == .zh
                    ? "演示瘦身完成 — 100% 对话文本与 2,287 张用户原图零损伤！"
                    : "Demo Diet complete — 100% text & 2,287 user originals intact!"
            } else {
                statusBanner = language == .zh
                    ? "只读预览已生成 — 未修改任何磁盘文件。"
                    : "Dry-run projection ready — zero files modified."
            }
            compactReport = DemoFixtures.compactReport(
                provider: provider,
                mode: mode,
                olderThan14d: skipRecent14Days,
                dryRun: !apply
            )
            isCompacting = false
            return
        }

        isCompacting = true
        defer { isCompacting = false }
        do {
            let report = try await CLIRunner.runCompact(
                provider: provider,
                mode: mode,
                preserveUserImages: preserveUserImages,
                olderThanDays: skipRecent14Days ? 14 : nil,
                includeSqlite: includeSqlite,
                archiveDir: customArchiveDir.isEmpty ? nil : customArchiveDir,
                apply: apply
            )
            compactReport = report
            if apply {
                statusBanner = language == .zh
                    ? "已释放 \(formatBytes(report.bytesSaved))（\(report.filesModified) 个文件）— SHA-256 校验通过"
                    : "Freed \(formatBytes(report.bytesSaved)) across \(report.filesModified) file(s) — SHA-256 verified."
                manifests = CLIRunner.discoverLocalManifests()
                await refreshAudit()
            } else {
                statusBanner = language == .zh
                    ? "只读预览完成：预计释放 \(formatBytes(report.bytesSaved))，对话零丢失"
                    : "Dry-run complete: can free \(formatBytes(report.bytesSaved)) with 0 text loss."
            }
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    func trashSafeCaches() async {
        errorMessage = nil
        statusBanner = nil
        if isDemoMode {
            statusBanner = "Demo: Moved 2.24 GB of Safe Electron/HTTP caches to Trash (Sessions untouched)."
            return
        }
        isAuditing = true
        defer { isAuditing = false }
        do {
            _ = try await CLIRunner.cleanSafe(apply: true)
            statusBanner = "Moved Safe caches to macOS Trash (Session-Sacred paths locked)."
            await refreshAudit()
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    func copyShareCard() {
        guard let report = compactReport else { return }
        if ShareCardExporter.copyToPasteboard(report: report, lang: language) {
            statusBanner = language == .zh
                ? "2× Retina 减重战报图已复制到剪贴板，可直接粘贴到小红书 / X / 微信！"
                : "2× Retina Share Card copied to clipboard — ready to paste!"
        }
    }

    func saveShareCard() {
        guard let report = compactReport else { return }
        if let url = ShareCardExporter.saveToDisk(report: report, lang: language) {
            statusBanner = language == .zh
                ? "战报图已保存：\(url.lastPathComponent)"
                : "Saved Share Card: \(url.lastPathComponent)"
        }
    }

    func restore(manifest: ManifestRecord) async {
        errorMessage = nil
        statusBanner = nil
        if manifest.isDemo || isDemoMode {
            isRestoring = true
            try? await Task.sleep(nanoseconds: 500_000_000)
            demoApplied = false
            loadDemoState()
            isRestoring = false
            statusBanner = "Demo: Restored \(manifest.fileCount) files with 100% SHA-256 pixel match."
            return
        }
        isRestoring = true
        defer { isRestoring = false }
        do {
            let msg = try await CLIRunner.restore(manifestPath: manifest.path)
            statusBanner = msg
            await refreshAudit()
        } catch {
            errorMessage = error.localizedDescription
        }
    }
}
