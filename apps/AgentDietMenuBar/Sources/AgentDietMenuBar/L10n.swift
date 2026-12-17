import Foundation

enum AppLanguage: String, CaseIterable, Sendable {
    case zh
    case en

    static var systemDefault: AppLanguage {
        if let first = Locale.preferredLanguages.first, first.lowercased().hasPrefix("zh") {
            return .zh
        }
        return .en
    }

    var toggleLabel: String {
        switch self {
        case .zh: return "中"
        case .en: return "EN"
        }
    }
}

struct L10n {
    let lang: AppLanguage
    private var isZh: Bool { lang == .zh }

    // Header & tabs
    var tagline: String { isZh ? "会话无损 · AI 存储减重" : "Session-Sacred Storage Diet" }
    var tabOverview: String { isZh ? "体检总览" : "Overview" }
    var tabDiet: String { isZh ? "无损瘦身" : "Diet" }
    var tabRestore: String { isZh ? "时光机" : "Time Machine" }
    var demoLabel: String { isZh ? "演示" : "Demo" }
    var liveLabel: String { isZh ? "实机" : "Live" }
    var guardActive: String { isZh ? "Session-Sacred 防删硬锁已激活" : "Session-Sacred Guard Active" }
    var quit: String { isZh ? "退出" : "Quit" }

    // Overview
    var scanningText: String {
        isZh
            ? "正在只读体检 Codex、Claude、Antigravity、WorkBuddy 等 12+ AI 助手..."
            : "Scanning Codex, Claude, Antigravity, WorkBuddy & 12+ AI Agents..."
    }
    var noScanYet: String { isZh ? "暂无扫描数据" : "No scan data yet" }
    var runAuditBtn: String { isZh ? "开始只读体检" : "Run Session-Sacred Audit" }
    var tileProtected: String { isZh ? "受保护会话" : "Protected" }
    var tileProtectedSub: String { isZh ? "机械锁死绝不删" : "Never deleted" }
    var tileSafe: String { isZh ? "安全缓存" : "Safe Cache" }
    var tileSafeSub: String { isZh ? "可移废纸篓" : "Trashable" }
    var tileReview: String { isZh ? "待确认项" : "Review" }
    var tileReviewSub: String { isZh ? "需人工核对" : "Human check" }

    var bloatCardEyebrow: String { isZh ? "会话膨胀真相" : "WHERE BLOAT ACTUALLY COMES FROM" }
    var bloatCardHeadline: String { isZh ? "98.9% 都是 AI 自己截的图和重复副本" : "98.9% is machine screenshots & dupes" }
    var bloatCardCta: String { isZh ? "去瘦身 →" : "Start Diet →" }
    var legendUser: String { isZh ? "1.1% 你贴的原图（锁定不动）" : "1.1% Your Originals (Locked)" }
    var legendDupes: String { isZh ? "32.5% 重复副本" : "32.5% Dupes" }
    var legendAgent: String { isZh ? "66.4% 机器截图" : "66.4% Agent Shots" }

    var secProtected: String { isZh ? "受保护会话（可无损瘦身）" : "SESSION-SACRED PROTECTED" }
    var secSafe: String { isZh ? "安全缓存" : "SAFE CACHES" }
    var secReview: String { isZh ? "待确认项（需人工核对）" : "NEEDS REVIEW" }
    var trashSafeBtn: String { isZh ? "移至废纸篓" : "Trash Safe" }
    var trashSafeAlertTitle: String { isZh ? "确认将安全缓存移至废纸篓？" : "Move Safe Caches to Trash?" }
    func trashSafeAlertBody(count: Int, size: String) -> String {
        isZh
            ? "即将把 \(count) 项可重建缓存（共 \(size)）移入 macOS 废纸篓。\n\n所有 AI 聊天记录与数据库受 Session-Sacred 硬锁保护，绝不会被删除。"
            : "Move \(count) rebuildable cache item(s) (\(size)) to macOS Trash?\n\nAll AI chats & databases remain mechanically locked by Session-Sacred."
    }
    var revealFinderHelp: String { isZh ? "在访达中打开" : "Reveal in Finder" }
    var copyCmdHelp: String { isZh ? "复制清理命令" : "Copy git command" }
    var expandAll: String { isZh ? "展开全部" : "Show all" }
    var collapseList: String { isZh ? "收起" : "Collapse" }
    var secWorktrees: String { isZh ? "Git 工作树" : "GIT WORKTREES" }
    func dirtyProtectedBadge(_ n: Int) -> String {
        isZh ? "\(n) 个脏分支已保护" : "\(n) Dirty Protected"
    }
    func dirtyFilesText(_ n: Int, branch: String) -> String {
        isZh ? "有 \(n) 处未提交改动 · \(branch)" : "DIRTY (\(n) files) · \(branch)"
    }

