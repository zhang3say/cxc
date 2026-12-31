use std::process::Stdio;

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::agent::AgentKind;
use crate::config::Env;

use super::{
    AgentUsageSnapshot, USAGE_TIMEOUT, UsageAvailability, UsageGroup, UsageWindow,
    build_env_command, clamp_percent,
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RateLimitsResult {
    #[serde(default)]
    rate_limits: Option<RateLimitSnapshot>,
    #[serde(default)]
    rate_limits_by_limit_id: Option<std::collections::HashMap<String, RateLimitSnapshot>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RateLimitSnapshot {
    #[serde(default)]
    limit_name: Option<String>,
    #[serde(default)]
    plan_type: Option<String>,
    #[serde(default)]
    primary: Option<RateLimitWindow>,
    #[serde(default)]
    secondary: Option<RateLimitWindow>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RateLimitWindow {
    #[serde(default)]
    used_percent: Option<f64>,
    #[serde(default)]
    window_duration_mins: Option<i64>,
    #[serde(default)]
    resets_at: Option<i64>,
}

pub(crate) async fn fetch_usage(agent: AgentKind, env: Env) -> AgentUsageSnapshot {
    match tokio::time::timeout(USAGE_TIMEOUT, query_codex_app_server(agent, env)).await {
        Ok(snapshot) => snapshot,
        Err(_) => AgentUsageSnapshot::error(agent, env, "codex app-server timed out"),
    }
}

async fn query_codex_app_server(agent: AgentKind, env: Env) -> AgentUsageSnapshot {
    let mut cmd = build_env_command(env, "codex", &["app-server", "--stdio"]);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            let msg = err.to_string();
            if msg.contains("No such file")
                || msg.contains("not found")
                || msg.contains("os error 2")
            {
                return AgentUsageSnapshot::unsupported(agent, env);
            }
            return AgentUsageSnapshot::error(agent, env, format!("spawn codex: {msg}"));
        }
    };

    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.kill().await;
        return AgentUsageSnapshot::error(agent, env, "codex stdin unavailable");
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill().await;
        return AgentUsageSnapshot::error(agent, env, "codex stdout unavailable");
    };

    let init_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "clientInfo": {
                "name": "cxc",
                "title": "CXC",
                "version": env!("CARGO_PKG_VERSION")
            },
            "capabilities": null
        }
    });
    let initialized_notif = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "initialized",
        "params": {}
    });
    let rate_limits_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "account/rateLimits/read",
        "params": null
    });
    let account_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "account/read",
        "params": { "refreshToken": false }
    });

    let write_ok = async {
        stdin
            .write_all(
                format!("{init_req}\n{initialized_notif}\n{rate_limits_req}\n{account_req}\n")
                    .as_bytes(),
            )
            .await?;
        stdin.flush().await
    }
    .await;

    if let Err(err) = write_ok {
        let _ = child.kill().await;
        return AgentUsageSnapshot::error(agent, env, format!("codex write failed: {err}"));
    }

    let mut reader = BufReader::new(stdout).lines();
    let mut rate_limits_rpc: Option<Value> = None;
    let mut account_rpc: Option<Value> = None;

    while let Ok(Some(line)) = reader.next_line().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let id = val.get("id").and_then(|v| v.as_i64());
        if id == Some(2) {
            rate_limits_rpc = Some(val);
            if account_rpc.is_some() {
                break;
            }
        } else if id == Some(3) {
            account_rpc = Some(val);
            if rate_limits_rpc.is_some() {
                break;
            }
        } else if id == Some(1) && val.get("error").is_some() {
            rate_limits_rpc = Some(val);
            break;
        }
    }

    let _ = child.kill().await;

    let mut snapshot = match rate_limits_rpc {
        Some(rpc) => parse_codex_rpc_response(agent, env, &rpc),
        None => AgentUsageSnapshot::unsupported(agent, env),
    };

    if let Some(acc_rpc) = account_rpc {
        let (acc_label, acc_plan) = parse_codex_account_response(&acc_rpc);
        if snapshot.account.is_none() {
            snapshot.account = acc_label;
        }
        if snapshot.plan.is_none() {
            snapshot.plan = acc_plan;
        }
    }

    snapshot
}

pub(crate) fn parse_codex_account_response(rpc: &Value) -> (Option<String>, Option<String>) {
    let Some(account) = rpc.get("result").and_then(|r| r.get("account")) else {
        return (None, None);
    };
    if account.get("type").and_then(|v| v.as_str()) != Some("chatgpt") {
        return (None, None);
    }
    let email = account
        .get("email")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let workspace = account
        .get("workspaceName")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let label = match (email, workspace) {
        (Some(mail), Some(ws)) => Some(format!("{mail} · {ws}")),
        (Some(mail), None) => Some(mail),
        (None, Some(ws)) => Some(ws.to_string()),
        (None, None) => None,
    };
    let plan = account
        .get("planType")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "unknown")
        .map(str::to_string);
    (label, plan)
}

