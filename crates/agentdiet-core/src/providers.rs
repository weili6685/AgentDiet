use rusqlite::{Connection, OpenFlags};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

use crate::protocol::{ActionKind, Finding, SafetyTier, WorktreeFinding, format_bytes};
use crate::scanner::{dir_physical_bytes, mtime_days_ago};

/// Resolve cross-platform desktop app support directories (macOS `Library/Application Support/<App>`
/// + Linux XDG `~/.config/<App>`).
fn desktop_support_dirs(home: &Path, dir_name: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mac = home.join("Library/Application Support").join(dir_name);
    if mac.exists() {
        dirs.push(mac);
    }
    let xdg = home.join(".config").join(dir_name);
    if xdg.exists() {
        dirs.push(xdg);
    }
    dirs
}

/// Surface existing `.agentdiet-backups` folders so users never wonder why free space hasn't jumped yet.
fn maybe_push_backup_finding(
    findings: &mut Vec<Finding>,
    provider_id: &str,
    display_name: &str,
    backup_root: PathBuf,
) {
    if !backup_root.exists() {
        return;
    }
    let bytes = dir_physical_bytes(&backup_root);
    if bytes >= 5 * 1024 * 1024 {
        findings.push(Finding {
            id: format!("{provider_id}:agentdiet_backups"),
            provider: provider_id.into(),
            label: format!("AgentDiet {display_name} Backups (Purge in Time Machine)"),
            path: backup_root,
            physical_bytes: bytes,
            tier: SafetyTier::Review,
            action: ActionKind::NeverDelete,
            reason: format!(
                "Safety backups from previous AgentDiet runs. Open {display_name} to verify chats, then purge in Time Machine or `agentdiet purge-backup` to reclaim disk space."
            ),
            evidence: vec!["Purgeable in Time Machine tab once verified".into()],
        });
    }
}

/// Audit Claude Code & Claude Desktop storage.
pub fn audit_claude(home: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();
    let claude_dir = home.join(".claude");
    if claude_dir.exists() {
        for (sub, label) in [
            ("projects", "Claude Code Sessions (Session-Sacred)"),
            ("sessions", "Claude Code Sessions Dir (Session-Sacred)"),
        ] {
            let p = claude_dir.join(sub);
            if p.exists() {
                let bytes = dir_physical_bytes(&p);
                if bytes > 0 {
                    let is_projects = sub == "projects";
                    let mut evidence = vec!["Protected by Session-Sacred hard guard".into()];
                    if is_projects {
                        let (jsonl_cnt, _) = count_ext_bytes(&p, "jsonl");
                        evidence.insert(0, format!("{jsonl_cnt} .jsonl session files"));
                    }
                    findings.push(Finding {
                        id: format!("claude:{sub}"),
                        provider: "claude".into(),
                        label: label.into(),
                        path: p,
                        physical_bytes: bytes,
                        tier: SafetyTier::Protected,
                        action: if is_projects {
                            ActionKind::CompactSessionMedia
                        } else {
                            ActionKind::NeverDelete
                        },
                        reason: if is_projects {
                            "Local Claude Code transcripts — NEVER deleted. Use `agentdiet compact claude` to losslessly shrink embedded tool/progress screenshots while keeping user-pasted images untouched.".into()
                        } else {
                            "Local Claude Code transcripts — NEVER deleted.".into()
                        },
                        evidence,
                    });
                }
            }
        }

        for sub in ["shell-snapshots", "statsig"] {
            let p = claude_dir.join(sub);
            if p.exists() {
                let bytes = dir_physical_bytes(&p);
                if bytes >= 1024 * 1024 {
                    findings.push(Finding {
                        id: format!("claude:{sub}"),
                        provider: "claude".into(),
                        label: format!("Claude Code Rebuildable Cache ({sub})"),
                        path: p,
                        physical_bytes: bytes,
                        tier: SafetyTier::Safe,
                        action: ActionKind::TrashPath,
                        reason: "Regenerated automatically on next CLI startup.".into(),
                        evidence: vec!["Rebuildable CLI cache".into()],
                    });
                }
            }
        }
        maybe_push_backup_finding(
            &mut findings,
            "claude",
            "Claude Code",
            claude_dir.join(".agentdiet-backups"),
        );
    }

    let claude_mem = home.join(".claude-mem");
    if claude_mem.exists() {
        let bytes = dir_physical_bytes(&claude_mem);
        if bytes > 0 {
            findings.push(Finding {
                id: "claude:claude-mem".into(),
                provider: "claude".into(),
                label: "Claude Memory Store (Session-Sacred)".into(),
                path: claude_mem,
                physical_bytes: bytes,
                tier: SafetyTier::Protected,
                action: ActionKind::NeverDelete,
                reason: "Persistent Claude memory — NEVER deleted.".into(),
                evidence: vec!["Protected by Session-Sacred hard guard".into()],
            });
        }
    }

    for app_support in desktop_support_dirs(home, "Claude") {
        let vm_bundles = app_support.join("vm_bundles");
        if vm_bundles.exists() {
            let bytes = dir_physical_bytes(&vm_bundles);
            if bytes >= 50 * 1024 * 1024 {
                findings.push(Finding {
                    id: "claude:vm_bundles".into(),
                    provider: "claude".into(),
                    label: "Claude Desktop VM Bundles".into(),
                    path: vm_bundles,
                    physical_bytes: bytes,
                    tier: SafetyTier::Review,
                    action: ActionKind::TrashPath,
                    reason: "Local sandbox VM image for Claude Desktop; re-downloads if needed.".into(),
                    evidence: vec!["Desktop sandbox VM".into()],
                });
            }
        }
        for cache_sub in ["Cache", "Code Cache", "GPUCache"] {
            let p = app_support.join(cache_sub);
            if p.exists() {
                let bytes = dir_physical_bytes(&p);
                if bytes >= 20 * 1024 * 1024 {
                    findings.push(Finding {
                        id: format!("claude:desktop_{cache_sub}"),
                        provider: "claude".into(),
                        label: format!("Claude Desktop {cache_sub}"),
                        path: p,
                        physical_bytes: bytes,
                        tier: SafetyTier::Safe,
                        action: ActionKind::TrashPath,
                        reason: "Electron runtime cache; quit Claude Desktop before cleaning.".into(),
                        evidence: vec!["Electron cache".into()],
                    });
                }
            }
        }
    }

    findings
}

