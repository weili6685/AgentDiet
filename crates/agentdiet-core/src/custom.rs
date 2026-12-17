use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::protocol::{ActionKind, Finding, SafetyTier};
use crate::scanner::dir_physical_bytes;

/// Optional user-defined AI Agent provider configuration stored at `~/.config/agentdiet/providers.json`.
/// Allows extending AgentDiet to ANY new/internal AI coding agent without waiting for a release.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CustomProvidersConfig {
    #[serde(default)]
    pub providers: Vec<CustomProviderSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomProviderSpec {
    /// Short identifier, e.g. `"my-agent"`.
    pub id: String,
    /// Display name, e.g. `"My Custom Agent"`.
    pub name: String,
    /// Session / memory / DB paths locked by Session-Sacred hard guard (never deleted).
    #[serde(default)]
    pub protected_paths: Vec<String>,
    /// Rebuildable cache / log directories safe to move to OS Trash.
    #[serde(default)]
    pub safe_cache_paths: Vec<String>,
    /// Large model/artifact directories flagged for human review.
    #[serde(default)]
    pub review_paths: Vec<String>,
}

pub fn custom_config_path(home: &Path) -> PathBuf {
    home.join(".config/agentdiet/providers.json")
}

pub fn expand_tilde(home: &Path, raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/") {
        home.join(rest)
    } else if raw == "~" {
        home.to_path_buf()
    } else {
        PathBuf::from(raw)
    }
}

pub fn load_custom_config(home: &Path) -> Option<CustomProvidersConfig> {
    let p = custom_config_path(home);
    if !p.exists() {
        return None;
    }
    let raw = fs::read_to_string(&p).ok()?;
    serde_json::from_str::<CustomProvidersConfig>(&raw).ok()
}

/// Check whether `norm_lowercase_path` falls under any user-configured `protected_paths`.
pub fn is_custom_protected(norm_lowercase_path: &str) -> bool {
    let Ok(home_str) = std::env::var("HOME") else {
        return false;
    };
    let home = PathBuf::from(home_str);
    let Some(cfg) = load_custom_config(&home) else {
        return false;
    };
    for spec in &cfg.providers {
        for raw in &spec.protected_paths {
            let expanded = expand_tilde(&home, raw)
                .to_string_lossy()
                .replace('\\', "/")
                .to_ascii_lowercase();
            let trimmed = expanded.trim_end_matches('/');
            if !trimmed.is_empty()
                && (norm_lowercase_path == trimmed
                    || norm_lowercase_path.starts_with(&format!("{trimmed}/")))
            {
                return true;
            }
        }
    }
    false
}

/// Audit all user-defined custom agents in `~/.config/agentdiet/providers.json`.
pub fn audit_custom_providers(home: &Path) -> Vec<Finding> {
    let Some(cfg) = load_custom_config(home) else {
        return Vec::new();
    };
    let mut findings = Vec::new();

    for spec in cfg.providers {
        for (idx, raw) in spec.protected_paths.iter().enumerate() {
            let p = expand_tilde(home, raw);
            if !p.exists() {
                continue;
            }
            let bytes = dir_physical_bytes(&p);
            if bytes > 0 {
                findings.push(Finding {
                    id: format!("custom:{}:protected:{idx}", spec.id),
                    provider: spec.id.clone(),
                    label: format!("{} Sessions (Session-Sacred)", spec.name),
                    path: p,
                    physical_bytes: bytes,
                    tier: SafetyTier::Protected,
                    action: ActionKind::NeverDelete,
                    reason: "User-configured Session-Sacred agent path — NEVER deleted.".into(),
                    evidence: vec!["Defined in ~/.config/agentdiet/providers.json".into()],
                });
            }
        }

        for (idx, raw) in spec.safe_cache_paths.iter().enumerate() {
            let p = expand_tilde(home, raw);
            if !p.exists() {
                continue;
            }
            let bytes = dir_physical_bytes(&p);
            if bytes >= 1024 * 1024 {
                findings.push(Finding {
                    id: format!("custom:{}:safe:{idx}", spec.id),
                    provider: spec.id.clone(),
                    label: format!("{} Cache", spec.name),
                    path: p,
                    physical_bytes: bytes,
                    tier: SafetyTier::Safe,
                    action: ActionKind::TrashPath,
                    reason: "User-configured rebuildable cache directory.".into(),
                    evidence: vec!["Defined in ~/.config/agentdiet/providers.json".into()],
                });
            }
        }

        for (idx, raw) in spec.review_paths.iter().enumerate() {
            let p = expand_tilde(home, raw);
            if !p.exists() {
                continue;
            }
            let bytes = dir_physical_bytes(&p);
            if bytes >= 10 * 1024 * 1024 {
                findings.push(Finding {
                    id: format!("custom:{}:review:{idx}", spec.id),
                    provider: spec.id.clone(),
                    label: format!("{} Data (Review)", spec.name),
                    path: p,
                    physical_bytes: bytes,
                    tier: SafetyTier::Review,
                    action: ActionKind::TrashPath,
                    reason: "User-configured review directory; confirm before cleaning.".into(),
                    evidence: vec!["Defined in ~/.config/agentdiet/providers.json".into()],
                });
            }
        }
    }

    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_and_audits_custom_provider_config() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let cfg_dir = home.join(".config/agentdiet");
        fs::create_dir_all(&cfg_dir).unwrap();

        let sess = home.join(".acme-agent/sessions");
        let logs = home.join(".acme-agent/logs");
        fs::create_dir_all(&sess).unwrap();
        fs::create_dir_all(&logs).unwrap();
        fs::write(sess.join("chat.jsonl"), vec![b'a'; 64 * 1024]).unwrap();
        fs::write(logs.join("run.log"), vec![b'b'; 2 * 1024 * 1024]).unwrap();

        let cfg = CustomProvidersConfig {
            providers: vec![CustomProviderSpec {
                id: "acme-agent".into(),
                name: "Acme Agent".into(),
                protected_paths: vec!["~/.acme-agent/sessions".into()],
                safe_cache_paths: vec!["~/.acme-agent/logs".into()],
                review_paths: vec![],
            }],
        };
        fs::write(
            custom_config_path(home),
            serde_json::to_vec_pretty(&cfg).unwrap(),
        )
        .unwrap();

        let findings = audit_custom_providers(home);
        assert_eq!(findings.len(), 2);
        assert!(findings.iter().any(|f| f.tier == SafetyTier::Protected && f.provider == "acme-agent"));
        assert!(findings.iter().any(|f| f.tier == SafetyTier::Safe && f.provider == "acme-agent"));
    }
}