pub(crate) fn parse_codex_rpc_response(
    agent: AgentKind,
    env: Env,
    rpc: &Value,
) -> AgentUsageSnapshot {
    if let Some(err) = rpc.get("error") {
        let msg = err
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("codex rpc error");
        let lower = msg.to_ascii_lowercase();
        if lower.contains("not logged in")
            || lower.contains("unauthorized")
            || lower.contains("authentication")
            || lower.contains("chatgpt")
        {
            return AgentUsageSnapshot::not_logged_in(agent, env);
        }
        if lower.contains("api key")
            || lower.contains("unsupported")
            || lower.contains("not available")
        {
            return AgentUsageSnapshot::unsupported(agent, env);
        }
        return AgentUsageSnapshot::error(agent, env, msg.to_string());
    }

    let Some(result_val) = rpc.get("result") else {
        return AgentUsageSnapshot::unsupported(agent, env);
    };

    let parsed: RateLimitsResult = match serde_json::from_value(result_val.clone()) {
        Ok(v) => v,
        Err(_) => return AgentUsageSnapshot::unsupported(agent, env),
    };

    let mut plan: Option<String> = None;
    let mut groups = Vec::new();

    if let Some(primary_snap) = parsed.rate_limits {
        if plan.is_none() {
            plan = primary_snap.plan_type.clone();
        }
        if let Some(group) = snapshot_to_group(&primary_snap, "Codex") {
            groups.push(group);
        }
    }

    if groups.is_empty()
        && let Some(by_id) = parsed.rate_limits_by_limit_id
    {
        let mut entries: Vec<(String, RateLimitSnapshot)> = by_id.into_iter().collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        for (id, snap) in entries {
            if plan.is_none() {
                plan = snap.plan_type.clone();
            }
            if let Some(group) = snapshot_to_group(&snap, &id) {
                groups.push(group);
            }
        }
    }

    if groups.is_empty() {
        return AgentUsageSnapshot::unsupported(agent, env);
    }

    AgentUsageSnapshot {
        agent,
        env,
        availability: UsageAvailability::Available,
        plan,
        account: None,
        groups,
        error: None,
        fetched_at: Utc::now().to_rfc3339(),
    }
}

fn snapshot_to_group(snap: &RateLimitSnapshot, fallback_name: &str) -> Option<UsageGroup> {
    let mut windows = Vec::new();
    if let Some(primary) = &snap.primary
        && let Some(w) = convert_window(primary, "primary")
    {
        windows.push(w);
    }
    if let Some(secondary) = &snap.secondary
        && let Some(w) = convert_window(secondary, "secondary")
    {
        windows.push(w);
    }
    if windows.is_empty() {
        return None;
    }
    let name = snap
        .limit_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_name)
        .to_string();
    Some(UsageGroup { name, windows })
}

fn convert_window(raw: &RateLimitWindow, fallback_id: &str) -> Option<UsageWindow> {
    let used = raw.used_percent?;
    let remaining = clamp_percent(100.0 - used);
    let (window, label) = match raw.window_duration_mins {
        Some(mins) if mins <= 360 => {
            let hours = (mins as f64 / 60.0).round() as i64;
            let tag = format!("{}h", hours.max(1));
            (tag.clone(), tag)
        }
        Some(mins) if mins >= 6 * 24 * 60 => ("weekly".to_string(), "weekly".to_string()),
        Some(mins) => {
            let hours = (mins as f64 / 60.0).round() as i64;
            let tag = format!("{}h", hours.max(1));
            (tag.clone(), tag)
        }
        None => (fallback_id.to_string(), fallback_id.to_string()),
    };
    let resets_at = raw
        .resets_at
        .and_then(|ts| DateTime::<Utc>::from_timestamp(ts, 0))
        .map(|dt| dt.to_rfc3339());
    Some(UsageWindow {
        window,
        label,
        remaining_percent: remaining,
        resets_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_codex_rate_limits_response() {
        let rpc = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "result": {
                "rateLimits": {
                    "planType": "plus",
                    "limitName": "Codex",
                    "primary": {
                        "usedPercent": 24.5,
                        "windowDurationMins": 300,
                        "resetsAt": 1798735200
                    },
                    "secondary": {
                        "usedPercent": 62.0,
                        "windowDurationMins": 10080,
                        "resetsAt": 1799200000
                    }
                }
            }
        });

        let snap = parse_codex_rpc_response(AgentKind::Codex, Env::Wsl, &rpc);
        assert_eq!(snap.availability, UsageAvailability::Available);
        assert_eq!(snap.plan.as_deref(), Some("plus"));
        assert_eq!(snap.groups.len(), 1);
        assert_eq!(snap.groups[0].windows.len(), 2);
        assert_eq!(snap.groups[0].windows[0].window, "5h");
        assert_eq!(snap.groups[0].windows[0].remaining_percent, 75.5);
        assert!(snap.groups[0].windows[0].resets_at.is_some());
        assert_eq!(snap.groups[0].windows[1].window, "weekly");
        assert_eq!(snap.groups[0].windows[1].remaining_percent, 38.0);
    }

    #[test]
    fn maps_auth_error_to_not_logged_in() {
        let rpc = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "error": {
                "code": -32000,
                "message": "User is not logged in to ChatGPT"
            }
        });
        let snap = parse_codex_rpc_response(AgentKind::Codex, Env::Windows, &rpc);
        assert_eq!(snap.availability, UsageAvailability::NotLoggedIn);
    }

    #[test]
    fn maps_empty_windows_to_unsupported() {
        let rpc = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "result": {
                "rateLimits": {
                    "planType": "unknown"
                }
            }
        });
        let snap = parse_codex_rpc_response(AgentKind::Codex, Env::Wsl, &rpc);
        assert_eq!(snap.availability, UsageAvailability::Unsupported);
    }

    #[test]
    fn parses_codex_account_email_and_plan() {
        let rpc = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "result": {
                "requiresOpenaiAuth": true,
                "account": {
                    "type": "chatgpt",
                    "email": "bob@example.com",
                    "planType": "pro",
                    "workspaceName": "Acme"
                }
            }
        });
        let (label, plan) = parse_codex_account_response(&rpc);
        assert_eq!(label.as_deref(), Some("bob@example.com · Acme"));
        assert_eq!(plan.as_deref(), Some("pro"));
    }
}
