use agentdiet_core::antigravity::compact_antigravity;
use agentdiet_core::claude::compact_claude;
use agentdiet_core::codex::compact_codex;
use agentdiet_core::cursor::compact_cursor;
use agentdiet_core::protocol::{CompactMode, CompactOptions, format_bytes};
use agentdiet_core::providers::audit_worktrees;
use agentdiet_core::{default_worktree_roots, run_audit};
use anyhow::Result;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

const SERVER_NAME: &str = "agentdiet";
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
const DEFAULT_PROTOCOL_VERSION: &str = "2024-11-05";

/// Run the JSON-RPC 2.0 MCP server over stdin/stdout (newline-delimited JSON).
/// All MCP tools are mechanically non-destructive (read-only audit / dry-run compaction proposal).
pub fn run_stdio_server() -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut writer = io::BufWriter::new(stdout.lock());

    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            break; // EOF
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(resp) = handle_jsonrpc_message(trimmed) {
            serde_json::to_writer(&mut writer, &resp)?;
            writer.write_all(b"\n")?;
            writer.flush()?;
        }
    }
    Ok(())
}

/// Process a single JSON-RPC 2.0 request/notification line.
/// Returns `None` for notifications that require no response.
pub fn handle_jsonrpc_message(raw: &str) -> Option<Value> {
    let msg: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(e) => {
            return Some(jsonrpc_error(
                Value::Null,
                -32700,
                &format!("Parse error: {e}"),
            ));
        }
    };

    let id = msg.get("id").cloned();
    let method = match msg.get("method").and_then(|m| m.as_str()) {
        Some(m) => m,
        None => {
            return id.map(|req_id| jsonrpc_error(req_id, -32600, "Invalid Request: missing method"));
        }
    };
    let params = msg.get("params").cloned().unwrap_or(Value::Null);

    // Notifications (no `id`) receive no response per JSON-RPC 2.0.
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let req_id = id.unwrap();

    match method {
        "initialize" => {
            let client_ver = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or(DEFAULT_PROTOCOL_VERSION);
            Some(jsonrpc_ok(
                req_id,
                json!({
                    "protocolVersion": client_ver,
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": SERVER_NAME,
                        "version": SERVER_VERSION
                    },
                    "instructions": "agentdiet is a Session-Sacred AI coding agent storage auditor. All MCP tools are strictly read-only or dry-run; destructive cleanup or in-place compaction must be executed explicitly by the user via the `agentdiet` CLI."
                }),
            ))
        }
        "ping" => Some(jsonrpc_ok(req_id, json!({}))),
        "tools/list" => Some(jsonrpc_ok(req_id, json!({ "tools": tool_definitions() }))),
        "tools/call" => {
            let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let result = dispatch_tool(tool_name, &args);
            Some(jsonrpc_ok(req_id, result))
        }
        _ => Some(jsonrpc_error(
            req_id,
            -32601,
            &format!("Method not found: {method}"),
        )),
    }
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "audit_agent_storage",
            "description": "Run a read-only Session-Sacred audit across Codex, Claude Code, Antigravity, Cursor, WorkBuddy/CodeBuddy, OpenClaw, Qoder, Windsurf, Trae, Kiro, Cline/Roo Code, OpenCode, Cherry Studio, user-configured providers (~/.config/agentdiet/providers.json), AI caches, and linked git worktrees. Categorizes items into protected (never delete), safe (trashable caches), and review. Never modifies disk.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "home_dir": {
                        "type": "string",
                        "description": "Optional home directory override (defaults to $HOME)."
                    },
                    "extra_worktree_roots": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional extra directories to scan for linked git worktrees."
                    }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "inspect_worktrees",
            "description": "Inspect linked git worktrees for uncommitted dirty files, unpushed commits ahead of upstream, and prunable stale git metadata. Strictly read-only.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "roots": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Directories to scan for git repositories with linked worktrees. Defaults to common workspace folders under $HOME."
                    }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "propose_codex_compaction",
            "description": "Run a strictly DRY-RUN lossless compaction simulation on Codex rollout sessions (.jsonl and .jsonl.zst). Preserves 100% of conversation text and paginated lineage offsets, reports projected savings, and outputs the exact CLI command for explicit user execution. Never modifies disk.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "codex_home": {
                        "type": "string",
                        "description": "Path to Codex home directory (defaults to ~/.codex)."
                    },
                    "mode": {
                        "type": "string",
                        "enum": ["smart", "strip_agent", "archive"],
                        "description": "3-tier policy: 'smart' (default: keep user images untouched, 1x1 strip compacted duplicates, thumbnail agent screenshots), 'strip_agent' (keep user images, 1x1 strip all machine screenshots), or 'archive' (same footprint as smart + deduplicated reversible SHA-256 original pixel cold store)."
                    },
                    "preserve_user_images": {
                        "type": "boolean",
                        "description": "Keep user-pasted screenshots 100% original pixels untouched (default true)."
                    },
                    "older_than_days": {
                        "type": "integer",
                        "minimum": 0,
                        "description": "Only compact threads whose newest segment is at least N days old (protects active threads)."
                    },
                    "max_dim": {
                        "type": "integer",
                        "minimum": 128,
                        "maximum": 2048,
                        "description": "Max image dimension in pixels for thumbnail mode (default 768)."
                    },
                    "jpeg_quality": {
                        "type": "integer",
                        "minimum": 30,
                        "maximum": 95,
                        "description": "JPEG quality for inline data:image/* screenshots (default 68)."
                    },
                    "min_mb": {
                        "type": "number",
                        "minimum": 0,
                        "description": "Skip rollout files smaller than this size in MB unless referenced by paginated lineage (default 1.0)."
                    },
                    "include_sqlite": {
                        "type": "boolean",
                        "description": "Whether to also estimate thread_history_1.sqlite imageGeneration compaction (default false)."
                    }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "propose_claude_compaction",
            "description": "Run a strictly DRY-RUN lossless compaction simulation on Claude Code session JSONL files (~/.claude/projects/**/*.jsonl). Keeps user-pasted images untouched by default, updates Anthropic media_type safely for tool_result screenshots, strips progress duplicates, and outputs the exact CLI command for user confirmation. Never modifies disk.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "claude_home": {
                        "type": "string",
                        "description": "Path to Claude home directory (defaults to ~/.claude)."
                    },
                    "mode": {
                        "type": "string",
                        "enum": ["smart", "strip_agent", "archive"],
                        "description": "3-tier policy: 'smart' (default), 'strip_agent', or 'archive'."
                    },
                    "preserve_user_images": {
                        "type": "boolean",
                        "description": "Keep user-pasted screenshots 100% original pixels untouched (default true)."
                    },
                    "older_than_days": {
                        "type": "integer",
                        "minimum": 0,
                        "description": "Only compact session families whose newest file is at least N days old."
                    },
                    "max_dim": {
                        "type": "integer",
                        "minimum": 128,
                        "maximum": 2048,
                        "description": "Max image dimension in pixels for thumbnail mode (default 768)."
                    },
                    "jpeg_quality": {
                        "type": "integer",
                        "minimum": 30,
                        "maximum": 95,
                        "description": "JPEG quality for transcoded screenshots (default 68)."
                    },
                    "min_mb": {
                        "type": "number",
                        "minimum": 0,
                        "description": "Skip JSONL files smaller than this size in MB (default 0.5)."
                    }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "propose_cursor_compaction",
            "description": "Run a strictly DRY-RUN inspection of Cursor IDE state.vscdb freelist bloat and legacy state.vscdb.backup. Returns exact projected VACUUM savings and CLI command. Never modifies disk.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "cursor_dir": {
                        "type": "string",
                        "description": "Optional path to Cursor support dir or $HOME (defaults to $HOME)."
                    }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "propose_antigravity_compaction",
            "description": "Run a strictly DRY-RUN lossless compaction simulation on Antigravity brain screenshots (~/.gemini/antigravity/brain/**) and optional state.vscdb VACUUM. Never touches conversations, transcripts, or Markdown artifacts; keeps user artifact images untouched by default. Outputs projected savings and exact CLI command. Never modifies disk.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "antigravity_dir": {
                        "type": "string",
                        "description": "Optional path to ~/.gemini/antigravity or $HOME (defaults to $HOME)."
                    },
                    "mode": {
                        "type": "string",
                        "enum": ["smart", "strip_agent", "archive"],
                        "description": "3-tier policy: 'smart' (default: quantize/resize auto-agent PNG/JPG screenshots), 'strip_agent' (1x1 strip auto-agent PNGs), or 'archive'."
                    },
                    "preserve_user_images": {
                        "type": "boolean",
                        "description": "Keep non-auto artifact images 100% original pixels untouched (default true)."
                    },
                    "older_than_days": {
                        "type": "integer",
                        "minimum": 0,
                        "description": "Only compact screenshots older than N days."
                    },
                    "max_dim": {
                        "type": "integer",
                        "minimum": 128,
                        "maximum": 2048,
                        "description": "Max image dimension in pixels (default 1024)."
                    },
                    "jpeg_quality": {
                        "type": "integer",
                        "minimum": 30,
                        "maximum": 95,
                        "description": "JPEG quality for JPEG screenshots (default 72)."
                    },
                    "min_kb": {
                        "type": "integer",
                        "minimum": 16,
                        "description": "Skip image files smaller than this size in KB (default 150)."
                    },
                    "include_sqlite": {
                        "type": "boolean",
                        "description": "Whether to also estimate Antigravity state.vscdb VACUUM savings (default false)."
                    }
                },
                "additionalProperties": false
            }
        }
    ])
}