/// Audit Antigravity (`~/.gemini/antigravity`) storage.
pub fn audit_antigravity(home: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();
    let ag_dir = home.join(".gemini/antigravity");

    if ag_dir.exists() {
        let conv = ag_dir.join("conversations");
        if conv.exists() {
            let bytes = dir_physical_bytes(&conv);
            if bytes > 0 {
                findings.push(Finding {
                    id: "antigravity:conversations".into(),
                    provider: "antigravity".into(),
                    label: "Antigravity Conversations (Session-Sacred)".into(),
                    path: conv,
                    physical_bytes: bytes,
                    tier: SafetyTier::Protected,
                    action: ActionKind::NeverDelete,
                    reason: "Local conversation history — NEVER deleted.".into(),
                    evidence: vec!["Protected by Session-Sacred hard guard".into()],
                });
            }
        }

        let brain = ag_dir.join("brain");
        if brain.exists() {
            let bytes = dir_physical_bytes(&brain);
            if bytes > 0 {
                let (png_cnt, png_bytes) = count_ext_bytes(&brain, "png");
                let (mp4_cnt, mp4_bytes) = count_ext_bytes(&brain, "mp4");
                findings.push(Finding {
                    id: "antigravity:brain".into(),
                    provider: "antigravity".into(),
                    label: "Antigravity Brain & Artifacts (Session-Sacred)".into(),
                    path: brain,
                    physical_bytes: bytes,
                    tier: SafetyTier::Protected,
                    action: ActionKind::CompactSessionMedia,
                    reason: "Conversation artifacts & logs — NEVER deleted; external PNG/MP4 media can be losslessly quantized in-place.".into(),
                    evidence: vec![
                        format!("{png_cnt} .png ({}) + {mp4_cnt} .mp4 ({})", format_bytes(png_bytes), format_bytes(mp4_bytes)),
                        "Protected by Session-Sacred hard guard".into(),
                    ],
                });
            }
        }

        // Inspect each child of `scratch/` individually so active not-git experiments (e.g. digital-human) are clearly flagged!
        let scratch = ag_dir.join("scratch");
        if scratch.exists() {
            if let Ok(rd) = fs::read_dir(&scratch) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    let bytes = dir_physical_bytes(&p);
                    if bytes >= 50 * 1024 * 1024 {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        let is_git = p.join(".git").exists();
                        let age = mtime_days_ago(&p).unwrap_or(0);
                        findings.push(Finding {
                            id: format!("antigravity:scratch:{name}"),
                            provider: "antigravity".into(),
                            label: format!("Antigravity Scratch: {name}"),
                            path: p,
                            physical_bytes: bytes,
                            tier: SafetyTier::Review,
                            action: ActionKind::TrashPath,
                            reason: if !is_git && age <= 7 {
                                "RECENT non-git experiment in scratch — do NOT blind-delete; review first!".into()
                            } else {
                                "Temporary scratch directory; confirm no unpushed work before trashing.".into()
                            },
                            evidence: vec![
                                if is_git { "git repo".into() } else { "NOT a git repo".into() },
                                format!("last modified {age}d ago"),
                            ],
                        });
                    }
                }
            }
        }
        maybe_push_backup_finding(
            &mut findings,
            "antigravity",
            "Antigravity",
            ag_dir.join(".agentdiet-backups"),
        );
    }

    for ag_app_support in desktop_support_dirs(home, "Antigravity") {
        findings.extend(audit_vscode_support_dir(
            "antigravity",
            "Antigravity",
            &ag_app_support,
            "agentdiet compact antigravity --include-sqlite --apply",
        ));
    }

    let ag_dot_ext = home.join(".antigravity/extensions");
    if ag_dot_ext.exists() {
        let bytes = dir_physical_bytes(&ag_dot_ext);
        if bytes >= 50 * 1024 * 1024 {
            findings.push(Finding {
                id: "antigravity:extensions".into(),
                provider: "antigravity".into(),
                label: "Antigravity IDE Extensions".into(),
                path: ag_dot_ext,
                physical_bytes: bytes,
                tier: SafetyTier::Review,
                action: ActionKind::NeverDelete,
                reason: "Installed Antigravity extensions; uninstall unused extensions from inside Antigravity.".into(),
                evidence: vec!["IDE extensions directory".into()],
            });
        }
    }

    let updater = home.join("Library/Caches/antigravity-updater");
    if updater.exists() {
        let bytes = dir_physical_bytes(&updater);
        if bytes >= 10 * 1024 * 1024 {
            findings.push(Finding {
                id: "antigravity:updater".into(),
                provider: "antigravity".into(),
                label: "Antigravity Updater Cache".into(),
                path: updater,
                physical_bytes: bytes,
                tier: SafetyTier::Safe,
                action: ActionKind::TrashPath,
                reason: "Downloaded app update packages; clean when app is idle.".into(),
                evidence: vec!["Updater download cache".into()],
            });
        }
    }

    findings
}

