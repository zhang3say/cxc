pub mod crypto;
pub mod gist;
pub mod merge;

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

use crate::agent::{AgentKind, Agents};
use crate::config::{self, Config};
use crate::supplier::{Supplier, SupplierModel};
use crypto::{decrypt_aes_gcm, encrypt_aes_gcm};
pub use gist::{GistClient, GistError};

pub const CURRENT_SYNC_VERSION: u32 = 6;

#[derive(Error, Debug)]
pub enum SyncError {
    #[error("Gist 操作失败：{0}")]
    Gist(#[from] GistError),
    #[error("加解密失败：{0}")]
    Crypto(#[from] crypto::CryptoError),
    #[error("JSON 序列化或解析失败：{0}")]
    Json(#[from] serde_json::Error),
    #[error("同步载荷已加密，但没有提供口令")]
    MissingSecretKey,
    #[error("缺少 Gist Token")]
    MissingToken,
    #[error("缺少 Gist ID")]
    MissingGistId,
    #[error("配置错误：{0}")]
    Config(#[from] crate::config::ConfigError),
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct SyncConfig {
    #[serde(default)]
    pub gist_token: String,
    #[serde(default)]
    pub gist_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<DateTime<Local>>,
}

/// 跨设备载荷：全局中转站 + 每个 Agent 每个环境的一份配置。
/// 严禁包含本机 `proxy`（端口 / 本地 Token）与本机测试结果。
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SyncPayload {
    pub version: u32,
    pub updated_at: DateTime<Local>,
    #[serde(default)]
    pub suppliers: Vec<Supplier>,
    #[serde(default)]
    pub agents: Agents,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct SyncEnvelope {
    pub version: u32,
    pub encrypted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nonce: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ciphertext: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<Value>,
}

#[derive(Deserialize)]
struct LegacySyncPayloadV5 {
    #[serde(default)]
    updated_at: Option<DateTime<Local>>,
    #[serde(default)]
    suppliers: Vec<Supplier>,
    #[serde(default)]
    agents: config::LegacyAgentsV5,
}

#[derive(Deserialize)]
struct LegacySyncPayloadV4 {
    #[serde(default)]
    updated_at: Option<DateTime<Local>>,
    #[serde(default)]
    suppliers: Vec<crate::supplier::LegacySupplier>,
    #[serde(default)]
    agents: config::LegacyAgentsV5,
}

#[derive(Deserialize)]
struct LegacySyncPayloadV3 {
    #[serde(default)]
    updated_at: Option<DateTime<Local>>,
    #[serde(default)]
    suppliers: Vec<crate::supplier::LegacySupplier>,
    #[serde(default)]
    agents: config::LegacyAgentsV3,
}

#[derive(Deserialize)]
struct LegacySyncPayloadV2 {
    #[serde(default)]
    updated_at: Option<DateTime<Local>>,
    #[serde(default)]
    suppliers: Vec<crate::supplier::LegacySupplier>,
    #[serde(default)]
    agents: config::LegacyAgentsV2,
}

#[derive(Deserialize)]
struct LegacySyncPayloadV1 {
    #[serde(default)]
    updated_at: Option<DateTime<Local>>,
    #[serde(default)]
    codex_providers: Vec<crate::migration::LegacyProvider>,
    #[serde(default)]
    claude_providers: Vec<crate::migration::LegacyProvider>,
    #[serde(default)]
    grok_providers: Vec<crate::migration::LegacyProvider>,
}

pub fn build_payload(cfg: &Config) -> SyncPayload {
    let mut agents = cfg.agents.clone();
    // `connected` 属于本机状态，绝不随云端载荷外传。
    for kind in AgentKind::ALL {
        for env in config::Env::ALL {
            if let Some(slot) = agents.get_mut(kind).get_mut(env) {
                slot.connected = false;
            }
        }
    }
    SyncPayload {
        version: CURRENT_SYNC_VERSION,
        updated_at: Local::now(),
        suppliers: cfg.suppliers.iter().map(sanitize_supplier).collect(),
        agents,
    }
}

fn sanitize_supplier(supplier: &Supplier) -> Supplier {
    Supplier {
        id: supplier.id.clone(),
        name: supplier.name.clone(),
        base_url: supplier.base_url.clone(),
        keys: supplier.keys.clone(),
        default_key_id: supplier.default_key_id.clone(),
        protocols: supplier.protocols.clone(),
        remark: supplier.remark.clone(),
        last_probe: None,
        models: supplier
            .models
            .iter()
            .map(|model| SupplierModel {
                model: model.model.clone(),
                protocols: model.protocols.clone(),
                enabled: model.enabled,
                default_protocol: model.default_protocol,
                reasoning_effort: model.reasoning_effort.clone(),
                context_length: model.context_length.clone(),
                compact_ratio: model.compact_ratio,
                last_test: None,
                latency_ms: None,
                last_ok: None,
                last_error: None,
                tested_key_id: None,
                reasoning_efforts: model.reasoning_efforts.clone(),
            })
            .collect(),
    }
}

pub fn pack_payload(payload: &SyncPayload, secret_key: Option<&str>) -> Result<String, SyncError> {
    let has_key = secret_key
        .map(|key| !key.trim().is_empty())
        .unwrap_or(false);
    if has_key {
        let json = serde_json::to_vec(payload)?;
        let (ciphertext, nonce) = encrypt_aes_gcm(secret_key.unwrap().trim(), &json)?;
        let envelope = SyncEnvelope {
            version: CURRENT_SYNC_VERSION,
            encrypted: true,
            nonce: Some(nonce),
            ciphertext: Some(ciphertext),
            payload: None,
        };
        Ok(serde_json::to_string_pretty(&envelope)?)
    } else {
        let envelope = SyncEnvelope {
            version: CURRENT_SYNC_VERSION,
            encrypted: false,
            nonce: None,
            ciphertext: None,
            payload: Some(serde_json::to_value(payload)?),
        };
        Ok(serde_json::to_string_pretty(&envelope)?)
    }
}

pub fn unpack_payload(raw: &str, secret_key: Option<&str>) -> Result<SyncPayload, SyncError> {
    let envelope: SyncEnvelope = serde_json::from_str(raw)?;
    let value = if envelope.encrypted {
        let key = secret_key
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .ok_or(SyncError::MissingSecretKey)?;
        let ciphertext = envelope.ciphertext.ok_or(SyncError::MissingSecretKey)?;
        let nonce = envelope.nonce.ok_or(SyncError::MissingSecretKey)?;
        let plaintext = decrypt_aes_gcm(key, &ciphertext, &nonce)?;
        serde_json::from_slice::<Value>(&plaintext)?
    } else {
        envelope.payload.ok_or_else(|| {
            SyncError::Json(serde_json::Error::io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "同步载荷为空",
            )))
        })?
    };

    parse_payload_value(value)
}

fn parse_payload_value(value: Value) -> Result<SyncPayload, SyncError> {
    let raw_version = value.get("version").and_then(Value::as_u64).unwrap_or(1);
    let version = u32::try_from(raw_version).map_err(|_| {
        SyncError::Json(serde_json::Error::io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("同步载荷版本溢出：{raw_version}"),
        )))
    })?;

    if version >= CURRENT_SYNC_VERSION {
        let mut payload: SyncPayload = serde_json::from_value(value)?;
        let mut cfg = Config {
            suppliers: payload.suppliers,
            agents: payload.agents,
            ..Config::default()
        };
        config::normalize_migrated_aliases(&mut cfg);
        payload.suppliers = cfg.suppliers;
        payload.agents = cfg.agents;
        return Ok(payload);
    }

    if version == 5 {
        let legacy: LegacySyncPayloadV5 = serde_json::from_value(value)?;
        let mut cfg = Config {
            suppliers: legacy.suppliers,
            agents: config::agents_from_v5(legacy.agents),
            ..Config::default()
        };
        config::normalize_migrated_aliases(&mut cfg);
        let mut payload = build_payload(&cfg);
        payload.updated_at = legacy.updated_at.unwrap_or_else(Local::now);
        return Ok(payload);
    }

    if version == 4 {
        let legacy: LegacySyncPayloadV4 = serde_json::from_value(value)?;
        let mut cfg = Config {
            suppliers: legacy
                .suppliers
                .into_iter()
                .map(crate::supplier::LegacySupplier::into_supplier)
                .collect(),
            agents: config::agents_from_v5(legacy.agents),
            ..Config::default()
        };
        config::normalize_migrated_aliases(&mut cfg);
        let mut payload = build_payload(&cfg);
        payload.updated_at = legacy.updated_at.unwrap_or_else(Local::now);
        return Ok(payload);
    }

    if version == 3 {
        let legacy: LegacySyncPayloadV3 = serde_json::from_value(value)?;
        let cfg = Config {
            suppliers: legacy
                .suppliers
                .into_iter()
                .map(crate::supplier::LegacySupplier::into_supplier)
                .collect(),
            agents: config::agents_from_v3(&legacy.agents),
            ..Config::default()
        };
        let mut payload = build_payload(&cfg);
        payload.updated_at = legacy.updated_at.unwrap_or_else(Local::now);
        return Ok(payload);
    }

    if version == 2 {
        let legacy: LegacySyncPayloadV2 = serde_json::from_value(value)?;
        let cfg = Config {
            suppliers: legacy
                .suppliers
                .into_iter()
                .map(crate::supplier::LegacySupplier::into_supplier)
                .collect(),
            agents: config::agents_from_v2(&legacy.agents, None),
            ..Config::default()
        };
        let mut payload = build_payload(&cfg);
        payload.updated_at = legacy.updated_at.unwrap_or_else(Local::now);
        return Ok(payload);
    }

    let legacy: LegacySyncPayloadV1 = serde_json::from_value(value)?;
    let mut cfg = Config::default();
    let mut report = crate::migration::ImportReport::default();
    let mut supplier_ids = std::collections::HashMap::new();
    crate::migration::import_agent(
        &mut cfg,
        AgentKind::Codex,
        &legacy.codex_providers,
        "",
        "",
        &mut supplier_ids,
        &mut report,
    );
    crate::migration::import_agent(
        &mut cfg,
        AgentKind::Claude,
        &legacy.claude_providers,
        "",
        "",
        &mut supplier_ids,
        &mut report,
    );
    crate::migration::import_agent(
        &mut cfg,
        AgentKind::Grok,
        &legacy.grok_providers,
        "",
        "",
        &mut supplier_ids,
        &mut report,
    );
    let mut payload = build_payload(&cfg);
    payload.updated_at = legacy.updated_at.unwrap_or_else(Local::now);
    Ok(payload)
}

pub async fn test_gist_connection(token: &str, gist_id: Option<&str>) -> Result<String, SyncError> {
    if token.trim().is_empty() {
        return Err(SyncError::MissingToken);
    }
    let client = GistClient::new(token.to_string());
    let login = client.validate_token().await?;
    if let Some(gist_id) = gist_id.map(str::trim).filter(|id| !id.is_empty()) {
        client.get_sync_gist(gist_id).await?;
    }
    Ok(login)
}

pub async fn push_to_gist(cfg: &Config, sync: &mut SyncConfig) -> Result<(), SyncError> {
    if sync.gist_token.trim().is_empty() {
        return Err(SyncError::MissingToken);
    }
    let client = GistClient::new(sync.gist_token.clone());
    let payload = build_payload(cfg);
    let content = pack_payload(&payload, sync.secret_key.as_deref())?;

    if sync.gist_id.trim().is_empty() {
        sync.gist_id = client.create_sync_gist(&content).await?;
    } else {
        client.update_sync_gist(&sync.gist_id, &content).await?;
    }
    sync.last_synced_at = Some(Local::now());
    Ok(())
}

pub async fn pull_from_gist(
    cfg: &mut Config,
    sync: &mut SyncConfig,
    mode: merge::SyncMode,
) -> Result<merge::MergeReport, SyncError> {
    if sync.gist_token.trim().is_empty() {
        return Err(SyncError::MissingToken);
    }
    if sync.gist_id.trim().is_empty() {
        return Err(SyncError::MissingGistId);
    }
    let client = GistClient::new(sync.gist_token.clone());
    let raw = client.get_sync_gist(&sync.gist_id).await?;
    let payload = unpack_payload(&raw, sync.secret_key.as_deref())?;
    let report = match mode {
        merge::SyncMode::Merge => merge::merge_payload(cfg, payload),
        merge::SyncMode::Overwrite => merge::overwrite_payload(cfg, payload),
    };
    sync.last_synced_at = Some(Local::now());
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{AgentConfig, AgentKind, AgentSlot};
    use crate::config::Env;
    use crate::protocol::Protocol;
    use crate::supplier::{SupplierInput, add_supplier};

    fn binding(id: &str, model: &str) -> AgentConfig {
        AgentConfig {
            id: id.to_string(),
            supplier_id: "s1".to_string(),
            key_id: None,
            protocol: Protocol::Responses,
            model: model.to_string(),
            alias: format!("relay/{model}"),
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
        }
    }

    fn sample_config() -> Config {
        let mut cfg = Config {
            proxy: config::ProxyConfig::with_generated_token(),
            ..Config::default()
        };
        let supplier = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "relay".to_string(),
                "https://api.example.com/v1".to_string(),
                "sk-1".to_string(),
                None,
                Some(vec![Protocol::Responses]),
            ),
        )
        .unwrap();
        let mut first = binding("b1", "gpt-5");
        first.supplier_id = supplier.id.clone();
        let mut second = binding("b2", "gpt-5-mini");
        second.supplier_id = supplier.id;
        cfg.agent_mut(AgentKind::Codex).set(
            Env::Wsl,
            Some(AgentSlot {
                connected: true,
                default_binding_id: Some("b1".to_string()),
                antigravity_wire_protocol: None,
                bindings: vec![first, second],
                ..AgentSlot::default()
            }),
        );
        cfg
    }

