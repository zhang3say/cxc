use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

use crate::agent::AgentKind;
use crate::config::Env;
use crate::detect::ManagedState;
use crate::protocol::Protocol;

use super::{
    AgentAdapter, ApplyPreview, PreviewChange, PreviewFile, ProxySlotView, TargetError, backup,
    mask_secret, read_to_string, resolve_config_dir, validate_gateway_url, write_secure_file,
};

pub const MAX_ANTIGRAVITY_MODELS: usize = 32;

pub struct AntigravityAdapter;

impl AntigravityAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl Default for AntigravityAdapter {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) fn wire_protocol_for(protocol: Protocol) -> Result<&'static str, TargetError> {
    match protocol {
        Protocol::ChatCompletions => Ok("openai"),
        Protocol::Genai => Ok("genai"),
        Protocol::Responses | Protocol::Messages => Err(TargetError::ParseError(
            "Antigravity 仅支持 OpenAI Chat Completions 或 Google Gemini (GenAI) 协议".to_string(),
        )),
    }
}

/// 写入共享的 `~/.gemini/config/config.json`（同时作用于 Antigravity 桌面端与 `agy` CLI）。
pub(crate) fn write_shared_proxy_gateway(
    dir: &Path,
    slot: &ProxySlotView,
) -> Result<(), TargetError> {
    let wire_proto = slot
        .antigravity_wire_protocol
        .unwrap_or(Protocol::ChatCompletions);
    let wire = wire_protocol_for(wire_proto)?;
    let default_route = slot.default_route.as_ref().ok_or_else(|| {
        TargetError::ParseError(format!(
            "当前线协议（{wire}）下至少需要一条已启用的模型绑定才能接入本地代理"
        ))
    })?;
    let url = validate_gateway_url(&slot.antigravity_gateway_url(wire_proto))?;

    fs::create_dir_all(dir).map_err(|source| TargetError::WriteError {
        path: dir.to_path_buf(),
        source,
    })?;
    let path = dir.join("config.json");
    backup(&path)?;

    let mut doc: Value = if path.exists() {
        let data = read_to_string(&path)?;
        serde_json::from_str(&data)
            .map_err(|err| TargetError::ParseError(format!("config.json 解析失败: {err}")))?
    } else {
        json!({})
    };
    if !doc.is_object() {
        doc = json!({});
    }

    let root = doc.as_object_mut().unwrap();
    root.insert(
        "gateway".to_string(),
        json!({
            "enabled": true,
            "url": url,
            "apiKey": slot.token,
            "wireProtocol": wire
        }),
    );

    let list: Vec<Value> = slot
        .routes
        .iter()
        .take(MAX_ANTIGRAVITY_MODELS)
        .map(|route| {
            let mut entry = json!({
                "modelId": route.alias,
                "displayName": route.display_name,
            });
            if let Some(tokens) = route.context_tokens {
                entry["maxTokens"] = json!(tokens);
            }
            entry
        })
        .collect();
    root.insert(
        "models".to_string(),
        json!({
            "defaultModelId": default_route.alias,
            "list": list,
        }),
    );

    let output = serde_json::to_string_pretty(&doc)
        .map_err(|err| TargetError::SerializeError(err.to_string()))?;
    write_secure_file(&path, output.as_bytes())
        .map_err(|source| TargetError::WriteError { path, source })
}

/// 精准移除 `~/.gemini/config/config.json` 中的顶级 `gateway` 与 `models`，保留 plugins/sidecars/userSettings。
pub(crate) fn disconnect_shared_gateway(dir: &Path) -> Result<(), TargetError> {
    let path = dir.join("config.json");
    if !path.exists() {
        return Ok(());
    }
    backup(&path)?;
    let data = read_to_string(&path)?;
    let mut doc: Value = serde_json::from_str(&data)
        .map_err(|err| TargetError::ParseError(format!("config.json 解析失败: {err}")))?;
    if let Some(obj) = doc.as_object_mut() {
        obj.remove("gateway");
        obj.remove("models");
    }
    let output = serde_json::to_string_pretty(&doc)
        .map_err(|err| TargetError::SerializeError(err.to_string()))?;
    write_secure_file(&path, output.as_bytes())
        .map_err(|source| TargetError::WriteError { path, source })
}