/// Shared read-only auditor for VS Code-fork AI IDEs (Cursor / Antigravity / Windsurf / Trae / Kiro).
fn audit_vscode_support_dir(
    provider_id: &str,
    display_name: &str,
    app_support: &Path,
    vacuum_cmd: &str,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    let state_db = app_support.join("User/globalStorage/state.vscdb");
    if state_db.exists() {
        let bytes = dir_physical_bytes(&state_db);
        if bytes > 0 {
            let mut evidence = vec![format!("Global {display_name} SQLite state (state.vscdb)")];
            if let Ok(conn) = Connection::open_with_flags(
                &state_db,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            ) {
                let page_sz: u64 = conn.query_row("PRAGMA page_size", [], |r| r.get(0)).unwrap_or(4096);
                let pages: u64 = conn.query_row("PRAGMA page_count", [], |r| r.get(0)).unwrap_or(0);
                let free: u64 = conn.query_row("PRAGMA freelist_count", [], |r| r.get(0)).unwrap_or(0);
                evidence.push(format!(
                    "pages={pages}, reclaimable freelist via VACUUM={}",
                    format_bytes(free * page_sz)
                ));
            }
            findings.push(Finding {
                id: format!("{provider_id}:state_vscdb"),
                provider: provider_id.into(),
                label: format!("{display_name} Global State DB (Session-Sacred)"),
                path: state_db,
                physical_bytes: bytes,
                tier: SafetyTier::Protected,
                action: ActionKind::VacuumSqlite,
                reason: format!(
                    "Contains {display_name} agent/chat histories — NEVER deleted; quit {display_name} and run `{vacuum_cmd}` to reclaim bloat."
                ),
                evidence,
            });
        }
    }

    let ws_storage = app_support.join("User/workspaceStorage");
    if ws_storage.exists() {
        let bytes = dir_physical_bytes(&ws_storage);
        if bytes >= 20 * 1024 * 1024 {
            findings.push(Finding {
                id: format!("{provider_id}:workspace_storage"),
                provider: provider_id.into(),
                label: format!("{display_name} Workspace Storage (Session-Sacred)"),
                path: ws_storage,
                physical_bytes: bytes,
                tier: SafetyTier::Protected,
                action: ActionKind::NeverDelete,
                reason: format!("Per-workspace {display_name} state & chat indexes — NEVER deleted."),
                evidence: vec!["Protected by Session-Sacred hard guard".into()],
            });
        }
    }

    let stale_backup = app_support.join("User/globalStorage/state.vscdb.backup");
    if stale_backup.exists() {
        let bytes = dir_physical_bytes(&stale_backup);
        if bytes >= 10 * 1024 * 1024 {
            findings.push(Finding {
                id: format!("{provider_id}:state_vscdb_backup"),
                provider: provider_id.into(),
                label: format!("{display_name} Stale state.vscdb.backup"),
                path: stale_backup,
                physical_bytes: bytes,
                tier: SafetyTier::Safe,
                action: ActionKind::TrashPath,
                reason: format!("Legacy duplicate database backup left behind by {display_name}; safe to trash when closed."),
                evidence: vec![format!("Reclaimable via `{vacuum_cmd}` or `clean-safe`")],
            });
        }
    }

    for sub in ["Cache", "CachedData", "Code Cache", "GPUCache", "logs"] {
        let p = app_support.join(sub);
        if p.exists() {
            let bytes = dir_physical_bytes(&p);
            if bytes >= 20 * 1024 * 1024 {
                findings.push(Finding {
                    id: format!("{provider_id}:{}", sub.to_ascii_lowercase().replace(' ', "_")),
                    provider: provider_id.into(),
                    label: format!("{display_name} Electron {sub}"),
                    path: p,
                    physical_bytes: bytes,
                    tier: SafetyTier::Safe,
                    action: ActionKind::TrashPath,
                    reason: format!("Rebuildable {display_name} runtime cache/logs."),
                    evidence: vec![format!("Safe to clean when {display_name} is closed")],
                });
            }
        }
    }

    maybe_push_backup_finding(
        &mut findings,
        provider_id,
        display_name,
        app_support.join("User/globalStorage/.agentdiet-backups"),
    );

    findings
}

