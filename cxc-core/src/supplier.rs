use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

use crate::agent::AgentKind;
use crate::config::Config;
use crate::protocol::Protocol;

/// 中转站下的一个账号。
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SupplierKey {
    /// 创建时生成，之后不变。绑定按它引用账号。
    pub id: String,
    pub name: String,
    pub api_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remark: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Supplier {
    pub id: String,
    pub name: String,
    pub base_url: String,
    #[serde(default)]
    pub keys: Vec<SupplierKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_key_id: Option<String>,
    #[serde(default)]
    pub protocols: Vec<Protocol>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remark: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_probe: Option<DateTime<Local>>,
    #[serde(default)]
    pub models: Vec<SupplierModel>,
}

impl Supplier {
    pub fn key(&self, id: &str) -> Option<&SupplierKey> {
        self.keys.iter().find(|key| key.id == id)
    }

    /// 中转站默认账号：`default_key_id` 有效时用它，否则退回第一个账号。
    pub fn default_key(&self) -> Option<&SupplierKey> {
        self.default_key_id
            .as_deref()
            .and_then(|id| self.key(id))
            .or_else(|| self.keys.first())
    }
}

/// 解析绑定实际使用的账号：显式指定 → 中转站默认 → 第一个账号。
pub fn effective_key<'a>(supplier: &'a Supplier, key_id: Option<&str>) -> Option<&'a SupplierKey> {
    key_id
        .and_then(|id| supplier.key(id))
        .or_else(|| supplier.default_key())
}