    #[test]
    fn payload_roundtrip_without_encryption() {
        let cfg = sample_config();
        let payload = build_payload(&cfg);
        let raw = pack_payload(&payload, None).unwrap();
        assert!(!raw.contains("cxc_local_"));
        assert!(!raw.contains("\"proxy\""));
        let restored = unpack_payload(&raw, None).unwrap();
        assert_eq!(restored.version, CURRENT_SYNC_VERSION);
        assert_eq!(restored.suppliers.len(), 1);
        let slot = restored.agents.codex.wsl.as_ref().unwrap();
        assert!(!slot.connected);
        assert_eq!(slot.bindings.len(), 2);
        assert_eq!(slot.default_binding_id.as_deref(), Some("b1"));
    }

    #[test]
    fn payload_roundtrip_with_encryption() {
        let cfg = sample_config();
        let payload = build_payload(&cfg);
        let raw = pack_payload(&payload, Some("secret")).unwrap();
        assert!(raw.contains("\"encrypted\": true"));
        let restored = unpack_payload(&raw, Some("secret")).unwrap();
        assert_eq!(restored.suppliers.len(), 1);
    }

    #[test]
    fn payload_excludes_test_results() {
        let mut cfg = sample_config();
        cfg.suppliers[0].models.push(SupplierModel {
            model: "gpt-5".to_string(),
            last_ok: Some(true),
            latency_ms: Some(100),
            ..SupplierModel::default()
        });
        let payload = build_payload(&cfg);
        assert!(payload.suppliers[0].models[0].last_ok.is_none());
    }

