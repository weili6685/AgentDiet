import Foundation

enum SafetyTier: String, Codable, Sendable {
    case protected
    case safe
    case review
}

enum ActionKind: String, Codable, Sendable {
    case neverDelete = "never_delete"
    case trashPath = "trash_path"
    case compactSessionMedia = "compact_session_media"
    case vacuumSqlite = "vacuum_sqlite"
    case gitWorktreePrune = "git_worktree_prune"
    case officialCommand = "official_command"
}

struct Finding: Codable, Identifiable, Sendable {
    let id: String
    let provider: String
    let label: String
    let path: String
    let physicalBytes: UInt64
    let tier: SafetyTier
    let action: ActionKind
    let reason: String
    let evidence: [String]

    enum CodingKeys: String, CodingKey {
        case id, provider, label, path, tier, action, reason, evidence
        case physicalBytes = "physical_bytes"
    }
}

struct WorktreeFinding: Codable, Identifiable, Sendable {
    var id: String { worktreePath }
    let repoPath: String
    let worktreePath: String
    let branch: String
    let prunable: Bool
    let dirtyFiles: Int
    let aheadCommits: Int?
    let physicalBytes: UInt64
    let tier: SafetyTier
    let reason: String

    enum CodingKeys: String, CodingKey {
        case branch, prunable, tier, reason
        case repoPath = "repo_path"
        case worktreePath = "worktree_path"
        case dirtyFiles = "dirty_files"
        case aheadCommits = "ahead_commits"
        case physicalBytes = "physical_bytes"
    }
}

struct AuditReport: Codable, Sendable {
    let schemaVersion: Int
    let generatedAt: String
    let homeDir: String
    let totalProtectedBytes: UInt64
    let totalSafeBytes: UInt64
    let totalReviewBytes: UInt64
    let findings: [Finding]
    let worktrees: [WorktreeFinding]

    enum CodingKeys: String, CodingKey {
        case findings, worktrees
        case schemaVersion = "schema_version"
        case generatedAt = "generated_at"
        case homeDir = "home_dir"
        case totalProtectedBytes = "total_protected_bytes"
        case totalSafeBytes = "total_safe_bytes"
        case totalReviewBytes = "total_review_bytes"
    }
}

enum CompactProvider: String, CaseIterable, Identifiable, Sendable {
    case codex
    case claude
    case antigravity
    case cursor
    case windsurf
    case trae
    case kiro

    static let primaryCases: [CompactProvider] = [.codex, .claude, .antigravity, .cursor]
    static let extraIdeCases: [CompactProvider] = [.windsurf, .trae, .kiro]

    var id: String { rawValue }
    var displayName: String {
        switch self {
        case .codex: return "Codex"
        case .claude: return "Claude Code"
        case .antigravity: return "Antigravity"
        case .cursor: return "Cursor"
        case .windsurf: return "Windsurf"
        case .trae: return "Trae"
        case .kiro: return "Kiro"
        }
    }

    var shortName: String {
        switch self {
        case .codex: return "Codex"
        case .claude: return "Claude"
        case .antigravity: return "Antigravity"
        case .cursor: return "Cursor"
        case .windsurf: return "Windsurf"
        case .trae: return "Trae"
        case .kiro: return "Kiro"
        }
    }

    var isVscodeVacuum: Bool {
        switch self {
        case .cursor, .windsurf, .trae, .kiro: return true
        default: return false
        }
    }
}

struct CompactStreamProgress: Sendable {
    let current: Int
    let total: Int
    let fileName: String
    let bytesSavedSoFar: UInt64

    var fraction: Double {
        guard total > 0 else { return 0 }
        return min(1.0, max(0.0, Double(current) / Double(total)))
    }
}

enum CompactTierMode: String, CaseIterable, Identifiable, Sendable {
    case smart = "smart"
    case stripAgent = "strip-agent"
    case archive = "archive"

