<p align="center">
  <img src="apps/AgentDietMenuBar/Assets/AppIcon-1024.png" width="128" height="128" alt="AgentDiet App Icon" />
</p>

<h1 align="center">AgentDiet</h1>

<p align="center">
  <strong>Put your AI coding agents on a diet — without deleting a single word of chat history.</strong><br/>
  给你的 AI 编程助手无损减重：<strong>不删一句话、不动你亲手贴的一张原图，覆盖 Codex / Claude Code / Antigravity / Cursor / WorkBuddy / OpenClaw / Qoder / Windsurf / Trae / Kiro 等 12+ AI 助手</strong>
</p>

<p align="center">
  <strong>v0.4.0 · 5 MB Native macOS MenuBar App (中文 / EN + Share Card) · Rust CLI · Read-Only MCP Server · Custom Agent Config</strong>
</p>

---

## The Discovery: Why Your AI Agent Folder Ate 40+ GB

Profiling real-world Codex sessions (9.68 GB across Top 25 sessions = 10.79 GB of inline Base64 images) revealed a surprising truth:

| Embedded Image Source | Share of Bloat | What It Actually Is |
|---|---:|---|
| **Agent Tool Screenshots** (`tool_output`) | **43.8%** | Automated iOS Simulator / Playwright / browser / desktop screenshots taken in loops |
| **Compaction Duplicates** (`compacted` / `progress`) | **32.5%** | Historical screenshots re-serialized 5–10× inside context compaction checkpoints |
| **UI Event Mirrors & AI Images** (`item_completed` / `imageGeneration`) | **22.7%** | Uncompressed full-res PNGs duplicated into UI mirrors & `thread_history_1.sqlite` |
| **Your Own Pasted Screenshots** (`user input_image`) | **1.1%** | The only images you actually attached yourself |

**98.9% of session bloat is machine-captured screenshots & duplicate checkpoints.**
Meanwhile, in a real 5.93 GB `thread_history_1.sqlite`, all **356,000+ rows of actual conversation text, reasoning, and code diffs take only 153.8 MB (2.6%)** — while **1,067 `imageGeneration` PNG blobs take 2.91 GB (57%)**.

Traditional Mac cleaners either refuse to touch AI folders or wipe your entire chat history. **AgentDiet** keeps every conversation 100% browsable inside Codex & Claude Code while reclaiming **80%–94%** of disk space.

---

## Real-World Verified Results

Tested on a real 37.5 GB `~/.codex` (1,669 sessions, verified against live `codex app-server` `0.164.0`) and Claude Code JSONL transcripts:

| Target & Mode | Before | After | Space Freed | User Originals & Text |
|---|---:|---:|---:|---|
| **Codex Rollouts (`strip-agent`, full)** | `31.59 GB` | **`4.31 GB`** | **27.27 GB (-86.3%)** | **2,287 / 2,287** user images untouched · SHA-256 100% text match |
| **Codex Rollouts (`--older-than-days 14`)** | `12.17 GB` | **`1.00 GB`** | **11.17 GB (-91.8%)** | Skipped 1,701 recent active files cleanly |
| **Codex Single Multi-Segment Thread (`01a05c18`)** | `69.19 MB` | **`5.15 MB`** | **-92.6%** | 3 paginated segments remapped & verified in live `codex app-server` |
| **Claude Code Session (Playwright + `progress` dupes)** | `91.39 MB` | **`5.46 MB`** | **-94.0%** | User PNG untouched · Anthropic `media_type` synced · 100% `unarchive` verified |
| **Antigravity Brain (`smart`, `--older-than-days 1`)** | `591.1 MB` | **`152.5 MB`** | **-74.2%** | 1,524 auto screenshots quantized · 98 user artifacts & all transcripts untouched |
| **Cursor IDE (`state.vscdb` VACUUM + stale `.backup`)** | `649.3 MB` | **`421.8 MB`** | **-35.0%** | 100% Composer/Agent chats preserved · SHA-256 backup + `restore` verified |

---

## Supported AI Agents (v0.4.0 — 12+ Built-in + Custom JSON)

