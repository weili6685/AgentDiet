pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod cursor;
pub mod custom;
pub mod guard;
pub mod protocol;
pub mod providers;
pub mod scanner;
pub mod transcode;

use chrono::Utc;
use std::path::{Path, PathBuf};

use crate::protocol::{AuditReport, SafetyTier};

/// Default code roots scanned for linked git worktrees.
pub fn default_worktree_roots(home: &Path) -> Vec<PathBuf> {
    [
        "vibe-code",
        "xcode",
        "code",
        "projects",
        "workspace",
        "dev",
        "Developer",
        "work",
    ]
    .iter()
    .map(|name| home.join(name))
    .filter(|p| p.exists())
    .collect()
}

/// Run a complete read-only Session-Sacred audit across AI Agents and git worktrees.
pub fn run_audit(home: &Path, extra_worktree_roots: &[PathBuf]) -> AuditReport {
    let mut findings = Vec::new();
    findings.extend(codex::audit_codex(home));
    findings.extend(providers::audit_claude(home));
    findings.extend(providers::audit_antigravity(home));
    findings.extend(providers::audit_cursor(home));
    findings.extend(providers::audit_workbuddy(home));
    findings.extend(providers::audit_more_agents(home));
    findings.extend(custom::audit_custom_providers(home));
    findings.extend(providers::audit_ai_caches(home));

    findings.sort_by(|a, b| b.physical_bytes.cmp(&a.physical_bytes));

    let mut wt_roots = default_worktree_roots(home);
    wt_roots.extend(extra_worktree_roots.iter().cloned());
    let worktrees = providers::audit_worktrees(&wt_roots);

    let total_protected_bytes: u64 = findings
        .iter()
        .filter(|f| f.tier == SafetyTier::Protected)
        .map(|f| f.physical_bytes)
        .sum();
    let total_safe_bytes: u64 = findings
        .iter()
        .filter(|f| f.tier == SafetyTier::Safe)
        .map(|f| f.physical_bytes)
        .sum::<u64>()
        + worktrees
            .iter()
            .filter(|w| w.tier == SafetyTier::Safe)
            .map(|w| w.physical_bytes)
            .sum::<u64>();
    let total_review_bytes: u64 = findings
        .iter()
        .filter(|f| f.tier == SafetyTier::Review)
        .map(|f| f.physical_bytes)
        .sum::<u64>()
        + worktrees
            .iter()
            .filter(|w| w.tier == SafetyTier::Review)
            .map(|w| w.physical_bytes)
            .sum::<u64>();

    AuditReport {
        schema_version: 1,
        generated_at: Utc::now(),
        home_dir: home.to_path_buf(),
        total_protected_bytes,
        total_safe_bytes,
        total_review_bytes,
        findings,
        worktrees,
    }
}
