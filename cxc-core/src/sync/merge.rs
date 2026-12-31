use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::agent::{AgentKind, AgentSlot, Agents};
use crate::config::{Config, Env};
use crate::protocol::Protocol;
use crate::supplier::{Supplier, SupplierModel};

use super::SyncPayload;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SyncMode {
    Merge,
    Overwrite,
}

#[derive(Serialize, Debug, Clone, Default)]
pub struct MergeReport {
    pub suppliers_added: usize,
    pub suppliers_updated: usize,
    pub bindings_added: usize,
    pub bindings_updated: usize,
}

pub fn merge_payload(cfg: &mut Config, payload: SyncPayload) -> MergeReport {
    let mut report = MergeReport::default();
    let mut id_map: HashMap<String, String> = HashMap::new();
    let mut key_id_map: HashMap<(String, String), String> = HashMap::new();

    for remote in payload.suppliers {
        let remote_id = remote.id.clone();
        let (local_id, mapped_keys) =
            if let Some(local) = cfg.suppliers.iter_mut().find(|local| local.id == remote.id) {
                let km = merge_supplier(local, &remote);
                report.suppliers_updated += 1;
                (local.id.clone(), km)
            } else if let Some(local) = cfg
                .suppliers
                .iter_mut()
                .find(|local| same_endpoint(local, &remote))
            {
                let km = merge_supplier(local, &remote);
                report.suppliers_updated += 1;
                (local.id.clone(), km)
            } else {
                cfg.suppliers.push(remote.clone());
                report.suppliers_added += 1;
                (remote.id.clone(), HashMap::new())
            };
        for (rk, lk) in mapped_keys {
            key_id_map.insert((remote_id.clone(), rk), lk);
        }
        id_map.insert(remote_id, local_id);
    }

    for kind in AgentKind::ALL {
        for env in Env::ALL {
            let Some(remote_slot) = payload.agents.get(kind).get(env).cloned() else {
                continue;
            };
            let mut remote_slot = remote_slot;
            for binding in &mut remote_slot.bindings {
                let orig_supplier_id = binding.supplier_id.clone();
                if let Some(orig_key_id) = binding.key_id.as_deref()
                    && let Some(mapped_key) =
                        key_id_map.get(&(orig_supplier_id.clone(), orig_key_id.to_string()))
                {
                    binding.key_id = Some(mapped_key.clone());
                }
                if let Some(supplier_id) = id_map.get(&orig_supplier_id) {
                    binding.supplier_id = supplier_id.clone();
                }
            }
            remote_slot
                .bindings
                .retain(|binding| cfg.supplier(&binding.supplier_id).is_some());
            for sb in &mut remote_slot.supplier_bindings {
                let orig_supplier_id = sb.supplier_id.clone();
                if let Some(orig_key_id) = sb.key_id.as_deref()
                    && let Some(mapped_key) =
                        key_id_map.get(&(orig_supplier_id.clone(), orig_key_id.to_string()))
                {
                    sb.key_id = Some(mapped_key.clone());
                }
                if let Some(supplier_id) = id_map.get(&orig_supplier_id) {
                    sb.supplier_id = supplier_id.clone();
                }
            }
            remote_slot
                .supplier_bindings
                .retain(|sb| cfg.supplier(&sb.supplier_id).is_some());
            if remote_slot.bindings.is_empty() && remote_slot.supplier_bindings.is_empty() {
                continue;
            }
            if remote_slot
                .default_binding_id
                .as_deref()
                .is_some_and(|id| remote_slot.binding(id).is_none())
            {
                remote_slot.default_binding_id = None;
            }

            let agent = cfg.agent_mut(kind);
            let local = agent.slot_mut(env);
            for mut remote in remote_slot.bindings {
                if let Some(existing) = local.binding_mut(&remote.id) {
                    *existing = remote;
                    report.bindings_updated += 1;
                } else {
                    let used: Vec<String> =
                        local.bindings.iter().map(|b| b.alias.clone()).collect();
                    let used_refs: Vec<&str> = used.iter().map(String::as_str).collect();
                    remote.alias = crate::agent::ensure_unique_alias(
                        &remote.alias,
                        &used_refs,
                        remote.key_id.as_deref(),
                    );
                    local.bindings.push(remote);
                    report.bindings_added += 1;
                }
            }
            for remote_sb in remote_slot.supplier_bindings {
                if let Some(existing) = local.supplier_binding_mut(&remote_sb.id) {
                    *existing = remote_sb;
                    report.bindings_updated += 1;
                } else if let Some(existing) = local
                    .supplier_bindings
                    .iter_mut()
                    .find(|sb| sb.supplier_id == remote_sb.supplier_id)
                {
                    *existing = remote_sb;
                    report.bindings_updated += 1;
                } else {
                    local.supplier_bindings.push(remote_sb);
                    report.bindings_added += 1;
                }
            }
            if local.default_binding_id.is_none() && local.default_alias.is_none() {
                local.default_binding_id = remote_slot.default_binding_id;
                local.default_alias = remote_slot.default_alias;
            }
            if local.antigravity_wire_protocol.is_none() {
                local.antigravity_wire_protocol = remote_slot.antigravity_wire_protocol;
            }
            if local.plan_reasoning_effort.is_none() {
                local.plan_reasoning_effort = remote_slot.plan_reasoning_effort;
            }
            if local.claude_models.is_none() {
                local.claude_models = remote_slot.claude_models;
            }
            if local.claude_lock_effort_env.is_none() {
                local.claude_lock_effort_env = remote_slot.claude_lock_effort_env;
            }
            if local.claude_auth_mode.is_none() {
                local.claude_auth_mode = remote_slot.claude_auth_mode;
            }
            if local.grok_web_search.is_none() {
                local.grok_web_search = remote_slot.grok_web_search;
            }
        }
    }
    crate::config::normalize_migrated_aliases(cfg);

    report
}