/// Audit Cursor IDE storage (`state.vscdb` + Electron caches).
pub fn audit_cursor(home: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();
    for app_support in desktop_support_dirs(home, "Cursor") {
        findings.extend(audit_vscode_support_dir(
            "cursor",
            "Cursor",
            &app_support,
            "agentdiet compact cursor --apply",
        ));
    }
    findings
}

/// Audit WorkBuddy / CodeBuddy local storage (`~/.workbuddy`, `~/.workbuddy-ai`, `~/WorkBuddy`, `CodeBuddyExtension`).
pub fn audit_workbuddy(home: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();

    for (id_suffix, dir_name) in [("dot", ".workbuddy"), ("ai", ".workbuddy-ai")] {
        let root = home.join(dir_name);
        if !root.exists() {
            continue;
        }
        let safe_names = ["logs", "cache", "tmp", "Cache", "Code Cache", "GPUCache"];
        let mut safe_bytes_sum = 0u64;
        for s in safe_names {
            let sp = root.join(s);
            if sp.exists() {
                let bytes = dir_physical_bytes(&sp);
                safe_bytes_sum += bytes;
                if bytes >= 5 * 1024 * 1024 {
                    findings.push(Finding {
                        id: format!("workbuddy:{id_suffix}:{}", s.to_ascii_lowercase().replace(' ', "_")),
                        provider: "workbuddy".into(),
                        label: format!("WorkBuddy {s} Cache"),
                        path: sp,
                        physical_bytes: bytes,
                        tier: SafetyTier::Safe,
                        action: ActionKind::TrashPath,
                        reason: "Rebuildable WorkBuddy cache/logs.".into(),
                        evidence: vec!["Safe to move to Trash when WorkBuddy is idle".into()],
                    });
                }
            }
        }
        let total = dir_physical_bytes(&root);
        let protected = total.saturating_sub(safe_bytes_sum);
        if protected > 0 {
            findings.push(Finding {
                id: format!("workbuddy:{id_suffix}:data"),
                provider: "workbuddy".into(),
                label: format!("WorkBuddy Local Data ({dir_name}) (Session-Sacred)"),
                path: root,
                physical_bytes: protected,
                tier: SafetyTier::Protected,
                action: ActionKind::NeverDelete,
                reason: "WorkBuddy conversations, memory, and database records — NEVER deleted.".into(),
                evidence: vec!["Protected by Session-Sacred hard guard".into()],
            });
        }
    }

    let wb_ws = home.join("WorkBuddy");
    if wb_ws.exists() {
        let bytes = dir_physical_bytes(&wb_ws);
        if bytes > 0 {
            findings.push(Finding {
                id: "workbuddy:workspace".into(),
                provider: "workbuddy".into(),
                label: "WorkBuddy Task Workspaces (~/WorkBuddy) (Session-Sacred)".into(),
                path: wb_ws,
                physical_bytes: bytes,
                tier: SafetyTier::Protected,
                action: ActionKind::NeverDelete,
                reason: "User task outputs & workspaces created by WorkBuddy — NEVER deleted.".into(),
                evidence: vec!["User workspace output".into()],
            });
        }
    }

    let cb_ext = home.join("Library/Application Support/CodeBuddyExtension");
    if cb_ext.exists() {
        let bytes = dir_physical_bytes(&cb_ext);
        if bytes > 0 {
            findings.push(Finding {
                id: "workbuddy:codebuddy_ext".into(),
                provider: "workbuddy".into(),
                label: "CodeBuddy Extension Data (Session-Sacred)".into(),
                path: cb_ext,
                physical_bytes: bytes,
                tier: SafetyTier::Protected,
                action: ActionKind::NeverDelete,
                reason: "CodeBuddy / WorkBuddy extension state & histories — NEVER deleted.".into(),
                evidence: vec!["Protected by Session-Sacred hard guard".into()],
            });
        }
    }

    let wb_app = home.join("Library/Application Support/WorkBuddy");
    if wb_app.exists() {
        for sub in ["Cache", "CachedData", "Code Cache", "GPUCache", "logs"] {
            let p = wb_app.join(sub);
            if p.exists() {
                let bytes = dir_physical_bytes(&p);
                if bytes >= 10 * 1024 * 1024 {
                    findings.push(Finding {
                        id: format!("workbuddy:app_{}", sub.to_ascii_lowercase().replace(' ', "_")),
                        provider: "workbuddy".into(),
                        label: format!("WorkBuddy Electron {sub}"),
                        path: p,
                        physical_bytes: bytes,
                        tier: SafetyTier::Safe,
                        action: ActionKind::TrashPath,
                        reason: "Rebuildable WorkBuddy desktop runtime cache.".into(),
                        evidence: vec!["Electron cache".into()],
                    });
                }
            }
        }
    }

    findings
}