| Agent / IDE | Session-Sacred Audit & Hard Guard | Safe Cache Cleanup | Lossless Compaction |
|---|---|---|---|
| **Codex** (`~/.codex`) | `sessions`, `archived_sessions`, `thread_history_1.sqlite` | `.tmp`, `cache` | 3-tier JSONL/ZST + SQLite + lineage remap |
| **Claude Code / Desktop** | `~/.claude/projects`, `~/.claude-mem` | Electron `Cache`, `Code Cache`, `GPUCache` | 3-tier JSONL + Anthropic MIME sync |
| **Antigravity** | `~/.gemini/antigravity/{conversations,brain}`, `state.vscdb`, `workspaceStorage` | `logs`, `CachedData`, `Cache`, `antigravity-updater` | 3-tier brain PNG/JPEG compactor + `state.vscdb` VACUUM |
| **Cursor** | `state.vscdb`, `workspaceStorage` | `CachedData`, `Cache`, `logs`, stale `.backup` | `state.vscdb` WAL checkpoint + VACUUM |
| **Windsurf / Trae / Kiro** | `state.vscdb`, `workspaceStorage` | `CachedData`, `Cache`, `logs`, stale `.backup` | `agentdiet compact windsurf\|trae\|kiro` VACUUM |
| **WorkBuddy / CodeBuddy** | `~/.workbuddy`, `~/.workbuddy-ai`, `~/WorkBuddy`, `CodeBuddyExtension` | Electron `Cache`, `CachedData`, `logs` | Session-Sacred audit + guard |
| **OpenClaw** | `~/.openclaw/{agents,memory,workspace,identity}` | `~/.openclaw/{logs,browser}` | Session-Sacred audit + guard |
| **Qoder / Cline / Roo Code / OpenCode / Cherry Studio** | Sessions, `tasks`, local DBs | Caches / logs | Session-Sacred audit + guard |
| **Any New / Internal Agent** | `~/.config/agentdiet/providers.json` (`protected_paths`) | `safe_cache_paths` | Auto-merged into audit & hard guard |

### Custom Agent Config (`~/.config/agentdiet/providers.json`)

Want to protect and audit a new or internal AI agent without waiting for a release? Create `~/.config/agentdiet/providers.json`:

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

Any path listed under `protected_paths` is automatically enforced by `agentdiet-core::guard::assert_deletable` (hard-blocked from deletion).

---

## 3-Tier Lossless Compaction Modes

| Mode | Your Pasted Images (~1.1%) | `compacted` / `progress` Dupes (~32.5%) | Agent Tool & Generated Media (~66.4%) | Rollback |
|---|---|---|---|---|
| **`smart`** *(default)* | **100% original pixels untouched** | Valid 1×1 transparent PNG | Readable thumbnails (768px JPEG / 8-bit Indexed PNG) | Atomic backup + `agentdiet restore` |
| **`strip-agent`** | **100% original pixels untouched** | Valid 1×1 transparent PNG | Valid 1×1 transparent PNG (schema-safe strip) | Atomic backup + `agentdiet restore` |
| **`archive`** | **100% original pixels untouched** | Valid 1×1 transparent PNG | Readable thumbnails in-place + deduped zstd SHA-256 cold blob store (local or external SSD) | **100% original pixel restore** via `agentdiet unarchive` |

---

## Safety Architecture (`Session-Sacred`)

1. **Mechanically Blocked Deletion**: Paths inside `~/.codex/sessions`, `~/.codex/archived_sessions`, `~/.codex/thread_history*`, `~/.claude/projects`, `~/.gemini/antigravity/{conversations,brain}`, `~/.workbuddy`, `~/.openclaw/{agents,memory,workspace}`, `~/.qoder*/sessions`, IDE `state.vscdb` / `workspaceStorage` (Cursor / Antigravity / Windsurf / Trae / Kiro), Cline/Roo `tasks`, OpenCode, Cherry Studio, and user-configured `providers.json` `protected_paths` are hard-blocked inside `agentdiet-core::guard::assert_deletable` (with symlink `canonicalize` protection).
2. **Per-Line Non-Image SHA-256 Proof**: Every modified record is canonicalized (stripping only image bytes) and hashed before & after. A single altered character of conversation text or diff aborts before writing.
3. **Unicode `\u2028`/`\u2029` Safe + SIMD Zero-Copy**: Splits strictly on raw `0x0A` LF bytes; pure-text lines bypass JSON parsing entirely via SIMD `memchr::memmem`.
4. **Codex Paginated Lineage & SQLite Sync**: Topologically sorts parent → child rollouts, remaps `session_meta.payload.history_base.end_byte_offset`, and syncs `thread_history_projection_state` + `thread_turns` byte offsets + `VACUUM` (with `PRAGMA table_info` schema introspection).
5. **Claude Code Anthropic MIME Sync**: Distinguishes user-pasted images in `message.content[]` from `tool_result` blocks (which also live under `type: "user"`), and keeps `source.media_type` (`image/jpeg` / `image/png`) strictly matched to payload bytes.
6. **Non-Destructive MCP Server**: `agentdiet mcp` hardcodes `dry_run: true` and exposes zero delete/write tools.

