use chrono::Utc;
use serde::Deserialize;

use crate::agent::AgentKind;
use crate::config::Env;

use super::{
    AgentUsageSnapshot, UsageAvailability, UsageGroup, UsageWindow, clamp_percent, run_capture,
};

#[derive(Debug, Deserialize)]
struct AgyUsageEnvelope {
    #[serde(default)]
    status: String,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    command: Option<AgyUsageCommand>,
}

#[derive(Debug, Deserialize)]
struct AgyUsageCommand {
    #[serde(default)]
    data: Option<AgyUsageData>,
}

#[derive(Debug, Deserialize)]
struct AgyUsageData {
    #[serde(default)]
    groups: Vec<AgyUsageGroup>,
}

#[derive(Debug, Deserialize)]
struct AgyUsageGroup {
    name: String,
    #[serde(default)]
    buckets: Vec<AgyUsageBucket>,
}

#[derive(Debug, Deserialize)]
struct AgyUsageBucket {
    #[serde(default)]
    window: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    remaining_fraction: Option<f64>,
    #[serde(default)]
    reset_time: Option<String>,
}

pub(crate) async fn fetch_usage(agent: AgentKind, env: Env) -> AgentUsageSnapshot {
    let (usage_res, status_res) = tokio::join!(
        run_capture(env, "agy", &["usage", "--json"]),
        run_capture(env, "agy", &["login", "--status"]),
    );

    let output = match usage_res {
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

    let mut snap = parse_agy_output(agent, env, &output.stdout, &output.stderr, output.status_ok);
    if snap.availability == UsageAvailability::Available
        && let Ok(status_out) = status_res
        && status_out.status_ok
    {
        snap.account = parse_agy_login_status(&status_out.stdout);
    }
    snap
}

pub(crate) fn parse_agy_login_status(stdout: &str) -> Option<String> {
    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed
            .strip_prefix("Signed in as ")
            .or_else(|| trimmed.strip_prefix("Logged in as "))
        {
            let ident = rest
                .split(|c: char| c.is_whitespace() || c == '(')
                .next()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some(val) = ident {
                return Some(val.trim_end_matches('.').to_string());
            }
        }
        for token in trimmed.split_whitespace() {
            let clean =
                token.trim_matches(|c: char| matches!(c, '(' | ')' | '.' | ',' | '"' | '\''));
            if clean.contains('@') && clean.contains('.') && clean.len() >= 5 {
                return Some(clean.to_string());
            }
        }
    }
    None
}