fn dispatch_tool(name: &str, args: &Value) -> Value {
    match name {
        "audit_agent_storage" => tool_audit_agent_storage(args),
        "inspect_worktrees" => tool_inspect_worktrees(args),
        "propose_codex_compaction" => tool_propose_codex_compaction(args),
        "propose_claude_compaction" => tool_propose_claude_compaction(args),
        "propose_cursor_compaction" => tool_propose_cursor_compaction(args),
        "propose_antigravity_compaction" => tool_propose_antigravity_compaction(args),
        _ => tool_error(&format!("Unknown tool: {name}")),
    }
}

fn resolve_home(override_home: Option<&str>) -> Result<PathBuf, String> {
    if let Some(p) = override_home {
        return Ok(PathBuf::from(p));
    }
    std::env::var("HOME")
        .map(PathBuf::from)
        .map_err(|_| "Could not resolve $HOME environment variable".to_string())
}

fn tool_audit_agent_storage(args: &Value) -> Value {
    let home = match resolve_home(args.get("home_dir").and_then(|v| v.as_str())) {
        Ok(h) => h,
        Err(e) => return tool_error(&e),
    };
    let extra_roots: Vec<PathBuf> = args
        .get("extra_worktree_roots")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(PathBuf::from))
                .collect()
        })
        .unwrap_or_default();

    let report = run_audit(&home, &extra_roots);
    let summary = json!({
        "summary": {
            "home_dir": report.home_dir,
            "protected_session_sacred": format_bytes(report.total_protected_bytes),
            "safe_reclaimable": format_bytes(report.total_safe_bytes),
            "needs_review": format_bytes(report.total_review_bytes),
            "findings_count": report.findings.len(),
            "worktrees_count": report.worktrees.len(),
        },
        "report": report,
        "next_steps": [
            "To simulate lossless Codex session compaction: call `propose_codex_compaction` or run `agentdiet compact codex`.",
            "To trash safe caches only after user confirmation: run `agentdiet clean-safe --apply` in terminal."
        ]
    });
    tool_ok_json(&summary)
}

