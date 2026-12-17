<p align="center">
  <img src="apps/AgentDietMenuBar/Assets/AppIcon-1024.png" width="120" height="120" alt="AgentDiet App Icon" />
</p>

<h1 align="center">AgentDiet</h1>

<p align="center">
  <strong>Put your AI coding agents on a diet — without deleting a single word of chat history.</strong><br/>
  Session-Sacred storage auditor & lossless session media compactor for <strong>Codex, Claude Code, Antigravity, Cursor, WorkBuddy, OpenClaw, Windsurf, Trae, Kiro & 12+ AI coding agents</strong>.
</p>

<p align="center">
  <strong>English</strong> · <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/platform-macOS%2014%2B%20%7C%20Linux%20CLI-007AFF?style=flat-square" alt="Platform" />
  <img src="https://img.shields.io/badge/network-0%20calls%20(100%25%20offline)-10B981?style=flat-square" alt="100% Offline" />
  <img src="https://img.shields.io/badge/license-MIT-6366F1?style=flat-square" alt="License" />
</p>

<p align="center">
  <img src="docs/assets/share-card.png" width="760" alt="AgentDiet Lossless Diet Share Card" />
</p>

<p align="center">
  <img src="docs/assets/overview.png" width="365" alt="AgentDiet MenuBar Overview" />
  &nbsp;&nbsp;
  <img src="docs/assets/diet.png" width="365" alt="AgentDiet Lossless Diet Tab" />
</p>

---

## The Discovery: Why Your AI Agent Folder Ate 40+ GB

Profiling real-world Codex sessions (9.68 GB across Top 25 sessions = 10.79 GB of inline Base64 images) revealed why developers' SSDs mysteriously hit red:

| Embedded Image Source | Share of Bloat | What It Actually Is |
|---|---:|---|
| **Agent Tool Screenshots** (`tool_output`) | **43.8%** | Automated iOS Simulator / Playwright / browser / desktop screenshots taken in loops |
| **Compaction Duplicates** (`compacted` / `progress`) | **32.5%** | Historical screenshots re-serialized 5–10× inside context compaction checkpoints |
| **UI Event Mirrors & AI Images** (`item_completed` / `imageGeneration`) | **22.7%** | Uncompressed full-res PNGs duplicated into UI mirrors & `thread_history_1.sqlite` |
| **Your Own Pasted Screenshots** (`user input_image`) | **1.1%** | The only images you actually attached yourself |

**98.9% of session bloat is machine-captured screenshots & duplicate checkpoints.**  
In a real 5.93 GB `thread_history_1.sqlite`, all **356,000+ rows of actual conversation text, reasoning, and code diffs take only 153.8 MB (2.6%)** — while **1,067 `imageGeneration` PNG blobs take 2.91 GB (57%)**.

Traditional cleaners either skip AI folders or wipe your chat history. **AgentDiet** keeps every conversation 100% browsable while reclaiming **74%–94%** of disk space.

---

## Real-World Verified Results

Tested on a real 37.5 GB `~/.codex` (1,669 sessions, verified against live `codex app-server`), Claude Code JSONL transcripts, Antigravity `brain/`, and Cursor `state.vscdb`:

| Target & Mode | Before | After | Space Freed | User Originals & Text |
|---|---:|---:|---:|---|
| **Codex Rollouts (`strip-agent`, full)** | `31.59 GB` | **`4.31 GB`** | **27.27 GB (-86.3%)** | **2,287 / 2,287** user images untouched · SHA-256 100% text match |
| **Codex Rollouts (`--older-than-days 14`)** | `12.17 GB` | **`1.00 GB`** | **11.17 GB (-91.8%)** | Skipped 1,701 recent active files cleanly |
| **Codex Multi-Segment Thread (`01a05c18`)** | `69.19 MB` | **`5.15 MB`** | **-92.6%** | 3 paginated segments remapped & verified in live `codex app-server` |
| **Claude Code Session (Playwright + `progress` dupes)** | `91.39 MB` | **`5.46 MB`** | **-94.0%** | User PNG untouched · Anthropic `media_type` synced · 100% `unarchive` verified |
| **Antigravity Brain (`smart`, `--older-than-days 1`)** | `591.1 MB` | **`152.5 MB`** | **-74.2%** | 1,524 auto screenshots quantized · 98 user artifacts & all transcripts untouched |
| **Cursor IDE (`state.vscdb` VACUUM + stale `.backup`)** | `649.3 MB` | **`421.8 MB`** | **-35.0%** | 100% Composer/Agent chats preserved · SHA-256 backup + `restore` verified |

---

## Supported AI Agents (12+ Built-in + Custom JSON)

Works on **macOS** (`~/Library/Application Support/...`) and **Linux CLI** (`~/.config/...`):