---

## Quick Start

### Option 1: macOS Native MenuBar App (Recommended)

Features: **Bilingual UI (`中文 / EN`)**, **Codex + Claude Code + Antigravity + Cursor** (plus 12+ agents audited automatically), **One-Click 2× Retina Share Card** (copy to clipboard or save PNG), **SHA-256 Time Machine**, and a privacy-safe **`Demo` Mode** for screenshots & video recording.

Download `AgentDiet-macOS-arm64.dmg` from [Releases](https://github.com/weili6685/AgentDiet/releases), drag `AgentDiet.app` into `Applications`, and if macOS Gatekeeper warns on the ad-hoc open-source build:

```bash
xattr -cr /Applications/AgentDiet.app
open /Applications/AgentDiet.app
```

Or build from source in one command:

```bash
git clone https://github.com/weili6685/AgentDiet.git
cd AgentDiet
./scripts/build-app.sh --dmg    # creates dist/AgentDiet.app + dist/AgentDiet-macOS.dmg
open dist/AgentDiet.app

# Privacy-safe Demo Mode (sanitized fixtures for screenshots & screen recording):
AGENTDIET_DEMO=1 dist/AgentDiet.app/Contents/MacOS/AgentDietMenuBar
```

### Option 2: Rust CLI

```bash
cargo build --release
ln -sf "$(pwd)/target/release/agentdiet" ~/.local/bin/agentdiet

# 1. Read-only Session-Sacred audit (12+ AI agents, custom providers, AI caches, Git Worktrees)
agentdiet audit
agentdiet audit --format jsonl          # NDJSON stream contract for GUI helpers

# 2. Dry-run lossless compaction (zero files modified)
agentdiet compact codex --include-sqlite
agentdiet compact claude
agentdiet compact antigravity --older-than-days 1 --include-sqlite
agentdiet compact cursor                # also supports: windsurf, trae, kiro

# 3. Apply compaction (quit target app first)
agentdiet compact codex --mode smart --older-than-days 14 --include-sqlite --apply
agentdiet compact codex --mode strip-agent --include-sqlite --apply
agentdiet compact claude --mode smart --apply
agentdiet compact antigravity --mode smart --older-than-days 1 --include-sqlite --apply
agentdiet compact cursor --apply

# 4. Reversible cold pixel archive (e.g. external SSD) + 100% pixel restore
agentdiet compact codex --mode archive --archive-dir /Volumes/MySSD/codex-archive --apply
agentdiet unarchive /Volumes/MySSD/codex-archive/archive_manifest.json

# 5. Byte-exact restore from backup manifest anytime
agentdiet restore ~/.codex/.agentdiet-backups/<timestamp>/restore_manifest.json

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

Exposed read-only / dry-run tools:
- `audit_agent_storage` — Full three-tier (`protected` / `safe` / `review`) audit across 12+ AI agents, custom `providers.json`, & git worktrees.
- `inspect_worktrees` — Git worktree dirty / unpushed / prunable inspection.
- `propose_codex_compaction` — Always-dry-run Codex 3-tier projection + exact CLI command.
- `propose_claude_compaction` — Always-dry-run Claude Code 3-tier projection + exact CLI command.
- `propose_antigravity_compaction` — Always-dry-run Antigravity brain screenshot & `state.vscdb` VACUUM projection + exact CLI command.
- `propose_cursor_compaction` — Always-dry-run Cursor `state.vscdb` VACUUM & stale `.backup` projection.

---

## Architecture

```text
AgentDiet/
├── Cargo.toml
├── crates/
│   ├── agentdiet-core/       # Physical-bytes scanner, Session-Sacred guard, transcoder, Codex & Claude 3-tier compactors
│   ├── agentdiet-mcp/        # JSON-RPC 2.0 stdio MCP server (mechanically read-only / dry-run)
│   └── agentdiet-cli/        # CLI binary + NDJSON StreamEvent output
├── apps/
│   └── AgentDietMenuBar/     # Native macOS 14+ SwiftUI MenuBar app (zero FFI; invokes bundled Rust CLI)
├── skills/
│   └── agentdiet/SKILL.md    # Drop-in Agent Skill
└── scripts/
    └── build-app.sh          # One-command Rust + SwiftUI AgentDiet.app & DMG bundler
```

## License

MIT — see [LICENSE](LICENSE).
