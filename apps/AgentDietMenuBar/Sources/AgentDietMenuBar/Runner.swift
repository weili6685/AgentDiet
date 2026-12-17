import Foundation

enum RunnerError: LocalizedError {
    case binaryNotFound
    case executionFailed(Int32, String)
    case invalidOutput(String)

    var errorDescription: String? {
        switch self {
        case .binaryNotFound:
            return "Could not find `agentdiet` CLI binary. Build with `cargo build --release` or install to ~/.local/bin/agentdiet."
        case .executionFailed(let code, let stderr):
            let msg = stderr.trimmingCharacters(in: .whitespacesAndNewlines)
            return msg.isEmpty ? "agentdiet exited with code \(code)." : msg
        case .invalidOutput(let detail):
            return "Failed to decode agentdiet JSON output: \(detail)"
        }
    }
}

struct CLIRunner: Sendable {
    /// Resolve `agentdiet` binary in priority order:
    /// 1. Inside `AgentDiet.app/Contents/Resources/agentdiet`
    /// 2. `AGENTDIET_BIN` env override
    /// 3. `~/.local/bin/agentdiet` or Homebrew `/opt/homebrew/bin/agentdiet` / `/usr/local/bin/agentdiet`
    /// 4. Sibling workspace `target/release/agentdiet` (dev mode)
    static func resolveBinaryURL() -> URL? {
        let fm = FileManager.default
        if let resURL = Bundle.main.resourceURL?.appendingPathComponent("agentdiet"),
           fm.isExecutableFile(atPath: resURL.path) {
            return resURL
        }
        if let envPath = ProcessInfo.processInfo.environment["AGENTDIET_BIN"],
           fm.isExecutableFile(atPath: envPath) {
            return URL(fileURLWithPath: envPath)
        }
        let home = fm.homeDirectoryForCurrentUser.path
        var candidates = [
            "\(home)/.local/bin/agentdiet",
            "/opt/homebrew/bin/agentdiet",
            "/usr/local/bin/agentdiet",
        ]
        // Dev fallback: walk up from executable location to find Cargo target/release/agentdiet
        var dir = URL(fileURLWithPath: Bundle.main.executablePath ?? fm.currentDirectoryPath)
            .deletingLastPathComponent()
        for _ in 0..<8 {
            candidates.append(dir.appendingPathComponent("target/release/agentdiet").path)
            dir = dir.deletingLastPathComponent()
        }
        for path in candidates where fm.isExecutableFile(atPath: path) {
            return URL(fileURLWithPath: path)
        }
        return nil
    }

    static func run(args: [String]) async throws -> Data {
        guard let bin = resolveBinaryURL() else {
            throw RunnerError.binaryNotFound
        }
        return try await Task.detached(priority: .userInitiated) {
            let process = Process()
            process.executableURL = bin
            process.arguments = args
            let outPipe = Pipe()
            let errPipe = Pipe()
            process.standardOutput = outPipe
            process.standardError = errPipe
            try process.run()
            let outData = outPipe.fileHandleForReading.readDataToEndOfFile()
            let errData = errPipe.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
            if process.terminationStatus != 0 {
                let errText = String(data: errData, encoding: .utf8) ?? ""
                throw RunnerError.executionFailed(process.terminationStatus, errText)
            }
            return outData
        }.value
    }

    static func runAudit() async throws -> AuditReport {
        let data = try await run(args: ["audit", "--format", "json"])
        do {
            return try JSONDecoder().decode(AuditReport.self, from: data)
        } catch {
            throw RunnerError.invalidOutput(error.localizedDescription)
        }
    }

    static func runCompact(
        provider: CompactProvider,
        mode: CompactTierMode,
        preserveUserImages: Bool,
        olderThanDays: Int?,
        includeSqlite: Bool,
        archiveDir: String?,
        apply: Bool
    ) async throws -> CompactReport {
        var args = ["compact", provider.rawValue, "--format", "json"]
        if provider != .cursor {
            args += ["--mode", mode.rawValue]
            if !preserveUserImages {
                args.append("--no-preserve-user-images")
            }
            if let days = olderThanDays, days > 0 {
                args += ["--older-than-days", "\(days)"]
            }
            if (provider == .codex || provider == .antigravity) && includeSqlite {
                args.append("--include-sqlite")
            }
            if mode == .archive, let ad = archiveDir, !ad.isEmpty {
                args += ["--archive-dir", ad]
            }
        }
        if apply {
            args.append("--apply")
        }
        let data = try await run(args: args)
        do {
            return try JSONDecoder().decode(CompactReport.self, from: data)
        } catch {
            throw RunnerError.invalidOutput(error.localizedDescription)
        }
    }