    var id: String { rawValue }

    var title: String {
        switch self {
        case .smart: return "Smart"
        case .stripAgent: return "Strip Agent"
        case .archive: return "Archive"
        }
    }

    var badge: String {
        switch self {
        case .smart: return "Recommended"
        case .stripAgent: return "Max Savings"
        case .archive: return "100% Reversible"
        }
    }

    var subtitle: String {
        switch self {
        case .smart:
            return "User originals locked · compacted 1×1 · agent thumbnails"
        case .stripAgent:
            return "User originals locked · all machine screenshots 1×1"
        case .archive:
            return "Thumbnails in-place · deduped SHA-256 original pixel store"
        }
    }
}

struct FileCompactOutcome: Codable, Identifiable, Sendable {
    var id: String { path }
    let path: String
    let originalBytes: UInt64
    let compactedBytes: UInt64
    let imagesTotal: Int
    let imagesUnique: Int
    let rawB64Images: Int
    let userImagesPreserved: Int
    let compactedImagesStripped: Int
    let agentImagesCompacted: Int
    let lineageRemapped: String?
    let textHashVerified: Bool
    let modified: Bool

    enum CodingKeys: String, CodingKey {
        case path, modified
        case originalBytes = "original_bytes"
        case compactedBytes = "compacted_bytes"
        case imagesTotal = "images_total"
        case imagesUnique = "images_unique"
        case rawB64Images = "raw_b64_images"
        case userImagesPreserved = "user_images_preserved"
        case compactedImagesStripped = "compacted_images_stripped"
        case agentImagesCompacted = "agent_images_compacted"
        case lineageRemapped = "lineage_remapped"
        case textHashVerified = "text_hash_verified"
    }
}

struct CompactReport: Codable, Sendable {
    let provider: String
    let mode: String
    let dryRun: Bool
    let preserveUserImages: Bool
    let olderThanDays: UInt64?
    let filesScanned: Int
    let filesSkippedRecent: Int
    let filesModified: Int
    let originalBytes: UInt64
    let compactedBytes: UInt64
    let bytesSaved: UInt64
    let userImagesPreserved: Int
    let compactedImagesStripped: Int
    let agentImagesCompacted: Int
    let sqliteBeforeBytes: UInt64?
    let sqliteAfterBytes: UInt64?
    let sqliteRowsCompacted: Int
    let sqliteProjectionUpdated: Int
    let backupManifest: String?
    let archiveManifest: String?
    let archiveUniqueBlobs: Int
    let archiveBlobBytes: UInt64
    let outcomes: [FileCompactOutcome]

    enum CodingKeys: String, CodingKey {
        case provider, mode, outcomes
        case dryRun = "dry_run"
        case preserveUserImages = "preserve_user_images"
        case olderThanDays = "older_than_days"
        case filesScanned = "files_scanned"
        case filesSkippedRecent = "files_skipped_recent"
        case filesModified = "files_modified"
        case originalBytes = "original_bytes"
        case compactedBytes = "compacted_bytes"
        case bytesSaved = "bytes_saved"
        case userImagesPreserved = "user_images_preserved"
        case compactedImagesStripped = "compacted_images_stripped"
        case agentImagesCompacted = "agent_images_compacted"
        case sqliteBeforeBytes = "sqlite_before_bytes"
        case sqliteAfterBytes = "sqlite_after_bytes"
        case sqliteRowsCompacted = "sqlite_rows_compacted"
        case sqliteProjectionUpdated = "sqlite_projection_updated"
        case backupManifest = "backup_manifest"
        case archiveManifest = "archive_manifest"
        case archiveUniqueBlobs = "archive_unique_blobs"
        case archiveBlobBytes = "archive_blob_bytes"
    }

    var reductionPercent: Double {
        guard originalBytes > 0 else { return 0 }
        return (Double(bytesSaved) / Double(originalBytes)) * 100.0
    }
}

