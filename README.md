<p align="center">
  <img src="apps/AgentDietMenuBar/Assets/AppIcon-1024.png" width="128" height="128" alt="AgentDiet App Icon" />
</p>

<h1 align="center">AgentDiet</h1>

<p align="center">
  <strong>Put your AI coding agents on a diet — without deleting a single word of chat history.</strong><br/>
  给你的 AI 编程助手无损减重：<strong>不删一句话、不动你亲手贴的一张原图，直接从 Codex / Claude Code / Cursor 里白捡几十 GB 硬盘空间</strong>
</p>

<p align="center">
  <strong>5 MB Native macOS MenuBar App (中文 / EN + Share Card) · Rust CLI · Read-Only MCP Server · Agent Skill</strong>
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
| **Cursor IDE (`state.vscdb` VACUUM + stale `.backup`)** | `649.3 MB` | **`421.8 MB`** | **-35.0%** | 100% Composer/Agent chats preserved · SHA-256 backup + `restore` verified |

---

## 3-Tier Lossless Compaction Modes

| Mode | Your Pasted Images (~1.1%) | `compacted` / `progress` Dupes (~32.5%) | Agent Tool & Generated Media (~66.4%) | Rollback |
|---|---|---|---|---|
| **`smart`** *(default)* | **100% original pixels untouched** | Valid 1×1 transparent PNG | Readable thumbnails (768px JPEG / 8-bit Indexed PNG) | Atomic backup + `agentdiet restore` |
| **`strip-agent`** | **100% original pixels untouched** | Valid 1×1 transparent PNG | Valid 1×1 transparent PNG (schema-safe strip) | Atomic backup + `agentdiet restore` |
| **`archive`** | **100% original pixels untouched** | Valid 1×1 transparent PNG | Readable thumbnails in-place + deduped zstd SHA-256 cold blob store (local or external SSD) | **100% original pixel restore** via `agentdiet unarchive` |

---

## Safety Architecture (`Session-Sacred`)

1. **Mechanically Blocked Deletion**: Paths inside `~/.codex/sessions`, `~/.codex/archived_sessions`, `~/.codex/thread_history*`, `~/.claude/projects`, `~/.gemini/antigravity/conversations`, `~/.gemini/antigravity/brain`, and Cursor `state.vscdb` are hard-blocked inside `agentdiet-core::guard::assert_deletable` (with symlink `canonicalize` protection).
2. **Per-Line Non-Image SHA-256 Proof**: Every modified record is canonicalized (stripping only image bytes) and hashed before & after. A single altered character of conversation text or diff aborts before writing.
3. **Unicode `\u2028`/`\u2029` Safe + SIMD Zero-Copy**: Splits strictly on raw `0x0A` LF bytes; pure-text lines bypass JSON parsing entirely via SIMD `memchr::memmem`.
4. **Codex Paginated Lineage & SQLite Sync**: Topologically sorts parent → child rollouts, remaps `session_meta.payload.history_base.end_byte_offset`, and syncs `thread_history_projection_state` + `thread_turns` byte offsets + `VACUUM` (with `PRAGMA table_info` schema introspection).
5. **Claude Code Anthropic MIME Sync**: Distinguishes user-pasted images in `message.content[]` from `tool_result` blocks (which also live under `type: "user"`), and keeps `source.media_type` (`image/jpeg` / `image/png`) strictly matched to payload bytes.
6. **Non-Destructive MCP Server**: `agentdiet mcp` hardcodes `dry_run: true` and exposes zero delete/write tools.

---

## Quick Start

### Option 1: macOS Native MenuBar App (Recommended)

Features: **Bilingual UI (`中文 / EN`)**, **Codex + Claude Code + Cursor**, **One-Click 2× Retina Share Card** (copy to clipboard or save PNG), **SHA-256 Time Machine**, and a privacy-safe **`Demo` Mode** for screenshots & video recording.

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

# 1. Read-only Session-Sacred audit (Codex, Claude Code, Cursor, Antigravity, AI caches, Git Worktrees)
agentdiet audit
agentdiet audit --format jsonl          # NDJSON stream contract for GUI helpers

# 2. Dry-run lossless compaction (zero files modified)
agentdiet compact codex --include-sqlite
agentdiet compact claude
agentdiet compact cursor

# 3. Apply compaction (quit Codex / Claude Code / Cursor first)
agentdiet compact codex --mode smart --older-than-days 14 --include-sqlite --apply
agentdiet compact codex --mode strip-agent --include-sqlite --apply
agentdiet compact claude --mode smart --apply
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
- `audit_agent_storage` — Full three-tier (`protected` / `safe` / `review`) audit across AI agents & git worktrees.
- `inspect_worktrees` — Git worktree dirty / unpushed / prunable inspection.
- `propose_codex_compaction` — Always-dry-run Codex 3-tier projection + exact CLI command.
- `propose_claude_compaction` — Always-dry-run Claude Code 3-tier projection + exact CLI command.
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