    // Diet tab
    func tierTitle(_ mode: CompactTierMode) -> String {
        switch (mode, isZh) {
        case (.smart, true): return "Smart 智能分级"
        case (.smart, false): return "Smart"
        case (.stripAgent, true): return "Strip Agent 极限瘦身"
        case (.stripAgent, false): return "Strip Agent"
        case (.archive, true): return "Archive 原图冷归档"
        case (.archive, false): return "Archive"
        }
    }
    func tierBadge(_ mode: CompactTierMode) -> String {
        switch (mode, isZh) {
        case (.smart, true): return "推荐"
        case (.smart, false): return "Recommended"
        case (.stripAgent, true): return "最省空间"
        case (.stripAgent, false): return "Max Savings"
        case (.archive, true): return "100% 像素可逆"
        case (.archive, false): return "100% Reversible"
        }
    }
    func tierSubtitle(_ mode: CompactTierMode) -> String {
        switch (mode, isZh) {
        case (.smart, true): return "你贴的原图 1 像素不动 · 重复副本 1×1 · 机器截图留缩略图"
        case (.smart, false): return "User originals locked · dupes 1×1 · agent thumbnails"
        case (.stripAgent, true): return "你贴的原图 1 像素不动 · 其余 98.9% 机器图全换 1×1 合法占位"
        case (.stripAgent, false): return "User originals locked · all machine screenshots 1×1"
        case (.archive, true): return "会话内留缩略图 · 原图按 SHA-256 去重冷存，随时 100% 还原像素"
        case (.archive, false): return "Thumbnails in-place · deduped SHA-256 original pixel store"
        }
    }
    func vscodeExplainerTitle(_ name: String) -> String {
        isZh ? "\(name) 无损数据库瘦身（不动聊天记录）" : "\(name) Lossless DB Diet (Zero Chat Loss)"
    }
    var cursorExplainerBody: String {
        isZh
            ? "自动清理旧版遗留的 state.vscdb.backup，并对 state.vscdb 做 WAL 落盘、完整性校验、SHA-256 备份与 SQLite VACUUM 回收空洞页。"
            : "Trashes legacy state.vscdb.backup and runs WAL checkpoint, integrity check, SHA-256 backup, and SQLite VACUUM on state.vscdb."
    }
    var toggleAllowRunning: String {
        isZh ? "已确认无活跃写入（忽略进程占用检测）" : "Bypass running-app check (advanced)"
    }
    var moreIdesLabel: String { isZh ? "更多 IDE" : "More IDEs" }
    var togglePreserveUser: String {
        isZh ? "锁定我亲手贴的截图（100% 原像素不动）" : "Keep my pasted screenshots 100% original"
    }
    var toggleSkip14d: String {
        isZh ? "跳过近 14 天活跃会话（整条分页链不动）" : "Skip active threads from last 14 days"
    }
    func toggleSqlite(for provider: CompactProvider) -> String {
        switch provider {
        case .antigravity:
            return isZh
                ? "同步 VACUUM Antigravity state.vscdb"
                : "Also VACUUM Antigravity state.vscdb"
        default:
            return isZh
                ? "同步压缩 thread_history_1.sqlite + VACUUM"
                : "Compact thread_history_1.sqlite + VACUUM"
        }
    }
    var chooseFolder: String { isZh ? "选择目录..." : "Choose..." }
    var defaultArchiveHint: String {
        isZh ? "默认：~/.agentdiet-archive/（可选外置硬盘）" : "Default: ~/.agentdiet-archive/ (or external SSD)"
    }
    func runningDietText(_ modeTitle: String) -> String {
        isZh ? "正在执行 SHA-256 校验与 \(modeTitle)..." : "Running SHA-256 verified \(modeTitle)..."
    }
    func projectedLine(saved: String, files: Int, dryRun: Bool) -> String {
        if dryRun {
            return isZh
                ? "预计无损释放 \(saved)（涉及 \(files) 个文件 · 纯预览未动盘）"
                : "Projected savings: \(saved) across \(files) file(s) (Dry-Run)"
        } else {
            return isZh
                ? "已无损释放 \(saved)（\(files) 个文件 · 对话文本 SHA-256 100% 校验通过）"
                : "Freed \(saved) across \(files) file(s) — 100% text SHA-256 verified"
        }
    }
    var emptyProjectionHint: String {
        isZh
            ? "点击「只读预览」精确测算可省空间，不修改任何磁盘文件。"
            : "Click Preview (Dry-Run) to calculate exact lossless savings without touching disk."
    }
    func userKeptPill(_ n: Int) -> String { isZh ? "原图保留 \(n)" : "User Kept: \(n)" }
    func dupesStrippedPill(_ n: Int) -> String { isZh ? "重复剥离 \(n)" : "Dupes 1×1: \(n)" }
    func agentMediaPill(_ n: Int) -> String { isZh ? "机器图 \(n)" : "Agent: \(n)" }
    var previewBtn: String { isZh ? "只读预览" : "Preview (Dry-Run)" }
    var applyBtn: String { isZh ? "开始无损瘦身" : "Run Diet (Apply)" }
    var copyShareCardBtn: String { isZh ? "复制战报图" : "Copy Share Card" }
    var saveShareCardBtn: String { isZh ? "保存战报 PNG" : "Save PNG" }
    var applyAlertTitle: String { isZh ? "确认执行无损瘦身？" : "Apply Lossless Session Diet?" }
    func applyAlertMessage(_ appName: String) -> String {
        isZh
            ? "请确认已完全退出 \(appName)。\n\n所有对话文字会做逐行 SHA-256 校验，并自动写入可一键还原的备份清单。"
            : "Make sure \(appName) is closed first.\n\n100% of conversation text is SHA-256 verified, and restore manifests are saved automatically."
    }
    var cancelBtn: String { isZh ? "取消" : "Cancel" }
    var confirmApplyBtn: String { isZh ? "确认执行" : "Apply Now" }

