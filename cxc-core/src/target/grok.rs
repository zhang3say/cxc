use std::fs;
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Table, Value};

use crate::agent::{AgentKind, GrokWebSearch};
use crate::config::Env;
use crate::detect::ManagedState;
use crate::protocol::Protocol;

use super::{
    AgentAdapter, ApplyPreview, PreviewChange, PreviewFile, ProxyRouteView, ProxySlotView,
    TargetError, backup, mask_secret, read_to_string, resolve_config_dir, write_secure_file,
};

fn grok_proxy_provider_id(protocol: Protocol) -> Result<&'static str, TargetError> {
    match protocol {
        Protocol::ChatCompletions => Ok("cxc-chat"),
        Protocol::Responses => Ok("cxc-responses"),
        Protocol::Messages => Ok("cxc-messages"),
        Protocol::Genai => Err(TargetError::ParseError(
            "Grok CLI 不支持 Google Gemini (GenAI) 协议".to_string(),
        )),
    }
}

const MODELS_SECTION: &str = "models";
const MODEL_SECTION: &str = "model";
const MODEL_PROVIDERS_SECTION: &str = "model_providers";
const ENDPOINT_FIELDS: [&str; 3] = ["base_url", "api_key", "api_backend"];

pub struct GrokAdapter;

impl GrokAdapter {
    pub fn new() -> Self {
        Self
    }

    fn api_backend(protocol: Protocol) -> Result<&'static str, TargetError> {
        match protocol {
            Protocol::ChatCompletions => Ok("chat_completions"),
            Protocol::Responses => Ok("responses"),
            Protocol::Messages => Ok("messages"),
            Protocol::Genai => Err(TargetError::ParseError(
                "Grok CLI 不支持 Google Gemini (GenAI) 协议".to_string(),
            )),
        }
    }
}