/// Audit OpenClaw (`~/.openclaw`), Qoder (`~/.qoder-cn` / `~/.qoder`), VS Code AI IDEs
/// (Windsurf / Trae / Kiro), Cline / Roo Code, OpenCode, and Cherry Studio.
pub fn audit_more_agents(home: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();

    // 1. OpenClaw (~/.openclaw)
    let openclaw = home.join(".openclaw");
    if openclaw.exists() {
        for (sub, label) in [
            ("agents", "OpenClaw Agent Sessions (Session-Sacred)"),
            ("memory", "OpenClaw Memory Store (Session-Sacred)"),
            ("workspace", "OpenClaw Workspace (Session-Sacred)"),
        ] {
            let p = openclaw.join(sub);
            if p.exists() {
                let bytes = dir_physical_bytes(&p);
                if bytes > 0 {
                    findings.push(Finding {
                        id: format!("openclaw:{sub}"),
                        provider: "openclaw".into(),
                        label: label.into(),
                        path: p,
                        physical_bytes: bytes,
                        tier: SafetyTier::Protected,
                        action: ActionKind::NeverDelete,
                        reason: "OpenClaw agent conversations & memory — NEVER deleted.".into(),
                        evidence: vec!["Protected by Session-Sacred hard guard".into()],
                    });
                }
            }
        }
        for (sub, label) in [
            ("logs", "OpenClaw Logs"),
            ("browser", "OpenClaw Browser Profile Cache"),
        ] {
            let p = openclaw.join(sub);
            if p.exists() {
                let bytes = dir_physical_bytes(&p);
                if bytes >= 10 * 1024 * 1024 {
                    findings.push(Finding {
                        id: format!("openclaw:{sub}"),
                        provider: "openclaw".into(),
                        label: label.into(),
                        path: p,
                        physical_bytes: bytes,
                        tier: SafetyTier::Safe,
                        action: ActionKind::TrashPath,
                        reason: "Rebuildable OpenClaw logs/browser runtime cache.".into(),
                        evidence: vec!["Safe to move to Trash when OpenClaw is idle".into()],
                    });
                }
            }
        }
    }

    // 2. Qoder (~/.qoder-cn, ~/.qoder, ~/Library/Caches/QoderCN)
    for (suffix, dir_name) in [("cn", ".qoder-cn"), ("global", ".qoder")] {
        let qroot = home.join(dir_name);
        if !qroot.exists() {
            continue;
        }
        for sub in ["sessions", "session-env"] {
            let p = qroot.join(sub);
            if p.exists() {
                let bytes = dir_physical_bytes(&p);
                if bytes > 0 {
                    findings.push(Finding {
                        id: format!("qoder:{suffix}:{sub}"),
                        provider: "qoder".into(),
                        label: format!("Qoder Sessions ({dir_name}/{sub}) (Session-Sacred)"),
                        path: p,
                        physical_bytes: bytes,
                        tier: SafetyTier::Protected,
                        action: ActionKind::NeverDelete,
                        reason: "Qoder local session state — NEVER deleted.".into(),
                        evidence: vec!["Protected by Session-Sacred hard guard".into()],
                    });
                }
            }
        }
        let shared = qroot.join("shared_client");
        if shared.exists() {
            let bytes = dir_physical_bytes(&shared);
            if bytes >= 50 * 1024 * 1024 {
                findings.push(Finding {
                    id: format!("qoder:{suffix}:shared_client"),
                    provider: "qoder".into(),
                    label: "Qoder Local Runtime Client".into(),
                    path: shared,
                    physical_bytes: bytes,
                    tier: SafetyTier::Review,
                    action: ActionKind::NeverDelete,
                    reason: "Qoder runtime binaries; managed by Qoder itself.".into(),
                    evidence: vec!["Runtime client bundle".into()],
                });
            }
        }
    }
    for cache_name in ["QoderCN", "Qoder"] {
        let p = home.join("Library/Caches").join(cache_name);
        if p.exists() {
            let bytes = dir_physical_bytes(&p);
            if bytes >= 10 * 1024 * 1024 {
                findings.push(Finding {
                    id: format!("qoder:cache_{}", cache_name.to_ascii_lowercase()),
                    provider: "qoder".into(),
                    label: format!("Qoder Cache ({cache_name})"),
                    path: p,
                    physical_bytes: bytes,
                    tier: SafetyTier::Safe,
                    action: ActionKind::TrashPath,
                    reason: "Rebuildable Qoder cache.".into(),
                    evidence: vec!["Safe to move to Trash".into()],
                });
            }
        }
    }

    // 3. VS Code-fork AI IDEs (Windsurf, Trae, Kiro) — full SQLite VACUUM + Electron cache audit (macOS + Linux)
    for (id, name, dir_name) in [
        ("windsurf", "Windsurf", "Windsurf"),
        ("trae", "Trae", "Trae"),
        ("kiro", "Kiro", "Kiro"),
    ] {
        for app_support in desktop_support_dirs(home, dir_name) {
            findings.extend(audit_vscode_support_dir(
                id,
                name,
                &app_support,
                &format!("agentdiet compact {id} --apply"),
            ));
        }
    }

    // 4. Cline & Roo Code extension task histories inside VS Code / Cursor / Windsurf / Trae / Antigravity
    for host in ["Code", "Cursor", "Windsurf", "Trae", "Antigravity"] {
        for host_dir in desktop_support_dirs(home, host) {
            let gs = host_dir.join("User/globalStorage");
            for (ext_id, prov, label) in [
                ("saoudrizwan.claude-dev/tasks", "cline", "Cline Task Histories"),
                ("rooveterinaryinc.roo-cline/tasks", "roo-code", "Roo Code Task Histories"),
            ] {
                let p = gs.join(ext_id);
                if p.exists() {
                    let bytes = dir_physical_bytes(&p);
                    if bytes > 0 {
                        findings.push(Finding {
                            id: format!("{prov}:{}:tasks", host.to_ascii_lowercase()),
                            provider: prov.into(),
                            label: format!("{label} in {host} (Session-Sacred)"),
                            path: p,
                            physical_bytes: bytes,
                            tier: SafetyTier::Protected,
                            action: ActionKind::NeverDelete,
                            reason: "Local Cline/Roo conversation task logs — NEVER deleted.".into(),
                            evidence: vec!["Protected by Session-Sacred hard guard".into()],
                        });
                    }
                }
            }
        }
    }

    // 5. OpenCode (~/.local/share/opencode & ~/.opencode)
    for (suffix, rel) in [("share", ".local/share/opencode"), ("dot", ".opencode")] {
        let p = home.join(rel);
        if p.exists() {
            let bytes = dir_physical_bytes(&p);
            if bytes > 0 {
                findings.push(Finding {
                    id: format!("opencode:{suffix}"),
                    provider: "opencode".into(),
                    label: format!("OpenCode Sessions ({rel}) (Session-Sacred)"),
                    path: p,
                    physical_bytes: bytes,
                    tier: SafetyTier::Protected,
                    action: ActionKind::NeverDelete,
                    reason: "OpenCode local conversation storage — NEVER deleted.".into(),
                    evidence: vec!["Protected by Session-Sacred hard guard".into()],
                });
            }
        }
    }

    // 6. Cherry Studio (macOS Application Support + Linux ~/.config/CherryStudio)
    for cherry in desktop_support_dirs(home, "CherryStudio") {
        let mut safe_sum = 0u64;
        for sub in ["Cache", "Code Cache", "GPUCache", "logs"] {
            let sp = cherry.join(sub);
            if sp.exists() {
                let bytes = dir_physical_bytes(&sp);
                safe_sum += bytes;
                if bytes >= 20 * 1024 * 1024 {
                    findings.push(Finding {
                        id: format!("cherrystudio:{}", sub.to_ascii_lowercase().replace(' ', "_")),
                        provider: "cherrystudio".into(),
                        label: format!("Cherry Studio {sub}"),
                        path: sp,
                        physical_bytes: bytes,
                        tier: SafetyTier::Safe,
                        action: ActionKind::TrashPath,
                        reason: "Rebuildable Cherry Studio Electron cache.".into(),
                        evidence: vec!["Electron cache".into()],
                    });
                }
            }
        }
        let protected = dir_physical_bytes(&cherry).saturating_sub(safe_sum);
        if protected > 0 {
            findings.push(Finding {
                id: "cherrystudio:data".into(),
                provider: "cherrystudio".into(),
                label: "Cherry Studio Conversations & Knowledge Base (Session-Sacred)".into(),
                path: cherry,
                physical_bytes: protected,
                tier: SafetyTier::Protected,
                action: ActionKind::NeverDelete,
                reason: "Cherry Studio local chats & IndexedDB — NEVER deleted.".into(),
                evidence: vec!["Protected by Session-Sacred hard guard".into()],
            });
        }
    }

    findings
}