pub(crate) fn admin_override_warnings(env: Env) -> Vec<String> {
    let mut warnings = Vec::new();
    match env {
        Env::Windows => {
            #[cfg(target_os = "windows")]
            if let Ok(program_data) = std::env::var("ProgramData") {
                let p = Path::new(&program_data).join("Antigravity/admin_settings.json");
                if p.exists() {
                    warnings.push(format!(
                        "检测到管理员配置文件 {}，优先级高于用户 config.json",
                        p.display()
                    ));
                }
            }
            #[cfg(target_os = "linux")]
            {
                let p = Path::new("/mnt/c/ProgramData/Antigravity/admin_settings.json");
                if p.exists() {
                    warnings.push(format!(
                        "检测到管理员配置文件 {}，优先级高于用户 config.json",
                        p.display()
                    ));
                }
            }
        }
        Env::Wsl => {
            #[cfg(target_os = "macos")]
            {
                let p = "/Library/Application Support/Antigravity/admin_settings.json";
                if Path::new(p).exists() {
                    warnings.push(format!(
                        "检测到管理员配置文件 {p}，优先级高于用户 config.json"
                    ));
                }
            }
            #[cfg(target_os = "linux")]
            {
                let p = "/etc/antigravity/admin_settings.json";
                if Path::new(p).exists() {
                    warnings.push(format!(
                        "检测到管理员配置文件 {p}，优先级高于用户 config.json"
                    ));
                }
            }
            #[cfg(target_os = "windows")]
            if let Some(distro) = super::windows_antigravity_wsl_distro() {
                let p = format!(r"\\wsl.localhost\{distro}\etc\antigravity\admin_settings.json");
                if Path::new(&p).exists() {
                    warnings.push(format!(
                        "检测到管理员配置文件 {p}，优先级高于用户 config.json"
                    ));
                }
            }
        }
    }
    if crate::detect::is_host_env(env) {
        for var in [
            "AGY_LLM_GATEWAY_URL",
            "AGY_LLM_GATEWAY_API_KEY",
            "AGY_LLM_GATEWAY_WIRE_PROTOCOL",
            "AGY_LLM_GATEWAY_MODELS",
        ] {
            if std::env::var(var)
                .ok()
                .is_some_and(|v| !v.trim().is_empty())
            {
                warnings.push(format!("检测到环境变量 {var}，可能覆盖用户 gateway 设置"));
            }
        }
    }
    warnings
}

fn format_wsl_connection_notices(
    env: Env,
    linked_distro: Option<&str>,
    current_wsl_distro: Option<&str>,
) -> (Vec<String>, bool) {
    let Some(distro) = linked_distro.map(str::trim).filter(|d| !d.is_empty()) else {
        return (Vec::new(), false);
    };
    match env {
        Env::Windows => (
            vec![format!(
                "检测到 Windows 版 Antigravity 当前已连接 WSL（{distro}），实际生效的是 WSL 侧 ~/.gemini/config/config.json；此处配置仅在切回本地 Windows 模式后生效"
            )],
            false,
        ),
        Env::Wsl => {
            if let Some(cur) = current_wsl_distro.map(str::trim).filter(|d| !d.is_empty())
                && !cur.eq_ignore_ascii_case(distro)
            {
                return (
                    vec![format!(
                        "检测到 Windows 版 Antigravity 当前连接的是 WSL 发行版 {distro}，与当前发行版（{cur}）不一致，此处修改不会作用于 Windows 桌面端"
                    )],
                    false,
                );
            }
            (
                vec![format!(
                    "Windows 版 Antigravity 当前已连接此 WSL（{distro}），此处 ~/.gemini/config/config.json 直接作用于桌面端与 WSL 内 agy CLI，首次接入后需重启 Antigravity 生效"
                )],
                true,
            )
        }
    }
}