    #[test]
    fn reads_v3_payload_as_single_binding() {
        let raw = r#"{
            "version": 3,
            "updated_at": "2026-10-30T12:00:00+08:00",
            "suppliers": [
                {
                    "id": "s1",
                    "name": "relay",
                    "base_url": "https://api.example.com/v1",
                    "api_key": "sk-1",
                    "protocols": ["responses"],
                    "models": []
                }
            ],
            "agents": {
                "codex": {
                    "wsl": {
                        "supplier_id": "s1",
                        "protocol": "responses",
                        "model": "gpt-5"
                    }
                },
                "claude": {},
                "grok": {},
                "opencode": {}
            }
        }"#;
        let payload = unpack_payload(
            &format!(r#"{{"version":3,"encrypted":false,"payload":{raw}}}"#),
            None,
        )
        .unwrap();
        assert_eq!(payload.version, CURRENT_SYNC_VERSION);
        let slot = payload.agents.codex.wsl.as_ref().unwrap();
        assert_eq!(slot.bindings.len(), 1);
        assert_eq!(slot.default_binding().unwrap().model, "gpt-5");
    }

    #[test]
    fn reads_v5_payload_and_strips_connected() {
        let raw = r#"{
            "version": 5,
            "updated_at": "2026-10-30T12:00:00+08:00",
            "suppliers": [
                {
                    "id": "s1",
                    "name": "relay",
                    "base_url": "https://api.example.com/v1",
                    "keys": [{"id": "k1", "name": "默认", "api_key": "sk-1"}],
                    "default_key_id": "k1",
                    "protocols": ["responses"],
                    "models": []
                }
            ],
            "agents": {
                "codex": {
                    "wsl": {
                        "active": "b1",
                        "bindings": [
                            {
                                "id": "b1",
                                "supplier_id": "s1",
                                "protocol": "responses",
                                "model": "gpt-5"
                            }
                        ]
                    }
                }
            }
        }"#;
        let payload = unpack_payload(
            &format!(r#"{{"version":5,"encrypted":false,"payload":{raw}}}"#),
            None,
        )
        .unwrap();
        assert_eq!(payload.version, CURRENT_SYNC_VERSION);
        let slot = payload.agents.codex.wsl.as_ref().unwrap();
        assert!(!slot.connected);
        assert_eq!(slot.default_binding_id.as_deref(), Some("b1"));
        assert_eq!(slot.bindings[0].alias, "relay/gpt-5");
    }