pub fn overwrite_payload(cfg: &mut Config, payload: SyncPayload) -> MergeReport {
    let mut local_connected = std::collections::HashMap::new();
    for kind in AgentKind::ALL {
        for env in Env::ALL {
            let connected = cfg.agent(kind).get(env).is_some_and(|slot| slot.connected);
            local_connected.insert((kind, env), connected);
        }
    }

    let report = MergeReport {
        suppliers_added: payload.suppliers.len(),
        bindings_added: count_bindings(&payload.agents),
        ..MergeReport::default()
    };
    cfg.suppliers = payload.suppliers;
    cfg.agents = payload.agents;
    // 保留本机各槽位的接入状态与本机 ProxyConfig，不被远端覆盖。
    for kind in AgentKind::ALL {
        for env in Env::ALL {
            if let Some(slot) = cfg.agent_mut(kind).get_mut(env) {
                slot.connected = *local_connected.get(&(kind, env)).unwrap_or(&false);
            }
        }
    }
    crate::config::normalize_migrated_aliases(cfg);
    report
}

fn count_bindings(agents: &Agents) -> usize {
    AgentKind::ALL
        .iter()
        .map(|kind| {
            Env::ALL
                .iter()
                .filter_map(|env| agents.get(*kind).get(*env))
                .map(|slot: &AgentSlot| slot.bindings.len() + slot.supplier_bindings.len())
                .sum::<usize>()
        })
        .sum()
}

fn merge_supplier(local: &mut Supplier, remote: &Supplier) -> HashMap<String, String> {
    local.name = remote.name.clone();
    local.base_url = remote.base_url.clone();
    local.remark = remote.remark.clone();
    let key_map = merge_keys(local, remote);
    local.protocols = Protocol::normalize_all(
        local
            .protocols
            .iter()
            .copied()
            .chain(remote.protocols.iter().copied()),
    );

    for remote_model in &remote.models {
        if let Some(local_model) = local
            .models
            .iter_mut()
            .find(|model| model.model == remote_model.model)
        {
            local_model.protocols = Protocol::normalize_all(
                local_model
                    .protocols
                    .iter()
                    .copied()
                    .chain(remote_model.protocols.iter().copied()),
            );
            local_model.enabled = remote_model.enabled;
            if remote_model.default_protocol.is_some() {
                local_model.default_protocol = remote_model.default_protocol;
            }
            if remote_model.reasoning_effort.is_some() {
                local_model.reasoning_effort = remote_model.reasoning_effort.clone();
            }
            if remote_model.reasoning_efforts.is_some() {
                local_model.reasoning_efforts = remote_model.reasoning_efforts.clone();
            }
            if remote_model.context_length.is_some() {
                local_model.context_length = remote_model.context_length.clone();
            }
            if remote_model.compact_ratio.is_some() {
                local_model.compact_ratio = remote_model.compact_ratio;
            }
        } else {
            local.models.push(SupplierModel {
                model: remote_model.model.clone(),
                protocols: remote_model.protocols.clone(),
                enabled: remote_model.enabled,
                default_protocol: remote_model.default_protocol,
                reasoning_effort: remote_model.reasoning_effort.clone(),
                context_length: remote_model.context_length.clone(),
                compact_ratio: remote_model.compact_ratio,
                reasoning_efforts: remote_model.reasoning_efforts.clone(),
                ..SupplierModel::default()
            });
        }
    }
    key_map
}