struct ManifestRecord: Identifiable, Sendable {
    let id: String
    let path: String
    let provider: String
    let createdAt: String
    let kind: ManifestKind
    let fileCount: Int
    let savedBytes: UInt64
    let backupDiskBytes: UInt64
    let isDemo: Bool

    enum ManifestKind: String, Sendable {
        case backup = "Backup"
        case pixelArchive = "Pixel Archive"
    }
}

func formatBytes(_ bytes: UInt64) -> String {
    let gb: Double = 1024 * 1024 * 1024
    let mb: Double = 1024 * 1024
    let kb: Double = 1024
    let b = Double(bytes)
    if b >= gb {
        return String(format: "%.2f GB", b / gb)
    } else if b >= mb {
        return String(format: "%.1f MB", b / mb)
    } else if b >= kb {
        return String(format: "%.1f KB", b / kb)
    } else {
        return "\(bytes) B"
    }
}

/// Clean, privacy-safe showcase fixtures for video recording & screenshots (`Demo Mode`).
enum DemoFixtures {
    static let gb: UInt64 = 1024 * 1024 * 1024
    static let mb: UInt64 = 1024 * 1024

    static func auditReport(afterDiet: Bool = false) -> AuditReport {
        let codexSessBytes: UInt64 = afterDiet ? UInt64(4.31 * Double(gb)) : UInt64(31.59 * Double(gb))
        let codexDbBytes: UInt64 = afterDiet ? UInt64(1.42 * Double(gb)) : UInt64(5.93 * Double(gb))
        let claudeBytes: UInt64 = afterDiet ? UInt64(0.38 * Double(gb)) : UInt64(4.85 * Double(gb))
        let agBrainBytes: UInt64 = afterDiet ? UInt64(0.28 * Double(gb)) : UInt64(3.48 * Double(gb))
        let cursorBytes: UInt64 = afterDiet ? UInt64(0.56 * Double(gb)) : UInt64(2.14 * Double(gb))

        let findings: [Finding] = [
            Finding(
                id: "codex:sessions",
                provider: "codex",
                label: "Codex Sessions (Session-Sacred)",
                path: "~/codex-demo/.codex/sessions",
                physicalBytes: codexSessBytes,
                tier: .protected,
                action: .compactSessionMedia,
                reason: "Local conversation history — NEVER deleted. 98.9% bloat is agent screenshots & compacted dupes.",
                evidence: ["1,283 sessions · 2,287 user originals locked"]
            ),
            Finding(
                id: "codex:thread_history_sqlite",
                provider: "codex",
                label: "Codex Thread History DB (Session-Sacred)",
                path: "~/codex-demo/.codex/thread_history_1.sqlite",
                physicalBytes: codexDbBytes,
                tier: .protected,
                action: .compactSessionMedia,
                reason: "SQLite history mirror — NEVER deleted; compactable in-place with VACUUM.",
                evidence: ["1,067 imageGeneration rows (57% of DB)"]
            ),
            Finding(
                id: "claude:projects",
                provider: "claude",
                label: "Claude Code Sessions (Session-Sacred)",
                path: "~/.claude/projects",
                physicalBytes: claudeBytes,
                tier: .protected,
                action: .compactSessionMedia,
                reason: "Playwright MCP screenshots & progress snapshots — user-pasted images locked untouched.",
                evidence: ["142 .jsonl sessions · Session-Sacred guard"]
            ),
            Finding(
                id: "antigravity:brain",
                provider: "antigravity",
                label: "Antigravity Brain & Artifacts (Session-Sacred)",
                path: "~/.gemini/antigravity/brain",
                physicalBytes: agBrainBytes,
                tier: .protected,
                action: .compactSessionMedia,
                reason: "Transcripts & artifacts NEVER deleted; auto browser screenshots losslessly compactable.",
                evidence: ["2,996 auto screenshots · 202 user artifacts locked"]
            ),
            Finding(
                id: "workbuddy:home",
                provider: "workbuddy",
                label: "WorkBuddy Sessions & Config (Session-Sacred)",
                path: "~/.workbuddy",
                physicalBytes: UInt64(480 * Double(mb)),
                tier: .protected,
                action: .neverDelete,
                reason: "WorkBuddy conversation state & skills — mechanically protected.",
                evidence: ["Session-Sacred guard"]
            ),
            Finding(
                id: "cursor:state_vscdb",
                provider: "cursor",
                label: "Cursor Global State DB (Session-Sacred)",
                path: "~/Library/Application Support/Cursor/.../state.vscdb",
                physicalBytes: cursorBytes,
                tier: .protected,
                action: .vacuumSqlite,
                reason: "Composer & Agent histories — NEVER deleted.",
                evidence: ["reclaimable freelist via VACUUM=410 MB"]
            ),
            Finding(
                id: "claude:desktop_Cache",
                provider: "claude",
                label: "Claude Desktop Cache",
                path: "~/Library/Application Support/Claude/Cache",
                physicalBytes: UInt64(1.18 * Double(gb)),
                tier: .safe,
                action: .trashPath,
                reason: "Rebuildable Electron cache.",
                evidence: ["Safe to move to Trash"]
            ),
            Finding(
                id: "cursor:CachedData",
                provider: "cursor",
                label: "Cursor Electron CachedData",
                path: "~/Library/Application Support/Cursor/CachedData",
                physicalBytes: UInt64(0.64 * Double(gb)),
                tier: .safe,
                action: .trashPath,
                reason: "Rebuildable Chromium/Electron cache.",
                evidence: ["Safe to move to Trash"]
            ),
            Finding(
                id: "codex:cache",
                provider: "codex",
                label: "Codex Temp & HTTP Cache",
                path: "~/.codex/cache",
                physicalBytes: UInt64(0.42 * Double(gb)),
                tier: .safe,
                action: .trashPath,
                reason: "Rebuildable temporary staging cache.",
                evidence: ["Safe to move to Trash"]
            ),
            Finding(
                id: "models:huggingface",
                provider: "ai-caches",
                label: "HuggingFace Local Weights",
                path: "~/.cache/huggingface",
                physicalBytes: UInt64(5.25 * Double(gb)),
                tier: .review,
                action: .trashPath,
                reason: "Re-downloadable local model cache.",
                evidence: ["Review before removing"]
            ),
        ]

        let worktrees: [WorktreeFinding] = [
            WorktreeFinding(
                repoPath: "~/code/swift-focus-timer",
                worktreePath: "~/code/swift-focus-timer-wt-redesign",
                branch: "feat/menubar-redesign",
                prunable: false,
                dirtyFiles: 14,
                aheadCommits: 2,
                physicalBytes: UInt64(1.82 * Double(gb)),
                tier: .review,
                reason: "DIRTY worktree (14 uncommitted files) — DO NOT auto-delete."
            ),
            WorktreeFinding(
                repoPath: "~/code/nextjs-saas-kit",
                worktreePath: "~/code/nextjs-saas-kit-wt-billing",
                branch: "fix/stripe-webhook",
                prunable: false,
                dirtyFiles: 0,
                aheadCommits: 0,
                physicalBytes: UInt64(0.74 * Double(gb)),
                tier: .safe,
                reason: "Clean worktree with 0 unpushed commits; safe to remove."
            ),
            WorktreeFinding(
                repoPath: "~/code/rust-mcp-starter",
                worktreePath: "/tmp/codex-wt-stale-991a",
                branch: "(detached)",
                prunable: true,
                dirtyFiles: 0,
                aheadCommits: nil,
                physicalBytes: 0,
                tier: .safe,
                reason: "Prunable stale worktree metadata; run `git worktree prune`."
            ),
        ]

        let protectedSum = findings.filter { $0.tier == .protected }.reduce(0) { $0 + $1.physicalBytes }
        let safeSum = findings.filter { $0.tier == .safe }.reduce(0) { $0 + $1.physicalBytes }
            + worktrees.filter { $0.tier == .safe }.reduce(0) { $0 + $1.physicalBytes }
        let reviewSum = findings.filter { $0.tier == .review }.reduce(0) { $0 + $1.physicalBytes }
            + worktrees.filter { $0.tier == .review }.reduce(0) { $0 + $1.physicalBytes }

        return AuditReport(
            schemaVersion: 1,
            generatedAt: "2026-12-16T16:30:00Z",
            homeDir: "/Users/demo",
            totalProtectedBytes: protectedSum,
            totalSafeBytes: safeSum,
            totalReviewBytes: reviewSum,
            findings: findings,
            worktrees: worktrees
        )
    }

