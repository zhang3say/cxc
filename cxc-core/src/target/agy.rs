use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

use crate::agent::{AgentConfig, AgentKind, AgyMode};
use crate::config::Env;
use crate::detect::ManagedState;
use crate::protocol::Protocol;
use crate::supplier::{Supplier, SupplierKey};

use super::{
    AgentAdapter, ApplyPreview, PreviewChange, PreviewFile, TargetError, antigravity, backup,
    mask_secret, provider_key, read_to_string, resolve_config_dir, write_secure_file,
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

    fn model_label(supplier: &Supplier, model: &str) -> String {
        format!("{} / {}", supplier.name.trim(), model.trim())
    }

    fn standalone_model_name(base_url: &str, model: &str) -> String {
        let mut base = base_url.trim().trim_end_matches('/').to_string();
        if let Some(stripped) = base.strip_suffix("/v1beta") {
            base = stripped.trim_end_matches('/').to_string();
        }
        let model = model.trim().strip_prefix("models/").unwrap_or(model.trim());
        format!("gemini-api://{base}/models/{model}")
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

        let mode = config.agy_mode.unwrap_or_default();
        match mode {
            AgyMode::SharedGateway => {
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
                write_json(&settings_path, &doc)
            }
            AgyMode::StandaloneGemini => {
                if config.protocol != Protocol::Genai {
                    return Err(TargetError::ParseError(
                        "agy 独立直连模式仅支持 Google Gemini (GenAI) 协议".to_string(),
                    ));
                }

                backup(&settings_path)?;
                let mut doc = load_json_or_empty(&settings_path)?;
                let obj = doc.as_object_mut().unwrap();
                obj.entry("$schema".to_string())
                    .or_insert_with(|| json!(AGY_SCHEMA_URL));
                obj.insert("modelProvider".to_string(), json!("gemini"));

                let key = provider_key(supplier);
                let label = Self::model_label(supplier, &config.model);
                obj.insert("model".to_string(), json!(label));

                if !obj.get("customModelsConfig").is_some_and(Value::is_object) {
                    obj.insert("customModelsConfig".to_string(), json!({}));
                }
                let cmc = obj
                    .get_mut("customModelsConfig")
                    .and_then(Value::as_object_mut)
                    .unwrap();
                if !cmc.get("customModels").is_some_and(Value::is_object) {
                    cmc.insert("customModels".to_string(), json!({}));
                }
                let mut entry = json!({
                    "modelName": Self::standalone_model_name(&supplier.base_url, &config.model),
                    "label": label,
                });
                if let Some(tokens) = config.context_tokens() {
                    entry["maxTokens"] = json!(tokens);
                }
                cmc.get_mut("customModels")
                    .and_then(Value::as_object_mut)
                    .unwrap()
                    .insert(key, entry);

                write_json(&settings_path, &doc)
            }
        }
    }

    fn disconnect(&self, custom_dir: Option<&Path>, env: Env) -> Result<(), TargetError> {
        let dir = resolve_config_dir(AgentKind::Agy, env, custom_dir)?;
        let settings_path = dir.join("settings.json");
        let mut had_standalone = false;
        let mut removed_labels: Vec<String> = Vec::new();

        if settings_path.exists() {
            backup(&settings_path)?;
            let mut doc = load_json_or_empty(&settings_path)?;
            if let Some(obj) = doc.as_object_mut() {
                if obj
                    .get("modelProvider")
                    .and_then(Value::as_str)
                    .is_some_and(|v| v == "gemini")
                {
                    had_standalone = true;
                    obj.remove("modelProvider");
                }
                if let Some(cmc) = obj
                    .get_mut("customModelsConfig")
                    .and_then(Value::as_object_mut)
                {
                    if let Some(models) = cmc.get_mut("customModels").and_then(Value::as_object_mut)
                    {
                        let keys: Vec<String> = models
                            .keys()
                            .filter(|k| k.starts_with("cxc-"))
                            .cloned()
                            .collect();
                        for key in keys {
                            if let Some(val) = models.remove(&key)
                                && let Some(label) = val.get("label").and_then(Value::as_str)
                            {
                                removed_labels.push(label.to_string());
                            }
                        }
                        if models.is_empty() {
                            cmc.remove("customModels");
                        }
                    }
                    if cmc.is_empty() {
                        obj.remove("customModelsConfig");
                    }
                }
                if let Some(current_model) = obj.get("model").and_then(Value::as_str)
                    && (had_standalone && removed_labels.iter().any(|l| l == current_model))
                {
                    obj.remove("model");
                } else if !had_standalone {
                    // 共享模式下同步清理 model
                    obj.remove("model");
                }
            }
            write_json(&settings_path, &doc)?;
        }

        if !had_standalone {
            let shared_dir = Self::shared_config_dir(env, custom_dir)?;
            let shared_file = shared_dir.join("config.json");
            if shared_file.exists() {
                antigravity::disconnect_shared_gateway(&shared_dir)?;
            }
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
        let mode = config.agy_mode.unwrap_or_default();
        match mode {
            AgyMode::SharedGateway => {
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
            AgyMode::StandaloneGemini => {
                warnings.push(
                    "独立直连模式不写入 API Key，请在终端环境中设置 GEMINI_API_KEY".to_string(),
                );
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
                let provider = doc
                    .get("modelProvider")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if provider != "gemini" {
                    return (
                        ManagedState::Drifted,
                        Some("modelProvider 已不再是 \"gemini\"".to_string()),
                        warnings,
                    );
                }
                let expected_label = Self::model_label(supplier, &config.model);
                let actual_model = doc.get("model").and_then(Value::as_str).unwrap_or("");
                if actual_model != expected_label {
                    return (
                        ManagedState::Drifted,
                        Some(format!("model 已变更为 {actual_model}")),
                        warnings,
                    );
                }
                let key = provider_key(supplier);
                let expected_model_name =
                    Self::standalone_model_name(&supplier.base_url, &config.model);
                let actual_model_name = doc
                    .get("customModelsConfig")
                    .and_then(|v| v.get("customModels"))
                    .and_then(|v| v.get(&key))
                    .and_then(|v| v.get("modelName"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if actual_model_name != expected_model_name {
                    return (
                        ManagedState::Drifted,
                        Some(format!(
                            "customModels.{key}.modelName 已变更为 {actual_model_name}"
                        )),
                        warnings,
                    );
                }
                (ManagedState::Active, None, warnings)
            }
        }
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
        match config.agy_mode.unwrap_or_default() {
            AgyMode::SharedGateway => {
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
            AgyMode::StandaloneGemini => {
                if config.protocol != Protocol::Genai {
                    return Err(TargetError::ParseError(
                        "agy 独立直连模式仅支持 Google Gemini (GenAI) 协议".to_string(),
                    ));
                }
                let key = provider_key(supplier);
                let label = Self::model_label(supplier, &config.model);
                let model_name = Self::standalone_model_name(&supplier.base_url, &config.model);
                let mut changes = vec![
                    PreviewChange {
                        key: "modelProvider".to_string(),
                        value: "gemini".to_string(),
                    },
                    PreviewChange {
                        key: "model".to_string(),
                        value: label.clone(),
                    },
                    PreviewChange {
                        key: format!("customModelsConfig.customModels.{key}.modelName"),
                        value: model_name,
                    },
                ];
                if let Some(tokens) = config.context_tokens() {
                    changes.push(PreviewChange {
                        key: format!("customModelsConfig.customModels.{key}.maxTokens"),
                        value: tokens.to_string(),
                    });
                }
                Ok(ApplyPreview {
                    files: vec![PreviewFile {
                        path: settings_path.to_string_lossy().to_string(),
                        exists: settings_path.exists(),
                        changes,
                    }],
                    notes: vec![format!(
                        "请先在 shell 设置环境变量：export GEMINI_API_KEY=\"{}\"",
                        mask_secret(&account.api_key)
                    )],
                })
            }
        }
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

    fn config(protocol: Protocol, mode: AgyMode) -> AgentConfig {
        AgentConfig {
            id: "b1".to_string(),
            supplier_id: "abcdef1234567890".to_string(),
            key_id: None,
            protocol,
            model: "gemini-4-neon".to_string(),
            reasoning_effort: Some("high".to_string()),
            plan_reasoning_effort: None,
            context_length: Some("1m".to_string()),
            compact_ratio: None,
            claude_models: None,
            claude_lock_effort_env: None,
            claude_auth_mode: None,
            grok_web_search: None,
            agy_mode: Some(mode),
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
        let cfg = config(Protocol::ChatCompletions, AgyMode::SharedGateway);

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
    fn standalone_gemini_mode_does_not_touch_shared_config() {
        let root = TempDir::new().unwrap();
        let agy_dir = root.path().join("antigravity-cli");
        let shared_dir = root.path().join("config");
        fs::create_dir_all(&agy_dir).unwrap();
        fs::create_dir_all(&shared_dir).unwrap();
        fs::write(shared_dir.join("config.json"), r#"{"keep":true}"#).unwrap();

        let adapter = AgyAdapter::new();
        let sup = supplier("https://relay.example.com/v1beta");
        let cfg = config(Protocol::Genai, AgyMode::StandaloneGemini);

        adapter
            .apply(&sup, &key(), &cfg, Some(&agy_dir), Env::Wsl)
            .unwrap();

        let settings: Value =
            serde_json::from_str(&fs::read_to_string(agy_dir.join("settings.json")).unwrap())
                .unwrap();
        assert_eq!(settings["modelProvider"], "gemini");
        assert_eq!(settings["model"], "relay / gemini-4-neon");
        assert_eq!(
            settings["customModelsConfig"]["customModels"]["cxc-abcdef12"]["modelName"],
            "gemini-api://https://relay.example.com/models/gemini-4-neon"
        );
        let shared: Value =
            serde_json::from_str(&fs::read_to_string(shared_dir.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(shared, json!({"keep": true}));

        adapter.disconnect(Some(&agy_dir), Env::Wsl).unwrap();
        let after: Value =
            serde_json::from_str(&fs::read_to_string(agy_dir.join("settings.json")).unwrap())
                .unwrap();
        assert!(after.get("modelProvider").is_none());
        assert!(after.get("customModelsConfig").is_none());
        assert!(after.get("model").is_none());
    }

    #[test]
    fn shared_gateway_detects_missing_or_corrupt_settings_and_standalone_url_drift() {
        let root = TempDir::new().unwrap();
        let agy_dir = root.path().join("antigravity-cli");
        let shared_dir = root.path().join("config");
        fs::create_dir_all(&agy_dir).unwrap();
        fs::create_dir_all(&shared_dir).unwrap();
        let adapter = AgyAdapter::new();
        let sup = supplier("https://relay.example.com");
        let shared_cfg = config(Protocol::ChatCompletions, AgyMode::SharedGateway);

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

        let solo_cfg = config(Protocol::Genai, AgyMode::StandaloneGemini);
        adapter
            .apply(&sup, &key(), &solo_cfg, Some(&agy_dir), Env::Wsl)
            .unwrap();
        let changed_sup = supplier("https://other.example.com");
        assert_eq!(
            adapter
                .inspect_state(Some((&changed_sup, &solo_cfg)), Some(&agy_dir), Env::Wsl)
                .0,
            ManagedState::Drifted
        );
    }
}