fn wsl_connection_notices(env: Env) -> (Vec<String>, bool) {
    let linked = super::windows_antigravity_wsl_distro();
    #[cfg(target_os = "linux")]
    let current = std::env::var("WSL_DISTRO_NAME").ok();
    #[cfg(not(target_os = "linux"))]
    let current: Option<String> = None;
    format_wsl_connection_notices(env, linked.as_deref(), current.as_deref())
}

impl AgentAdapter for AntigravityAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Antigravity
    }

    fn config_path(&self, env: Env, custom_dir: Option<&Path>) -> Result<PathBuf, TargetError> {
        Ok(resolve_config_dir(AgentKind::Antigravity, env, custom_dir)?.join("config.json"))
    }

    fn apply_slot(
        &self,
        slot: &ProxySlotView,
        custom_dir: Option<&Path>,
    ) -> Result<(), TargetError> {
        let dir = resolve_config_dir(AgentKind::Antigravity, slot.env, custom_dir)?;
        write_shared_proxy_gateway(&dir, slot)
    }

    fn disconnect(&self, custom_dir: Option<&Path>, env: Env) -> Result<(), TargetError> {
        let dir = resolve_config_dir(AgentKind::Antigravity, env, custom_dir)?;
        disconnect_shared_gateway(&dir)
    }

    fn inspect_slot(
        &self,
        expected: Option<&ProxySlotView>,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> (ManagedState, Option<String>, Vec<String>) {
        let mut warnings = admin_override_warnings(env);
        let (wsl_notices, covers_shared_note) = wsl_connection_notices(env);
        warnings.extend(wsl_notices);
        if !covers_shared_note {
            warnings.push(
                "修改共享 ~/.gemini/config/config.json 会同时影响 Antigravity 桌面端与 agy CLI"
                    .to_string(),
            );
        }

        let Some(slot) = expected else {
            return (ManagedState::Disconnected, None, warnings);
        };
        if slot.routes.len() > MAX_ANTIGRAVITY_MODELS {
            warnings.push(format!(
                "Antigravity 自定义模型上限为 {MAX_ANTIGRAVITY_MODELS} 个，当前已截断展示前 {MAX_ANTIGRAVITY_MODELS} 个"
            ));
        }

        let Ok(path) = self.config_path(env, custom_dir) else {
            return (
                ManagedState::Drifted,
                Some("无法定位 Antigravity 配置文件".to_string()),
                warnings,
            );
        };
        let Ok(data) = fs::read_to_string(&path) else {
            return (
                ManagedState::Drifted,
                Some("config.json 不存在".to_string()),
                warnings,
            );
        };
        let Ok(doc) = serde_json::from_str::<Value>(&data) else {
            return (
                ManagedState::Drifted,
                Some("config.json 解析失败".to_string()),
                warnings,
            );
        };
        let wire_proto = slot
            .antigravity_wire_protocol
            .unwrap_or(Protocol::ChatCompletions);
        let expected_wire = wire_protocol_for(wire_proto).unwrap_or("openai");
        let expected_url = slot.antigravity_gateway_url(wire_proto);

        let enabled = doc
            .pointer("/gateway/enabled")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !enabled {
            return (
                ManagedState::Drifted,
                Some("gateway.enabled 未开启或已被清除".to_string()),
                warnings,
            );
        }
        let actual_url = doc
            .pointer("/gateway/url")
            .and_then(Value::as_str)
            .unwrap_or("");
        if actual_url != expected_url {
            return (
                ManagedState::Drifted,
                Some(format!("网关地址已变更为 {actual_url}")),
                warnings,
            );
        }
        let actual_wire = doc
            .pointer("/gateway/wireProtocol")
            .and_then(Value::as_str)
            .unwrap_or("");
        if actual_wire != expected_wire {
            return (
                ManagedState::Drifted,
                Some(format!(
                    "线协议已变更为 {actual_wire}（预期 {expected_wire}）"
                )),
                warnings,
            );
        }
        let actual_key = doc
            .pointer("/gateway/apiKey")
            .and_then(Value::as_str)
            .unwrap_or("");
        if actual_key != slot.token {
            return (
                ManagedState::Drifted,
                Some("gateway.apiKey 本地代理令牌不匹配".to_string()),
                warnings,
            );
        }
        let expected_ids: Vec<&str> = slot
            .routes
            .iter()
            .take(MAX_ANTIGRAVITY_MODELS)
            .map(|r| r.alias.as_str())
            .collect();
        let actual_ids: Vec<&str> = doc
            .pointer("/models/list")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| item.get("modelId").and_then(Value::as_str))
                    .collect()
            })
            .unwrap_or_default();
        if actual_ids.len() != expected_ids.len()
            || !expected_ids.iter().all(|id| actual_ids.contains(id))
        {
            return (
                ManagedState::Drifted,
                Some("models.list 与当前 CXC 已启用模型不一致".to_string()),
                warnings,
            );
        }
        (ManagedState::Active, None, warnings)
    }

    fn preview_slot(
        &self,
        slot: &ProxySlotView,
        custom_dir: Option<&Path>,
    ) -> Result<ApplyPreview, TargetError> {
        let wire_proto = slot
            .antigravity_wire_protocol
            .unwrap_or(Protocol::ChatCompletions);
        let wire = wire_protocol_for(wire_proto)?;
        let default_route = slot.default_route.as_ref().ok_or_else(|| {
            TargetError::ParseError(format!(
                "当前线协议（{wire}）下至少需要一条已启用的模型绑定才能接入本地代理"
            ))
        })?;
        let url = validate_gateway_url(&slot.antigravity_gateway_url(wire_proto))?;
        let path = self.config_path(slot.env, custom_dir)?;
        let changes = vec![
            PreviewChange {
                key: "gateway.enabled".to_string(),
                value: "true".to_string(),
            },
            PreviewChange {
                key: "gateway.url".to_string(),
                value: url,
            },
            PreviewChange {
                key: "gateway.apiKey（本地代理令牌）".to_string(),
                value: mask_secret(&slot.token),
            },
            PreviewChange {
                key: "gateway.wireProtocol".to_string(),
                value: wire.to_string(),
            },
            PreviewChange {
                key: "models.defaultModelId".to_string(),
                value: default_route.alias.clone(),
            },
            PreviewChange {
                key: "models.list".to_string(),
                value: slot
                    .routes
                    .iter()
                    .take(MAX_ANTIGRAVITY_MODELS)
                    .map(|r| r.alias.as_str())
                    .collect::<Vec<_>>()
                    .join("、"),
            },
        ];
        let (wsl_notices, covers_shared_note) = wsl_connection_notices(slot.env);
        let mut notes = wsl_notices;
        if slot.routes.len() > MAX_ANTIGRAVITY_MODELS {
            notes.push(format!(
                "Antigravity 自定义模型上限为 {MAX_ANTIGRAVITY_MODELS} 个，超出部分将被截断"
            ));
        }
        if !covers_shared_note {
            notes.push("此配置与 agy CLI 共享同一份 ~/.gemini/config/config.json".to_string());
            notes.push("首次接入后需重启 Antigravity 桌面端生效".to_string());
        }
        Ok(ApplyPreview {
            files: vec![PreviewFile {
                path: path.to_string_lossy().to_string(),
                exists: path.exists(),
                changes,
            }],
            notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target::ProxyRouteView;
    use tempfile::TempDir;

    fn sample_slot(wire: Protocol) -> ProxySlotView {
        let r1 = ProxyRouteView {
            binding_id: "a1".to_string(),
            alias: "relay/gemini-2.5-pro".to_string(),
            display_name: "gemini-2.5-pro (Relay)".to_string(),
            protocol: wire,
            reasoning_effort: None,
            supported_reasoning_efforts: None,
            plan_reasoning_effort: None,
            context_tokens: Some(1_000_000),
            compact_ratio: None,
            compact_token_limit: None,
            claude_models: None,
            claude_lock_effort_env: None,
            claude_auth_mode: None,
            claude_behaves_as: None,
            grok_web_search: None,
        };
        ProxySlotView {
            kind: AgentKind::Antigravity,
            env: Env::Wsl,
            port: 52033,
            token: "cxc_local_ag_tok".to_string(),
            default_route: Some(r1.clone()),
            routes: vec![r1],
            antigravity_wire_protocol: Some(wire),
        }
    }

    #[test]
    fn proxy_slot_writes_shared_gateway_and_disconnects_cleanly() {
        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join("config.json"),
            r#"{"plugins":{"p":1},"sidecars":{},"userSettings":{"themeMode":"dark"}}"#,
        )
        .unwrap();
        let adapter = AntigravityAdapter::new();
        let slot = sample_slot(Protocol::Genai);

        let preview = adapter.preview_slot(&slot, Some(dir.path())).unwrap();
        assert!(!format!("{preview:?}").contains("cxc_local_ag_tok"));

        adapter.apply_slot(&slot, Some(dir.path())).unwrap();
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("config.json")).unwrap())
                .unwrap();
        assert_eq!(doc["gateway"]["enabled"], true);
        assert_eq!(
            doc["gateway"]["url"],
            "http://127.0.0.1:52033/a/antigravity/wsl/genai"
        );
        assert_eq!(doc["gateway"]["wireProtocol"], "genai");
        assert_eq!(doc["gateway"]["apiKey"], "cxc_local_ag_tok");
        assert_eq!(doc["models"]["defaultModelId"], "relay/gemini-2.5-pro");
        assert_eq!(doc["models"]["list"][0]["maxTokens"], 1_000_000);
        assert_eq!(doc["userSettings"]["themeMode"], "dark");

        let (state, reason, _) = adapter.inspect_slot(Some(&slot), Some(dir.path()), Env::Wsl);
        assert_eq!(state, ManagedState::Active, "reason: {reason:?}");

        adapter.disconnect(Some(dir.path()), Env::Wsl).unwrap();
        let after: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("config.json")).unwrap())
                .unwrap();
        assert!(after.get("gateway").is_none());
        assert!(after.get("models").is_none());
        assert_eq!(after["userSettings"]["themeMode"], "dark");
    }

    #[test]
    fn detects_port_and_wire_protocol_drift() {
        let dir = TempDir::new().unwrap();
        let adapter = AntigravityAdapter::new();
        let slot = sample_slot(Protocol::ChatCompletions);
        adapter.apply_slot(&slot, Some(dir.path())).unwrap();

        let mut changed = slot.clone();
        changed.port = 52099;
        assert_eq!(
            adapter
                .inspect_slot(Some(&changed), Some(dir.path()), Env::Wsl)
                .0,
            ManagedState::Drifted
        );
    }

    #[test]
    fn formats_wsl_connection_notices() {
        let (none_notices, none_covers) = format_wsl_connection_notices(Env::Windows, None, None);
        assert!(none_notices.is_empty());
        assert!(!none_covers);

        let (win_notices, win_covers) =
            format_wsl_connection_notices(Env::Windows, Some("Ubuntu"), Some("Ubuntu"));
        assert!(!win_covers);
        assert_eq!(win_notices.len(), 1);
        assert!(win_notices[0].contains("WSL（Ubuntu）"));

        let (wsl_match, wsl_match_covers) =
            format_wsl_connection_notices(Env::Wsl, Some("Ubuntu"), Some("ubuntu"));
        assert!(wsl_match_covers);
        assert_eq!(wsl_match.len(), 1);
        assert!(wsl_match[0].contains("直接作用于桌面端与 WSL 内 agy CLI"));
    }
}
