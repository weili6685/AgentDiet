---
name: agentdiet
description: Session-Sacred AI Coding Agent storage audit & lossless session compaction for Codex, Claude Code, Cursor, Antigravity, and git worktrees. Trigger when the user asks to check AI agent disk usage, shrink ~/.codex or ~/.claude sessions without losing chat history, inspect dirty worktrees, or restore from an agentdiet backup/archive.
---

# AgentDiet Skill

Use the local `agentdiet` Rust CLI (never ad-hoc `rm -rf` or handwritten JSONL scripts) to audit and losslessly shrink AI coding agent storage.

## Hard Rules (Session-Sacred)

1. **NEVER delete** `~/.codex/sessions`, `~/.codex/archived_sessions`, `~/.codex/thread_history*`, `~/.claude/projects`, `~/.gemini/antigravity/conversations`, `~/.gemini/antigravity/brain`, or Cursor `state.vscdb`.
2. **Always run dry-run first** (`agentdiet audit` / `agentdiet compact codex` / `agentdiet compact claude` without `--apply`) and present the projected savings + breakdown to the user before asking for confirmation.
3. **Never pass `--apply` without explicit user confirmation** and confirming the target app (Codex / Claude Code) has been quit.

## Standard Workflow

1. **Read-only audit**:
   ```bash
   agentdiet audit
   ```
   Summarize `PROTECTED`, `SAFE`, `REVIEW`, and dirty vs clean `GIT WORKTREES`.
2. **Dry-run lossless session compaction** (defaults to `--mode smart` + `--preserve-user-images`):
   ```bash
   agentdiet compact codex --include-sqlite
   agentdiet compact claude
   ```
   Offer the 3 tiers clearly:
   - `smart` (default): keep user-pasted screenshots 100% original, 1×1 strip `compacted`/`progress` duplicates, thumbnail agent screenshots.
   - `strip-agent`: keep user-pasted screenshots 100% original, 1×1 strip all machine screenshots (maximum savings).
   - `archive`: readable thumbnails in-place + deduplicated SHA-256 original pixel store (`--archive-dir <path>`), 100% pixel-restorable via `agentdiet unarchive`.
3. **Execute only after user confirms & quits target app**:
   ```bash
   agentdiet compact codex --mode smart --older-than-days 14 --include-sqlite --apply
   ```
4. **Undo anytime**:
   ```bash
   agentdiet restore <path-to-restore_manifest.json-or-archive_manifest.json>
   ```