fn default_true() -> bool {
    true
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SupplierModel {
    pub model: String,
    #[serde(default)]
    pub protocols: Vec<Protocol>,
    /// 是否在 Agent 整站绑定时对外暴露该模型。
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 模型级默认协议（为空时跟随整站绑定的协议）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_protocol: Option<Protocol>,
    /// 模型级默认推理强度。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    /// 模型级默认上下文长度（如 `200k` / `1m`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_length: Option<String>,
    /// 模型级默认自动压缩比例（70..=100）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compact_ratio: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_test: Option<DateTime<Local>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_ok: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    /// 最近一次测试使用的账号；`None` 表示迁移前的结果。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tested_key_id: Option<String>,
    /// 探测到的该模型支持的推理档位（`None` 表示未探测，空数组表示不支持推理）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_efforts: Option<Vec<String>>,
}

impl Default for SupplierModel {
    fn default() -> Self {
        Self {
            model: String::new(),
            protocols: Vec::new(),
            enabled: true,
            default_protocol: None,
            reasoning_effort: None,
            context_length: None,
            compact_ratio: None,
            last_test: None,
            latency_ms: None,
            last_ok: None,
            last_error: None,
            tested_key_id: None,
            reasoning_efforts: None,
        }
    }
}

impl SupplierModel {
    /// 拉取或首次记录模型时使用：聊天模型默认开启，非聊天模型（生图/语音/视频/向量/重排等）默认关闭。
    pub fn discovered(model: &str) -> Self {
        let model = model.trim();
        Self {
            model: model.to_string(),
            enabled: !crate::connectivity::is_non_chat_model(model),
            ..Self::default()
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct SupplierModelDefaultsInput {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub default_protocol: Option<Protocol>,
    #[serde(default)]
    pub reasoning_effort: Option<String>,
    #[serde(default)]
    pub reasoning_efforts: Option<Vec<String>>,
    #[serde(default)]
    pub context_length: Option<String>,
    #[serde(default)]
    pub compact_ratio: Option<u8>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct SupplierKeyInput {
    /// `None` 表示新增账号；`Some` 表示编辑现有账号。
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    /// 编辑现有账号时留空表示保留原 Key。
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub remark: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct SupplierInput {
    pub name: String,
    pub base_url: String,
    pub remark: Option<String>,
    /// `None` 表示编辑时保留原协议集合；`Some` 表示整份替换。
    pub protocols: Option<Vec<Protocol>>,
    #[serde(default)]
    pub keys: Vec<SupplierKeyInput>,
    #[serde(default)]
    pub default_key_id: Option<String>,
}

impl SupplierInput {
    /// 迁移与旧版导入用：单个 Key 建成一个名为「默认」的账号。
    pub fn single_key(
        name: String,
        base_url: String,
        api_key: String,
        remark: Option<String>,
        protocols: Option<Vec<Protocol>>,
    ) -> Self {
        Self {
            name,
            base_url,
            remark,
            protocols,
            keys: vec![SupplierKeyInput {
                id: None,
                name: "默认".to_string(),
                api_key,
                remark: None,
            }],
            default_key_id: None,
        }
    }
}

#[derive(Error, Debug)]
pub enum SupplierError {
    #[error("供应商不存在：{0}")]
    NotFound(String),
    #[error("供应商名称已存在：{0}")]
    DuplicateName(String),
    #[error("供应商名称不能为空")]
    EmptyName,
    #[error("中转站地址无效：{0}")]
    InvalidUrl(String),
    #[error("API Key 不能为空")]
    EmptyKey,
    #[error("账号名称不能为空")]
    EmptyKeyName,
    #[error("账号名称已存在：{0}")]
    DuplicateKeyName(String),
    #[error("中转站至少要有一个账号")]
    NoKeys,
    #[error("账号不存在：{0}")]
    KeyNotFound(String),
    #[error("账号「{0}」仍被以下 Agent 的绑定引用：{1}")]
    KeyReferenced(String, String),
    #[error("供应商仍被以下绑定引用：{0}")]
    Referenced(String),
    #[error("模型不存在：{0}")]
    ModelNotFound(String),
    #[error("该中转站尚未确认支持 {0} 协议")]
    UnsupportedModelProtocol(&'static str),
}

pub fn new_id() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn short_id(id: &str) -> String {
    id.chars().take(8).collect()
}

pub fn normalize_name(raw: &str) -> Result<String, SupplierError> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(SupplierError::EmptyName);
    }
    Ok(name.to_string())
}

pub fn normalize_base_url(raw: &str) -> Result<String, SupplierError> {
    let value = raw.trim();
    let parsed = Url::parse(value).map_err(|_| SupplierError::InvalidUrl(value.to_string()))?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(SupplierError::InvalidUrl(value.to_string()));
    }
    Ok(value.to_string())
}

pub fn normalize_remark(raw: Option<String>) -> Option<String> {
    raw.map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// 校验并生成账号列表。编辑现有账号时 `api_key` 留空表示保留原 Key。
fn resolve_keys(
    existing: &[SupplierKey],
    inputs: Vec<SupplierKeyInput>,
) -> Result<Vec<SupplierKey>, SupplierError> {
    let mut keys: Vec<SupplierKey> = Vec::new();

    for input in inputs {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(SupplierError::EmptyKeyName);
        }
        if keys.iter().any(|key| key.name == name) {
            return Err(SupplierError::DuplicateKeyName(name.to_string()));
        }

        let existing_key = input
            .id
            .as_deref()
            .and_then(|id| existing.iter().find(|key| key.id == id));
        let api_key = {
            let trimmed = input.api_key.trim();
            if trimmed.is_empty() {
                existing_key
                    .map(|key| key.api_key.clone())
                    .ok_or(SupplierError::EmptyKey)?
            } else {
                trimmed.to_string()
            }
        };

        keys.push(SupplierKey {
            id: existing_key
                .map(|key| key.id.clone())
                .unwrap_or_else(new_id),
            name: name.to_string(),
            api_key,
            remark: normalize_remark(input.remark),
        });
    }

    if keys.is_empty() {
        return Err(SupplierError::NoKeys);
    }
    Ok(keys)
}

fn resolve_default_key_id(keys: &[SupplierKey], requested: Option<&str>) -> Option<String> {
    requested
        .and_then(|id| keys.iter().find(|key| key.id == id))
        .or_else(|| keys.first())
        .map(|key| key.id.clone())
}

pub fn add_supplier(cfg: &mut Config, input: SupplierInput) -> Result<Supplier, SupplierError> {
    let name = normalize_name(&input.name)?;
    if cfg.suppliers.iter().any(|supplier| supplier.name == name) {
        return Err(SupplierError::DuplicateName(name));
    }
    let base_url = normalize_base_url(&input.base_url)?;
    let keys = resolve_keys(&[], input.keys)?;
    let default_key_id = resolve_default_key_id(&keys, input.default_key_id.as_deref());

    let supplier = Supplier {
        id: new_id(),
        name,
        base_url,
        keys,
        default_key_id,
        protocols: Protocol::normalize_all(input.protocols.unwrap_or_default()),
        remark: normalize_remark(input.remark),
        last_probe: None,
        models: Vec::new(),
    };
    cfg.suppliers.push(supplier.clone());
    Ok(supplier)
}

pub fn edit_supplier(
    cfg: &mut Config,
    id: &str,
    input: SupplierInput,
) -> Result<Supplier, SupplierError> {
    let name = normalize_name(&input.name)?;
    if cfg
        .suppliers
        .iter()
        .any(|supplier| supplier.id != id && supplier.name == name)
    {
        return Err(SupplierError::DuplicateName(name));
    }
    let base_url = normalize_base_url(&input.base_url)?;

    let existing = cfg
        .supplier(id)
        .ok_or_else(|| SupplierError::NotFound(id.to_string()))?
        .clone();
    let keys = resolve_keys(&existing.keys, input.keys)?;

    // 被绑定显式引用的账号不能删。
    let removed: Vec<&SupplierKey> = existing
        .keys
        .iter()
        .filter(|key| !keys.iter().any(|next| next.id == key.id))
        .collect();
    if !removed.is_empty() {
        let removed_ids: Vec<&str> = removed.iter().map(|key| key.id.as_str()).collect();
        if let Some((key_name, agents)) = referencing_agents(cfg, id, &removed_ids) {
            return Err(SupplierError::KeyReferenced(key_name, agents));
        }
    }

    let default_key_id = resolve_default_key_id(&keys, input.default_key_id.as_deref());
    let endpoint_changed = existing.base_url != base_url;

    let supplier = cfg
        .supplier_mut(id)
        .ok_or_else(|| SupplierError::NotFound(id.to_string()))?;
    supplier.name = name;
    supplier.base_url = base_url;
    supplier.keys = keys;
    supplier.default_key_id = default_key_id;
    if endpoint_changed {
        supplier.models.iter_mut().for_each(clear_model_test);
        supplier.last_probe = None;
    }
    if let Some(protocols) = input.protocols {
        supplier.protocols = Protocol::normalize_all(protocols);
    }
    supplier.remark = normalize_remark(input.remark);
    Ok(supplier.clone())
}

/// 找出显式引用这些账号的 Agent 名称，返回 `(账号名, Agent 列表)`。
fn referencing_agents(
    cfg: &Config,
    supplier_id: &str,
    key_ids: &[&str],
) -> Option<(String, String)> {
    for key_id in key_ids {
        let mut agents: Vec<String> = Vec::new();
        for kind in AgentKind::ALL {
            let agent = cfg.agent(kind);
            let referenced = crate::config::Env::ALL.iter().any(|env| {
                agent.get(*env).is_some_and(|slot| {
                    slot.bindings.iter().any(|binding| {
                        binding.supplier_id == supplier_id
                            && binding.key_id.as_deref() == Some(*key_id)
                    }) || slot.supplier_bindings.iter().any(|binding| {
                        binding.supplier_id == supplier_id
                            && binding.key_id.as_deref() == Some(*key_id)
                    })
                })
            });
            if referenced {
                agents.push(kind.display_name().to_string());
            }
        }
        if !agents.is_empty() {
            let name = cfg
                .supplier(supplier_id)
                .and_then(|supplier| supplier.key(key_id))
                .map(|key| key.name.clone())
                .unwrap_or_else(|| key_id.to_string());
            return Some((name, agents.join("、")));
        }
    }
    None
}

fn clear_model_test(model: &mut SupplierModel) {
    model.last_test = None;
    model.latency_ms = None;
    model.last_ok = None;
    model.last_error = None;
    model.tested_key_id = None;
}

pub fn remove_supplier(cfg: &mut Config, id: &str) -> Result<(), SupplierError> {
    if cfg.supplier(id).is_none() {
        return Err(SupplierError::NotFound(id.to_string()));
    }

    let mut references = Vec::new();
    for kind in AgentKind::ALL {
        let agent = cfg.agent(kind);
        if crate::config::Env::ALL.iter().any(|env| {
            agent.get(*env).is_some_and(|slot| {
                slot.bindings
                    .iter()
                    .any(|binding| binding.supplier_id == id)
                    || slot
                        .supplier_bindings
                        .iter()
                        .any(|binding| binding.supplier_id == id)
            })
        }) {
            references.push(kind.display_name().to_string());
        }
    }
    if !references.is_empty() {
        return Err(SupplierError::Referenced(references.join("、")));
    }

    cfg.suppliers.retain(|supplier| supplier.id != id);
    Ok(())
}

pub fn get_supplier<'a>(cfg: &'a Config, id: &str) -> Option<&'a Supplier> {
    cfg.supplier(id)
}

pub fn merge_discovered_models(supplier: &mut Supplier, models: Vec<String>) {
    for model in models {
        let model = model.trim();
        if model.is_empty() {
            continue;
        }
        if !supplier.models.iter().any(|entry| entry.model == model) {
            supplier.models.push(SupplierModel::discovered(model));
        }
    }
}

/// 用接口返回的模型列表替换现有目录：下架模型连同测试结果一起移除，
/// 仍然存在的模型保留原有测试结果，新出现的模型结果为空。
pub fn replace_discovered_models(supplier: &mut Supplier, models: Vec<String>) {
    let previous = std::mem::take(&mut supplier.models);
    let mut next: Vec<SupplierModel> = Vec::new();

    for model in models {
        let model = model.trim();
        if model.is_empty() || next.iter().any(|entry| entry.model == model) {
            continue;
        }
        let mut entry = previous
            .iter()
            .find(|entry| entry.model == model)
            .cloned()
            .unwrap_or_else(|| SupplierModel::discovered(model));
        entry.model = model.to_string();
        next.push(entry);
    }

    supplier.models = next;
}

#[allow(clippy::too_many_arguments)]
pub fn record_model_test(
    cfg: &mut Config,
    supplier_id: &str,
    model: &str,
    protocol: Protocol,
    key_id: Option<&str>,
    ok: bool,
    latency_ms: i64,
    error: Option<String>,
) -> Result<(), SupplierError> {
    let supplier = cfg
        .supplier_mut(supplier_id)
        .ok_or_else(|| SupplierError::NotFound(supplier_id.to_string()))?;
    let model = model.trim();
    if model.is_empty() {
        return Ok(());
    }
    let tested_key_id = key_id.map(str::to_string);

    if let Some(entry) = supplier
        .models
        .iter_mut()
        .find(|entry| entry.model == model)
    {
        entry.last_test = Some(Local::now());
        entry.latency_ms = Some(latency_ms);
        entry.last_ok = Some(ok);
        entry.last_error = error;
        entry.tested_key_id = tested_key_id;
        if ok && !entry.protocols.contains(&protocol) {
            entry.protocols.push(protocol);
            entry.protocols = Protocol::normalize_all(entry.protocols.iter().copied());
        }
    } else {
        supplier.models.push(SupplierModel {
            protocols: if ok { vec![protocol] } else { Vec::new() },
            last_test: Some(Local::now()),
            latency_ms: Some(latency_ms),
            last_ok: Some(ok),
            last_error: error,
            tested_key_id,
            ..SupplierModel::discovered(model)
        });
    }
    Ok(())
}

/// 批量写回同一次测试产生的多个模型/协议结果。
/// 同一模型下若任一协议成功，优先保留延迟最低的成功结果，避免同批失败协议覆盖成功状态。
pub fn record_model_outcomes(
    cfg: &mut Config,
    supplier_id: &str,
    key_id: Option<&str>,
    outcomes: &[crate::connectivity::ModelTestOutcome],
) -> Result<(), SupplierError> {
    use std::collections::BTreeMap;

    if outcomes.is_empty() {
        return Ok(());
    }
    let supplier = cfg
        .supplier_mut(supplier_id)
        .ok_or_else(|| SupplierError::NotFound(supplier_id.to_string()))?;

    let mut grouped: BTreeMap<&str, Vec<&crate::connectivity::ModelTestOutcome>> = BTreeMap::new();
    for outcome in outcomes {
        let model = outcome.model.trim();
        if !model.is_empty() {
            grouped.entry(model).or_default().push(outcome);
        }
    }

    let now = Local::now();
    let tested_key_id = key_id.map(str::to_string);

    for (model, items) in grouped {
        let ok_protocols: Vec<Protocol> = items
            .iter()
            .filter(|o| o.result.ok)
            .map(|o| o.protocol)
            .collect();
        let best_ok = items
            .iter()
            .filter(|o| o.result.ok)
            .min_by_key(|o| o.result.latency_ms);
        let chosen = best_ok.or_else(|| items.last());
        let Some(chosen) = chosen else {
            continue;
        };

        if let Some(entry) = supplier.models.iter_mut().find(|e| e.model == model) {
            entry.last_test = Some(now);
            entry.latency_ms = Some(chosen.result.latency_ms);
            entry.last_ok = Some(chosen.result.ok);
            entry.last_error = if chosen.result.ok {
                None
            } else {
                chosen.result.error.clone()
            };
            entry.tested_key_id = tested_key_id.clone();
            if !ok_protocols.is_empty() {
                entry.protocols = Protocol::normalize_all(
                    entry
                        .protocols
                        .iter()
                        .copied()
                        .chain(ok_protocols.iter().copied()),
                );
            }
        } else {
            supplier.models.push(SupplierModel {
                protocols: Protocol::normalize_all(ok_protocols),
                last_test: Some(now),
                latency_ms: Some(chosen.result.latency_ms),
                last_ok: Some(chosen.result.ok),
                last_error: if chosen.result.ok {
                    None
                } else {
                    chosen.result.error.clone()
                },
                tested_key_id: tested_key_id.clone(),
                ..SupplierModel::discovered(model)
            });
        }
    }
    Ok(())
}

/// 记录模型探测到的支持推理档位（空列表表示已探测且不支持推理）。
pub fn record_model_reasoning_efforts(
    cfg: &mut Config,
    supplier_id: &str,
    model: &str,
    efforts: Vec<String>,
) -> Result<(), SupplierError> {
    let supplier = cfg
        .supplier_mut(supplier_id)
        .ok_or_else(|| SupplierError::NotFound(supplier_id.to_string()))?;
    let model = model.trim();
    if model.is_empty() {
        return Ok(());
    }
    let normalized = crate::agent::normalize_reasoning_efforts(&efforts);
    if let Some(entry) = supplier.models.iter_mut().find(|e| e.model == model) {
        entry.reasoning_efforts = Some(normalized);
    } else {
        supplier.models.push(SupplierModel {
            reasoning_efforts: Some(normalized),
            ..SupplierModel::discovered(model)
        });
    }
    Ok(())
}

/// 快速切换中转站下某个模型的暴露开关（供整站绑定展开使用）。
pub fn set_model_enabled(
    cfg: &mut Config,
    supplier_id: &str,
    model: &str,
    enabled: bool,
) -> Result<(), SupplierError> {
    let supplier = cfg
        .supplier_mut(supplier_id)
        .ok_or_else(|| SupplierError::NotFound(supplier_id.to_string()))?;
    let model = model.trim();
    let entry = supplier
        .models
        .iter_mut()
        .find(|e| e.model == model)
        .ok_or_else(|| SupplierError::ModelNotFound(model.to_string()))?;
    entry.enabled = enabled;
    Ok(())
}

/// 更新中转站下某个模型的暴露开关与默认参数。
pub fn update_model_defaults(
    cfg: &mut Config,
    supplier_id: &str,
    model: &str,
    input: SupplierModelDefaultsInput,
) -> Result<SupplierModel, SupplierError> {
    let supplier = cfg
        .supplier_mut(supplier_id)
        .ok_or_else(|| SupplierError::NotFound(supplier_id.to_string()))?;
    let model = model.trim();
    if let Some(proto) = input.default_protocol
        && !supplier.protocols.is_empty()
        && !supplier.protocols.contains(&proto)
    {
        return Err(SupplierError::UnsupportedModelProtocol(proto.as_str()));
    }
    let entry = supplier
        .models
        .iter_mut()
        .find(|e| e.model == model)
        .ok_or_else(|| SupplierError::ModelNotFound(model.to_string()))?;

    entry.enabled = input.enabled;
    entry.default_protocol = input.default_protocol;
    entry.reasoning_effort = input
        .reasoning_effort
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("none"))
        .map(str::to_string);
    entry.reasoning_efforts = input
        .reasoning_efforts
        .map(|list| crate::agent::normalize_reasoning_efforts(&list));
    entry.context_length = input
        .context_length
        .as_deref()
        .and_then(crate::agent::canonical_context_length);
    entry.compact_ratio = input
        .compact_ratio
        .filter(|ratio| (70..=100).contains(ratio));
    Ok(entry.clone())
}

pub fn find_model<'a>(supplier: &'a Supplier, model: &str) -> Option<&'a SupplierModel> {
    supplier.models.iter().find(|entry| entry.model == model)
}

