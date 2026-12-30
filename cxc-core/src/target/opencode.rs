use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

use crate::agent::{AgentConfig, AgentKind};
use crate::config::Env;
use crate::detect::ManagedState;
use crate::protocol::Protocol;
use crate::supplier::{Supplier, SupplierKey};

use super::{
    AgentAdapter, ApplyPreview, PreviewChange, PreviewFile, TargetError, backup, mask_secret,
    parse_jsonc, provider_key, read_to_string, resolve_config_dir, write_secure_file,
};

pub struct OpenCodeAdapter;

impl OpenCodeAdapter {
    pub fn new() -> Self {
        Self
    }

    fn npm_v1(protocol: Protocol) -> Result<&'static str, TargetError> {
        match protocol {
            Protocol::ChatCompletions => Ok("@ai-sdk/openai-compatible"),
            Protocol::Messages => Ok("@ai-sdk/anthropic"),
            Protocol::Responses => Ok("@ai-sdk/openai"),
            Protocol::Genai => Err(TargetError::ParseError(
                "OpenCode 暂不支持 Google Gemini (GenAI) 协议".to_string(),
            )),
        }
    }

    fn package_v2(protocol: Protocol) -> Result<&'static str, TargetError> {
        match protocol {
            Protocol::ChatCompletions => Ok("@opencode/ai/providers/openai-compatible"),
            Protocol::Responses => Ok("@opencode/ai/providers/openai-compatible/responses"),
            Protocol::Messages => Ok("@opencode/ai/providers/anthropic-compatible"),
            Protocol::Genai => Err(TargetError::ParseError(
                "OpenCode 暂不支持 Google Gemini (GenAI) 协议".to_string(),
            )),
        }
    }

    fn resolve_file(dir: &Path) -> PathBuf {
        let jsonc = dir.join("opencode.jsonc");
        if jsonc.exists() {
            jsonc
        } else {
            dir.join("opencode.json")
        }
    }

    fn uses_legacy_v1(doc: &Value) -> bool {
        if doc.get("providers").is_some() {
            return false;
        }
        doc.get("provider")
            .and_then(Value::as_object)
            .is_some_and(|map| map.keys().any(|k| !k.starts_with("cxc-")))
    }
}