/// 账号按 id 合并：远端新增的账号加入，同名同 Key 的账号去重，本地独有账号保留。
/// 返回 `remote_key_id -> local_key_id` 映射，供绑定重映射 `key_id`。
fn merge_keys(local: &mut Supplier, remote: &Supplier) -> HashMap<String, String> {
    let mut key_map = HashMap::new();
    for remote_key in &remote.keys {
        if let Some(key) = local.keys.iter_mut().find(|key| key.id == remote_key.id) {
            key.name = remote_key.name.clone();
            key.api_key = remote_key.api_key.clone();
            key.remark = remote_key.remark.clone();
            key_map.insert(remote_key.id.clone(), key.id.clone());
            continue;
        }
        if let Some(existing) = local
            .keys
            .iter()
            .find(|key| key.api_key.trim() == remote_key.api_key.trim())
        {
            key_map.insert(remote_key.id.clone(), existing.id.clone());
        } else {
            local.keys.push(remote_key.clone());
            key_map.insert(remote_key.id.clone(), remote_key.id.clone());
        }
    }
    if local.default_key_id.is_none() {
        local.default_key_id = remote.default_key_id.clone();
    }
    if local
        .default_key_id
        .as_deref()
        .is_none_or(|id| local.key(id).is_none())
    {
        local.default_key_id = local.keys.first().map(|key| key.id.clone());
    }
    key_map
}

