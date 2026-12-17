# Security & Privacy Policy

## 100% Local & Offline Architecture

AgentDiet is designed to inspect and compact highly sensitive local developer data (AI coding agent conversations, SQLite state databases, and local git worktrees).

- **Zero Network Calls**: `agentdiet-core`, `agentdiet-cli`, `agentdiet-mcp`, and `AgentDietMenuBar` include **no HTTP client dependencies** (`reqwest`, `hyper`, `curl`, `URLSession` telemetry, etc.). You can verify this in `Cargo.toml` and `apps/AgentDietMenuBar/Package.swift`.
- **Mechanically Non-Destructive Guard**: All known AI session directories (`~/.codex/sessions`, `~/.claude/projects`, `~/.gemini/antigravity/{conversations,brain}`, IDE `state.vscdb`, `~/.workbuddy`, `~/.openclaw`, etc., plus user `providers.json` `protected_paths`) are hard-blocked inside `agentdiet-core::guard::assert_deletable` with symlink `canonicalize` resolution.
- **Read-Only MCP Server**: `agentdiet mcp` hardcodes `dry_run: true` and exposes zero write or delete endpoints.
- **Per-Line SHA-256 Text Proof**: Before any compacted session file is written, non-image canonical JSON is hashed before and after; a single character mismatch aborts before disk mutation.
- **Verifiable Release Artifacts**: Every tagged release built by GitHub Actions publishes `SHA256SUMS.txt` alongside `AgentDiet-macOS-arm64.dmg` and CLI tarballs.

## Reporting a Vulnerability

If you discover a safety bypass (e.g. a way to trigger deletion inside a Session-Sacred path, a lineage corruption bug, or a manifest/restore flaw):

1. Please open a private security advisory via GitHub Security Advisories on `weili6685/AgentDiet` (or open an issue without including private session transcripts).
2. Never attach raw `~/.codex` or `~/.claude` logs containing secrets or API keys.