    #[test]
    fn reads_v2_payload_and_keeps_catalog() {
        let raw = r#"{
            "version": 2,
            "updated_at": "2026-10-30T12:00:00+08:00",
            "suppliers": [
                {
                    "id": "s1",
                    "name": "relay",
                    "base_url": "https://api.example.com/v1",
                    "api_key": "sk-1",
                    "protocols": ["responses"],
                    "models": []
                }
            ],
            "agents": {
                "codex": {
                    "active_wsl": "b1",
                    "bindings": [
                        {
                            "id": "b1",
                            "supplier_id": "s1",
                            "protocol": "responses",
                            "model": "gpt-5"
                        },
                        {
                            "id": "b2",
                            "supplier_id": "s1",
                            "protocol": "responses",
                            "model": "gpt-5-mini"
                        }
                    ]
                },
                "claude": { "bindings": [] },
                "grok": { "bindings": [] },
                "opencode": { "bindings": [] }
            }
        }"#;
        let payload = unpack_payload(
            &format!(r#"{{"version":2,"encrypted":false,"payload":{raw}}}"#),
            None,
        )
        .unwrap();
        assert_eq!(payload.version, CURRENT_SYNC_VERSION);
        let slot = payload.agents.codex.wsl.as_ref().unwrap();
        assert_eq!(slot.bindings.len(), 2);
        assert_eq!(slot.default_binding().unwrap().model, "gpt-5");
    }
}