impl Default for GrokAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentAdapter for GrokAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Grok
    }

    fn config_path(&self, env: Env, custom_dir: Option<&Path>) -> Result<PathBuf, TargetError> {
        Ok(resolve_config_dir(AgentKind::Grok, env, custom_dir)?.join("config.toml"))
    }

    fn disconnect(&self, custom_dir: Option<&Path>, env: Env) -> Result<(), TargetError> {
        let config_path = self.config_path(env, custom_dir)?;
        if !config_path.exists() {
            return Ok(());
        }
        backup(&config_path)?;
        let toml_data = read_to_string(&config_path)?;
        let mut doc: DocumentMut = toml_data
            .parse()
            .map_err(|error: toml_edit::TomlError| TargetError::ParseError(error.to_string()))?;

        let mut removed_models = Vec::new();
        if let Some(models) = doc
            .get_mut(MODEL_SECTION)
            .and_then(|item| item.as_table_mut())
        {
            let keys: Vec<String> = models
                .iter()
                .filter(|(_, item)| {
                    item.get("model_provider")
                        .and_then(|p| p.as_str())
                        .is_some_and(|p| p.starts_with("cxc-"))
                })
                .map(|(k, _)| k.to_string())
                .collect();
            for k in keys {
                models.remove(&k);
                removed_models.push(k);
            }
            if models.is_empty() {
                doc.as_table_mut().remove(MODEL_SECTION);
            }
        }
        if let Some(providers) = doc
            .get_mut(MODEL_PROVIDERS_SECTION)
            .and_then(|item| item.as_table_mut())
        {
            let keys: Vec<String> = providers
                .iter()
                .map(|(k, _)| k.to_string())
                .filter(|k| k.starts_with("cxc-"))
                .collect();
            for k in keys {
                providers.remove(&k);
            }
            if providers.is_empty() {
                doc.as_table_mut().remove(MODEL_PROVIDERS_SECTION);
            }
        }
        if let Some(models_sec) = doc
            .get_mut(MODELS_SECTION)
            .and_then(|item| item.as_table_mut())
            && let Some(default_model) = models_sec.get("default").and_then(|v| v.as_str())
            && removed_models.iter().any(|m| m == default_model)
        {
            models_sec.remove("default");
        }

        let output = doc.to_string();
        write_secure_file(&config_path, output.as_bytes()).map_err(|error| {
            TargetError::WriteError {
                path: config_path,
                source: error,
            }
        })
    }

    fn apply_slot(
        &self,
        slot: &ProxySlotView,
        custom_dir: Option<&Path>,
    ) -> Result<(), TargetError> {
        let default_route = slot.default_route.as_ref().ok_or_else(|| {
            TargetError::ParseError(
                "Grok CLI 至少需要一条已启用的模型绑定才能接入本地代理".to_string(),
            )
        })?;
        let dir = resolve_config_dir(AgentKind::Grok, slot.env, custom_dir)?;
        fs::create_dir_all(&dir).map_err(|error| TargetError::WriteError {
            path: dir.clone(),
            source: error,
        })?;
        let config_path = dir.join("config.toml");
        backup(&config_path)?;

        let toml_data = if config_path.exists() {
            read_to_string(&config_path)?
        } else {
            String::from("[models]\ndefault = \"\"\n")
        };
        let mut doc: DocumentMut = toml_data
            .parse()
            .map_err(|error: toml_edit::TomlError| TargetError::ParseError(error.to_string()))?;

        // 先清理旧的 cxc-* providers 和指向它们的 [model.*]，保留用户自有项。
        if let Some(models) = doc
            .get_mut(MODEL_SECTION)
            .and_then(|item| item.as_table_mut())
        {
            let stale: Vec<String> = models
                .iter()
                .filter(|(_, item)| {
                    item.get("model_provider")
                        .and_then(|p| p.as_str())
                        .is_some_and(|p| p.starts_with("cxc-"))
                })
                .map(|(k, _)| k.to_string())
                .collect();
            for k in stale {
                models.remove(&k);
            }
        }
        if let Some(providers) = doc
            .get_mut(MODEL_PROVIDERS_SECTION)
            .and_then(|item| item.as_table_mut())
        {
            let stale: Vec<String> = providers
                .iter()
                .map(|(k, _)| k.to_string())
                .filter(|k| k.starts_with("cxc-"))
                .collect();
            for k in stale {
                providers.remove(&k);
            }
        }

        ensure_table(&mut doc, MODELS_SECTION);
        doc[MODELS_SECTION]["default"] = toml_edit::value(default_route.alias.as_str());

        for proto in [
            Protocol::ChatCompletions,
            Protocol::Responses,
            Protocol::Messages,
        ] {
            let routes: Vec<&ProxyRouteView> =
                slot.routes.iter().filter(|r| r.protocol == proto).collect();
            if routes.is_empty() {
                continue;
            }
            let pid = grok_proxy_provider_id(proto)?;
            let backend = Self::api_backend(proto)?;
            let base_url = slot.protocol_base_url(proto);
            write_provider_block(&mut doc, pid, &base_url, &slot.token, backend);

            for route in routes {
                ensure_table(&mut doc, MODEL_SECTION);
                ensure_standard_table(&mut doc, MODEL_SECTION, &route.alias);
                let block = &mut doc[MODEL_SECTION][route.alias.as_str()];
                block["model"] = toml_edit::value(route.alias.as_str());
                block["model_provider"] = toml_edit::value(pid);
                clear_model_endpoint_fields(block);
                apply_model_context_window(block, route.context_tokens);
                if let Some(level) = route.reasoning_effort.as_deref() {
                    block["reasoning_effort"] = toml_edit::value(level);
                } else if let Some(table) = block.as_table_mut() {
                    table.remove("reasoning_effort");
                }
                apply_grok_reasoning_efforts(block, route);
            }
        }

        apply_web_search_view(&mut doc, default_route);
        apply_session_compact(&mut doc, default_route.compact_ratio);

        let output = doc.to_string();
        output
            .parse::<DocumentMut>()
            .map_err(|error| TargetError::SerializeError(error.to_string()))?;
        write_secure_file(&config_path, output.as_bytes()).map_err(|error| {
            TargetError::WriteError {
                path: config_path.clone(),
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
        for var in ["GROK_CONFIG", "GROK_CONFIG_PATH"] {
            if std::env::var(var)
                .ok()
                .is_some_and(|v| !v.trim().is_empty())
            {
                warnings.push(format!(
                    "检测到环境变量 {var}，将作为高优先级覆盖层作用于 Grok 配置"
                ));
            }
        }
        let Some(slot) = expected else {
            return (ManagedState::Disconnected, None, warnings);
        };
        let Ok(path) = self.config_path(env, custom_dir) else {
            return (
                ManagedState::Drifted,
                Some("无法定位 Grok config.toml".to_string()),
                warnings,
            );
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return (
                ManagedState::Drifted,
                Some("config.toml 不存在".to_string()),
                warnings,
            );
        };
        let Ok(doc) = raw.parse::<DocumentMut>() else {
            return (
                ManagedState::Drifted,
                Some("config.toml 解析失败".to_string()),
                warnings,
            );
        };
        for proto in [
            Protocol::ChatCompletions,
            Protocol::Responses,
            Protocol::Messages,
        ] {
            let routes: Vec<&ProxyRouteView> =
                slot.routes.iter().filter(|r| r.protocol == proto).collect();
            let Ok(pid) = grok_proxy_provider_id(proto) else {
                continue;
            };
            if routes.is_empty() {
                if doc
                    .get(MODEL_PROVIDERS_SECTION)
                    .and_then(|s| s.get(pid))
                    .is_some()
                {
                    return (
                        ManagedState::Drifted,
                        Some(format!("存在已无启用模型的残留 provider：{pid}")),
                        warnings,
                    );
                }
                continue;
            }
            let Some(p) = doc.get(MODEL_PROVIDERS_SECTION).and_then(|s| s.get(pid)) else {
                return (
                    ManagedState::Drifted,
                    Some(format!("缺少本地代理 provider：{pid}")),
                    warnings,
                );
            };
            let actual_url = p.get("base_url").and_then(|v| v.as_str()).unwrap_or("");
            if actual_url != slot.protocol_base_url(proto) {
                return (
                    ManagedState::Drifted,
                    Some(format!("{pid}.base_url 已变更为 \"{actual_url}\"")),
                    warnings,
                );
            }
            let actual_key = p.get("api_key").and_then(|v| v.as_str()).unwrap_or("");
            if actual_key != slot.token {
                return (
                    ManagedState::Drifted,
                    Some(format!("{pid} 本地代理令牌不匹配")),
                    warnings,
                );
            }
            for r in routes {
                let actual_pid = doc
                    .get(MODEL_SECTION)
                    .and_then(|s| s.get(&r.alias))
                    .and_then(|m| m.get("model_provider"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if actual_pid != pid {
                    return (
                        ManagedState::Drifted,
                        Some(format!("模型 {} 缺失或 provider 不一致", r.alias)),
                        warnings,
                    );
                }
            }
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
                "Grok CLI 至少需要一条已启用的模型绑定才能接入本地代理".to_string(),
            )
        })?;
        let path = self.config_path(slot.env, custom_dir)?;
        let mut changes = vec![PreviewChange {
            key: "models.default".to_string(),
            value: default_route.alias.clone(),
        }];
        for proto in [
            Protocol::ChatCompletions,
            Protocol::Responses,
            Protocol::Messages,
        ] {
            let routes: Vec<&ProxyRouteView> =
                slot.routes.iter().filter(|r| r.protocol == proto).collect();
            if routes.is_empty() {
                continue;
            }
            let pid = grok_proxy_provider_id(proto)?;
            changes.push(PreviewChange {
                key: format!("model_providers.{pid}.base_url"),
                value: slot.protocol_base_url(proto),
            });
            changes.push(PreviewChange {
                key: format!("model_providers.{pid}.api_key（本地代理令牌）"),
                value: mask_secret(&slot.token),
            });
            changes.push(PreviewChange {
                key: format!("model（{pid}）"),
                value: routes
                    .iter()
                    .map(|r| r.alias.as_str())
                    .collect::<Vec<_>>()
                    .join("、"),
            });
        }
        Ok(ApplyPreview {
            files: vec![PreviewFile {
                path: path.to_string_lossy().to_string(),
                exists: path.exists(),
                changes,
            }],
            notes: Vec::new(),
        })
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
        Some(Item::Value(Value::InlineTable(inline))) => {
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

fn write_provider_block(
    doc: &mut DocumentMut,
    key: &str,
    base_url: &str,
    api_key: &str,
    api_backend: &str,
) {
    ensure_table(doc, MODEL_PROVIDERS_SECTION);
    ensure_standard_table(doc, MODEL_PROVIDERS_SECTION, key);
    let block = &mut doc[MODEL_PROVIDERS_SECTION][key];
    block["base_url"] = toml_edit::value(base_url);
    block["api_key"] = toml_edit::value(api_key);
    block["api_backend"] = toml_edit::value(api_backend);
}

fn clear_model_endpoint_fields(block: &mut Item) {
    let Some(table) = block.as_table_mut() else {
        return;
    };
    for field in ENDPOINT_FIELDS {
        table.remove(field);
    }
}

fn apply_model_context_window(block: &mut Item, tokens: Option<u64>) {
    if let Some(tokens) = tokens {
        block["context_window"] = toml_edit::value(tokens as i64);
    } else if let Some(table) = block.as_table_mut() {
        table.remove("context_window");
    }
}

fn apply_grok_reasoning_efforts(block: &mut Item, route: &ProxyRouteView) {
    const GROK_ALLOWED: [&str; 6] = ["minimal", "low", "medium", "high", "xhigh", "max"];
    let label_of = |lvl: &str| match lvl {
        "minimal" => "Minimal",
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        "xhigh" => "X-High",
        "max" => "Max",
        _ => "Medium",
    };

    let Some(detected) = route.supported_reasoning_efforts.as_deref() else {
        if let Some(table) = block.as_table_mut() {
            table.remove("reasoning_efforts");
            table.remove("supports_reasoning_effort");
        }
        return;
    };

    let filtered: Vec<&str> = GROK_ALLOWED
        .iter()
        .copied()
        .filter(|allowed| detected.iter().any(|l| l == allowed))
        .collect();

    if filtered.is_empty() {
        block["supports_reasoning_effort"] = toml_edit::value(false);
        if let Some(table) = block.as_table_mut() {
            table.remove("reasoning_efforts");
            table.remove("reasoning_effort");
        }
        return;
    }

    let default_effort = route
        .reasoning_effort
        .as_deref()
        .filter(|e| filtered.contains(e))
        .or_else(|| filtered.iter().copied().find(|e| *e == "medium"))
        .unwrap_or(filtered[0]);

    let mut arr = toml_edit::Array::new();
    for lvl in filtered {
        let mut tbl = toml_edit::InlineTable::new();
        tbl.insert("value", Value::from(lvl));
        tbl.insert("label", Value::from(label_of(lvl)));
        if lvl == default_effort {
            tbl.insert("default", Value::from(true));
        }
        arr.push(Value::InlineTable(tbl));
    }
    block["reasoning_efforts"] = Item::Value(Value::Array(arr));
    if let Some(table) = block.as_table_mut() {
        table.remove("supports_reasoning_effort");
    }
}

fn apply_web_search_view(doc: &mut DocumentMut, route: &ProxyRouteView) {
    let policy = route
        .grok_web_search
        .clone()
        .unwrap_or(GrokWebSearch::Follow);
    if matches!(policy, GrokWebSearch::Keep) {
        return;
    }
    ensure_table(doc, MODELS_SECTION);
    match policy {
        GrokWebSearch::Keep => {}
        GrokWebSearch::Unset => {
            if let Some(table) = doc[MODELS_SECTION].as_table_mut() {
                table.remove("web_search");
            }
        }
        GrokWebSearch::Follow => {
            doc[MODELS_SECTION]["web_search"] = toml_edit::value(route.alias.as_str());
        }
        GrokWebSearch::Model { model } => {
            doc[MODELS_SECTION]["web_search"] = toml_edit::value(model.trim());
        }
    }
}

fn apply_session_compact(doc: &mut DocumentMut, ratio: Option<u8>) {
    if let Some(ratio) = ratio {
        ensure_table(doc, "session");
        doc["session"]["auto_compact_threshold_percent"] = toml_edit::value(i64::from(ratio));
    } else if let Some(table) = doc
        .get_mut("session")
        .and_then(|value| value.as_table_mut())
    {
        table.remove("auto_compact_threshold_percent");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Protocol;
    use tempfile::TempDir;

    #[test]
    fn proxy_slot_writes_multi_protocol_models_and_disconnects() {
        let dir = TempDir::new().unwrap();
        let make = |id: &str, proto: Protocol, alias: &str| ProxyRouteView {
            binding_id: id.to_string(),
            alias: alias.to_string(),
            display_name: alias.to_string(),
            protocol: proto,
            reasoning_effort: Some("high".to_string()),
            supported_reasoning_efforts: Some(vec![
                "low".to_string(),
                "medium".to_string(),
                "high".to_string(),
            ]),
            plan_reasoning_effort: None,
            context_tokens: Some(200_000),
            compact_ratio: Some(80),
            compact_token_limit: None,
            claude_models: None,
            claude_lock_effort_env: None,
            claude_auth_mode: None,
            claude_behaves_as: None,
            grok_web_search: None,
        };
        let r1 = make("g1", Protocol::Responses, "relay-a/grok-4.5");
        let r2 = make("g2", Protocol::ChatCompletions, "relay-b/grok-3");
        let slot = ProxySlotView {
            kind: AgentKind::Grok,
            env: Env::Wsl,
            port: 52033,
            token: "cxc_local_grok_tok".to_string(),
            default_route: Some(r1.clone()),
            routes: vec![r1, r2],
            antigravity_wire_protocol: None,
        };

        let adapter = GrokAdapter::new();
        let preview = adapter.preview_slot(&slot, Some(dir.path())).unwrap();
        assert!(!format!("{preview:?}").contains("cxc_local_grok_tok"));

        adapter.apply_slot(&slot, Some(dir.path())).unwrap();
        let doc: DocumentMut = fs::read_to_string(dir.path().join("config.toml"))
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(doc["models"]["default"].as_str(), Some("relay-a/grok-4.5"));
        assert_eq!(
            doc["model_providers"]["cxc-responses"]["base_url"].as_str(),
            Some("http://127.0.0.1:52033/a/grok/wsl/responses/v1")
        );
        assert_eq!(
            doc["model_providers"]["cxc-chat"]["api_key"].as_str(),
            Some("cxc_local_grok_tok")
        );
        assert_eq!(
            doc["model"]["relay-a/grok-4.5"]["model_provider"].as_str(),
            Some("cxc-responses")
        );
        assert_eq!(
            doc["model"]["relay-b/grok-3"]["model_provider"].as_str(),
            Some("cxc-chat")
        );
        let efforts = doc["model"]["relay-a/grok-4.5"]["reasoning_efforts"]
            .as_array()
            .expect("should write reasoning_efforts array of tables");
        assert_eq!(efforts.len(), 3);
        assert_eq!(
            efforts.get(0).unwrap().as_inline_table().unwrap()["value"].as_str(),
            Some("low")
        );
        assert_eq!(
            efforts.get(2).unwrap().as_inline_table().unwrap()["default"].as_bool(),
            Some(true)
        );

        let mut no_reason = make("g3", Protocol::ChatCompletions, "relay-c/plain");
        no_reason.supported_reasoning_efforts = Some(Vec::new());
        let slot_no_reason = ProxySlotView {
            kind: AgentKind::Grok,
            env: Env::Wsl,
            port: 52033,
            token: "cxc_local_grok_tok".to_string(),
            default_route: Some(no_reason.clone()),
            routes: vec![no_reason],
            antigravity_wire_protocol: None,
        };
        adapter
            .apply_slot(&slot_no_reason, Some(dir.path()))
            .unwrap();
        let doc2: DocumentMut = fs::read_to_string(dir.path().join("config.toml"))
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            doc2["model"]["relay-c/plain"]["supports_reasoning_effort"].as_bool(),
            Some(false)
        );
        assert!(
            doc2["model"]["relay-c/plain"]
                .get("reasoning_efforts")
                .is_none()
        );

        adapter.apply_slot(&slot, Some(dir.path())).unwrap();

        let (state, reason, _) = adapter.inspect_slot(Some(&slot), Some(dir.path()), Env::Wsl);
        assert_eq!(state, ManagedState::Active, "reason: {reason:?}");

        adapter.disconnect(Some(dir.path()), Env::Wsl).unwrap();
        let after: DocumentMut = fs::read_to_string(dir.path().join("config.toml"))
            .unwrap()
            .parse()
            .unwrap();
        assert!(after.get("model_providers").is_none());
        assert!(after.get("model").is_none());
    }
}