fn tool_inspect_worktrees(args: &Value) -> Value {
    let roots: Vec<PathBuf> = match args.get("roots").and_then(|v| v.as_array()) {
        Some(arr) if !arr.is_empty() => arr
            .iter()
            .filter_map(|x| x.as_str().map(PathBuf::from))
            .collect(),
        _ => match resolve_home(None) {
            Ok(h) => default_worktree_roots(&h),
            Err(e) => return tool_error(&e),
        },
    };
    let worktrees = audit_worktrees(&roots);
    let total_bytes: u64 = worktrees.iter().map(|w| w.physical_bytes).sum();
    let payload = json!({
        "roots_scanned": roots,
        "worktrees_count": worktrees.len(),
        "total_size": format_bytes(total_bytes),
        "worktrees": worktrees
    });
    tool_ok_json(&payload)
}

fn tool_propose_codex_compaction(args: &Value) -> Value {
    let codex_home = match args.get("codex_home").and_then(|v| v.as_str()) {
        Some(p) => PathBuf::from(p),
        None => match resolve_home(None) {
            Ok(h) => h.join(".codex"),
            Err(e) => return tool_error(&e),
        },
    };
    let mode = match args.get("mode").and_then(|v| v.as_str()) {
        Some("strip_agent") | Some("strip-agent") => CompactMode::StripAgent,
        Some("archive") | Some("cold_archive") => CompactMode::Archive,
        _ => CompactMode::Smart,
    };
    let preserve_user_images = args
        .get("preserve_user_images")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let older_than_days = args.get("older_than_days").and_then(|v| v.as_u64());
    let max_dim = args
        .get("max_dim")
        .and_then(|v| v.as_u64())
        .map(|n| n.clamp(128, 2048) as u32)
        .unwrap_or(768);
    let jpeg_quality = args
        .get("jpeg_quality")
        .and_then(|v| v.as_u64())
        .map(|n| n.clamp(30, 95) as u8)
        .unwrap_or(68);
    let min_mb = args.get("min_mb").and_then(|v| v.as_f64()).unwrap_or(1.0);
    let include_sqlite = args
        .get("include_sqlite")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    // HARD INVARIANT: MCP can NEVER pass `dry_run: false`.
    let opts = CompactOptions {
        mode,
        max_dim,
        jpeg_quality,
        dry_run: true,
        include_sqlite,
        backup_dir: None,
        archive_dir: None,
        min_file_bytes: (min_mb.max(0.0) * 1024.0 * 1024.0) as u64,
        allow_while_running: true,
        preserve_user_images,
        older_than_days,
    };

    match compact_codex(&codex_home, &opts) {
        Ok(report) => {
            let mode_flag = match mode {
                CompactMode::Smart => "smart",
                CompactMode::StripAgent => "strip-agent",
                CompactMode::Archive => "archive",
            };
            let sqlite_flag = if include_sqlite { " --include-sqlite" } else { "" };
            let user_flag = if preserve_user_images {
                ""
            } else {
                " --no-preserve-user-images"
            };
            let age_flag = older_than_days
                .map(|d| format!(" --older-than-days {d}"))
                .unwrap_or_default();
            let cli_cmd = format!(
                "agentdiet compact codex --codex-home {:?} --mode {mode_flag} --max-dim {max_dim} --quality {jpeg_quality} --min-mb {min_mb}{user_flag}{age_flag}{sqlite_flag} --apply",
                codex_home
            );
            let pct = if report.original_bytes > 0 {
                (report.bytes_saved as f64 / report.original_bytes as f64) * 100.0
            } else {
                0.0
            };
            let payload = json!({
                "dry_run": true,
                "safety_note": "No files were modified. Run the CLI command below after quitting Codex to apply with atomic backup & SHA-256 restore manifest.",
                "projected_savings": format_bytes(report.bytes_saved),
                "projected_reduction_pct": format!("{pct:.1}%"),
                "recommended_cli_command": cli_cmd,
                "report": report
            });
            tool_ok_json(&payload)
        }
        Err(e) => tool_error(&format!("Codex compaction dry-run failed: {e}")),
    }
}

