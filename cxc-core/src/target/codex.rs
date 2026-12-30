use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Table, Value as TomlValue};

use crate::agent::{AgentConfig, AgentKind};
use crate::config::Env;
use crate::detect::ManagedState;
use crate::protocol::Protocol;
use crate::supplier::{Supplier, SupplierKey};

use super::{
    AgentAdapter, ApplyPreview, PreviewChange, PreviewFile, ProxySlotView, TargetError, backup,
    mask_secret, provider_key, read_to_string, resolve_config_dir, write_secure_file,
};

const CODEX_PROXY_PROVIDER: &str = "cxc";

pub struct CodexAdapter;

impl CodexAdapter {
    pub fn new() -> Self {
        Self
    }

    fn wire_api(protocol: Protocol) -> Result<&'static str, TargetError> {
        match protocol {
            Protocol::Responses => Ok("responses"),
            Protocol::ChatCompletions => Err(TargetError::ParseError(
                "新版 Codex CLI 仅支持 OpenAI Responses 协议，请在绑定中切换为 Responses"
                    .to_string(),
            )),
            Protocol::Messages | Protocol::Genai => Err(TargetError::ParseError(
                "Codex 仅支持 OpenAI Responses 协议".to_string(),
            )),
        }
    }
}

impl Default for CodexAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentAdapter for CodexAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Codex
    }

    fn config_path(&self, env: Env, custom_dir: Option<&Path>) -> Result<PathBuf, TargetError> {
        Ok(resolve_config_dir(AgentKind::Codex, env, custom_dir)?.join("config.toml"))
    }

    fn apply(
        &self,
        supplier: &Supplier,
        account: &SupplierKey,
        config: &AgentConfig,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> Result<(), TargetError> {
        let dir = resolve_config_dir(AgentKind::Codex, env, custom_dir)?;
        fs::create_dir_all(&dir).map_err(|error| TargetError::WriteError {
            path: dir.clone(),
            source: error,
        })?;

        let config_path = dir.join("config.toml");
        let auth_path = dir.join("auth.json");
        backup(&config_path)?;
        backup(&auth_path)?;

        let toml_data = if config_path.exists() {
            read_to_string(&config_path)?
        } else {
            String::from("model_provider = \"codex\"\nmodel = \"\"\n")
        };
        let mut doc: DocumentMut = toml_data
            .parse()
            .map_err(|error: toml_edit::TomlError| TargetError::ParseError(error.to_string()))?;

        let key = provider_key(supplier);
        doc["model"] = toml_edit::value(config.model.trim());
        doc["model_provider"] = toml_edit::value(&key);
        apply_optional_key(
            &mut doc,
            "model_reasoning_effort",
            config.reasoning_effort_level(),
        );
        apply_optional_key(
            &mut doc,
            "plan_mode_reasoning_effort",
            config.plan_reasoning_effort_level(),
        );
        apply_optional_int(&mut doc, "model_context_window", config.context_tokens());
        apply_optional_int(
            &mut doc,
            "model_auto_compact_token_limit",
            config.compact_token_limit(),
        );

        ensure_table(&mut doc, "model_providers");
        ensure_standard_table(&mut doc, "model_providers", &key);
        let block = &mut doc["model_providers"][&key];
        block["base_url"] = toml_edit::value(supplier.base_url.trim());
        block["wire_api"] = toml_edit::value(Self::wire_api(config.protocol)?);
        block["name"] = toml_edit::value(&key);
        block["requires_openai_auth"] = toml_edit::value(true);

        let output = doc.to_string();
        output
            .parse::<DocumentMut>()
            .map_err(|error| TargetError::SerializeError(error.to_string()))?;

        // 先完成 auth.json 的读取、解析与序列化校验，避免 config.toml 已改而 auth.json 失败造成半写入。
        let auth_data = if auth_path.exists() {
            read_to_string(&auth_path)?
        } else {
            String::from("{\"auth_mode\": \"apikey\", \"OPENAI_API_KEY\": \"\"}")
        };
        let mut auth: Value = serde_json::from_str(&auth_data)
            .map_err(|error| TargetError::ParseError(format!("auth.json 解析失败: {error}")))?;
        auth["auth_mode"] = Value::String("apikey".to_string());
        auth["OPENAI_API_KEY"] = Value::String(account.api_key.clone());
        let auth_output = serde_json::to_string_pretty(&auth)
            .map_err(|error| TargetError::SerializeError(error.to_string()))?;

        write_secure_file(&config_path, output.as_bytes()).map_err(|error| {
            TargetError::WriteError {
                path: config_path.clone(),
                source: error,
            }
        })?;
        write_secure_file(&auth_path, auth_output.as_bytes()).map_err(|error| {
            TargetError::WriteError {
                path: auth_path.clone(),
                source: error,
            }
        })?;

        Ok(())
    }

    fn disconnect(&self, custom_dir: Option<&Path>, env: Env) -> Result<(), TargetError> {
        let dir = resolve_config_dir(AgentKind::Codex, env, custom_dir)?;
        let config_path = dir.join("config.toml");
        if config_path.exists() {
            backup(&config_path)?;
            let toml_data = read_to_string(&config_path)?;
            let mut doc: DocumentMut =
                toml_data.parse().map_err(|error: toml_edit::TomlError| {
                    TargetError::ParseError(error.to_string())
                })?;
            if doc
                .get("model_provider")
                .and_then(|item| item.as_str())
                .is_some_and(|val| val == CODEX_PROXY_PROVIDER || val.starts_with("cxc-"))
            {
                doc.as_table_mut().remove("model_provider");
            }
            if let Some(providers) = doc
                .get_mut("model_providers")
                .and_then(|item| item.as_table_mut())
            {
                let keys: Vec<String> = providers
                    .iter()
                    .map(|(k, _)| k.to_string())
                    .filter(|k| k == CODEX_PROXY_PROVIDER || k.starts_with("cxc-"))
                    .collect();
                for k in keys {
                    providers.remove(&k);
                }
                if providers.is_empty() {
                    doc.as_table_mut().remove("model_providers");
                }
            }
            let output = doc.to_string();
            write_secure_file(&config_path, output.as_bytes()).map_err(|error| {
                TargetError::WriteError {
                    path: config_path,
                    source: error,
                }
            })?;
        }

        let auth_path = dir.join("auth.json");
        if auth_path.exists() {
            backup(&auth_path)?;
            let auth_data = read_to_string(&auth_path)?;
            let mut auth: Value = serde_json::from_str(&auth_data)
                .map_err(|error| TargetError::ParseError(format!("auth.json 解析失败: {error}")))?;
            if let Some(obj) = auth.as_object_mut() {
                obj.remove("OPENAI_API_KEY");
                if obj.get("auth_mode").and_then(Value::as_str) == Some("apikey") {
                    obj.remove("auth_mode");
                }
                let auth_output = serde_json::to_string_pretty(&auth)
                    .map_err(|error| TargetError::SerializeError(error.to_string()))?;
                write_secure_file(&auth_path, auth_output.as_bytes()).map_err(|error| {
                    TargetError::WriteError {
                        path: auth_path,
                        source: error,
                    }
                })?;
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
        let mut warnings = Vec::new();
        if let Some(notice) = format_codex_wsl_notice(env, &super::windows_codex_wsl_distros()) {
            warnings.push(notice);
        }
        let Ok(config_path) = self.config_path(env, custom_dir) else {
            return (
                if expected.is_some() {
                    ManagedState::Drifted
                } else {
                    ManagedState::Disconnected
                },
                expected.map(|_| "无法定位 config.toml".to_string()),
                warnings,
            );
        };
        let Ok(raw) = fs::read_to_string(&config_path) else {
            return (
                if expected.is_some() {
                    ManagedState::Drifted
                } else {
                    ManagedState::Disconnected
                },
                expected.map(|_| "config.toml 不存在".to_string()),
                warnings,
            );
        };
        let Ok(doc) = raw.parse::<DocumentMut>() else {
            return (
                if expected.is_some() {
                    ManagedState::Drifted
                } else {
                    ManagedState::Disconnected
                },
                expected.map(|_| "config.toml 解析失败".to_string()),
                warnings,
            );
        };
        if doc.get("openai_base_url").is_some() {
            warnings
                .push("检测到外部顶层 openai_base_url 字段，可能覆盖当前中转站配置".to_string());
        }
        let Some((supplier, config)) = expected else {
            return (ManagedState::Disconnected, None, warnings);
        };
        let expected_provider = provider_key(supplier);
        let actual_provider = doc
            .get("model_provider")
            .and_then(|item| item.as_str())
            .unwrap_or("");
        if actual_provider != expected_provider {
            return (
                ManagedState::Drifted,
                Some(format!(
                    "model_provider 已变更为 \"{actual_provider}\"（预期 {expected_provider}）"
                )),
                warnings,
            );
        }
        let actual_model = doc
            .get("model")
            .and_then(|item| item.as_str())
            .unwrap_or("");
        if actual_model != config.model.trim() {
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
        let wire = Self::wire_api(config.protocol)?;
        let dir = resolve_config_dir(AgentKind::Codex, env, custom_dir)?;
        let config_path = dir.join("config.toml");
        let auth_path = dir.join("auth.json");
        let key = provider_key(supplier);
        let mut changes = vec![
            PreviewChange {
                key: "model".to_string(),
                value: config.model.trim().to_string(),
            },
            PreviewChange {
                key: "model_provider".to_string(),
                value: key.clone(),
            },
            PreviewChange {
                key: format!("model_providers.{key}.base_url"),
                value: supplier.base_url.trim().to_string(),
            },
            PreviewChange {
                key: format!("model_providers.{key}.wire_api"),
                value: wire.to_string(),
            },
        ];
        if let Some(level) = config.reasoning_effort_level() {
            changes.push(PreviewChange {
                key: "model_reasoning_effort".to_string(),
                value: level.to_string(),
            });
        }
        if let Some(tokens) = config.context_tokens() {
            changes.push(PreviewChange {
                key: "model_context_window".to_string(),
                value: tokens.to_string(),
            });
        }
        let mut notes = Vec::new();
        if let Some(notice) = format_codex_wsl_notice(env, &super::windows_codex_wsl_distros()) {
            notes.push(notice);
        }
        Ok(ApplyPreview {
            files: vec![
                PreviewFile {
                    path: config_path.to_string_lossy().to_string(),
                    exists: config_path.exists(),
                    changes,
                },
                PreviewFile {
                    path: auth_path.to_string_lossy().to_string(),
                    exists: auth_path.exists(),
                    changes: vec![
                        PreviewChange {
                            key: "auth_mode".to_string(),
                            value: "apikey".to_string(),
                        },
                        PreviewChange {
                            key: "OPENAI_API_KEY".to_string(),
                            value: mask_secret(&account.api_key),
                        },
                    ],
                },
            ],
            notes,
        })
    }

    fn apply_slot(
        &self,
        slot: &ProxySlotView,
        custom_dir: Option<&Path>,
    ) -> Result<(), TargetError> {
        let default_route = slot.default_route.as_ref().ok_or_else(|| {
            TargetError::ParseError("Codex 至少需要一条已启用的模型绑定才能接入本地代理".to_string())
        })?;
        for route in &slot.routes {
            Self::wire_api(route.protocol)?;
        }

        let dir = resolve_config_dir(AgentKind::Codex, slot.env, custom_dir)?;
        fs::create_dir_all(&dir).map_err(|error| TargetError::WriteError {
            path: dir.clone(),
            source: error,
        })?;

        let config_path = dir.join("config.toml");
        let auth_path = dir.join("auth.json");
        backup(&config_path)?;
        backup(&auth_path)?;

        let toml_data = if config_path.exists() {
            read_to_string(&config_path)?
        } else {
            String::from("model_provider = \"cxc\"\nmodel = \"\"\n")
        };
        let mut doc: DocumentMut = toml_data
            .parse()
            .map_err(|error: toml_edit::TomlError| TargetError::ParseError(error.to_string()))?;

        doc["model"] = toml_edit::value(default_route.alias.as_str());
        doc["model_provider"] = toml_edit::value(CODEX_PROXY_PROVIDER);
        apply_optional_key(
            &mut doc,
            "model_reasoning_effort",
            default_route.reasoning_effort.as_deref(),
        );
        apply_optional_key(
            &mut doc,
            "plan_mode_reasoning_effort",
            default_route.plan_reasoning_effort.as_deref(),
        );
        apply_optional_int(&mut doc, "model_context_window", default_route.context_tokens);
        apply_optional_int(
            &mut doc,
            "model_auto_compact_token_limit",
            default_route.compact_token_limit,
        );

        ensure_table(&mut doc, "model_providers");
        if let Some(providers) = doc
            .get_mut("model_providers")
            .and_then(|item| item.as_table_mut())
        {
            let legacy_keys: Vec<String> = providers
                .iter()
                .map(|(k, _)| k.to_string())
                .filter(|k| k.starts_with("cxc-"))
                .collect();
            for k in legacy_keys {
                providers.remove(&k);
            }
        }
        ensure_standard_table(&mut doc, "model_providers", CODEX_PROXY_PROVIDER);
        let block = &mut doc["model_providers"][CODEX_PROXY_PROVIDER];
        block["name"] = toml_edit::value(CODEX_PROXY_PROVIDER);
        block["base_url"] = toml_edit::value(slot.codex_base_url());
        block["wire_api"] = toml_edit::value("responses");
        block["supports_websockets"] = toml_edit::value(false);
        block["model_catalog_url"] = toml_edit::value(slot.codex_catalog_url());
        block["requires_openai_auth"] = toml_edit::value(true);

        let output = doc.to_string();
        output
            .parse::<DocumentMut>()
            .map_err(|error| TargetError::SerializeError(error.to_string()))?;

        // 先完成 auth.json 解析与序列化校验，避免 config.toml 已改而 auth.json 失败导致半写入。
        let auth_data = if auth_path.exists() {
            read_to_string(&auth_path)?
        } else {
            String::from("{\"auth_mode\": \"apikey\", \"OPENAI_API_KEY\": \"\"}")
        };
        let mut auth: Value = serde_json::from_str(&auth_data)
            .map_err(|error| TargetError::ParseError(format!("auth.json 解析失败: {error}")))?;
        auth["auth_mode"] = Value::String("apikey".to_string());
        auth["OPENAI_API_KEY"] = Value::String(slot.token.clone());
        let auth_output = serde_json::to_string_pretty(&auth)
            .map_err(|error| TargetError::SerializeError(error.to_string()))?;

        write_secure_file(&config_path, output.as_bytes()).map_err(|error| {
            TargetError::WriteError {
                path: config_path.clone(),
                source: error,
            }
        })?;
        write_secure_file(&auth_path, auth_output.as_bytes()).map_err(|error| {
            TargetError::WriteError {
                path: auth_path.clone(),
                source: error,
            }
        })?;

        Ok(())
    }

    fn inspect_slot(
        &self,
        expected: Option<&ProxySlotView>,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> (ManagedState, Option<String>, Vec<String>) {
        let mut warnings = Vec::new();
        if let Some(notice) = format_codex_wsl_notice(env, &super::windows_codex_wsl_distros()) {
            warnings.push(notice);
        }
        let Ok(config_path) = self.config_path(env, custom_dir) else {
            return (
                if expected.is_some() {
                    ManagedState::Drifted
                } else {
                    ManagedState::Disconnected
                },
                expected.map(|_| "无法定位 config.toml".to_string()),
                warnings,
            );
        };
        let Ok(raw) = fs::read_to_string(&config_path) else {
            return (
                if expected.is_some() {
                    ManagedState::Drifted
                } else {
                    ManagedState::Disconnected
                },
                expected.map(|_| "config.toml 不存在".to_string()),
                warnings,
            );
        };
        let Ok(doc) = raw.parse::<DocumentMut>() else {
            return (
                if expected.is_some() {
                    ManagedState::Drifted
                } else {
                    ManagedState::Disconnected
                },
                expected.map(|_| "config.toml 解析失败".to_string()),
                warnings,
            );
        };
        if doc.get("openai_base_url").is_some() {
            warnings.push("检测到外部顶层 openai_base_url 字段，可能覆盖本地代理配置".to_string());
        }
        let Some(slot) = expected else {
            return (ManagedState::Disconnected, None, warnings);
        };
        let actual_provider = doc
            .get("model_provider")
            .and_then(|item| item.as_str())
            .unwrap_or("");
        if actual_provider != CODEX_PROXY_PROVIDER {
            return (
                ManagedState::Drifted,
                Some(format!(
                    "model_provider 已变更为 \"{actual_provider}\"（预期 cxc）"
                )),
                warnings,
            );
        }
        let provider = doc
            .get("model_providers")
            .and_then(|m| m.get(CODEX_PROXY_PROVIDER));
        let expected_base = slot.codex_base_url();
        let actual_base = provider
            .and_then(|p| p.get("base_url"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if actual_base != expected_base {
            return (
                ManagedState::Drifted,
                Some(format!(
                    "代理地址已变更为 \"{actual_base}\"（预期 {expected_base}）"
                )),
                warnings,
            );
        }
        let expected_catalog = slot.codex_catalog_url();
        let actual_catalog = provider
            .and_then(|p| p.get("model_catalog_url"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if actual_catalog != expected_catalog {
            return (
                ManagedState::Drifted,
                Some("model_catalog_url 与本地代理端口不一致".to_string()),
                warnings,
            );
        }
        let auth_path = config_path.with_file_name("auth.json");
        let auth_ok = fs::read_to_string(&auth_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .and_then(|v| v.get("OPENAI_API_KEY").and_then(Value::as_str).map(str::to_string))
            .is_some_and(|tok| tok == slot.token);
        if !auth_ok {
            return (
                ManagedState::Drifted,
                Some("auth.json 中的本地代理令牌不匹配".to_string()),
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
            TargetError::ParseError("Codex 至少需要一条已启用的模型绑定才能接入本地代理".to_string())
        })?;
        let dir = resolve_config_dir(AgentKind::Codex, slot.env, custom_dir)?;
        let config_path = dir.join("config.toml");
        let auth_path = dir.join("auth.json");
        let mut changes = vec![
            PreviewChange {
                key: "model".to_string(),
                value: default_route.alias.clone(),
            },
            PreviewChange {
                key: "model_provider".to_string(),
                value: CODEX_PROXY_PROVIDER.to_string(),
            },
            PreviewChange {
                key: "model_providers.cxc.base_url".to_string(),
                value: slot.codex_base_url(),
            },
            PreviewChange {
                key: "model_providers.cxc.model_catalog_url".to_string(),
                value: slot.codex_catalog_url(),
            },
            PreviewChange {
                key: "model_providers.cxc.wire_api".to_string(),
                value: "responses".to_string(),
            },
            PreviewChange {
                key: "model_providers.cxc.supports_websockets".to_string(),
                value: "false".to_string(),
            },
        ];
        if let Some(level) = default_route.reasoning_effort.as_deref() {
            changes.push(PreviewChange {
                key: "model_reasoning_effort".to_string(),
                value: level.to_string(),
            });
        }
        if let Some(tokens) = default_route.context_tokens {
            changes.push(PreviewChange {
                key: "model_context_window".to_string(),
                value: tokens.to_string(),
            });
        }
        let mut notes = vec![format!(
            "将通过 /models 目录暴露 {} 个已启用模型（{}）",
            slot.routes.len(),
            slot.routes
                .iter()
                .map(|r| r.alias.as_str())
                .collect::<Vec<_>>()
                .join("、")
        )];
        if let Some(notice) =
            format_codex_wsl_notice(slot.env, &super::windows_codex_wsl_distros())
        {
            notes.push(notice);
        }
        Ok(ApplyPreview {
            files: vec![
                PreviewFile {
                    path: config_path.to_string_lossy().to_string(),
                    exists: config_path.exists(),
                    changes,
                },
                PreviewFile {
                    path: auth_path.to_string_lossy().to_string(),
                    exists: auth_path.exists(),
                    changes: vec![
                        PreviewChange {
                            key: "auth_mode".to_string(),
                            value: "apikey".to_string(),
                        },
                        PreviewChange {
                            key: "OPENAI_API_KEY（本地代理令牌）".to_string(),
                            value: mask_secret(&slot.token),
                        },
                    ],
                },
            ],
            notes,
        })
    }
}

fn format_codex_wsl_notice(env: Env, distros: &[String]) -> Option<String> {
    if distros.is_empty() {
        return None;
    }
    let joined = distros.join("、");
    let msg = match env {
        Env::Windows => format!(
            "检测到 Windows 版 Codex 桌面端已连接 WSL（{joined}）：本地 Windows 项目读取此处 config.toml，WSL 项目读取 WSL 侧 ~/.codex/config.toml，两者独立生效"
        ),
        Env::Wsl => format!(
            "检测到 Windows 版 Codex 桌面端已连接 WSL（{joined}）：WSL 项目与 WSL CLI 共同读取此处 ~/.codex/config.toml，与 Windows 本地项目相互独立"
        ),
    };
    Some(msg)
}

fn apply_optional_key(doc: &mut DocumentMut, key: &str, value: Option<&str>) {
    if let Some(value) = value {
        doc[key] = toml_edit::value(value);
    } else {
        doc.as_table_mut().remove(key);
    }
}

fn apply_optional_int(doc: &mut DocumentMut, key: &str, value: Option<u64>) {
    if let Some(value) = value {
        doc[key] = toml_edit::value(value as i64);
    } else {
        doc.as_table_mut().remove(key);
    }
}

fn ensure_table(doc: &mut DocumentMut, section: &str) {
    if doc.get(section).and_then(|item| item.as_table()).is_none() {
        let mut table = Table::new();
        table.set_implicit(true);
        doc.insert(section, Item::Table(table));
    }
}

fn ensure_standard_table(doc: &mut DocumentMut, section: &str, key: &str) {
    let existing = doc
        .get(section)
        .and_then(|item| item.as_table())
        .and_then(|table| table.get(key))
        .cloned();
    match existing {
        Some(Item::Table(_)) => {}
        Some(Item::Value(TomlValue::InlineTable(inline))) => {
            let mut table = inline.into_table();
            table.set_implicit(false);
            doc[section][key] = Item::Table(table);
        }
        _ => {
            let mut table = Table::new();
            table.set_implicit(false);
            doc[section][key] = Item::Table(table);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{AgentConfig, AgentKind};
    use crate::supplier::{Supplier, SupplierKey};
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
            protocols: vec![Protocol::Responses],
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
            protocol: Protocol::Responses,
            model: "gpt-5".to_string(),
            reasoning_effort: Some("high".to_string()),
            plan_reasoning_effort: Some("xhigh".to_string()),
            context_length: Some("200k".to_string()),
            compact_ratio: Some(80),
            claude_models: None,
            claude_lock_effort_env: None,
            claude_auth_mode: None,
            grok_web_search: None,
            alias: "relay/gpt-5".to_string(),
            enabled: true,
            claude_behaves_as: None,
        }
    }

    #[test]
    fn writes_config_and_auth() {
        let dir = TempDir::new().unwrap();
        let adapter = CodexAdapter::new();
        adapter
            .apply(&supplier(), &key(), &config(), Some(dir.path()), Env::Wsl)
            .unwrap();

        let config = fs::read_to_string(dir.path().join("config.toml")).unwrap();
        let doc: DocumentMut = config.parse().unwrap();
        assert_eq!(doc["model"].as_str(), Some("gpt-5"));
        assert_eq!(doc["model_provider"].as_str(), Some("cxc-abcdef12"));
        assert_eq!(doc["model_reasoning_effort"].as_str(), Some("high"));
        assert_eq!(doc["plan_mode_reasoning_effort"].as_str(), Some("xhigh"));
        assert_eq!(doc["model_context_window"].as_integer(), Some(200_000));
        assert_eq!(
            doc["model_auto_compact_token_limit"].as_integer(),
            Some(160_000)
        );
        assert_eq!(
            doc["model_providers"]["cxc-abcdef12"]["wire_api"].as_str(),
            Some("responses")
        );

        let auth: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("auth.json")).unwrap())
                .unwrap();
        assert_eq!(auth["auth_mode"].as_str(), Some("apikey"));
        assert_eq!(auth["OPENAI_API_KEY"].as_str(), Some("sk-test"));
    }

    #[test]
    fn disconnects_and_detects_drift_with_openai_base_url_warning() {
        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join("config.toml"),
            "openai_base_url = \"http://127.0.0.1:3425\"\n[ui]\ntheme = \"dark\"\n",
        )
        .unwrap();
        let adapter = CodexAdapter::new();
        let sup = supplier();
        let cfg = config();
        adapter
            .apply(&sup, &key(), &cfg, Some(dir.path()), Env::Wsl)
            .unwrap();
        let (state, _, warnings) =
            adapter.inspect_state(Some((&sup, &cfg)), Some(dir.path()), Env::Wsl);
        assert_eq!(state, ManagedState::Active);
        assert!(warnings.iter().any(|w| w.contains("openai_base_url")));

        adapter.disconnect(Some(dir.path()), Env::Wsl).unwrap();
        let doc: DocumentMut = fs::read_to_string(dir.path().join("config.toml"))
            .unwrap()
            .parse()
            .unwrap();
        assert!(doc.get("model_provider").is_none());
        assert!(doc.get("model_providers").is_none());
        assert_eq!(doc["ui"]["theme"].as_str(), Some("dark"));
        let auth: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("auth.json")).unwrap())
                .unwrap();
        assert!(auth.get("OPENAI_API_KEY").is_none());
    }

    #[test]
    fn preserves_unrelated_sections_and_clears_unset_keys() {
        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join("config.toml"),
            "[ui]\ntheme = \"dark\"\nmodel_reasoning_effort = \"low\"\n",
        )
        .unwrap();
        let mut config = config();
        config.reasoning_effort = None;
        config.plan_reasoning_effort = None;
        config.context_length = None;
        config.compact_ratio = None;
        CodexAdapter::new()
            .apply(&supplier(), &key(), &config, Some(dir.path()), Env::Wsl)
            .unwrap();
        let doc: DocumentMut = fs::read_to_string(dir.path().join("config.toml"))
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(doc["ui"]["theme"].as_str(), Some("dark"));
        assert!(doc.get("model_reasoning_effort").is_none());
        assert!(doc.get("plan_mode_reasoning_effort").is_none());
        assert!(doc.get("model_context_window").is_none());
    }

    #[test]
    fn rejects_messages_and_chat_protocols() {
        let dir = TempDir::new().unwrap();
        let mut config = config();
        config.protocol = Protocol::Messages;
        assert!(
            CodexAdapter::new()
                .apply(&supplier(), &key(), &config, Some(dir.path()), Env::Wsl)
                .is_err()
        );
        config.protocol = Protocol::ChatCompletions;
        assert!(
            CodexAdapter::new()
                .apply(&supplier(), &key(), &config, Some(dir.path()), Env::Wsl)
                .is_err()
        );
    }

    #[test]
    fn formats_codex_wsl_notice() {
        assert_eq!(format_codex_wsl_notice(Env::Windows, &[]), None);
        let distros = vec!["Ubuntu".to_string(), "Debian".to_string()];
        let win = format_codex_wsl_notice(Env::Windows, &distros).unwrap();
        assert!(win.contains("Ubuntu、Debian"));
        assert!(win.contains("两者独立生效"));
        let wsl = format_codex_wsl_notice(Env::Wsl, &distros).unwrap();
        assert!(wsl.contains("WSL 项目与 WSL CLI"));
    }

    #[test]
    fn corrupt_auth_json_fails_before_writing_config_toml() {
        let dir = TempDir::new().unwrap();
        let original_toml = "model = \"keep-me\"\n";
        fs::write(dir.path().join("config.toml"), original_toml).unwrap();
        fs::write(dir.path().join("auth.json"), "{broken json").unwrap();

        let err =
            CodexAdapter::new().apply(&supplier(), &key(), &config(), Some(dir.path()), Env::Wsl);
        assert!(err.is_err());
        assert_eq!(
            fs::read_to_string(dir.path().join("config.toml")).unwrap(),
            original_toml
        );
    }

    #[test]
    fn kind_is_codex() {
        assert_eq!(CodexAdapter::new().kind(), AgentKind::Codex);
    }

    #[test]
    fn proxy_slot_writes_catalog_url_local_token_and_disconnects() {
        use crate::target::ProxyRouteView;

        let dir = TempDir::new().unwrap();
        let route = ProxyRouteView {
            binding_id: "b1".to_string(),
            alias: "relay-a/gpt-5.4".to_string(),
            display_name: "gpt-5.4 (Relay A)".to_string(),
            protocol: Protocol::Responses,
            reasoning_effort: Some("high".to_string()),
            plan_reasoning_effort: Some("xhigh".to_string()),
            context_tokens: Some(400_000),
            compact_ratio: Some(90),
            compact_token_limit: Some(360_000),
            claude_models: None,
            claude_lock_effort_env: None,
            claude_auth_mode: None,
            claude_behaves_as: None,
            grok_web_search: None,
        };
        let slot = ProxySlotView {
            kind: AgentKind::Codex,
            env: Env::Wsl,
            port: 52033,
            token: "cxc_local_token_123456".to_string(),
            default_route: Some(route.clone()),
            routes: vec![route],
            antigravity_wire_protocol: None,
        };

        let adapter = CodexAdapter::new();
        let preview = adapter.preview_slot(&slot, Some(dir.path())).unwrap();
        assert!(!format!("{preview:?}").contains("cxc_local_token_123456"));

        adapter.apply_slot(&slot, Some(dir.path())).unwrap();
        let raw_toml = fs::read_to_string(dir.path().join("config.toml")).unwrap();
        let doc: DocumentMut = raw_toml.parse().unwrap();
        assert_eq!(doc["model"].as_str(), Some("relay-a/gpt-5.4"));
        assert_eq!(doc["model_provider"].as_str(), Some("cxc"));
        assert_eq!(
            doc["model_providers"]["cxc"]["base_url"].as_str(),
            Some("http://127.0.0.1:52033/a/codex/wsl/v1")
        );
        assert_eq!(
            doc["model_providers"]["cxc"]["model_catalog_url"].as_str(),
            Some("http://127.0.0.1:52033/a/codex/wsl/v1/models")
        );
        assert_eq!(
            doc["model_providers"]["cxc"]["supports_websockets"].as_bool(),
            Some(false)
        );
        let auth: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("auth.json")).unwrap())
                .unwrap();
        assert_eq!(auth["OPENAI_API_KEY"], "cxc_local_token_123456");

        let (state, reason, _) = adapter.inspect_slot(Some(&slot), Some(dir.path()), Env::Wsl);
        assert_eq!(state, ManagedState::Active, "reason: {reason:?}");

        // 端口变更应触发漂移检测
        let mut moved = slot.clone();
        moved.port = 52034;
        assert_eq!(
            adapter.inspect_slot(Some(&moved), Some(dir.path()), Env::Wsl).0,
            ManagedState::Drifted
        );

        adapter.disconnect(Some(dir.path()), Env::Wsl).unwrap();
        let doc_after: DocumentMut = fs::read_to_string(dir.path().join("config.toml"))
            .unwrap()
            .parse()
            .unwrap();
        assert!(doc_after.get("model_provider").is_none());
        assert!(doc_after.get("model_providers").is_none());
    }
}