/// Audit local AI model caches (HuggingFace, Ollama, LM Studio, Playwright/Puppeteer).
pub fn audit_ai_caches(home: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();
    let review_dirs = [
        ("models:huggingface", "HuggingFace Model Cache", home.join(".cache/huggingface"), "Downloaded HF model weights/datasets."),
        ("models:ollama", "Ollama Local Models", home.join(".ollama"), "Local Ollama LLM weights."),
        ("models:lmstudio", "LM Studio Models", home.join(".lmstudio"), "Local LM Studio GGUF/MLX weights."),
        ("agent:playwright", "Playwright Browser Binaries", home.join("Library/Caches/ms-playwright"), "Downloaded Chromium/WebKit binaries for browser agents."),
        ("agent:playwright_xdg", "Playwright Browser Binaries", home.join(".cache/ms-playwright"), "Downloaded Chromium/WebKit binaries for browser agents."),
        ("agent:puppeteer", "Puppeteer Browser Binaries", home.join(".cache/puppeteer"), "Downloaded Chromium binaries for Puppeteer."),
    ];

    for (id, label, path, reason) in review_dirs {
        if path.exists() {
            let bytes = dir_physical_bytes(&path);
            if bytes >= 50 * 1024 * 1024 {
                findings.push(Finding {
                    id: id.into(),
                    provider: "ai-caches".into(),
                    label: label.into(),
                    path,
                    physical_bytes: bytes,
                    tier: SafetyTier::Review,
                    action: ActionKind::TrashPath,
                    reason: reason.into(),
                    evidence: vec!["Re-downloadable large AI asset cache".into()],
                });
            }
        }
    }

    let safe_pkg_dirs = [
        ("pkg:uv", "uv Python Package Cache", home.join(".cache/uv"), "Run `uv cache clean` to safely reclaim."),
        ("pkg:npm", "npm Package Cache", home.join(".npm"), "Run `npm cache clean --force` to safely reclaim."),
    ];
    for (id, label, path, reason) in safe_pkg_dirs {
        if path.exists() {
            let bytes = dir_physical_bytes(&path);
            if bytes >= 50 * 1024 * 1024 {
                findings.push(Finding {
                    id: id.into(),
                    provider: "pkg-caches".into(),
                    label: label.into(),
                    path,
                    physical_bytes: bytes,
                    tier: SafetyTier::Safe,
                    action: ActionKind::OfficialCommand,
                    reason: reason.into(),
                    evidence: vec!["Official package manager cache".into()],
                });
            }
        }
    }

    findings
}