fn tool_propose_claude_compaction(args: &Value) -> Value {
    let claude_home = match args.get("claude_home").and_then(|v| v.as_str()) {
        Some(p) => PathBuf::from(p),
        None => match resolve_home(None) {
            Ok(h) => h.join(".claude"),
            Err(e) => return tool_error(&e),
        },
    };
    let mode = match args.get("mode").and_then(|v| v.as_str()) {
        Some("strip_agent") | Some("strip-agent") => CompactMode::StripAgent,
        Some("archive") => CompactMode::Archive,
        _ => CompactMode::Smart,
    };
    let preserve_user_images = args
        .get("preserve_user_images")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let older_than_days = args.get("older_than_days").and_then(|v| v.as_u64());
    let max_dim = args
        .get("max_dim")
        .and_then(|v| v.as_u64())
        .map(|n| n.clamp(128, 2048) as u32)
        .unwrap_or(768);
    let jpeg_quality = args
        .get("jpeg_quality")
        .and_then(|v| v.as_u64())
        .map(|n| n.clamp(30, 95) as u8)
        .unwrap_or(68);
    let min_mb = args.get("min_mb").and_then(|v| v.as_f64()).unwrap_or(0.5);

    // HARD INVARIANT: MCP can NEVER pass `dry_run: false`.
    let opts = CompactOptions {
        mode,
        max_dim,
        jpeg_quality,
        dry_run: true,
        include_sqlite: false,
        backup_dir: None,
        archive_dir: None,
        min_file_bytes: (min_mb.max(0.0) * 1024.0 * 1024.0) as u64,
        allow_while_running: true,
        preserve_user_images,
        older_than_days,
    };

    match compact_claude(&claude_home, &opts) {
        Ok(report) => {
            let mode_flag = match mode {
                CompactMode::Smart => "smart",
                CompactMode::StripAgent => "strip-agent",
                CompactMode::Archive => "archive",
            };
            let user_flag = if preserve_user_images {
                ""
            } else {
                " --no-preserve-user-images"
            };
            let age_flag = older_than_days
                .map(|d| format!(" --older-than-days {d}"))
                .unwrap_or_default();
            let cli_cmd = format!(
                "agentdiet compact claude --claude-home {:?} --mode {mode_flag} --max-dim {max_dim} --quality {jpeg_quality} --min-mb {min_mb}{user_flag}{age_flag} --apply",
                claude_home
            );
            let pct = if report.original_bytes > 0 {
                (report.bytes_saved as f64 / report.original_bytes as f64) * 100.0
            } else {
                0.0
            };
            let payload = json!({
                "dry_run": true,
                "safety_note": "No files were modified. Run the CLI command below after closing Claude Code to apply with atomic backup & SHA-256 restore manifest.",
                "projected_savings": format_bytes(report.bytes_saved),
                "projected_reduction_pct": format!("{pct:.1}%"),
                "recommended_cli_command": cli_cmd,
                "report": report
            });
            tool_ok_json(&payload)
        }
        Err(e) => tool_error(&format!("Claude compaction dry-run failed: {e}")),
    }
}