impl Default for OpenCodeAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentAdapter for OpenCodeAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::OpenCode
    }

    fn config_path(&self, env: Env, custom_dir: Option<&Path>) -> Result<PathBuf, TargetError> {
        let dir = resolve_config_dir(AgentKind::OpenCode, env, custom_dir)?;
        Ok(Self::resolve_file(&dir))
    }

    fn apply(
        &self,
        supplier: &Supplier,
        account: &SupplierKey,
        config: &AgentConfig,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> Result<(), TargetError> {
        let dir = resolve_config_dir(AgentKind::OpenCode, env, custom_dir)?;
        fs::create_dir_all(&dir).map_err(|error| TargetError::WriteError {
            path: dir.clone(),
            source: error,
        })?;
        let config_path = Self::resolve_file(&dir);
        backup(&config_path)?;

        let mut doc: Value = if config_path.exists() {
            let data = read_to_string(&config_path)?;
            parse_jsonc(&data).map_err(|error| {
                TargetError::ParseError(format!("opencode 配置解析失败: {error}"))
            })?
        } else {
            json!({ "$schema": "https://opencode.ai/config.json" })
        };

        if !doc.is_object() {
            doc = json!({ "$schema": "https://opencode.ai/config.json" });
        }

        let key = provider_key(supplier);
        let model = config.model.trim();

        if Self::uses_legacy_v1(&doc) {
            let npm = Self::npm_v1(config.protocol)?;
            if !doc.get("provider").is_some_and(Value::is_object) {
                doc["provider"] = json!({});
            }
            let mut model_config = Map::new();
            model_config.insert("name".to_string(), json!(model));
            if let Some(tokens) = config.context_tokens() {
                model_config.insert("limit".to_string(), json!({ "context": tokens }));
            }
            let mut options = Map::new();
            if let Some(level) = config.reasoning_effort_level() {
                options.insert("reasoningEffort".to_string(), json!(level));
            }
            if config.protocol == Protocol::Responses {
                options.insert("useResponses".to_string(), json!(true));
            }
            if !options.is_empty() {
                model_config.insert("options".to_string(), Value::Object(options));
            }
            let mut models = Map::new();
            models.insert(model.to_string(), Value::Object(model_config));
            doc["provider"][&key] = json!({
                "npm": npm,
                "name": supplier.name,
                "options": {
                    "baseURL": supplier.base_url.trim(),
                    "apiKey": account.api_key.trim()
                },
                "models": Value::Object(models)
            });
        } else {
            let package = Self::package_v2(config.protocol)?;
            if !doc.get("providers").is_some_and(Value::is_object) {
                doc["providers"] = json!({});
            }
            let mut model_config = Map::new();
            model_config.insert("name".to_string(), json!(model));
            if let Some(tokens) = config.context_tokens() {
                model_config.insert("limit".to_string(), json!({ "context": tokens }));
            }
            if let Some(level) = config.reasoning_effort_level() {
                model_config.insert("settings".to_string(), json!({ "reasoningEffort": level }));
            }
            let mut models = Map::new();
            models.insert(model.to_string(), Value::Object(model_config));
            doc["providers"][&key] = json!({
                "name": supplier.name,
                "package": package,
                "settings": {
                    "baseURL": supplier.base_url.trim(),
                    "apiKey": account.api_key.trim()
                },
                "models": Value::Object(models)
            });
        }

        doc["model"] = json!(format!("{key}/{model}"));

        if let Some(ratio) = config.compact_ratio_percent() {
            let buffer_pct = 100 - ratio;
            if let Some(compaction) = doc.get_mut("compaction").and_then(Value::as_object_mut) {
                compaction.insert("auto".to_string(), json!(true));
                compaction.insert("buffer".to_string(), json!(format!("{buffer_pct}%")));
                compaction.remove("reserved");
            } else {
                doc["compaction"] = json!({
                    "auto": true,
                    "buffer": format!("{buffer_pct}%")
                });
            }
        } else if let Some(compaction) = doc.get_mut("compaction").and_then(Value::as_object_mut) {
            compaction.remove("buffer");
            compaction.remove("reserved");
        }

        let output = serde_json::to_string_pretty(&doc)
            .map_err(|error| TargetError::SerializeError(error.to_string()))?;
        write_secure_file(&config_path, output.as_bytes()).map_err(|error| {
            TargetError::WriteError {
                path: config_path.clone(),
                source: error,
            }
        })?;
        Ok(())
    }

    fn disconnect(&self, custom_dir: Option<&Path>, env: Env) -> Result<(), TargetError> {
        let config_path = self.config_path(env, custom_dir)?;
        if !config_path.exists() {
            return Ok(());
        }
        backup(&config_path)?;
        let data = read_to_string(&config_path)?;
        let mut doc = parse_jsonc(&data)
            .map_err(|error| TargetError::ParseError(format!("opencode 配置解析失败: {error}")))?;
        if let Some(obj) = doc.as_object_mut() {
            for section in ["providers", "provider"] {
                if let Some(map) = obj.get_mut(section).and_then(Value::as_object_mut) {
                    let keys: Vec<String> = map
                        .keys()
                        .filter(|k| k.starts_with("cxc-"))
                        .cloned()
                        .collect();
                    for k in keys {
                        map.remove(&k);
                    }
                    if map.is_empty() {
                        obj.remove(section);
                    }
                }
            }
            if obj
                .get("model")
                .and_then(Value::as_str)
                .is_some_and(|m| m.starts_with("cxc-"))
            {
                obj.remove("model");
            }
        }
        let output = serde_json::to_string_pretty(&doc)
            .map_err(|error| TargetError::SerializeError(error.to_string()))?;
        write_secure_file(&config_path, output.as_bytes()).map_err(|error| {
            TargetError::WriteError {
                path: config_path,
                source: error,
            }
        })
    }

    fn inspect_state(
        &self,
        expected: Option<(&Supplier, &AgentConfig)>,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> (ManagedState, Option<String>, Vec<String>) {
        let mut warnings = Vec::new();
        #[cfg(target_os = "windows")]
        if env == Env::Windows
            && let Ok(appdata) = std::env::var("APPDATA")
        {
            let legacy = Path::new(&appdata).join("opencode/opencode.json");
            if legacy.exists() {
                warnings.push(
                    "检测到旧路径 %APPDATA%\\opencode\\opencode.json，新版 OpenCode 官方使用 %USERPROFILE%\\.config\\opencode".to_string(),
                );
            }
        }

        let path = match self.config_path(env, custom_dir) {
            Ok(p) => p,
            Err(_) => {
                return (
                    if expected.is_some() {
                        ManagedState::Drifted
                    } else {
                        ManagedState::Disconnected
                    },
                    expected.map(|_| "无法定位 opencode 配置文件".to_string()),
                    warnings,
                );
            }
        };

        let doc = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| parse_jsonc(&raw).ok());
        if let Some(ref value) = doc
            && Self::uses_legacy_v1(value)
        {
            warnings.push(
                "检测到 OpenCode V1 旧版 provider 格式，已保持兼容写入；建议升级到 V2 providers 结构".to_string(),
            );
        }

        let Some((supplier, config)) = expected else {
            return (ManagedState::Disconnected, None, warnings);
        };
        let Some(doc) = doc else {
            return (
                ManagedState::Drifted,
                Some("opencode 配置文件缺失或解析失败".to_string()),
                warnings,
            );
        };
        let expected_model = format!("{}/{}", provider_key(supplier), config.model.trim());
        let actual_model = doc.get("model").and_then(Value::as_str).unwrap_or("");
        if actual_model != expected_model {
            return (
                ManagedState::Drifted,
                Some(format!("model 已变更为 \"{actual_model}\"")),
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
        let path = self.config_path(env, custom_dir)?;
        let legacy_v1 = if path.exists() {
            fs::read_to_string(&path)
                .ok()
                .and_then(|raw| parse_jsonc(&raw).ok())
                .is_some_and(|doc| Self::uses_legacy_v1(&doc))
        } else {
            false
        };
        let key = provider_key(supplier);
        let model = config.model.trim();
        let mut changes = if legacy_v1 {
            let npm = Self::npm_v1(config.protocol)?;
            let mut list = vec![
                PreviewChange {
                    key: "model".to_string(),
                    value: format!("{key}/{model}"),
                },
                PreviewChange {
                    key: format!("provider.{key}.npm"),
                    value: npm.to_string(),
                },
                PreviewChange {
                    key: format!("provider.{key}.options.baseURL"),
                    value: supplier.base_url.trim().to_string(),
                },
                PreviewChange {
                    key: format!("provider.{key}.options.apiKey"),
                    value: mask_secret(&account.api_key),
                },
            ];
            if let Some(ratio) = config.compact_ratio_percent() {
                list.push(PreviewChange {
                    key: "compaction.reserved".to_string(),
                    value: format!("{}%", 100 - ratio),
                });
            }
            list
        } else {
            let package = Self::package_v2(config.protocol)?;
            let mut list = vec![
                PreviewChange {
                    key: "model".to_string(),
                    value: format!("{key}/{model}"),
                },
                PreviewChange {
                    key: format!("providers.{key}.package"),
                    value: package.to_string(),
                },
                PreviewChange {
                    key: format!("providers.{key}.settings.baseURL"),
                    value: supplier.base_url.trim().to_string(),
                },
                PreviewChange {
                    key: format!("providers.{key}.settings.apiKey"),
                    value: mask_secret(&account.api_key),
                },
            ];
            if let Some(ratio) = config.compact_ratio_percent() {
                list.push(PreviewChange {
                    key: "compaction.buffer".to_string(),
                    value: format!("{}%", 100 - ratio),
                });
            }
            list
        };
        let _ = &mut changes;
        let mut notes = Vec::new();
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("jsonc"))
        {
            notes.push("写入 opencode.jsonc 后会标准化为 JSON（原注释不会保留）".to_string());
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
            api_key: "sk-test".to_string(),
            remark: None,
        }
    }

    fn supplier() -> Supplier {
        Supplier {
            id: "abcdef1234567890".to_string(),
            name: "relay".to_string(),
            base_url: "https://api.example.com/v1".to_string(),
            keys: vec![key()],
            default_key_id: Some("k1".to_string()),
            protocols: vec![Protocol::ChatCompletions],
            remark: None,
            last_probe: None,
            models: vec![],
        }
    }

    fn config() -> AgentConfig {
        AgentConfig {
            id: "b1".to_string(),
            supplier_id: "abcdef1234567890".to_string(),
            key_id: None,
            protocol: Protocol::ChatCompletions,
            model: "gpt-5".to_string(),
            reasoning_effort: Some("high".to_string()),
            plan_reasoning_effort: None,
            context_length: Some("200k".to_string()),
            compact_ratio: Some(80),
            claude_models: None,
            claude_lock_effort_env: None,
            claude_auth_mode: None,
            grok_web_search: None,
            alias: "relay/model".to_string(),
            enabled: true,
            claude_behaves_as: None,
        }
    }

    #[test]
    fn writes_v2_providers_and_jsonc_and_disconnects() {
        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join("opencode.jsonc"),
            r#"{
                // 用户注释
                "$schema": "https://opencode.ai/config.json",
                "mcp": {},
                "compaction": { "reserved": 40000 },
            }"#,
        )
        .unwrap();
        let adapter = OpenCodeAdapter::new();
        adapter
            .apply(&supplier(), &key(), &config(), Some(dir.path()), Env::Wsl)
            .unwrap();

        let cfg: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("opencode.jsonc")).unwrap())
                .unwrap();
        assert_eq!(cfg["mcp"], json!({}));
        assert_eq!(
            cfg["providers"]["cxc-abcdef12"]["package"],
            "@opencode/ai/providers/openai-compatible"
        );
        assert_eq!(
            cfg["providers"]["cxc-abcdef12"]["settings"]["baseURL"],
            "https://api.example.com/v1"
        );
        assert_eq!(
            cfg["providers"]["cxc-abcdef12"]["models"]["gpt-5"]["limit"]["context"],
            200_000
        );
        assert_eq!(
            cfg["providers"]["cxc-abcdef12"]["models"]["gpt-5"]["settings"]["reasoningEffort"],
            "high"
        );
        assert_eq!(cfg["model"], "cxc-abcdef12/gpt-5");
        assert_eq!(cfg["compaction"]["auto"], true);
        assert_eq!(cfg["compaction"]["buffer"], "20%");
        assert!(cfg["compaction"].get("reserved").is_none());

        adapter.disconnect(Some(dir.path()), Env::Wsl).unwrap();
        let after: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("opencode.jsonc")).unwrap())
                .unwrap();
        assert!(after.get("providers").is_none());
        assert!(after.get("model").is_none());
        assert_eq!(after["mcp"], json!({}));
    }

    #[test]
    fn keeps_legacy_v1_shape_when_non_cxc_provider_exists() {
        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join("opencode.json"),
            r#"{"$schema":"https://opencode.ai/config.json","provider":{"other":{"npm":"x"}}}"#,
        )
        .unwrap();
        let mut cfg = config();
        cfg.protocol = Protocol::Messages;
        OpenCodeAdapter::new()
            .apply(&supplier(), &key(), &cfg, Some(dir.path()), Env::Wsl)
            .unwrap();
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("opencode.json")).unwrap())
                .unwrap();
        assert_eq!(doc["provider"]["other"]["npm"], "x");
        assert_eq!(doc["provider"]["cxc-abcdef12"]["npm"], "@ai-sdk/anthropic");

        let preview = OpenCodeAdapter::new()
            .preview_apply(&supplier(), &key(), &cfg, Some(dir.path()), Env::Wsl)
            .unwrap();
        assert!(
            preview.files[0]
                .changes
                .iter()
                .any(|c| c.key == "provider.cxc-abcdef12.npm" && c.value == "@ai-sdk/anthropic")
        );
    }
}
