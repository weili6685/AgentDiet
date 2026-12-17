import AppKit
import Foundation
import Observation
import ServiceManagement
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
    var allowWhileRunning: Bool = false
    var customArchiveDir: String = ""
    var compactReport: CompactReport?
    var isCompacting: Bool = false
    var demoProgress: Double = 0
    var liveProgress: Double = 0
    var liveProgressLabel: String = ""
    var demoApplied: Bool = false
    var hasAutoPickedProvider: Bool = false
    var launchAtLogin: Bool = (SMAppService.mainApp.status == .enabled)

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

    func toggleLaunchAtLogin() {
        do {
            if SMAppService.mainApp.status == .enabled {
                try SMAppService.mainApp.unregister()
                launchAtLogin = false
            } else {
                try SMAppService.mainApp.register()
                launchAtLogin = true
            }
        } catch {
            errorMessage = language == .zh
                ? "设置开机自启失败（请先将 AgentDiet.app 放入「应用程序」文件夹）：\(error.localizedDescription)"
                : "Could not update Launch at Login (move AgentDiet.app into /Applications first): \(error.localizedDescription)"
            launchAtLogin = (SMAppService.mainApp.status == .enabled)
        }
    }

    func revealInFinder(_ path: String) {
        let expanded = (path as NSString).expandingTildeInPath
        let url = URL(fileURLWithPath: expanded)
        if FileManager.default.fileExists(atPath: expanded) {
            NSWorkspace.shared.activateFileViewerSelecting([url])
        } else {
            NSWorkspace.shared.open(url.deletingLastPathComponent())
        }
    }

    func copyText(_ text: String, label: String) {
        let pb = NSPasteboard.general
        pb.clearContents()
        pb.setString(text, forType: .string)
        statusBanner = language == .zh ? "已复制：\(label)" : "Copied: \(label)"
    }

    func openCustomProvidersConfig() async {
        errorMessage = nil
        do {
            let url = try await CLIRunner.initCustomConfig()
            NSWorkspace.shared.open(url)
            statusBanner = language == .zh
                ? "已打开自定义配置：~/.config/agentdiet/providers.json"
                : "Opened ~/.config/agentdiet/providers.json"
        } catch {
            errorMessage = error.localizedDescription
        }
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
            let report = try await CLIRunner.runAudit()
            auditReport = report
            manifests = CLIRunner.discoverLocalManifests()
            // Auto-select the largest installed compactable provider once so non-Codex users don't land on 0 B!
            if !hasAutoPickedProvider {
                hasAutoPickedProvider = true
                var bytesByProvider: [CompactProvider: UInt64] = [:]
                for f in report.findings where f.tier == .protected {
                    if let cp = CompactProvider(rawValue: f.provider) {
                        bytesByProvider[cp, default: 0] += f.physicalBytes
                    }
                }
                if let top = bytesByProvider.max(by: { $0.value < $1.value }), top.value > 0 {
                    provider = top.key
                }
            }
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
        liveProgress = 0.02
        liveProgressLabel = ""
        defer {
            isCompacting = false
            liveProgress = 0
            liveProgressLabel = ""
        }
        do {
            let report = try await CLIRunner.runCompact(
                provider: provider,
                mode: mode,
                preserveUserImages: preserveUserImages,
                olderThanDays: skipRecent14Days ? 14 : nil,
                includeSqlite: includeSqlite,
                archiveDir: customArchiveDir.isEmpty ? nil : customArchiveDir,
                allowWhileRunning: allowWhileRunning,
                apply: apply,
                onProgress: { [weak self] prog in
                    Task { @MainActor in
                        self?.liveProgress = max(0.02, prog.fraction)
                        self?.liveProgressLabel = "\(prog.current)/\(prog.total) · \(prog.fileName)"
                    }
                }
            )
            compactReport = report
            if apply {
                if report.backupManifest != nil {
                    statusBanner = language == .zh
                        ? "瘦身完成（-\(formatBytes(report.bytesSaved))，对话 0 丢失）！原文件备份已存入「时光机」，核对正常后删除备份即可彻底腾出空间。"
                        : "Diet complete (-\(formatBytes(report.bytesSaved)), 0 words lost)! Verify chats, then purge the backup in Time Machine to reclaim disk space."
                } else {
                    statusBanner = language == .zh
                        ? "已释放 \(formatBytes(report.bytesSaved))（\(report.filesModified) 个文件）— SHA-256 校验通过"
                        : "Freed \(formatBytes(report.bytesSaved)) across \(report.filesModified) file(s) — SHA-256 verified."
                }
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
            statusBanner = language == .zh
                ? "演示：已将 5.62 GB 安全缓存移至废纸篓（聊天记录零改动）。"
                : "Demo: Moved 5.62 GB of Safe caches to Trash (Sessions untouched)."
            return
        }
        isAuditing = true
        defer { isAuditing = false }
        do {
            let result = try await CLIRunner.cleanSafe(apply: true)
            statusBanner = language == .zh
                ? "已将 \(result.movedCount) 项安全缓存（\(formatBytes(result.reclaimedBytes))）移至废纸篓，受保护会话零改动。"
                : "Moved \(result.movedCount) safe cache(s) (\(formatBytes(result.reclaimedBytes))) to Trash — Session-Sacred locked."
            await refreshAudit()
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    func purgeBackup(manifest: ManifestRecord) async {
        errorMessage = nil
        statusBanner = nil
        if manifest.isDemo || isDemoMode {
            manifests.removeAll { $0.id == manifest.id }
            statusBanner = language == .zh
                ? "演示：已将备份移入废纸篓，彻底腾出 \(formatBytes(manifest.backupDiskBytes))！"
                : "Demo: Moved backup to Trash, reclaiming \(formatBytes(manifest.backupDiskBytes))!"
            return
        }
        isRestoring = true
        defer { isRestoring = false }
        do {
            let freed = try await CLIRunner.purgeBackup(manifestPath: manifest.path)
            statusBanner = language == .zh
                ? "已将备份移入废纸篓，彻底腾出 \(formatBytes(freed)) 空间！"
                : "Moved backup to Trash — reclaimed \(formatBytes(freed))!"
            manifests = CLIRunner.discoverLocalManifests()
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