/// Semantically audit linked git worktrees under `roots` (depth <= 3).
/// Classifies PRUNABLE and CLEAN+PUSHED worktrees as Safe; DIRTY or unpushed as Review.
pub fn audit_worktrees(roots: &[PathBuf]) -> Vec<WorktreeFinding> {
    let mut results = Vec::new();
    let mut visited_repos = std::collections::HashSet::new();

    for root in roots {
        if !root.exists() {
            continue;
        }
        for entry in WalkDir::new(root)
            .max_depth(3)
            .follow_links(false)
            .into_iter()
            .flatten()
        {
            if !entry.file_type().is_dir() {
                continue;
            }
            let repo = entry.path();
            // Only treat real main `.git` directories (not worktree `.git` pointer files) as roots
            if !repo.join(".git").is_dir() {
                continue;
            }
            if !visited_repos.insert(repo.to_path_buf()) {
                continue;
            }

            let Ok(out) = Command::new("git")
                .args(["-C", &repo.to_string_lossy(), "worktree", "list", "--porcelain"])
                .output()
            else {
                continue;
            };
            if !out.status.success() {
                continue;
            }

            let text = String::from_utf8_lossy(&out.stdout);
            let blocks = parse_worktree_porcelain(&text);
            // Skip index 0 (main worktree)
            for wt in blocks.into_iter().skip(1) {
                let wt_path = PathBuf::from(&wt.path);
                let exists = wt_path.exists();
                let physical_bytes = if exists { dir_physical_bytes(&wt_path) } else { 0 };
                let (dirty_files, ahead_commits) = if exists {
                    inspect_git_worktree_state(&wt_path)
                } else {
                    (0, None)
                };

                let (tier, reason) = if wt.prunable && !exists {
                    (
                        SafetyTier::Safe,
                        "Prunable stale worktree metadata (directory already gone); run `git worktree prune`.".into(),
                    )
                } else if dirty_files == 0 && ahead_commits == Some(0) {
                    (
                        SafetyTier::Safe,
                        "Clean worktree with 0 unpushed commits; safe to remove via `git worktree remove`.".into(),
                    )
                } else if dirty_files > 0 {
                    (
                        SafetyTier::Review,
                        format!("DIRTY worktree ({dirty_files} uncommitted/untracked files) — DO NOT auto-delete."),
                    )
                } else {
                    (
                        SafetyTier::Review,
                        "No upstream tracking branch or has unpushed commits — review before removing.".into(),
                    )
                };

                results.push(WorktreeFinding {
                    repo_path: repo.to_path_buf(),
                    worktree_path: wt_path,
                    branch: wt.branch,
                    prunable: wt.prunable,
                    dirty_files,
                    ahead_commits,
                    physical_bytes,
                    tier,
                    reason,
                });
            }
        }
    }

    results.sort_by(|a, b| b.physical_bytes.cmp(&a.physical_bytes));
    results
}