| Agent / IDE | Session-Sacred Audit & Hard Guard | Safe Cache Cleanup | Lossless Compaction |
|---|---|---|---|
| **Codex** (`~/.codex`) | `sessions`, `archived_sessions`, `thread_history_1.sqlite` | `.tmp`, `cache` | 3-tier JSONL/ZST + SQLite + lineage remap |
| **Claude Code / Desktop** | `~/.claude/projects`, `~/.claude-mem` | Electron `Cache`, `Code Cache`, `GPUCache` | 3-tier JSONL + Anthropic MIME sync |
| **Antigravity** | `~/.gemini/antigravity/{conversations,brain}`, `state.vscdb`, `workspaceStorage` | `logs`, `CachedData`, `Cache`, `antigravity-updater` | 3-tier brain PNG/JPEG compactor + unified `state.vscdb` VACUUM |
| **Cursor** | `state.vscdb`, `workspaceStorage` | `CachedData`, `Cache`, `logs`, stale `.backup` | `state.vscdb` WAL checkpoint + VACUUM |
| **Windsurf / Trae / Kiro** | `state.vscdb`, `workspaceStorage` | `CachedData`, `Cache`, `logs`, stale `.backup` | GUI IDE menu & `agentdiet compact windsurf\|trae\|kiro` VACUUM |
| **WorkBuddy / CodeBuddy** | `~/.workbuddy`, `~/.workbuddy-ai`, `~/WorkBuddy`, `CodeBuddyExtension` | Electron `Cache`, `CachedData`, `logs` | Session-Sacred audit + guard |
| **OpenClaw** | `~/.openclaw/{agents,memory,workspace,identity}` | `~/.openclaw/{logs,browser}` | Session-Sacred audit + guard |
| **Qoder / Cline / Roo Code / OpenCode / Cherry Studio** | Sessions, `tasks`, local DBs | Caches / logs | Session-Sacred audit + guard |
| **Any New / Internal Agent** | `~/.config/agentdiet/providers.json` (`protected_paths`) | `safe_cache_paths` | Auto-merged into audit & hard guard |

### Custom Agent Config (`~/.config/agentdiet/providers.json`)

Run `agentdiet init-config` (or click the **⚙️ gear menu → Custom AI Agents** in the MenuBar app) to generate a starter config:

```json
{
  "providers": [
    {
      "id": "my-agent",
      "name": "My Internal Agent",
      "protected_paths": ["~/.my-agent/sessions", "~/.my-agent/memory"],
      "safe_cache_paths": ["~/.my-agent/logs", "~/.my-agent/browser-cache"],
      "review_paths": ["~/.my-agent/models"]
    }
  ]
}
```

---

## 3-Tier Lossless Compaction & How Space Is Actually Reclaimed

| Mode | Your Pasted Images (~1.1%) | `compacted` / `progress` Dupes (~32.5%) | Agent Tool & Generated Media (~66.4%) | Rollback |
|---|---|---|---|---|
| **`smart`** *(default)* | **100% original pixels untouched** | Valid 1×1 transparent PNG | Readable thumbnails (JPEG / 8-bit Indexed PNG) | Atomic SHA-256 backup + `agentdiet restore` |
| **`strip-agent`** | **100% original pixels untouched** | Valid 1×1 transparent PNG | Valid 1×1 transparent PNG (schema-safe strip) | Atomic SHA-256 backup + `agentdiet restore` |
| **`archive`** | **100% original pixels untouched** | Valid 1×1 transparent PNG | Readable thumbnails in-place + deduped zstd SHA-256 cold store (supports external SSD) | **100% original pixel restore** via `agentdiet unarchive` |

> **Important: Two-Step Safety Reclaim (`Backup → Verify → Purge`)**  
> In `smart` and `strip-agent` modes, AgentDiet backs up every modified file to `.agentdiet-backups/` before writing (with free-space preflight and incremental manifest flushing so a mid-run crash never loses your restore point).  
> **To reclaim that disk space on your SSD**: open Codex / Claude / Antigravity / Cursor, verify your chats look perfect, then click the **🗑️ Purge** button in the **Time Machine** tab (or run `agentdiet purge-backup <manifest> --apply`) to move the safety backup to OS Trash!  
> *Running low on free disk space right now?* Use `--mode archive --archive-dir /Volumes/YourSSD` or `--older-than-days 14`.

---

## Security & Zero-Network Guarantee (`Session-Sacred`)

See [SECURITY.md](SECURITY.md) for the full threat model. Key invariants:

1. **Zero Network Dependencies**: No HTTP client crates or telemetry SDKs anywhere in the workspace. 100% offline.
2. **Mechanically Blocked Deletion**: All 12+ built-in agent session paths and custom `providers.json` `protected_paths` are hard-blocked inside `agentdiet-core::guard::assert_deletable` (with symlink `canonicalize` resolution).
3. **Per-Line Non-Image SHA-256 Proof**: Every modified record is canonicalized (masking only image bytes) and hashed before & after; a single altered character aborts before touching disk.
4. **Disk-Space Preflight & Incremental Manifest Flush**: Checks free space via `statvfs` before `--apply` and atomically flushes `restore_manifest.json` after modified files so partial runs remain 100% recoverable.
5. **Read-Only MCP Server**: `agentdiet mcp` hardcodes `dry_run: true` and exposes zero delete or write tools.

---

## Quick Start

### Option 1: macOS Native MenuBar App (Apple Silicon `arm64`, macOS 14+)

Features: **Bilingual UI (`中文 / EN`)**, **Live Streaming Progress**, **Overview with Protected / Safe / Review / Git Worktrees + Finder Reveal**, **Codex / Claude / Antigravity / Cursor / Windsurf / Trae / Kiro**, **SHA-256 Time Machine (Restore & Purge Backup)**, **Launch at Login**, **1-Click 2× Share Card**, and **Demo Mode**.

1. Download `AgentDiet-macOS-arm64.dmg` from [Releases](https://github.com/weili6685/AgentDiet/releases) (verify with `SHA256SUMS.txt`).
2. Drag `AgentDiet.app` into `/Applications`.
3. Because this is an open-source ad-hoc signed build (no paid Apple Developer notarization), clear the quarantine flag once on first launch:

```bash
xattr -cr /Applications/AgentDiet.app
open /Applications/AgentDiet.app
```

*(Intel Mac users: download `agentdiet-macos-x86_64.tar.gz` from Releases or build the app locally in 1 command below.)*

```bash
git clone https://github.com/weili6685/AgentDiet.git
cd AgentDiet
./scripts/build-app.sh --dmg    # builds dist/AgentDiet.app + dist/AgentDiet-macOS.dmg
```

### Option 2: Rust CLI (macOS Apple Silicon / Intel & Linux)

```bash
cargo build --release
ln -sf "$(pwd)/target/release/agentdiet" ~/.local/bin/agentdiet

# 1. Read-only Session-Sacred audit (12+ AI agents, custom providers, caches, Git Worktrees)
agentdiet audit

# 2. Dry-run lossless compaction (zero files modified)
agentdiet compact codex --include-sqlite
agentdiet compact claude
agentdiet compact antigravity --older-than-days 1 --include-sqlite
agentdiet compact cursor                # also supports: windsurf, trae, kiro

# 3. Apply compaction (quit target app first)
agentdiet compact codex --mode smart --older-than-days 14 --include-sqlite --apply
agentdiet compact antigravity --mode smart --older-than-days 1 --include-sqlite --apply
agentdiet compact cursor --apply

# 4. Verify chats in target app, then purge safety backup to reclaim SSD space
agentdiet purge-backup ~/.codex/.agentdiet-backups/<timestamp>/restore_manifest.json --apply

# 5. Or restore byte-exact originals anytime (or 100% pixels from --mode archive)
agentdiet restore ~/.codex/.agentdiet-backups/<timestamp>/restore_manifest.json
agentdiet unarchive /Volumes/MySSD/codex-archive/archive_manifest.json

# 6. Trash ONLY Safe-tier caches (lsof + Session-Sacred guarded)
agentdiet clean-safe
agentdiet clean-safe --apply
```

### Option 3: Read-Only MCP Server (Claude / Cursor / Codex / Antigravity)

```json
{
  "mcpServers": {
    "agentdiet": {
      "command": "/Users/<you>/.local/bin/agentdiet",
      "args": ["mcp"]
    }
  }
}
```

Exposed strictly read-only / dry-run tools: `audit_agent_storage`, `inspect_worktrees`, `propose_codex_compaction`, `propose_claude_compaction`, `propose_antigravity_compaction`, `propose_cursor_compaction`.

---

## Architecture

```text
AgentDiet/
├── Cargo.toml
├── crates/
│   ├── agentdiet-core/       # Physical-bytes scanner, Session-Sacred guard, transcoder, Codex/Claude/Antigravity/IDE compactors, custom providers
│   ├── agentdiet-mcp/        # JSON-RPC 2.0 stdio MCP server (mechanically read-only / dry-run)
│   └── agentdiet-cli/        # CLI binary + NDJSON StreamEvent progress streaming
├── apps/
│   └── AgentDietMenuBar/     # Native macOS 14+ SwiftUI MenuBar app (zero FFI; streams bundled Rust CLI)
├── skills/
│   └── agentdiet/SKILL.md    # Drop-in Agent Skill
└── scripts/
    └── build-app.sh          # One-command Rust + SwiftUI AgentDiet.app & DMG bundler
```

## License

MIT — see [LICENSE](LICENSE).