pub fn supports(supplier: &Supplier, protocol: Protocol) -> bool {
    supplier.protocols.contains(&protocol)
}

// ---------------------------------------------------------------------------
// 版本 4 及更早：单个 api_key
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct LegacySupplier {
    #[serde(default)]
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) base_url: String,
    #[serde(default)]
    pub(crate) api_key: String,
    #[serde(default)]
    pub(crate) protocols: Vec<Protocol>,
    #[serde(default)]
    pub(crate) remark: Option<String>,
    #[serde(default)]
    pub(crate) last_probe: Option<DateTime<Local>>,
    #[serde(default)]
    pub(crate) models: Vec<SupplierModel>,
}

impl LegacySupplier {
    /// 单 Key 变成名为「默认」的账号，并设为默认账号。
    pub(crate) fn into_supplier(self) -> Supplier {
        let key = SupplierKey {
            id: new_id(),
            name: "默认".to_string(),
            api_key: self.api_key,
            remark: None,
        };
        Supplier {
            id: if self.id.is_empty() {
                new_id()
            } else {
                self.id
            },
            name: self.name,
            base_url: self.base_url,
            keys: vec![key.clone()],
            default_key_id: Some(key.id),
            protocols: self.protocols,
            remark: self.remark,
            last_probe: self.last_probe,
            models: self.models,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{AgentConfig, AgentKind, AgentSlot};
    use crate::config::Env;

    fn key_input(name: &str, api_key: &str) -> SupplierKeyInput {
        SupplierKeyInput {
            id: None,
            name: name.to_string(),
            api_key: api_key.to_string(),
            remark: None,
        }
    }

    fn supplier_input(name: &str, url: &str) -> SupplierInput {
        SupplierInput {
            name: name.to_string(),
            base_url: url.to_string(),
            remark: None,
            protocols: None,
            keys: vec![key_input("个人", "sk-1")],
            default_key_id: None,
        }
    }

    #[test]
    fn add_supplier_creates_first_key_as_default() {
        let mut cfg = Config::default();
        let supplier = add_supplier(
            &mut cfg,
            supplier_input("relay", "https://api.example.com/v1"),
        )
        .unwrap();
        assert_eq!(supplier.keys.len(), 1);
        assert_eq!(supplier.keys[0].name, "个人");
        assert_eq!(supplier.keys[0].api_key, "sk-1");
        assert_eq!(
            supplier.default_key_id.as_deref(),
            Some(supplier.keys[0].id.as_str())
        );
    }

    #[test]
    fn add_supplier_requires_at_least_one_key() {
        let mut cfg = Config::default();
        let mut input = supplier_input("relay", "https://api.example.com/v1");
        input.keys = Vec::new();
        assert!(matches!(
            add_supplier(&mut cfg, input),
            Err(SupplierError::NoKeys)
        ));
    }

    #[test]
    fn rejects_duplicate_and_empty_key_names() {
        let mut cfg = Config::default();
        let mut input = supplier_input("relay", "https://api.example.com/v1");
        input.keys = vec![key_input("个人", "sk-1"), key_input("个人", "sk-2")];
        assert!(matches!(
            add_supplier(&mut cfg, input),
            Err(SupplierError::DuplicateKeyName(_))
        ));

        let mut input = supplier_input("relay", "https://api.example.com/v1");
        input.keys = vec![key_input("  ", "sk-1")];
        assert!(matches!(
            add_supplier(&mut cfg, input),
            Err(SupplierError::EmptyKeyName)
        ));
    }

    #[test]
    fn edit_keeps_existing_key_when_api_key_blank() {
        let mut cfg = Config::default();
        let supplier = add_supplier(
            &mut cfg,
            supplier_input("relay", "https://api.example.com/v1"),
        )
        .unwrap();
        let key_id = supplier.keys[0].id.clone();

        let updated = edit_supplier(
            &mut cfg,
            &supplier.id,
            SupplierInput {
                name: "relay".to_string(),
                base_url: "https://api.example.com/v1".to_string(),
                remark: None,
                protocols: None,
                keys: vec![SupplierKeyInput {
                    id: Some(key_id.clone()),
                    name: "个人".to_string(),
                    api_key: String::new(),
                    remark: None,
                }],
                default_key_id: None,
            },
        )
        .unwrap();
        assert_eq!(updated.keys[0].id, key_id);
        assert_eq!(updated.keys[0].api_key, "sk-1");
    }

    #[test]
    fn edit_adds_and_removes_keys() {
        let mut cfg = Config::default();
        let supplier = add_supplier(
            &mut cfg,
            supplier_input("relay", "https://api.example.com/v1"),
        )
        .unwrap();
        let first_id = supplier.keys[0].id.clone();

        let updated = edit_supplier(
            &mut cfg,
            &supplier.id,
            SupplierInput {
                name: "relay".to_string(),
                base_url: "https://api.example.com/v1".to_string(),
                remark: None,
                protocols: None,
                keys: vec![
                    SupplierKeyInput {
                        id: Some(first_id.clone()),
                        name: "个人".to_string(),
                        api_key: String::new(),
                        remark: None,
                    },
                    key_input("团队", "sk-2"),
                ],
                default_key_id: None,
            },
        )
        .unwrap();
        assert_eq!(updated.keys.len(), 2);
        assert_eq!(updated.keys[1].name, "团队");
    }

    #[test]
    fn cannot_remove_key_referenced_by_binding() {
        let mut cfg = Config::default();
        let supplier = add_supplier(
            &mut cfg,
            supplier_input("relay", "https://api.example.com/v1"),
        )
        .unwrap();
        let key_id = supplier.keys[0].id.clone();
        cfg.agent_mut(AgentKind::Codex).set(
            Env::Wsl,
            Some(AgentSlot {
                connected: true,
                default_binding_id: Some("b1".to_string()),
                antigravity_wire_protocol: None,
                bindings: vec![AgentConfig {
                    id: "b1".to_string(),
                    supplier_id: supplier.id.clone(),
                    key_id: Some(key_id.clone()),
                    protocol: Protocol::Responses,
                    model: "gpt-5".to_string(),
                    alias: "relay/gpt-5".to_string(),
                    enabled: true,
                    reasoning_effort: None,
                    supported_reasoning_efforts: None,
                    plan_reasoning_effort: None,
                    context_length: None,
                    compact_ratio: None,
                    claude_models: None,
                    claude_lock_effort_env: None,
                    claude_auth_mode: None,
                    claude_behaves_as: None,
                    grok_web_search: None,
                }],
                ..AgentSlot::default()
            }),
        );

        let result = edit_supplier(
            &mut cfg,
            &supplier.id,
            SupplierInput {
                name: "relay".to_string(),
                base_url: "https://api.example.com/v1".to_string(),
                remark: None,
                protocols: None,
                keys: vec![key_input("团队", "sk-2")],
                default_key_id: None,
            },
        );
        assert!(matches!(result, Err(SupplierError::KeyReferenced(_, _))));
    }

    #[test]
    fn deleting_default_key_falls_back_to_first_remaining() {
        let mut cfg = Config::default();
        let mut start = supplier_input("relay", "https://api.example.com/v1");
        start.keys = vec![key_input("个人", "sk-1"), key_input("团队", "sk-2")];
        let supplier = add_supplier(&mut cfg, start).unwrap();
        let first_id = supplier.keys[0].id.clone();
        let second_id = supplier.keys[1].id.clone();

        let updated = edit_supplier(
            &mut cfg,
            &supplier.id,
            SupplierInput {
                name: "relay".to_string(),
                base_url: "https://api.example.com/v1".to_string(),
                remark: None,
                protocols: None,
                keys: vec![SupplierKeyInput {
                    id: Some(second_id.clone()),
                    name: "团队".to_string(),
                    api_key: String::new(),
                    remark: None,
                }],
                default_key_id: None,
            },
        )
        .unwrap();
        assert_eq!(updated.keys.len(), 1);
        assert_ne!(updated.keys[0].id, first_id);
        assert_eq!(updated.default_key_id.as_deref(), Some(second_id.as_str()));
    }

    #[test]
    fn effective_key_prefers_explicit_then_default() {
        let mut cfg = Config::default();
        let mut start = supplier_input("relay", "https://api.example.com/v1");
        start.keys = vec![key_input("个人", "sk-1"), key_input("团队", "sk-2")];
        let supplier = add_supplier(&mut cfg, start).unwrap();
        let first_id = supplier.keys[0].id.clone();
        let second_id = supplier.keys[1].id.clone();

        assert_eq!(
            effective_key(&supplier, Some(&second_id)).map(|key| key.name.as_str()),
            Some("团队")
        );
        assert_eq!(
            effective_key(&supplier, None).map(|key| key.name.as_str()),
            Some("个人")
        );
        // 指向已删除的账号时回退到默认。
        assert_eq!(
            effective_key(&supplier, Some("gone")).map(|key| key.name.as_str()),
            Some("个人")
        );
        assert_ne!(first_id, second_id);
    }

    #[test]
    fn refuses_to_remove_referenced_supplier() {
        let mut cfg = Config::default();
        let supplier = add_supplier(
            &mut cfg,
            supplier_input("relay", "https://api.example.com/v1"),
        )
        .unwrap();
        cfg.agent_mut(AgentKind::Codex).set(
            Env::Wsl,
            Some(AgentSlot {
                connected: true,
                default_binding_id: Some("b1".to_string()),
                antigravity_wire_protocol: None,
                bindings: vec![AgentConfig {
                    id: "b1".to_string(),
                    supplier_id: supplier.id.clone(),
                    key_id: None,
                    protocol: Protocol::Responses,
                    model: "gpt-5".to_string(),
                    alias: "relay/gpt-5".to_string(),
                    enabled: true,
                    reasoning_effort: None,
                    supported_reasoning_efforts: None,
                    plan_reasoning_effort: None,
                    context_length: None,
                    compact_ratio: None,
                    claude_models: None,
                    claude_lock_effort_env: None,
                    claude_auth_mode: None,
                    claude_behaves_as: None,
                    grok_web_search: None,
                }],
                ..AgentSlot::default()
            }),
        );
        assert!(matches!(
            remove_supplier(&mut cfg, &supplier.id),
            Err(SupplierError::Referenced(_))
        ));
    }

    fn supplier_with_models(models: Vec<SupplierModel>) -> Supplier {
        Supplier {
            id: "s1".to_string(),
            name: "relay".to_string(),
            base_url: "https://api.example.com/v1".to_string(),
            keys: vec![SupplierKey {
                id: "k1".to_string(),
                name: "个人".to_string(),
                api_key: "sk-1".to_string(),
                remark: None,
            }],
            default_key_id: Some("k1".to_string()),
            protocols: vec![],
            remark: None,
            last_probe: None,
            models,
        }
    }

    #[test]
    fn merges_models_without_losing_results() {
        let mut supplier = supplier_with_models(vec![SupplierModel {
            model: "a".to_string(),
            last_ok: Some(true),
            ..SupplierModel::default()
        }]);
        merge_discovered_models(&mut supplier, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(supplier.models.len(), 2);
        assert_eq!(supplier.models[0].last_ok, Some(true));
    }

    #[test]
    fn replace_drops_retired_models_and_keeps_surviving_results() {
        let mut supplier = supplier_with_models(vec![
            SupplierModel {
                model: "keep".to_string(),
                last_ok: Some(true),
                latency_ms: Some(120),
                tested_key_id: Some("k1".to_string()),
                ..SupplierModel::default()
            },
            SupplierModel {
                model: "retired".to_string(),
                last_ok: Some(false),
                last_error: Some("gone".to_string()),
                ..SupplierModel::default()
            },
        ]);

        replace_discovered_models(&mut supplier, vec!["keep".to_string(), "fresh".to_string()]);

        assert_eq!(supplier.models.len(), 2);
        assert_eq!(supplier.models[0].model, "keep");
        assert_eq!(supplier.models[0].last_ok, Some(true));
        assert_eq!(supplier.models[0].latency_ms, Some(120));
        assert_eq!(supplier.models[0].tested_key_id.as_deref(), Some("k1"));
        assert_eq!(supplier.models[1].model, "fresh");
        assert_eq!(supplier.models[1].last_ok, None);
        assert!(!supplier.models.iter().any(|entry| entry.model == "retired"));
    }

    #[test]
    fn replace_dedupes_and_ignores_blank_models() {
        let mut supplier = supplier_with_models(vec![SupplierModel {
            model: "a".to_string(),
            ..SupplierModel::default()
        }]);
        replace_discovered_models(
            &mut supplier,
            vec![
                "a".to_string(),
                " a ".to_string(),
                "  ".to_string(),
                "b".to_string(),
            ],
        );
        assert_eq!(supplier.models.len(), 2);
        assert_eq!(supplier.models[0].model, "a");
        assert_eq!(supplier.models[1].model, "b");
    }

    #[test]
    fn replace_with_empty_list_clears_models() {
        let mut supplier = supplier_with_models(vec![SupplierModel {
            model: "a".to_string(),
            last_ok: Some(true),
            ..SupplierModel::default()
        }]);
        replace_discovered_models(&mut supplier, Vec::new());
        assert!(supplier.models.is_empty());
    }

    #[test]
    fn legacy_supplier_becomes_single_default_key() {
        let legacy = LegacySupplier {
            id: "s1".to_string(),
            name: "relay".to_string(),
            base_url: "https://api.example.com/v1".to_string(),
            api_key: "sk-old".to_string(),
            protocols: vec![Protocol::Responses],
            remark: None,
            last_probe: None,
            models: Vec::new(),
        };
        let supplier = legacy.into_supplier();
        assert_eq!(supplier.keys.len(), 1);
        assert_eq!(supplier.keys[0].name, "默认");
        assert_eq!(supplier.keys[0].api_key, "sk-old");
        assert_eq!(
            supplier.default_key_id.as_deref(),
            Some(supplier.keys[0].id.as_str())
        );
    }

    #[test]
    fn discovered_models_auto_disable_non_chat_and_preserve_user_defaults() {
        let mut supplier = supplier_with_models(Vec::new());
        replace_discovered_models(
            &mut supplier,
            vec![
                "gpt-5".to_string(),
                "dall-e-3".to_string(),
                "text-embedding-3-small".to_string(),
            ],
        );
        assert_eq!(supplier.models.len(), 3);
        assert!(supplier.models[0].enabled);
        assert!(!supplier.models[1].enabled);
        assert!(!supplier.models[2].enabled);

        let mut cfg = Config {
            suppliers: vec![supplier],
            ..Config::default()
        };
        let updated = update_model_defaults(
            &mut cfg,
            "s1",
            "gpt-5",
            SupplierModelDefaultsInput {
                enabled: false,
                default_protocol: Some(Protocol::Responses),
                reasoning_effort: Some(" high ".to_string()),
                reasoning_efforts: Some(vec!["high".to_string(), "low".to_string()]),
                context_length: Some("200000".to_string()),
                compact_ratio: Some(85),
            },
        )
        .unwrap();
        assert!(!updated.enabled);
        assert_eq!(updated.default_protocol, Some(Protocol::Responses));
        assert_eq!(updated.reasoning_effort.as_deref(), Some("high"));
        assert_eq!(
            updated.reasoning_efforts.as_deref(),
            Some(&["low".to_string(), "high".to_string()][..])
        );
        assert_eq!(updated.context_length.as_deref(), Some("200k"));
        assert_eq!(updated.compact_ratio, Some(85));

        replace_discovered_models(&mut cfg.suppliers[0], vec!["gpt-5".to_string()]);
        assert!(!cfg.suppliers[0].models[0].enabled);
        assert_eq!(
            cfg.suppliers[0].models[0].context_length.as_deref(),
            Some("200k")
        );
    }

    #[test]
    fn refuses_removing_supplier_or_key_referenced_by_supplier_binding() {
        let mut cfg = Config::default();
        let sup = add_supplier(
            &mut cfg,
            supplier_input("relay", "https://api.example.com/v1"),
        )
        .unwrap();
        let key_id = sup.keys[0].id.clone();
        cfg.agent_mut(AgentKind::Codex).set(
            Env::Wsl,
            Some(AgentSlot {
                connected: false,
                supplier_bindings: vec![crate::agent::SupplierBinding {
                    id: "sb1".to_string(),
                    supplier_id: sup.id.clone(),
                    key_id: Some(key_id),
                    protocol: Protocol::Responses,
                    enabled: true,
                    reasoning_effort: None,
                    plan_reasoning_effort: None,
                    context_length: None,
                    compact_ratio: None,
                    claude_models: None,
                    claude_lock_effort_env: None,
                    claude_auth_mode: None,
                    claude_behaves_as: None,
                    grok_web_search: None,
                    excluded_models: Vec::new(),
                }],
                ..AgentSlot::default()
            }),
        );

        assert!(matches!(
            remove_supplier(&mut cfg, &sup.id),
            Err(SupplierError::Referenced(_))
        ));
        let edit_err = edit_supplier(
            &mut cfg,
            &sup.id,
            SupplierInput {
                name: "relay".to_string(),
                base_url: "https://api.example.com/v1".to_string(),
                remark: None,
                protocols: None,
                keys: vec![key_input("团队", "sk-2")],
                default_key_id: None,
            },
        );
        assert!(matches!(edit_err, Err(SupplierError::KeyReferenced(_, _))));
    }
}
