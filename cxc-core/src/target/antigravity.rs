use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

use crate::agent::{AgentConfig, AgentKind};
use crate::config::Env;
use crate::detect::ManagedState;
use crate::protocol::Protocol;
use crate::supplier::{Supplier, SupplierKey};

use super::{
    AgentAdapter, ApplyPreview, PreviewChange, PreviewFile, TargetError, backup, mask_secret,
    normalize_gateway_url, read_to_string, resolve_config_dir, validate_gateway_url,
    write_secure_file,
};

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
pub(crate) fn write_shared_gateway(
    dir: &Path,
    supplier: &Supplier,
    account: &SupplierKey,
    config: &AgentConfig,
) -> Result<(), TargetError> {
    let wire = wire_protocol_for(config.protocol)?;
    let url = validate_gateway_url(&supplier.base_url)?;
    let model = config.model.trim();
    if model.is_empty() {
        return Err(TargetError::ParseError("模型不能为空".to_string()));
    }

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
            "apiKey": account.api_key.trim(),
            "wireProtocol": wire
        }),
    );

    let mut model_entry = json!({ "modelId": model });
    if let Some(tokens) = config.context_tokens() {
        model_entry["maxTokens"] = json!(tokens);
    }
    root.insert(
        "models".to_string(),
        json!({
            "defaultModelId": model,
            "list": [model_entry]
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
                    "Windows 版 Antigravity 当前已连接此 WSL（{distro}），此处 ~/.gemini/config/config.json 直接作用于桌面端与 WSL 内 agy CLI，修改后需重启 Antigravity 生效"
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

    fn apply(
        &self,
        supplier: &Supplier,
        account: &SupplierKey,
        config: &AgentConfig,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> Result<(), TargetError> {
        let dir = resolve_config_dir(AgentKind::Antigravity, env, custom_dir)?;
        write_shared_gateway(&dir, supplier, account, config)
    }

    fn disconnect(&self, custom_dir: Option<&Path>, env: Env) -> Result<(), TargetError> {
        let dir = resolve_config_dir(AgentKind::Antigravity, env, custom_dir)?;
        disconnect_shared_gateway(&dir)
    }

    fn inspect_state(
        &self,
        expected: Option<(&Supplier, &AgentConfig)>,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> (ManagedState, Option<String>, Vec<String>) {
        let mut warnings = admin_override_warnings(env);
        let (wsl_notices, covers_shared_note) = wsl_connection_notices(env);
        warnings.extend(wsl_notices);
        if !covers_shared_note {
            warnings.push("修改共享 ~/.gemini/config/config.json 会同时影响 Antigravity 桌面端与 agy CLI，且需重启 Antigravity 生效".to_string());
        }

        let Some((supplier, config)) = expected else {
            return (ManagedState::Disconnected, None, warnings);
        };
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
        let enabled = doc
            .pointer("/gateway/enabled")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let actual_url = doc
            .pointer("/gateway/url")
            .and_then(Value::as_str)
            .unwrap_or("");
        let expected_url = normalize_gateway_url(&supplier.base_url);
        let actual_model = doc
            .pointer("/models/defaultModelId")
            .and_then(Value::as_str)
            .unwrap_or("");

        if !enabled {
            return (
                ManagedState::Drifted,
                Some("gateway.enabled 未开启或已被清除".to_string()),
                warnings,
            );
        }
        if actual_url != expected_url {
            return (
                ManagedState::Drifted,
                Some(format!("网关地址已变更为 {actual_url}")),
                warnings,
            );
        }
        if actual_model != config.model.trim() {
            return (
                ManagedState::Drifted,
                Some(format!("默认模型已变更为 {actual_model}")),
                warnings,
            );
        }
        (ManagedState::Active, None, warnings)
    }

    fn preview_apply(
        &self,
        supplier: &Supplier,
        account: &SupplierKey,
        config: &AgentConfig,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> Result<ApplyPreview, TargetError> {
        let wire = wire_protocol_for(config.protocol)?;
        let url = validate_gateway_url(&supplier.base_url)?;
        let path = self.config_path(env, custom_dir)?;
        let mut changes = vec![
            PreviewChange {
                key: "gateway.enabled".to_string(),
                value: "true".to_string(),
            },
            PreviewChange {
                key: "gateway.url".to_string(),
                value: url,
            },
            PreviewChange {
                key: "gateway.apiKey".to_string(),
                value: mask_secret(&account.api_key),
            },
            PreviewChange {
                key: "gateway.wireProtocol".to_string(),
                value: wire.to_string(),
            },
            PreviewChange {
                key: "models.defaultModelId".to_string(),
                value: config.model.trim().to_string(),
            },
        ];
        if let Some(tokens) = config.context_tokens() {
            changes.push(PreviewChange {
                key: "models.list[0].maxTokens".to_string(),
                value: tokens.to_string(),
            });
        }
        let (wsl_notices, covers_shared_note) = wsl_connection_notices(env);
        let mut notes = wsl_notices;
        if !covers_shared_note {
            notes.push("此配置与 agy CLI 共享同一份 ~/.gemini/config/config.json".to_string());
            notes.push("写入后需重启 Antigravity 桌面端生效".to_string());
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
    use tempfile::TempDir;

    fn key() -> SupplierKey {
        SupplierKey {
            id: "k1".to_string(),
            name: "默认".to_string(),
            api_key: "sk-antigravity-secret".to_string(),
            remark: None,
        }
    }

    fn supplier(base_url: &str) -> Supplier {
        Supplier {
            id: "abcdef1234567890".to_string(),
            name: "relay".to_string(),
            base_url: base_url.to_string(),
            keys: vec![key()],
            default_key_id: Some("k1".to_string()),
            protocols: vec![Protocol::ChatCompletions, Protocol::Genai],
            remark: None,
            last_probe: None,
            models: vec![],
        }
    }

    fn config(protocol: Protocol) -> AgentConfig {
        AgentConfig {
            id: "b1".to_string(),
            supplier_id: "abcdef1234567890".to_string(),
            key_id: None,
            protocol,
            model: "gemini-4-neon".to_string(),
            reasoning_effort: None,
            plan_reasoning_effort: None,
            context_length: Some("200k".to_string()),
            compact_ratio: None,
            claude_models: None,
            claude_lock_effort_env: None,
            claude_auth_mode: None,
            grok_web_search: None,
            alias: "relay/gemini-4-neon".to_string(),
            enabled: true,
            claude_behaves_as: None,
        }
    }

    #[test]
    fn writes_gateway_and_preserves_user_settings_then_disconnects_cleanly() {
        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join("config.json"),
            r#"{"plugins":{"p":1},"sidecars":{},"userSettings":{"themeMode":"dark"}}"#,
        )
        .unwrap();
        let adapter = AntigravityAdapter::new();
        let sup = supplier("https://relay.example.com/v1beta/");
        let cfg = config(Protocol::Genai);

        adapter
            .apply(&sup, &key(), &cfg, Some(dir.path()), Env::Wsl)
            .unwrap();
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("config.json")).unwrap())
                .unwrap();
        assert_eq!(doc["gateway"]["enabled"], true);
        assert_eq!(doc["gateway"]["url"], "https://relay.example.com");
        assert_eq!(doc["gateway"]["wireProtocol"], "genai");
        assert_eq!(doc["models"]["defaultModelId"], "gemini-4-neon");
        assert_eq!(doc["models"]["list"][0]["maxTokens"], 200_000);
        assert_eq!(doc["userSettings"]["themeMode"], "dark");
        assert_eq!(doc["plugins"]["p"], 1);

        let (state, _, _) = adapter.inspect_state(Some((&sup, &cfg)), Some(dir.path()), Env::Wsl);
        assert_eq!(state, ManagedState::Active);

        adapter.disconnect(Some(dir.path()), Env::Wsl).unwrap();
        let after: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("config.json")).unwrap())
                .unwrap();
        assert!(after.get("gateway").is_none());
        assert!(after.get("models").is_none());
        assert_eq!(after["userSettings"]["themeMode"], "dark");
        assert_eq!(after["plugins"]["p"], 1);
    }

    #[test]
    fn rejects_non_loopback_http() {
        let dir = TempDir::new().unwrap();
        let err = AntigravityAdapter::new().apply(
            &supplier("http://relay.example.com"),
            &key(),
            &config(Protocol::ChatCompletions),
            Some(dir.path()),
            Env::Wsl,
        );
        assert!(err.is_err());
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
        assert!(win_notices[0].contains("切回本地 Windows 模式"));

        let (wsl_match, wsl_match_covers) =
            format_wsl_connection_notices(Env::Wsl, Some("Ubuntu"), Some("ubuntu"));
        assert!(wsl_match_covers);
        assert_eq!(wsl_match.len(), 1);
        assert!(wsl_match[0].contains("直接作用于桌面端与 WSL 内 agy CLI"));

        let (wsl_mismatch, wsl_mismatch_covers) =
            format_wsl_connection_notices(Env::Wsl, Some("Ubuntu"), Some("Debian"));
        assert!(!wsl_mismatch_covers);
        assert_eq!(wsl_mismatch.len(), 1);
        assert!(wsl_mismatch[0].contains("不一致"));
    }

    #[test]
    fn allows_loopback_http_and_detects_drift() {
        let dir = TempDir::new().unwrap();
        let adapter = AntigravityAdapter::new();
        let sup = supplier("http://127.0.0.1:3425");
        let cfg = config(Protocol::ChatCompletions);
        adapter
            .apply(&sup, &key(), &cfg, Some(dir.path()), Env::Wsl)
            .unwrap();

        fs::write(
            dir.path().join("config.json"),
            r#"{"gateway":{"enabled":true,"url":"http://127.0.0.1:9999","wireProtocol":"openai"},"models":{"defaultModelId":"other"}}"#,
        )
        .unwrap();
        let (state, reason, _) =
            adapter.inspect_state(Some((&sup, &cfg)), Some(dir.path()), Env::Wsl);
        assert_eq!(state, ManagedState::Drifted);
        assert!(reason.unwrap().contains("9999"));
    }
}
