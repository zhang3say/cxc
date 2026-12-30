use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

use crate::agent::{AgentConfig, AgentKind};
use crate::config::Env;
use crate::detect::ManagedState;
use crate::supplier::{Supplier, SupplierKey};

use super::{
    AgentAdapter, ApplyPreview, PreviewChange, PreviewFile, TargetError, antigravity, backup,
    read_to_string, resolve_config_dir, write_secure_file,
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

    fn apply(
        &self,
        supplier: &Supplier,
        account: &SupplierKey,
        config: &AgentConfig,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> Result<(), TargetError> {
        let dir = resolve_config_dir(AgentKind::Agy, env, custom_dir)?;
        fs::create_dir_all(&dir).map_err(|source| TargetError::WriteError {
            path: dir.clone(),
            source,
        })?;
        let settings_path = dir.join("settings.json");
        let shared_dir = Self::shared_config_dir(env, custom_dir)?;
        antigravity::write_shared_gateway(&shared_dir, supplier, account, config)?;

        backup(&settings_path)?;
        let mut doc = load_json_or_empty(&settings_path)?;
        let obj = doc.as_object_mut().unwrap();
        obj.entry("$schema".to_string())
            .or_insert_with(|| json!(AGY_SCHEMA_URL));
        obj.insert("model".to_string(), json!(config.model.trim()));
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
        let dir = resolve_config_dir(AgentKind::Agy, env, custom_dir)?;
        let settings_path = dir.join("settings.json");
        if settings_path.exists() {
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
            write_json(&settings_path, &doc)?;
        }

        let shared_dir = Self::shared_config_dir(env, custom_dir)?;
        let shared_file = shared_dir.join("config.json");
        if shared_file.exists() {
            antigravity::disconnect_shared_gateway(&shared_dir)?;
        }
        Ok(())
    }

    fn inspect_state(
        &self,
        expected: Option<(&Supplier, &AgentConfig)>,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> (ManagedState, Option<String>, Vec<String>) {
        let mut warnings = antigravity::admin_override_warnings(env);
        let Some((supplier, config)) = expected else {
            return (ManagedState::Disconnected, None, warnings);
        };
        warnings.push("共享 Gateway 模式会同时影响 Antigravity 桌面端".to_string());
        let shared_dir = match Self::shared_config_dir(env, custom_dir) {
            Ok(dir) => dir,
            Err(err) => {
                return (ManagedState::Drifted, Some(err.to_string()), warnings);
            }
        };
        let (state, reason, antigravity_warnings) = antigravity::AntigravityAdapter::new()
            .inspect_state(Some((supplier, config)), Some(&shared_dir), env);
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
        match doc.get("model").and_then(Value::as_str) {
            Some(model) if model == config.model.trim() => {}
            Some(model) => {
                return (
                    ManagedState::Drifted,
                    Some(format!("settings.json 中的 model 已变更为 {model}")),
                    warnings,
                );
            }
            None => {
                return (
                    ManagedState::Drifted,
                    Some("settings.json 缺少 model 字段".to_string()),
                    warnings,
                );
            }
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
        let settings_path = self.config_path(env, custom_dir)?;
        let shared_dir = Self::shared_config_dir(env, custom_dir)?;
        let mut preview = antigravity::AntigravityAdapter::new().preview_apply(
            supplier,
            account,
            config,
            Some(&shared_dir),
            env,
        )?;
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
                    value: config.model.trim().to_string(),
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
    use tempfile::TempDir;

    use crate::protocol::Protocol;

    fn key() -> SupplierKey {
        SupplierKey {
            id: "k1".to_string(),
            name: "默认".to_string(),
            api_key: "sk-agy-secret".to_string(),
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
            alias: "relay/gemini-4-neon".to_string(),
            enabled: true,
            reasoning_effort: Some("high".to_string()),
            plan_reasoning_effort: None,
            context_length: Some("1m".to_string()),
            compact_ratio: None,
            claude_models: None,
            claude_lock_effort_env: None,
            claude_auth_mode: None,
            claude_behaves_as: None,
            grok_web_search: None,
        }
    }

    #[test]
    fn shared_gateway_mode_writes_both_files_and_disconnects() {
        let root = TempDir::new().unwrap();
        let agy_dir = root.path().join("antigravity-cli");
        let shared_dir = root.path().join("config");
        fs::create_dir_all(&agy_dir).unwrap();
        fs::create_dir_all(&shared_dir).unwrap();
        fs::write(
            agy_dir.join("settings.json"),
            r#"{"trustedWorkspaces":["/tmp/demo"],"notifications":true}"#,
        )
        .unwrap();
        fs::write(
            shared_dir.join("config.json"),
            r#"{"userSettings":{"themeMode":"dark"}}"#,
        )
        .unwrap();

        let adapter = AgyAdapter::new();
        let sup = supplier("https://relay.example.com");
        let cfg = config(Protocol::ChatCompletions);

        adapter
            .apply(&sup, &key(), &cfg, Some(&agy_dir), Env::Wsl)
            .unwrap();

        let settings: Value =
            serde_json::from_str(&fs::read_to_string(agy_dir.join("settings.json")).unwrap())
                .unwrap();
        assert_eq!(settings["model"], "gemini-4-neon");
        assert_eq!(settings["trustedWorkspaces"][0], "/tmp/demo");
        let shared: Value =
            serde_json::from_str(&fs::read_to_string(shared_dir.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(shared["gateway"]["wireProtocol"], "openai");
        assert_eq!(shared["userSettings"]["themeMode"], "dark");

        adapter.disconnect(Some(&agy_dir), Env::Wsl).unwrap();
        let shared_after: Value =
            serde_json::from_str(&fs::read_to_string(shared_dir.join("config.json")).unwrap())
                .unwrap();
        assert!(shared_after.get("gateway").is_none());
        assert_eq!(shared_after["userSettings"]["themeMode"], "dark");
    }

    #[test]
    fn shared_gateway_detects_missing_or_corrupt_settings() {
        let root = TempDir::new().unwrap();
        let agy_dir = root.path().join("antigravity-cli");
        let shared_dir = root.path().join("config");
        fs::create_dir_all(&agy_dir).unwrap();
        fs::create_dir_all(&shared_dir).unwrap();
        let adapter = AgyAdapter::new();
        let sup = supplier("https://relay.example.com");
        let shared_cfg = config(Protocol::ChatCompletions);

        adapter
            .apply(&sup, &key(), &shared_cfg, Some(&agy_dir), Env::Wsl)
            .unwrap();
        assert_eq!(
            adapter
                .inspect_state(Some((&sup, &shared_cfg)), Some(&agy_dir), Env::Wsl)
                .0,
            ManagedState::Active
        );

        fs::write(agy_dir.join("settings.json"), "{broken").unwrap();
        assert_eq!(
            adapter
                .inspect_state(Some((&sup, &shared_cfg)), Some(&agy_dir), Env::Wsl)
                .0,
            ManagedState::Drifted
        );

        fs::remove_file(agy_dir.join("settings.json")).unwrap();
        assert_eq!(
            adapter
                .inspect_state(Some((&sup, &shared_cfg)), Some(&agy_dir), Env::Wsl)
                .0,
            ManagedState::Drifted
        );
    }
}