fn tool_propose_cursor_compaction(args: &Value) -> Value {
    let target = match args.get("cursor_dir").and_then(|v| v.as_str()) {
        Some(p) => PathBuf::from(p),
        None => match resolve_home(None) {
            Ok(h) => h,
            Err(e) => return tool_error(&e),
        },
    };
    let opts = CompactOptions {
        dry_run: true,
        allow_while_running: true,
        ..Default::default()
    };
    match compact_cursor(&target, &opts) {
        Ok(report) => {
            let payload = json!({
                "dry_run": true,
                "safety_note": "No files were modified. Quit Cursor and run the CLI command below to VACUUM state.vscdb with automatic SHA-256 backup.",
                "projected_savings": format_bytes(report.bytes_saved),
                "recommended_cli_command": "agentdiet compact cursor --apply",
                "report": report
            });
            tool_ok_json(&payload)
        }
        Err(e) => tool_error(&format!("Cursor compaction dry-run failed: {e}")),
    }
}

fn tool_propose_antigravity_compaction(args: &Value) -> Value {
    let target = match args.get("antigravity_dir").and_then(|v| v.as_str()) {
        Some(p) => PathBuf::from(p),
        None => match resolve_home(None) {
            Ok(h) => h,
            Err(e) => return tool_error(&e),
        },
    };
    let mode = match args.get("mode").and_then(|v| v.as_str()) {
        Some("strip_agent") | Some("strip-agent") => CompactMode::StripAgent,
        Some("archive") => CompactMode::Archive,
        _ => CompactMode::Smart,
    };
    let preserve_user_images = args
        .get("preserve_user_images")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let older_than_days = args.get("older_than_days").and_then(|v| v.as_u64());
    let max_dim = args
        .get("max_dim")
        .and_then(|v| v.as_u64())
        .map(|n| n.clamp(128, 2048) as u32)
        .unwrap_or(1024);
    let jpeg_quality = args
        .get("jpeg_quality")
        .and_then(|v| v.as_u64())
        .map(|n| n.clamp(30, 95) as u8)
        .unwrap_or(72);
    let min_kb = args.get("min_kb").and_then(|v| v.as_u64()).unwrap_or(150);
    let include_sqlite = args
        .get("include_sqlite")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    // HARD INVARIANT: MCP can NEVER pass `dry_run: false`.
    let opts = CompactOptions {
        mode,
        max_dim,
        jpeg_quality,
        dry_run: true,
        include_sqlite,
        backup_dir: None,
        archive_dir: None,
        min_file_bytes: min_kb.saturating_mul(1024),
        allow_while_running: true,
        preserve_user_images,
        older_than_days,
    };

    match compact_antigravity(&target, &opts) {
        Ok(report) => {
            let mode_flag = match mode {
                CompactMode::Smart => "smart",
                CompactMode::StripAgent => "strip-agent",
                CompactMode::Archive => "archive",
            };
            let sqlite_flag = if include_sqlite {
                " --include-sqlite"
            } else {
                ""
            };
            let user_flag = if preserve_user_images {
                ""
            } else {
                " --no-preserve-user-images"
            };
            let age_flag = older_than_days
                .map(|d| format!(" --older-than-days {d}"))
                .unwrap_or_default();
            let cli_cmd = format!(
                "agentdiet compact antigravity --mode {mode_flag} --max-dim {max_dim} --quality {jpeg_quality} --min-kb {min_kb}{user_flag}{age_flag}{sqlite_flag} --apply"
            );
            let pct = if report.original_bytes > 0 {
                (report.bytes_saved as f64 / report.original_bytes as f64) * 100.0
            } else {
                0.0
            };
            let payload = json!({
                "dry_run": true,
                "safety_note": "No files were modified. Run the CLI command below to compact Antigravity brain screenshots with atomic SHA-256 backup (conversations & transcripts untouched).",
                "projected_savings": format_bytes(report.bytes_saved),
                "projected_reduction_pct": format!("{pct:.1}%"),
                "recommended_cli_command": cli_cmd,
                "report": report
            });
            tool_ok_json(&payload)
        }
        Err(e) => tool_error(&format!("Antigravity compaction dry-run failed: {e}")),
    }
}

