use chrono::Utc;
use serde_json::Value;

use crate::agent::AgentKind;
use crate::config::Env;

use super::{
    AgentUsageSnapshot, UsageAvailability, UsageGroup, UsageWindow, clamp_percent, run_capture,
};

pub(crate) async fn fetch_usage(agent: AgentKind, env: Env) -> AgentUsageSnapshot {
    let output = match run_capture(env, "grok", &["usage", "--json"]).await {
        Ok(out) => out,
        Err(err) => {
            if err.contains("No such file")
                || err.contains("not found")
                || err.contains("os error 2")
            {
                return AgentUsageSnapshot::unsupported(agent, env);
            }
            return AgentUsageSnapshot::error(agent, env, err);
        }
    };

    parse_grok_output(agent, env, &output.stdout, &output.stderr, output.status_ok)
}

pub(crate) fn parse_grok_output(
    agent: AgentKind,
    env: Env,
    stdout: &str,
    stderr: &str,
    status_ok: bool,
) -> AgentUsageSnapshot {
    let combined = format!("{stdout}\n{stderr}");
    let lower = combined.to_ascii_lowercase();

    // 当前 grok 1.0.122 在无后台服务或暂未开放非交互套餐查询时返回提示语，静默降级不报红。
    if lower.contains("can't show your plan's usage here yet")
        || lower.contains("run /usage inside grok")
        || lower.contains("background service")
    {
        return AgentUsageSnapshot::unsupported(agent, env);
    }

    if lower.contains("not logged in") || lower.contains("grok login") {
        return AgentUsageSnapshot::not_logged_in(agent, env);
    }

    let trimmed = stdout.trim();
    if trimmed.is_empty() || !status_ok {
        return AgentUsageSnapshot::unsupported(agent, env);
    }

    let Ok(json) = serde_json::from_str::<Value>(trimmed) else {
        return AgentUsageSnapshot::unsupported(agent, env);
    };

    let mut windows = Vec::new();
    if let Some(remaining) = json
        .get("remaining_percent")
        .or_else(|| json.get("remainingPercent"))
        .and_then(|v| v.as_f64())
    {
        windows.push(UsageWindow {
            window: "plan".to_string(),
            label: "plan".to_string(),
            remaining_percent: clamp_percent(remaining),
            resets_at: json
                .get("resets_at")
                .or_else(|| json.get("resetsAt"))
                .and_then(|v| v.as_str())
                .map(str::to_string),
        });
    } else if let Some(used) = json
        .get("used_percent")
        .or_else(|| json.get("usedPercent"))
        .and_then(|v| v.as_f64())
    {
        windows.push(UsageWindow {
            window: "plan".to_string(),
            label: "plan".to_string(),
            remaining_percent: clamp_percent(100.0 - used),
            resets_at: json
                .get("resets_at")
                .or_else(|| json.get("resetsAt"))
                .and_then(|v| v.as_str())
                .map(str::to_string),
        });
    }

    if windows.is_empty() {
        return AgentUsageSnapshot::unsupported(agent, env);
    }

    AgentUsageSnapshot {
        agent,
        env,
        availability: UsageAvailability::Available,
        plan: json
            .get("plan")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        account: json
            .get("email")
            .or_else(|| json.get("account"))
            .and_then(|v| v.as_str())
            .map(str::to_string),
        groups: vec![UsageGroup {
            name: "Grok".to_string(),
            windows,
        }],
        error: None,
        fetched_at: Utc::now().to_rfc3339(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gracefully_downgrades_current_grok_cli_error() {
        let snap = parse_grok_output(
            AgentKind::Grok,
            Env::Wsl,
            "",
            "Error: `grok usage` can't show your plan's usage here yet. Run /usage inside grok instead.",
            false,
        );
        assert_eq!(snap.availability, UsageAvailability::Unsupported);
        assert!(snap.error.is_none());
    }

    #[test]
    fn parses_future_grok_json_usage() {
        let snap = parse_grok_output(
            AgentKind::Grok,
            Env::Wsl,
            r#"{"plan":"supergrok","remaining_percent":72.5,"resets_at":"2027-01-01T00:00:00Z"}"#,
            "",
            true,
        );
        assert_eq!(snap.availability, UsageAvailability::Available);
        assert_eq!(snap.plan.as_deref(), Some("supergrok"));
        assert_eq!(snap.groups[0].windows[0].remaining_percent, 72.5);
    }
}