pub(crate) fn parse_agy_output(
    agent: AgentKind,
    env: Env,
    stdout: &str,
    stderr: &str,
    status_ok: bool,
) -> AgentUsageSnapshot {
    let combined_lower = format!("{stdout}\n{stderr}").to_ascii_lowercase();
    if combined_lower.contains("not logged in")
        || combined_lower.contains("sign in")
        || combined_lower.contains("unauthenticated")
        || combined_lower.contains("agy login")
    {
        return AgentUsageSnapshot::not_logged_in(agent, env);
    }

    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return if status_ok {
            AgentUsageSnapshot::unsupported(agent, env)
        } else {
            AgentUsageSnapshot::error(agent, env, stderr.trim().to_string())
        };
    }

    let envelope: AgyUsageEnvelope = match serde_json::from_str(trimmed) {
        Ok(parsed) => parsed,
        Err(_) => {
            return if status_ok {
                AgentUsageSnapshot::unsupported(agent, env)
            } else {
                let msg = stderr.trim();
                AgentUsageSnapshot::error(
                    agent,
                    env,
                    if msg.is_empty() {
                        "invalid agy usage json".to_string()
                    } else {
                        msg.to_string()
                    },
                )
            };
        }
    };

    if !envelope.status.is_empty() && !envelope.status.eq_ignore_ascii_case("SUCCESS") {
        let detail = envelope
            .error
            .unwrap_or_else(|| format!("agy usage status: {}", envelope.status));
        if detail.to_ascii_lowercase().contains("login")
            || detail.to_ascii_lowercase().contains("auth")
        {
            return AgentUsageSnapshot::not_logged_in(agent, env);
        }
        return AgentUsageSnapshot::error(agent, env, detail);
    }

    let raw_groups = envelope
        .command
        .and_then(|c| c.data)
        .map(|d| d.groups)
        .unwrap_or_default();

    let mut groups = Vec::new();
    for g in raw_groups {
        let mut windows = Vec::new();
        for b in g.buckets {
            let Some(frac) = b.remaining_fraction else {
                continue;
            };
            let window = if b.window.trim().is_empty() {
                b.name.trim().to_ascii_lowercase()
            } else {
                b.window.trim().to_ascii_lowercase()
            };
            let label = match window.as_str() {
                "5h" | "five_hour" => "5h".to_string(),
                "weekly" | "7d" => "weekly".to_string(),
                _ => {
                    if !b.window.trim().is_empty() {
                        b.window.trim().to_string()
                    } else {
                        b.name.trim().to_string()
                    }
                }
            };
            let resets_at = b
                .reset_time
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            windows.push(UsageWindow {
                window,
                label,
                remaining_percent: clamp_percent(frac * 100.0),
                resets_at,
            });
        }
        if !windows.is_empty() {
            // 将 5h 排在前面、weekly 排在后面，保持一致排序。
            windows.sort_by_key(|w| match w.window.as_str() {
                "5h" => 0,
                "weekly" => 1,
                _ => 2,
            });
            groups.push(UsageGroup {
                name: g.name,
                windows,
            });
        }
    }

    if groups.is_empty() {
        return AgentUsageSnapshot::unsupported(agent, env);
    }

    AgentUsageSnapshot {
        agent,
        env,
        availability: UsageAvailability::Available,
        plan: None,
        account: None,
        groups,
        error: None,
        fetched_at: Utc::now().to_rfc3339(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_AGY_JSON: &str = r#"{
      "status": "SUCCESS",
      "duration_seconds": 0,
      "num_turns": 0,
      "command": {
        "name": "usage",
        "data": {
          "groups": [
            {
              "name": "Gemini Models",
              "buckets": [
                {
                  "window": "weekly",
                  "name": "Weekly Limit Remaining",
                  "remaining_fraction": 0.485155,
                  "reset_time": "2027-01-06T01:16:37Z"
                },
                {
                  "window": "5h",
                  "name": "Five Hour Limit Remaining",
                  "remaining_fraction": 1,
                  "reset_time": "2026-12-31T16:37:45Z"
                }
              ]
            },
            {
              "name": "Claude and GPT models",
              "buckets": [
                {
                  "window": "weekly",
                  "name": "Weekly Limit Remaining",
                  "remaining_fraction": 0.88018,
                  "reset_time": "2027-01-04T10:01:27Z"
                },
                {
                  "window": "5h",
                  "name": "Five Hour Limit Remaining",
                  "remaining_fraction": 1
                }
              ]
            }
          ]
        }
      }
    }"#;

    #[test]
    fn parses_real_agy_usage_json() {
        let snap = parse_agy_output(AgentKind::Agy, Env::Wsl, SAMPLE_AGY_JSON, "", true);
        assert_eq!(snap.availability, UsageAvailability::Available);
        assert_eq!(snap.groups.len(), 2);
        assert_eq!(snap.groups[0].name, "Gemini Models");
        assert_eq!(snap.groups[0].windows[0].window, "5h");
        assert_eq!(snap.groups[0].windows[0].remaining_percent, 100.0);
        assert_eq!(snap.groups[0].windows[1].window, "weekly");
        assert_eq!(snap.groups[0].windows[1].remaining_percent, 48.5);
        assert_eq!(
            snap.groups[0].windows[1].resets_at.as_deref(),
            Some("2027-01-06T01:16:37Z")
        );
        assert_eq!(snap.groups[1].name, "Claude and GPT models");
        assert_eq!(snap.groups[1].windows[1].remaining_percent, 88.0);
        assert_eq!(snap.groups[1].windows[0].resets_at, None);
    }

    #[test]
    fn detects_not_logged_in() {
        let snap = parse_agy_output(
            AgentKind::Agy,
            Env::Wsl,
            "",
            "Error: not logged in. Run `agy login` first.",
            false,
        );
        assert_eq!(snap.availability, UsageAvailability::NotLoggedIn);
    }

    #[test]
    fn handles_non_success_status() {
        let snap = parse_agy_output(
            AgentKind::Antigravity,
            Env::Windows,
            r#"{"status":"ERROR","error":"backend unavailable"}"#,
            "",
            true,
        );
        assert_eq!(snap.availability, UsageAvailability::Error);
        assert_eq!(snap.error.as_deref(), Some("backend unavailable"));
    }

    #[test]
    fn parses_agy_login_status_email() {
        assert_eq!(
            parse_agy_login_status("Signed in as alice@gmail.com (Google OAuth).\n").as_deref(),
            Some("alice@gmail.com")
        );
        assert_eq!(parse_agy_login_status("Not signed in."), None);
    }
}