    static func cleanSafe(apply: Bool) async throws -> String {
        var args = ["clean-safe", "--format", "json"]
        if apply {
            args.append("--apply")
        }
        let data = try await run(args: args)
        return String(data: data, encoding: .utf8) ?? ""
    }

    static func restore(manifestPath: String) async throws -> String {
        let data = try await run(args: ["restore", manifestPath])
        return String(data: data, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines)
            ?? "Restored."
    }

    /// Scan local agent backup/archive directories for restore manifests.
    static func discoverLocalManifests() -> [ManifestRecord] {
        let fm = FileManager.default
        let home = fm.homeDirectoryForCurrentUser
        let roots: [(URL, String, ManifestRecord.ManifestKind)] = [
            (home.appendingPathComponent(".codex/.agentdiet-backups"), "codex", .backup),
            (home.appendingPathComponent(".codex/.agentdiet-archive"), "codex", .pixelArchive),
            (home.appendingPathComponent(".claude/.agentdiet-backups"), "claude", .backup),
            (home.appendingPathComponent(".claude/.agentdiet-archive"), "claude", .pixelArchive),
            (home.appendingPathComponent(".gemini/antigravity/.agentdiet-backups"), "antigravity", .backup),
            (home.appendingPathComponent(".gemini/antigravity/.agentdiet-archive"), "antigravity", .pixelArchive),
            (
                home.appendingPathComponent("Library/Application Support/Cursor/User/globalStorage/.agentdiet-backups"),
                "cursor",
                .backup
            ),
            (
                home.appendingPathComponent("Library/Application Support/Antigravity/User/globalStorage/.agentdiet-backups"),
                "antigravity",
                .backup
            ),
            (
                home.appendingPathComponent("Library/Application Support/Windsurf/User/globalStorage/.agentdiet-backups"),
                "windsurf",
                .backup
            ),
            (
                home.appendingPathComponent("Library/Application Support/Trae/User/globalStorage/.agentdiet-backups"),
                "trae",
                .backup
            ),
            (
                home.appendingPathComponent("Library/Application Support/Kiro/User/globalStorage/.agentdiet-backups"),
                "kiro",
                .backup
            ),
        ]

        var records: [ManifestRecord] = []
        for (root, provider, kind) in roots {
            guard let subdirs = try? fm.contentsOfDirectory(
                at: root,
                includingPropertiesForKeys: [.isDirectoryKey],
                options: [.skipsHiddenFiles]
            ) else { continue }
            for dir in subdirs {
                let candidates = kind == .backup
                    ? ["restore_manifest.json"]
                    : ["archive_manifest.json", "restore_manifest.json"]
                guard let manifestURL = candidates
                    .map({ dir.appendingPathComponent($0) })
                    .first(where: { fm.fileExists(atPath: $0.path) }),
                      let data = try? Data(contentsOf: manifestURL),
                      let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
                else { continue }

                let createdAt = (json["created_at"] as? String) ?? dir.lastPathComponent
                let fileCount: Int
                var savedBytes: UInt64 = 0
                if let entries = json["entries"] as? [[String: Any]] {
                    fileCount = entries.count
                    for e in entries {
                        let o = (e["original_bytes"] as? NSNumber)?.uint64Value ?? 0
                        let c = (e["compacted_bytes"] as? NSNumber)?.uint64Value ?? 0
                        if o > c { savedBytes += (o - c) }
                    }
                } else if let files = json["files"] as? [[String: Any]] {
                    fileCount = files.count
                } else {
                    fileCount = 0
                }
                records.append(ManifestRecord(
                    id: manifestURL.path,
                    path: manifestURL.path,
                    provider: (json["provider"] as? String) ?? provider,
                    createdAt: String(createdAt.prefix(19)).replacingOccurrences(of: "T", with: " "),
                    kind: kind,
                    fileCount: fileCount,
                    savedBytes: savedBytes,
                    isDemo: false
                ))
            }
        }
        return records.sorted { $0.createdAt > $1.createdAt }
    }
}