    static func compactReport(
        provider: CompactProvider,
        mode: CompactTierMode,
        olderThan14d: Bool,
        dryRun: Bool
    ) -> CompactReport {
        switch provider {
        case .codex:
            let orig: UInt64 = olderThan14d ? UInt64(12.17 * Double(gb)) : UInt64(31.59 * Double(gb))
            let ratio: Double = switch mode {
            case .smart: 0.165
            case .stripAgent: olderThan14d ? 0.082 : 0.136
            case .archive: 0.165
            }
            let comp = UInt64(Double(orig) * ratio)
            let sqliteBefore = UInt64(5.93 * Double(gb))
            let sqliteAfter = UInt64(1.42 * Double(gb))
            let totalOrig = orig + sqliteBefore
            let totalComp = comp + sqliteAfter
            let saved = totalOrig - totalComp
            return CompactReport(
                provider: "codex",
                mode: mode.rawValue,
                dryRun: dryRun,
                preserveUserImages: true,
                olderThanDays: olderThan14d ? 14 : nil,
                filesScanned: olderThan14d ? 841 : 1669,
                filesSkippedRecent: olderThan14d ? 1701 : 0,
                filesModified: olderThan14d ? 832 : 1283,
                originalBytes: totalOrig,
                compactedBytes: totalComp,
                bytesSaved: saved,
                userImagesPreserved: olderThan14d ? 1272 : 2287,
                compactedImagesStripped: olderThan14d ? 32056 : 71983,
                agentImagesCompacted: olderThan14d ? 25194 : 53088,
                sqliteBeforeBytes: sqliteBefore,
                sqliteAfterBytes: sqliteAfter,
                sqliteRowsCompacted: 5642,
                sqliteProjectionUpdated: olderThan14d ? 832 : 1283,
                backupManifest: (!dryRun && mode != .archive) ? "~/.codex/.agentdiet-backups/demo/restore_manifest.json" : nil,
                archiveManifest: (!dryRun && mode == .archive) ? "/Volumes/SSD/agentdiet-archive/archive_manifest.json" : nil,
                archiveUniqueBlobs: mode == .archive ? 4820 : 0,
                archiveBlobBytes: mode == .archive ? UInt64(2.94 * Double(gb)) : 0,
                outcomes: [
                    FileCompactOutcome(
                        path: "rollout-ios-simulator-debug-01a1440c.jsonl.zst",
                        originalBytes: 931 * mb,
                        compactedBytes: 52 * mb,
                        imagesTotal: 2520,
                        imagesUnique: 94,
                        rawB64Images: 14,
                        userImagesPreserved: 13,
                        compactedImagesStripped: 1792,
                        agentImagesCompacted: 728,
                        lineageRemapped: "24045998->6376853",
                        textHashVerified: true,
                        modified: true
                    ),
                    FileCompactOutcome(
                        path: "rollout-playwright-e2e-01a03197.jsonl.zst",
                        originalBytes: 649 * mb,
                        compactedBytes: 10 * mb,
                        imagesTotal: 517,
                        imagesUnique: 41,
                        rawB64Images: 0,
                        userImagesPreserved: 4,
                        compactedImagesStripped: 27,
                        agentImagesCompacted: 490,
                        lineageRemapped: nil,
                        textHashVerified: true,
                        modified: true
                    ),
                    FileCompactOutcome(
                        path: "rollout-ui-audit-01a1a140.jsonl.zst",
                        originalBytes: 205 * mb,
                        compactedBytes: 742 * 1024,
                        imagesTotal: 204,
                        imagesUnique: 19,
                        rawB64Images: 0,
                        userImagesPreserved: 0,
                        compactedImagesStripped: 70,
                        agentImagesCompacted: 134,
                        lineageRemapped: nil,
                        textHashVerified: true,
                        modified: true
                    ),
                ]
            )
        case .claude:
            let orig: UInt64 = UInt64(4.85 * Double(gb))
            let comp: UInt64 = mode == .stripAgent ? UInt64(0.31 * Double(gb)) : UInt64(0.38 * Double(gb))
            return CompactReport(
                provider: "claude",
                mode: mode.rawValue,
                dryRun: dryRun,
                preserveUserImages: true,
                olderThanDays: olderThan14d ? 14 : nil,
                filesScanned: 142,
                filesSkippedRecent: olderThan14d ? 28 : 0,
                filesModified: olderThan14d ? 74 : 96,
                originalBytes: orig,
                compactedBytes: comp,
                bytesSaved: orig - comp,
                userImagesPreserved: 184,
                compactedImagesStripped: 6120,
                agentImagesCompacted: 1940,
                sqliteBeforeBytes: nil,
                sqliteAfterBytes: nil,
                sqliteRowsCompacted: 0,
                sqliteProjectionUpdated: 0,
                backupManifest: (!dryRun && mode != .archive) ? "~/.claude/.agentdiet-backups/demo/restore_manifest.json" : nil,
                archiveManifest: (!dryRun && mode == .archive) ? "/Volumes/SSD/claude-archive/archive_manifest.json" : nil,
                archiveUniqueBlobs: mode == .archive ? 412 : 0,
                archiveBlobBytes: mode == .archive ? UInt64(420 * Double(mb)) : 0,
                outcomes: [
                    FileCompactOutcome(
                        path: "nextjs-saas/8fe94266-playwright-loop.jsonl",
                        originalBytes: 412 * mb,
                        compactedBytes: 24 * mb,
                        imagesTotal: 318,
                        imagesUnique: 38,
                        rawB64Images: 318,
                        userImagesPreserved: 9,
                        compactedImagesStripped: 240,
                        agentImagesCompacted: 78,
                        lineageRemapped: nil,
                        textHashVerified: true,
                        modified: true
                    ),
                ]
            )
        case .antigravity:
            let orig: UInt64 = UInt64(1.24 * Double(gb))
            let comp: UInt64 = mode == .stripAgent ? UInt64(0.11 * Double(gb)) : UInt64(0.28 * Double(gb))
            return CompactReport(
                provider: "antigravity",
                mode: mode.rawValue,
                dryRun: dryRun,
                preserveUserImages: true,
                olderThanDays: olderThan14d ? 14 : nil,
                filesScanned: 2996,
                filesSkippedRecent: olderThan14d ? 412 : 0,
                filesModified: olderThan14d ? 2382 : 2794,
                originalBytes: orig,
                compactedBytes: comp,
                bytesSaved: orig - comp,
                userImagesPreserved: 202,
                compactedImagesStripped: mode == .stripAgent ? 1858 : 0,
                agentImagesCompacted: mode == .stripAgent ? 936 : 2794,
                sqliteBeforeBytes: UInt64(340 * Double(mb)),
                sqliteAfterBytes: UInt64(210 * Double(mb)),
                sqliteRowsCompacted: 31200,
                sqliteProjectionUpdated: 0,
                backupManifest: !dryRun ? "~/.gemini/antigravity/.agentdiet-backups/demo/restore_manifest.json" : nil,
                archiveManifest: nil,
                archiveUniqueBlobs: 0,
                archiveBlobBytes: 0,
                outcomes: [
                    FileCompactOutcome(
                        path: "brain/conv-e2e/browser_sandbox/click_feedback_042.png",
                        originalBytes: 1840 * 1024,
                        compactedBytes: 196 * 1024,
                        imagesTotal: 1,
                        imagesUnique: 1,
                        rawB64Images: 0,
                        userImagesPreserved: 0,
                        compactedImagesStripped: 0,
                        agentImagesCompacted: 1,
                        lineageRemapped: nil,
                        textHashVerified: true,
                        modified: true
                    ),
                ]
            )
        case .cursor, .windsurf, .trae, .kiro:
            let orig: UInt64 = UInt64(2.14 * Double(gb))
            let comp: UInt64 = UInt64(0.56 * Double(gb))
            return CompactReport(
                provider: provider.rawValue,
                mode: "vacuum",
                dryRun: dryRun,
                preserveUserImages: true,
                olderThanDays: nil,
                filesScanned: 2,
                filesSkippedRecent: 0,
                filesModified: 2,
                originalBytes: orig,
                compactedBytes: comp,
                bytesSaved: orig - comp,
                userImagesPreserved: 0,
                compactedImagesStripped: 0,
                agentImagesCompacted: 0,
                sqliteBeforeBytes: UInt64(1.28 * Double(gb)),
                sqliteAfterBytes: comp,
                sqliteRowsCompacted: 184320,
                sqliteProjectionUpdated: 0,
                backupManifest: !dryRun ? "~/Library/Application Support/\(provider.displayName)/.../restore_manifest.json" : nil,
                archiveManifest: nil,
                archiveUniqueBlobs: 0,
                archiveBlobBytes: 0,
                outcomes: [
                    FileCompactOutcome(
                        path: "state.vscdb.backup",
                        originalBytes: UInt64(0.86 * Double(gb)),
                        compactedBytes: 0,
                        imagesTotal: 0,
                        imagesUnique: 0,
                        rawB64Images: 0,
                        userImagesPreserved: 0,
                        compactedImagesStripped: 0,
                        agentImagesCompacted: 0,
                        lineageRemapped: "stale backup -> Trash",
                        textHashVerified: true,
                        modified: true
                    ),
                    FileCompactOutcome(
                        path: "state.vscdb",
                        originalBytes: UInt64(1.28 * Double(gb)),
                        compactedBytes: comp,
                        imagesTotal: 0,
                        imagesUnique: 0,
                        rawB64Images: 0,
                        userImagesPreserved: 0,
                        compactedImagesStripped: 0,
                        agentImagesCompacted: 0,
                        lineageRemapped: "VACUUM freelist=184320 pages",
                        textHashVerified: true,
                        modified: true
                    ),
                ]
            )
        }
    }

    static let manifests: [ManifestRecord] = [
        ManifestRecord(
            id: "demo-codex-1",
            path: "~/.codex/.agentdiet-backups/20261216T163000Z/restore_manifest.json",
            provider: "codex",
            createdAt: "Just now",
            kind: .backup,
            fileCount: 1283,
            savedBytes: UInt64(27.27 * Double(gb)),
            backupDiskBytes: UInt64(31.59 * Double(gb)),
            isDemo: true
        ),
        ManifestRecord(
            id: "demo-claude-1",
            path: "/Volumes/SSD/agentdiet-archive/archive_manifest.json",
            provider: "claude",
            createdAt: "Yesterday",
            kind: .pixelArchive,
            fileCount: 96,
            savedBytes: UInt64(4.47 * Double(gb)),
            backupDiskBytes: UInt64(0.42 * Double(gb)),
            isDemo: true
        ),
    ]
}
