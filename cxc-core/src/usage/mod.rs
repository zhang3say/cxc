use std::collections::HashMap;
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::agent::AgentKind;
use crate::config::Env;
use crate::process::tokio_command;

mod agy;
mod codex;
mod grok;

/// 单次 CLI / JSON-RPC 额度查询硬超时。
pub(crate) const USAGE_TIMEOUT: Duration = Duration::from_secs(8);

/// 进程内内存缓存 TTL（60 秒，避免切换 Agent 时频繁拉起子进程）。
const CACHE_TTL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UsageAvailability {
    /// 成功拉取到官方实时额度
    Available,
    /// CLI 存在但用户未官方登录
    NotLoggedIn,
    /// 该 Agent 或当前 CLI 版本不支持非交互额度查询（静默不报错）
    Unsupported,
    /// 临时失败（超时、网络错误、子进程异常）
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UsageWindow {
    /// 窗口标识：如 "5h"、"weekly"、"primary"、"secondary"
    pub window: String,
    /// 展示标签：如 "5h"、"weekly"
    pub label: String,
    /// 剩余百分比（0.0 ~ 100.0，统一口径为「剩余」）
    pub remaining_percent: f64,
    /// 可选重置时间（RFC3339）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UsageGroup {
    /// 分组名（如 "Gemini Models"、"Claude and GPT models"、"Codex"）
    pub name: String,
    pub windows: Vec<UsageWindow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AgentUsageSnapshot {
    pub agent: AgentKind,
    pub env: Env,
    pub availability: UsageAvailability,
    /// 套餐等级（如 "plus"、"pro"），未知时为 None
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// 官方登录账号标识（如邮箱），未知时为 None
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    pub groups: Vec<UsageGroup>,
    /// 仅在 availability == Error 时填充简短原因
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// 拉取时间戳（RFC3339）
    pub fetched_at: String,
}

impl AgentUsageSnapshot {
    pub(crate) fn unsupported(agent: AgentKind, env: Env) -> Self {
        Self {
            agent,
            env,
            availability: UsageAvailability::Unsupported,
            plan: None,
            account: None,
            groups: Vec::new(),
            error: None,
            fetched_at: Utc::now().to_rfc3339(),
        }
    }

    pub(crate) fn not_logged_in(agent: AgentKind, env: Env) -> Self {
        Self {
            agent,
            env,
            availability: UsageAvailability::NotLoggedIn,
            plan: None,
            account: None,
            groups: Vec::new(),
            error: None,
            fetched_at: Utc::now().to_rfc3339(),
        }
    }

    pub(crate) fn error(agent: AgentKind, env: Env, message: impl Into<String>) -> Self {
        Self {
            agent,
            env,
            availability: UsageAvailability::Error,
            plan: None,
            account: None,
            groups: Vec::new(),
            error: Some(message.into()),
            fetched_at: Utc::now().to_rfc3339(),
        }
    }
}

#[derive(Debug, Clone)]
struct CacheEntry {
    snapshot: AgentUsageSnapshot,
    stored_at: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct CacheKey {
    canonical: AgentKind,
    env: Env,
}

/// `Agy` 与 `Antigravity` 共享同一 Google 账号额度池，合并缓存键避免重复调用。
pub(crate) fn canonical_agent(agent: AgentKind) -> AgentKind {
    match agent {
        AgentKind::Antigravity => AgentKind::Agy,
        other => other,
    }
}

fn cache() -> &'static Mutex<HashMap<CacheKey, CacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<CacheKey, CacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cache_get(agent: AgentKind, env: Env, now: Instant) -> Option<AgentUsageSnapshot> {
    let key = CacheKey {
        canonical: canonical_agent(agent),
        env,
    };
    let guard = cache().lock().ok()?;
    let entry = guard.get(&key)?;
    if now.duration_since(entry.stored_at) < CACHE_TTL {
        let mut snapshot = entry.snapshot.clone();
        snapshot.agent = agent;
        return Some(snapshot);
    }
    None
}

fn cache_put(agent: AgentKind, env: Env, snapshot: &AgentUsageSnapshot, now: Instant) {
    let key = CacheKey {
        canonical: canonical_agent(agent),
        env,
    };
    if let Ok(mut guard) = cache().lock() {
        guard.insert(
            key,
            CacheEntry {
                snapshot: snapshot.clone(),
                stored_at: now,
            },
        );
    }
}

#[cfg(test)]
pub(crate) fn clear_cache() {
    if let Ok(mut guard) = cache().lock() {
        guard.clear();
    }
}

/// 查询指定 Agent 在目标环境下的官方账号额度（纯只读、零 Token 消耗、60s 缓存）。
pub async fn get_agent_usage(
    agent: AgentKind,
    env: Env,
    force_refresh: bool,
) -> AgentUsageSnapshot {
    if matches!(
        agent,
        AgentKind::Claude | AgentKind::ClaudeDesktop | AgentKind::OpenCode
    ) {
        return AgentUsageSnapshot::unsupported(agent, env);
    }

    if !force_refresh && let Some(cached) = cache_get(agent, env, Instant::now()) {
        return cached;
    }

    let snapshot = match agent {
        AgentKind::Agy | AgentKind::Antigravity => agy::fetch_usage(agent, env).await,
        AgentKind::Codex => codex::fetch_usage(agent, env).await,
        AgentKind::Grok => grok::fetch_usage(agent, env).await,
        AgentKind::Claude | AgentKind::ClaudeDesktop | AgentKind::OpenCode => {
            AgentUsageSnapshot::unsupported(agent, env)
        }
    };

    cache_put(agent, env, &snapshot, Instant::now());
    snapshot
}

/// 构造跨环境（Windows 原生 / WSL / Linux / macOS）执行的异步子进程命令。
pub(crate) fn build_env_command(env: Env, program: &str, args: &[&str]) -> Command {
    #[cfg(target_os = "windows")]
    {
        if env == Env::Wsl {
            let mut cmd = tokio_command("wsl.exe");
            let mut line = String::from("exec ");
            line.push_str(&shell_escape(program));
            for arg in args {
                line.push(' ');
                line.push_str(&shell_escape(arg));
            }
            cmd.args(["--", "bash", "-lc", &line]);
            cmd
        } else if let Ok(resolved) = which::which(program) {
            let ext = resolved
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "cmd" || ext == "bat" {
                let mut cmd = tokio_command("cmd.exe");
                cmd.arg("/C").arg(&resolved).args(args);
                cmd
            } else {
                let mut cmd = tokio_command(&resolved);
                cmd.args(args);
                cmd
            }
        } else {
            let mut cmd = tokio_command(program);
            cmd.args(args);
            cmd
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        if env == Env::Windows {
            let mut cmd = tokio_command("cmd.exe");
            cmd.arg("/C").arg(program).args(args);
            cmd
        } else {
            let resolved = resolve_unix_binary(program);
            let mut cmd = tokio_command(resolved);
            cmd.args(args);
            cmd
        }
    }
}

#[cfg(target_os = "windows")]
fn shell_escape(arg: &str) -> String {
    if arg
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '='))
    {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

#[cfg(not(target_os = "windows"))]
fn resolve_unix_binary(program: &str) -> std::path::PathBuf {
    if let Ok(path) = which::which(program) {
        return path;
    }
    if let Some(home) = dirs::home_dir() {
        let candidates = [
            home.join(".local/bin").join(program),
            home.join(".grok/bin").join(program),
            home.join(".codex/bin").join(program),
            home.join(".gemini/antigravity-cli/bin").join(program),
            std::path::PathBuf::from("/usr/local/bin").join(program),
        ];
        for candidate in candidates {
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    std::path::PathBuf::from(program)
}

pub(crate) struct CaptureOutput {
    pub status_ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// 运行短生命周期 CLI 命令并采集 stdout/stderr，带 8 秒硬超时并在超时后强制 kill。
pub(crate) async fn run_capture(
    env: Env,
    program: &str,
    args: &[&str],
) -> Result<CaptureOutput, String> {
    let mut cmd = build_env_command(env, program, args);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let child = cmd
        .spawn()
        .map_err(|err| format!("spawn {program}: {err}"))?;
    let output = tokio::time::timeout(USAGE_TIMEOUT, child.wait_with_output())
        .await
        .map_err(|_| format!("{program} usage timed out"))?
        .map_err(|err| format!("{program} failed: {err}"))?;

    Ok(CaptureOutput {
        status_ok: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

pub(crate) fn clamp_percent(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    (value.clamp(0.0, 100.0) * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn unsupported_agents_return_immediately() {
        for kind in [
            AgentKind::Claude,
            AgentKind::ClaudeDesktop,
            AgentKind::OpenCode,
        ] {
            let snap = get_agent_usage(kind, Env::Wsl, false).await;
            assert_eq!(snap.availability, UsageAvailability::Unsupported);
            assert_eq!(snap.agent, kind);
            assert!(snap.groups.is_empty());
        }
    }

    #[test]
    fn agy_and_antigravity_share_cache_entry() {
        clear_cache();
        let now = Instant::now();
        let snap = AgentUsageSnapshot {
            agent: AgentKind::Agy,
            env: Env::Wsl,
            availability: UsageAvailability::Available,
            plan: None,
            account: Some("demo@gmail.com".into()),
            groups: vec![UsageGroup {
                name: "Gemini Models".into(),
                windows: vec![UsageWindow {
                    window: "weekly".into(),
                    label: "weekly".into(),
                    remaining_percent: 49.0,
                    resets_at: None,
                }],
            }],
            error: None,
            fetched_at: "2026-12-31T00:00:00Z".into(),
        };
        cache_put(AgentKind::Agy, Env::Wsl, &snap, now);

        let hit = cache_get(
            AgentKind::Antigravity,
            Env::Wsl,
            now + Duration::from_secs(10),
        )
        .expect("antigravity should hit agy cache");
        assert_eq!(hit.agent, AgentKind::Antigravity);
        assert_eq!(hit.groups[0].windows[0].remaining_percent, 49.0);

        let expired = cache_get(
            AgentKind::Antigravity,
            Env::Wsl,
            now + CACHE_TTL + Duration::from_secs(1),
        );
        assert!(expired.is_none());
    }
}