    // Time Machine tab
    var tmTitle: String { isZh ? "SHA-256 时光机" : "SHA-256 Time Machine" }
    var tmSubtitle: String {
        isZh
            ? "随时字节级还原备份文件，或从外置冷归档 100% 复原原始像素。"
            : "Restore byte-exact backups or re-hydrate 100% original pixels from cold archives."
    }
    var tmEmptyTitle: String { isZh ? "还没有备份或冷归档记录" : "No backups or archives yet" }
    var tmEmptyBody: String {
        isZh
            ? "每次点击「开始无损瘦身」都会自动在这里生成带 SHA-256 校验的还原点。"
            : "Every Apply run automatically writes a SHA-256 verified manifest here."
    }
    var restoreBtn: String { isZh ? "一键还原" : "Restore" }
    var purgeBtn: String { isZh ? "删备份" : "Purge" }
    var purgeAlertTitle: String { isZh ? "确认删除备份以彻底腾出空间？" : "Move Backup to Trash to Reclaim Space?" }
    func purgeAlertBody(provider: String, size: String) -> String {
        isZh
            ? "请确认你已打开 \(provider) 并核对聊天记录显示正常。\n\n确认后将把该备份目录（占 \(size)）移入 macOS 废纸篓以真正释放硬盘空间。"
            : "Confirm you have opened \(provider) and verified your chats look intact.\n\nThis moves the backup folder (\(size)) to macOS Trash to reclaim disk space."
    }
    var confirmPurgeBtn: String { isZh ? "移入废纸篓" : "Move to Trash" }
    func backupFootprintLabel(_ size: String) -> String {
        isZh ? "备份占 \(size)" : "Backup: \(size)"
    }
    var launchAtLoginLabel: String { isZh ? "登录 Mac 时自动启动" : "Launch at Login" }
    var customConfigLabel: String { isZh ? "编辑自定义 AI 助手 (providers.json)" : "Custom AI Agents (providers.json)" }
    var restoreExternalBtn: String {
        isZh ? "从外部清单文件恢复 (JSON)..." : "Restore from External Manifest JSON..."
    }
    func kindLabel(_ kind: ManifestRecord.ManifestKind) -> String {
        switch (kind, isZh) {
        case (.backup, true): return "完整备份"
        case (.backup, false): return "Backup"
        case (.pixelArchive, true): return "原像素冷归档"
        case (.pixelArchive, false): return "Pixel Archive"
        }
    }

    // Share Card
    var shareHeaderSub: String { isZh ? "AI 编程助手无损减重战报" : "Session-Sacred AI Storage Diet Report" }
    var shareFreed: String { isZh ? "无损释放空间" : "LOSSLESSLY FREED" }
    var shareWordsDeleted: String { isZh ? "删除对话字数" : "Words Deleted" }
    var shareOriginalsKept: String { isZh ? "手贴原图保留" : "Originals Kept" }
    var shareMachineDieted: String { isZh ? "机器截图瘦身" : "Agent Media Dieted" }
    var shareCursorRows: String { isZh ? "聊天数据保留" : "Chats Preserved" }
    var shareCursorPages: String { isZh ? "回收空洞页" : "Freelist Reclaimed" }
    var shareFooterRight: String { isZh ? "原生 macOS · 100% 本地开源" : "Native macOS · 100% Local & Open Source" }
}