fn tool_ok_json(payload: &Value) -> Value {
    let text = serde_json::to_string_pretty(payload).unwrap_or_else(|_| payload.to_string());
    json!({
        "content": [
            {
                "type": "text",
                "text": text
            }
        ],
        "isError": false
    })
}

fn tool_error(msg: &str) -> Value {
    json!({
        "content": [
            {
                "type": "text",
                "text": msg
            }
        ],
        "isError": true
    })
}

fn jsonrpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn jsonrpc_error(id: Value, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn mcp_initialize_and_tools_list() {
        let init_req = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"0.1"}}}"#;
        let resp = handle_jsonrpc_message(init_req).expect("initialize returns response");
        assert_eq!(resp["id"], 1);
        assert_eq!(resp["result"]["serverInfo"]["name"], "agentdiet");
        assert_eq!(resp["result"]["protocolVersion"], "2024-11-05");

        // Notification yields None
        let notif = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        assert!(handle_jsonrpc_message(notif).is_none());

        let list_req = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#;
        let list_resp = handle_jsonrpc_message(list_req).expect("tools/list returns response");
        let tools = list_resp["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 6);
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"audit_agent_storage"));
        assert!(names.contains(&"inspect_worktrees"));
        assert!(names.contains(&"propose_codex_compaction"));
        assert!(names.contains(&"propose_claude_compaction"));
        assert!(names.contains(&"propose_cursor_compaction"));
        assert!(names.contains(&"propose_antigravity_compaction"));
    }

    #[test]
    fn mcp_audit_and_propose_are_strictly_non_destructive() {
        let tmp = tempdir().unwrap();
        let sessions = tmp.path().join(".codex/sessions/2026/09/01");
        fs::create_dir_all(&sessions).unwrap();
        let rollout = sessions.join("rollout-2026-09-01T10-00-00-11111111-2222-3333-4444-555555555555.jsonl");
        let content = "{\"type\":\"session_meta\",\"payload\":{\"id\":\"11111111-2222-3333-4444-555555555555\"}}\n";
        fs::write(&rollout, content).unwrap();

        let audit_req = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "audit_agent_storage",
                "arguments": { "home_dir": tmp.path().to_string_lossy() }
            }
        })
        .to_string();
        let audit_resp = handle_jsonrpc_message(&audit_req).unwrap();
        assert_eq!(audit_resp["result"]["isError"], false);
        let text = audit_resp["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("codex:sessions"));

        let propose_req = json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "propose_codex_compaction",
                "arguments": {
                    "codex_home": tmp.path().join(".codex").to_string_lossy(),
                    "min_mb": 0.0
                }
            }
        })
        .to_string();
        let propose_resp = handle_jsonrpc_message(&propose_req).unwrap();
        assert_eq!(propose_resp["result"]["isError"], false);
        let ptext = propose_resp["result"]["content"][0]["text"].as_str().unwrap();
        assert!(ptext.contains("\"dry_run\": true"));
        assert_eq!(fs::read_to_string(&rollout).unwrap(), content);
    }
}
