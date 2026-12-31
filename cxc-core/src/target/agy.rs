use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

use crate::agent::AgentKind;
use crate::config::Env;
use crate::detect::ManagedState;

use super::{
    AgentAdapter, ApplyPreview, PreviewChange, PreviewFile, ProxySlotView, TargetError,
    antigravity, backup, read_to_string, resolve_config_dir, write_secure_file,
};

const AGY_SCHEMA_URL: &str = "https://antigravity.google/schemas/v1/settings.json";

pub struct AgyAdapter;

impl AgyAdapter {
    pub fn new() -> Self {
        Self
    }

    fn shared_config_dir(env: Env, custom_dir: Option<&Path>) -> Result<PathBuf, TargetError> {
        if let Some(dir) = custom_dir
            && let Some(parent) = dir.parent()
        {
            return Ok(parent.join("config"));
        }
        resolve_config_dir(AgentKind::Antigravity, env, None)
    }

    /// 仅清理 `agy` 自身的 `settings.json`，不动共享的 `~/.gemini/config/config.json`。
    /// 当同环境 Antigravity 桌面端仍保持已接入时使用。
    pub fn disconnect_settings_only(
        &self,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> Result<(), TargetError> {
        let dir = resolve_config_dir(AgentKind::Agy, env, custom_dir)?;
        let settings_path = dir.join("settings.json");
        if !settings_path.exists() {
            return Ok(());
        }
        backup(&settings_path)?;
        let mut doc = load_json_or_empty(&settings_path)?;
        if let Some(obj) = doc.as_object_mut() {
            if obj
                .get("modelProvider")
                .and_then(Value::as_str)
                .is_some_and(|v| v == "gemini")
            {
                obj.remove("modelProvider");
            }
            obj.remove("customModelsConfig");
            obj.remove("model");
        }
        write_json(&settings_path, &doc)
    }
}

impl Default for AgyAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentAdapter for AgyAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Agy
    }

    fn config_path(&self, env: Env, custom_dir: Option<&Path>) -> Result<PathBuf, TargetError> {
        Ok(resolve_config_dir(AgentKind::Agy, env, custom_dir)?.join("settings.json"))
    }

    fn apply_slot(
        &self,
        slot: &ProxySlotView,
        custom_dir: Option<&Path>,
    ) -> Result<(), TargetError> {
        let default_route = slot.default_route.as_ref().ok_or_else(|| {
            TargetError::ParseError(
                "agy CLI 在当前线协议下至少需要一条已启用的模型绑定才能接入本地代理".to_string(),
            )
        })?;
        let dir = resolve_config_dir(AgentKind::Agy, slot.env, custom_dir)?;
        fs::create_dir_all(&dir).map_err(|source| TargetError::WriteError {
            path: dir.clone(),
            source,
        })?;
        let settings_path = dir.join("settings.json");
        let shared_dir = Self::shared_config_dir(slot.env, custom_dir)?;
        antigravity::write_shared_proxy_gateway(&shared_dir, slot)?;

        backup(&settings_path)?;
        let mut doc = load_json_or_empty(&settings_path)?;
        let obj = doc.as_object_mut().unwrap();
        obj.entry("$schema".to_string())
            .or_insert_with(|| json!(AGY_SCHEMA_URL));
        obj.insert("model".to_string(), json!(default_route.alias));
        // 彻底清理历史独立直连遗留字段，确保走共享本地代理网关。
        if obj
            .get("modelProvider")
            .and_then(Value::as_str)
            .is_some_and(|v| v == "gemini")
        {
            obj.remove("modelProvider");
        }
        obj.remove("customModelsConfig");
        write_json(&settings_path, &doc)
    }

    fn disconnect(&self, custom_dir: Option<&Path>, env: Env) -> Result<(), TargetError> {
        self.disconnect_settings_only(custom_dir, env)?;
        let shared_dir = Self::shared_config_dir(env, custom_dir)?;
        let shared_file = shared_dir.join("config.json");
        if shared_file.exists() {
            antigravity::disconnect_shared_gateway(&shared_dir)?;
        }
        Ok(())
    }

    fn inspect_slot(
        &self,
        expected: Option<&ProxySlotView>,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> (ManagedState, Option<String>, Vec<String>) {
        let mut warnings = antigravity::admin_override_warnings(env);
        let Some(slot) = expected else {
            return (ManagedState::Disconnected, None, warnings);
        };
        warnings.push(
            "共享本地代理网关与 Antigravity 桌面端共用 ~/.gemini/config/config.json".to_string(),
        );
        let shared_dir = match Self::shared_config_dir(env, custom_dir) {
            Ok(dir) => dir,
            Err(err) => {
                return (ManagedState::Drifted, Some(err.to_string()), warnings);
            }
        };
        let (state, reason, antigravity_warnings) =
            antigravity::AntigravityAdapter::new().inspect_slot(Some(slot), Some(&shared_dir), env);
        for w in antigravity_warnings {
            if !warnings.contains(&w) {
                warnings.push(w);
            }
        }
        if state != ManagedState::Active {
            return (state, reason, warnings);
        }
        let Ok(settings_path) = self.config_path(env, custom_dir) else {
            return (
                ManagedState::Drifted,
                Some("无法定位 settings.json".to_string()),
                warnings,
            );
        };
        if !settings_path.exists() {
            return (
                ManagedState::Drifted,
                Some("settings.json 不存在".to_string()),
                warnings,
            );
        }
        let Ok(doc) = load_json_or_empty(&settings_path) else {
            return (
                ManagedState::Drifted,
                Some("settings.json 解析失败".to_string()),
                warnings,
            );
        };
        let actual_model = doc.get("model").and_then(Value::as_str).unwrap_or("");
        if actual_model.is_empty() {
            return (
                ManagedState::Drifted,
                Some("settings.json 缺少 model 字段".to_string()),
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
        let default_route = slot.default_route.as_ref().ok_or_else(|| {
            TargetError::ParseError(
                "agy CLI 在当前线协议下至少需要一条已启用的模型绑定才能接入本地代理".to_string(),
            )
        })?;
        let settings_path = self.config_path(slot.env, custom_dir)?;
        let shared_dir = Self::shared_config_dir(slot.env, custom_dir)?;
        let mut preview =
            antigravity::AntigravityAdapter::new().preview_slot(slot, Some(&shared_dir))?;
        preview.files.push(PreviewFile {
            path: settings_path.to_string_lossy().to_string(),
            exists: settings_path.exists(),
            changes: vec![
                PreviewChange {
                    key: "$schema".to_string(),
                    value: AGY_SCHEMA_URL.to_string(),
                },
                PreviewChange {
                    key: "model".to_string(),
                    value: default_route.alias.clone(),
                },
            ],
        });
        Ok(preview)
    }
}

fn load_json_or_empty(path: &Path) -> Result<Value, TargetError> {
    if !path.exists() {
        return Ok(json!({}));
    }
    let data = read_to_string(path)?;
    let doc: Value = serde_json::from_str(&data)
        .map_err(|err| TargetError::ParseError(format!("settings.json 解析失败: {err}")))?;
    if doc.is_object() {
        Ok(doc)
    } else {
        Ok(json!({}))
    }
}

fn write_json(path: &Path, doc: &Value) -> Result<(), TargetError> {
    let output = serde_json::to_string_pretty(doc)
        .map_err(|err| TargetError::SerializeError(err.to_string()))?;
    write_secure_file(path, output.as_bytes()).map_err(|source| TargetError::WriteError {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Protocol;
    use crate::target::ProxyRouteView;
    use tempfile::TempDir;

    fn sample_slot() -> ProxySlotView {
        let r1 = ProxyRouteView {
            binding_id: "g1".to_string(),
            alias: "relay/gemini-2.5-pro".to_string(),
            display_name: "gemini-2.5-pro (Relay)".to_string(),
            protocol: Protocol::ChatCompletions,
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
            kind: AgentKind::Agy,
            env: Env::Wsl,
            port: 52033,
            token: "cxc_local_agy_tok".to_string(),
            default_route: Some(r1.clone()),
            routes: vec![r1],
            antigravity_wire_protocol: Some(Protocol::ChatCompletions),
        }
    }

    #[test]
    fn shared_proxy_mode_writes_both_files_cleans_legacy_and_disconnects() {
        let root = TempDir::new().unwrap();
        let agy_dir = root.path().join("antigravity-cli");
        let shared_dir = root.path().join("config");
        fs::create_dir_all(&agy_dir).unwrap();
        fs::create_dir_all(&shared_dir).unwrap();
        fs::write(
            agy_dir.join("settings.json"),
            r#"{"trustedWorkspaces":["/tmp/demo"],"modelProvider":"gemini","customModelsConfig":{"customModels":{"cxc-old":{}}}}"#,
        )
        .unwrap();
        fs::write(
            shared_dir.join("config.json"),
            r#"{"userSettings":{"themeMode":"dark"}}"#,
        )
        .unwrap();

        let adapter = AgyAdapter::new();
        let slot = sample_slot();
        adapter.apply_slot(&slot, Some(&agy_dir)).unwrap();

        let settings: Value =
            serde_json::from_str(&fs::read_to_string(agy_dir.join("settings.json")).unwrap())
                .unwrap();
        assert_eq!(settings["model"], "relay/gemini-2.5-pro");
        assert!(settings.get("modelProvider").is_none());
        assert!(settings.get("customModelsConfig").is_none());
        assert_eq!(settings["trustedWorkspaces"][0], "/tmp/demo");

        let shared: Value =
            serde_json::from_str(&fs::read_to_string(shared_dir.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(
            shared["gateway"]["url"],
            "http://127.0.0.1:52033/a/antigravity/wsl/openai/v1"
        );
        assert_eq!(shared["gateway"]["apiKey"], "cxc_local_agy_tok");
        assert_eq!(shared["gateway"]["wireProtocol"], "openai");

        let (state, reason, _) = adapter.inspect_slot(Some(&slot), Some(&agy_dir), Env::Wsl);
        assert_eq!(state, ManagedState::Active, "reason: {reason:?}");

        adapter.disconnect(Some(&agy_dir), Env::Wsl).unwrap();
        let shared_after: Value =
            serde_json::from_str(&fs::read_to_string(shared_dir.join("config.json")).unwrap())
                .unwrap();
        assert!(shared_after.get("gateway").is_none());
        assert_eq!(shared_after["userSettings"]["themeMode"], "dark");
    }
}