fn same_endpoint(left: &Supplier, right: &Supplier) -> bool {
    left.base_url.trim().trim_end_matches('/') == right.base_url.trim().trim_end_matches('/')
        && left
            .default_key()
            .map(|key| key.api_key.trim())
            .zip(right.default_key().map(|key| key.api_key.trim()))
            .is_some_and(|(a, b)| a == b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::AgentConfig;
    use crate::protocol::Protocol;
    use crate::supplier::{SupplierInput, add_supplier};

    fn binding(id: &str, model: &str) -> AgentConfig {
        AgentConfig {
            id: id.to_string(),
            supplier_id: "local-supplier".to_string(),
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

    fn config_with_supplier() -> (Config, String) {
        let mut cfg = Config::default();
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
        let id = supplier.id.clone();
        let mut first = binding("b1", "gpt-5");
        first.supplier_id = id.clone();
        cfg.agent_mut(AgentKind::Codex).set(
            Env::Wsl,
            Some(AgentSlot {
                connected: true,
                default_binding_id: Some("b1".to_string()),
                antigravity_wire_protocol: None,
                bindings: vec![first],
                ..AgentSlot::default()
            }),
        );
        (cfg, id)
    }

    #[test]
    fn merge_remaps_supplier_ids_and_adds_bindings() {
        let (mut local, local_supplier) = config_with_supplier();
        let (remote_cfg, _) = config_with_supplier();
        let mut payload = super::super::build_payload(&remote_cfg);
        payload.suppliers[0].id = "remote-id".to_string();
        for binding in &mut payload.agents.codex.wsl.as_mut().unwrap().bindings {
            binding.supplier_id = "remote-id".to_string();
        }
        payload.agents.codex.wsl.as_mut().unwrap().bindings.push({
            let mut extra = binding("b2", "gpt-5-mini");
            extra.supplier_id = "remote-id".to_string();
            extra
        });

        let report = merge_payload(&mut local, payload);
        assert_eq!(local.suppliers.len(), 1);
        assert_eq!(report.suppliers_updated, 1);
        assert_eq!(report.bindings_added, 1);

        let slot = local.agent(AgentKind::Codex).get(Env::Wsl).unwrap();
        assert_eq!(slot.bindings.len(), 2);
        assert!(
            slot.bindings
                .iter()
                .all(|binding| binding.supplier_id == local_supplier)
        );
        assert_eq!(slot.default_binding_id.as_deref(), Some("b1"));
        assert!(slot.connected);
    }

    #[test]
    fn merge_remaps_deduped_key_id() {
        let (mut local, local_supplier) = config_with_supplier();
        let local_key_id = local.suppliers[0].keys[0].id.clone();

        let mut remote_cfg = Config::default();
        let remote_supplier = add_supplier(
            &mut remote_cfg,
            SupplierInput::single_key(
                "same".to_string(),
                "https://api.example.com/v1".to_string(),
                "sk-1".to_string(),
                None,
                Some(vec![Protocol::Responses]),
            ),
        )
        .unwrap();
        let remote_key_id = remote_supplier.keys[0].id.clone();
        assert_ne!(remote_key_id, local_key_id);

        remote_cfg
            .agent_mut(AgentKind::Codex)
            .slot_mut(Env::Wsl)
            .bindings
            .push(AgentConfig {
                id: "b-remote".to_string(),
                supplier_id: remote_supplier.id.clone(),
                key_id: Some(remote_key_id),
                ..binding("b-remote", "gpt-5-mini")
            });
        let payload = super::super::build_payload(&remote_cfg);
        merge_payload(&mut local, payload);

        let merged = local
            .agent(AgentKind::Codex)
            .get(Env::Wsl)
            .unwrap()
            .binding("b-remote")
            .unwrap();
        assert_eq!(merged.supplier_id, local_supplier);
        assert_eq!(merged.key_id.as_deref(), Some(local_key_id.as_str()));
    }

    #[test]
    fn overwrite_replaces_agents_and_preserves_local_connected() {
        let (mut local, _) = config_with_supplier();
        let (remote_cfg, _) = config_with_supplier();
        let payload = super::super::build_payload(&remote_cfg);
        overwrite_payload(&mut local, payload);
        assert_eq!(local.suppliers.len(), 1);
        let slot = local.agent(AgentKind::Codex).get(Env::Wsl).unwrap();
        assert_eq!(slot.bindings.len(), 1);
        assert!(slot.connected);
        assert!(local.agent(AgentKind::Codex).get(Env::Windows).is_none());
    }

    #[test]
    fn merge_preserves_supplier_bindings_and_model_defaults() {
        let (mut local, _) = config_with_supplier();
        let (mut remote_cfg, remote_sup_id) = config_with_supplier();
        remote_cfg.suppliers[0].models.push(SupplierModel {
            model: "gpt-5".to_string(),
            protocols: vec![Protocol::Responses],
            enabled: false,
            default_protocol: Some(Protocol::Responses),
            reasoning_effort: Some("high".to_string()),
            reasoning_efforts: Some(vec!["low".to_string(), "high".to_string()]),
            context_length: Some("400k".to_string()),
            compact_ratio: Some(85),
            ..SupplierModel::default()
        });
        remote_cfg
            .agent_mut(AgentKind::Codex)
            .slot_mut(Env::Wsl)
            .supplier_bindings
            .push(crate::agent::SupplierBinding {
                id: "sb-remote".to_string(),
                supplier_id: remote_sup_id,
                key_id: None,
                protocol: Protocol::Responses,
                enabled: true,
                reasoning_effort: Some("medium".to_string()),
                plan_reasoning_effort: None,
                context_length: None,
                compact_ratio: None,
                claude_models: None,
                claude_lock_effort_env: None,
                claude_auth_mode: None,
                claude_behaves_as: None,
                grok_web_search: None,
                excluded_models: Vec::new(),
            });

        let payload = super::super::build_payload(&remote_cfg);
        let raw = super::super::pack_payload(&payload, None).unwrap();
        let unpacked = super::super::unpack_payload(&raw, None).unwrap();
        merge_payload(&mut local, unpacked);

        let model = &local.suppliers[0].models[0];
        assert!(!model.enabled);
        assert_eq!(model.reasoning_effort.as_deref(), Some("high"));
        assert_eq!(model.context_length.as_deref(), Some("400k"));
        assert_eq!(model.compact_ratio, Some(85));
        assert_eq!(
            local
                .agent(AgentKind::Codex)
                .get(Env::Wsl)
                .unwrap()
                .supplier_bindings
                .len(),
            1
        );
    }
}