#[derive(Default)]
struct RawWorktree {
    path: String,
    branch: String,
    prunable: bool,
}

fn parse_worktree_porcelain(text: &str) -> Vec<RawWorktree> {
    let mut out = Vec::new();
    let mut cur: Option<RawWorktree> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if let Some(w) = cur.take() {
                out.push(w);
            }
            continue;
        }
        if let Some(p) = trimmed.strip_prefix("worktree ") {
            if let Some(w) = cur.take() {
                out.push(w);
            }
            cur = Some(RawWorktree {
                path: p.to_string(),
                branch: "(detached)".to_string(),
                prunable: false,
            });
        } else if let Some(b) = trimmed.strip_prefix("branch ") {
            if let Some(w) = cur.as_mut() {
                w.branch = b.strip_prefix("refs/heads/").unwrap_or(b).to_string();
            }
        } else if trimmed.starts_with("prunable") {
            if let Some(w) = cur.as_mut() {
                w.prunable = true;
            }
        }
    }
    if let Some(w) = cur {
        out.push(w);
    }
    out
}

fn inspect_git_worktree_state(wt_path: &Path) -> (usize, Option<usize>) {
    let dirty = Command::new("git")
        .args(["-C", &wt_path.to_string_lossy(), "status", "--porcelain"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count()
        })
        .unwrap_or(1);

    let ahead = Command::new("git")
        .args([
            "-C",
            &wt_path.to_string_lossy(),
            "rev-list",
            "--count",
            "@{u}..HEAD",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<usize>().ok());

    (dirty, ahead)
}

fn count_ext_bytes(root: &Path, ext: &str) -> (usize, u64) {
    let mut cnt = 0;
    let mut bytes = 0;
    for entry in WalkDir::new(root).follow_links(false).into_iter().flatten() {
        if entry.file_type().is_file()
            && entry
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case(ext))
                .unwrap_or(false)
        {
            cnt += 1;
            bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
        }
    }
    (cnt, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_dirty_vs_prunable_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("demo-repo");
        fs::create_dir_all(&repo).unwrap();
        assert!(Command::new("git").args(["init", "-q"]).current_dir(&repo).status().unwrap().success());
        assert!(Command::new("git").args(["config", "user.email", "test@example.com"]).current_dir(&repo).status().unwrap().success());
        assert!(Command::new("git").args(["config", "user.name", "Tester"]).current_dir(&repo).status().unwrap().success());
        fs::write(repo.join("README.md"), "hi\n").unwrap();
        assert!(Command::new("git").args(["add", "."]).current_dir(&repo).status().unwrap().success());
        assert!(Command::new("git").args(["commit", "-q", "-m", "init"]).current_dir(&repo).status().unwrap().success());

        let wt_dirty = dir.path().join("wt-dirty");
        assert!(Command::new("git")
            .args(["worktree", "add", "-q", "-b", "feat/dirty", &wt_dirty.to_string_lossy()])
            .current_dir(&repo)
            .status()
            .unwrap()
            .success());
        fs::write(wt_dirty.join("uncommitted.txt"), "wip").unwrap();

        let found = audit_worktrees(&[dir.path().to_path_buf()]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].dirty_files, 1);
        assert_eq!(found[0].tier, SafetyTier::Review);
    }
}
