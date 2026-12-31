use std::collections::HashMap;

use crate::agent::{AgentKind, ClaudeAuthMode};
use crate::config::{Config, Env};
use crate::protocol::Protocol;
use crate::supplier::effective_key;

/// 单条可路由到上游的已解析模型条目（不携带任何锁引用，可安全跨 `.await`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedRoute {
    pub binding_id: String,
    pub alias: String,
    pub display_name: String,
    pub real_model: String,
    pub protocol: Protocol,
    pub base_url: String,
    pub api_key: String,
    pub supplier_name: String,
    pub reasoning_effort: Option<String>,
    pub supported_reasoning_efforts: Option<Vec<String>>,
    pub context_tokens: Option<u64>,
    pub compact_token_limit: Option<u64>,
    pub claude_auth_mode: ClaudeAuthMode,
    pub claude_behaves_as: Option<String>,
}

/// 内存路由表快照：每次配置变更时原子替换整个 `RouteTable`。
#[derive(Debug, Clone, Default)]
pub struct RouteTable {
    pub token: String,
    routes: HashMap<(AgentKind, Env, Protocol), Vec<ResolvedRoute>>,
}

impl RouteTable {
    pub fn from_config(cfg: &Config) -> Self {
        let mut table = Self {
            token: cfg.proxy.token.trim().to_string(),
            routes: HashMap::new(),
        };

        for kind in AgentKind::ALL {
            if matches!(kind, AgentKind::Antigravity | AgentKind::Agy) {
                continue;
            }
            for env in Env::ALL {
                for route in collect_slot_routes(cfg, kind, env, None) {
                    table
                        .routes
                        .entry((kind, env, route.protocol))
                        .or_default()
                        .push(route);
                }
            }
        }

        // Antigravity 与 agy CLI 在同一环境下共享 ~/.gemini/config/config.json 与代理入口。
        for env in Env::ALL {
            let wire = resolve_antigravity_wire_protocol(cfg, env);
            let mut merged = collect_slot_routes(cfg, AgentKind::Antigravity, env, Some(wire));
            for route in collect_slot_routes(cfg, AgentKind::Agy, env, Some(wire)) {
                if !merged.iter().any(|existing| existing.alias == route.alias) {
                    merged.push(route);
                }
            }
            if !merged.is_empty() {
                table
                    .routes
                    .insert((AgentKind::Antigravity, env, wire), merged.clone());
                table.routes.insert((AgentKind::Agy, env, wire), merged);
            }
        }

        table
    }

    pub fn list(&self, kind: AgentKind, env: Env, protocol: Protocol) -> Vec<ResolvedRoute> {
        self.routes
            .get(&(kind, env, protocol))
            .cloned()
            .unwrap_or_default()
    }

    pub fn resolve(
        &self,
        kind: AgentKind,
        env: Env,
        protocol: Protocol,
        requested_model: &str,
    ) -> Option<ResolvedRoute> {
        let requested = requested_model.trim();
        let list = self.routes.get(&(kind, env, protocol))?;
        if let Some(found) = list.iter().find(|r| r.alias == requested) {
            return Some(found.clone());
        }
        // Claude Code 选中 `[1m]` 变体时可能在模型名末尾携带 `[1m]`，兼容剥离匹配。
        if kind == AgentKind::Claude
            && let Some(stripped) = strip_1m_case_insensitive(requested)
        {
            return list.iter().find(|r| r.alias == stripped).cloned();
        }
        None
    }

    pub fn route_count(&self) -> usize {
        self.routes.values().map(Vec::len).sum()
    }
}

/// 决定某个环境下 Antigravity / `agy` 共享槽位的线协议（仅限 `ChatCompletions` 或 `Genai`）。
pub fn resolve_antigravity_wire_protocol(cfg: &Config, env: Env) -> Protocol {
    let explicit = cfg
        .agent(AgentKind::Antigravity)
        .get(env)
        .and_then(|s| s.antigravity_wire_protocol)
        .or_else(|| {
            cfg.agent(AgentKind::Agy)
                .get(env)
                .and_then(|s| s.antigravity_wire_protocol)
        });
    if let Some(proto) = explicit
        && matches!(proto, Protocol::ChatCompletions | Protocol::Genai)
    {
        return proto;
    }
    let default_proto = cfg
        .agent(AgentKind::Antigravity)
        .get(env)
        .and_then(|s| s.default_binding())
        .or_else(|| {
            cfg.agent(AgentKind::Agy)
                .get(env)
                .and_then(|s| s.default_binding())
        })
        .map(|b| b.protocol);
    match default_proto {
        Some(Protocol::Genai) => Protocol::Genai,
        _ => Protocol::ChatCompletions,
    }
}

fn collect_slot_routes(
    cfg: &Config,
    kind: AgentKind,
    env: Env,
    filter_protocol: Option<Protocol>,
) -> Vec<ResolvedRoute> {
    let Some(slot) = cfg.agent(kind).get(env) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for binding in &slot.bindings {
        if !binding.enabled {
            continue;
        }
        if let Some(expected) = filter_protocol
            && binding.protocol != expected
        {
            continue;
        }
        let Some(supplier) = cfg.supplier(&binding.supplier_id) else {
            continue;
        };
        let Some(key) = effective_key(supplier, binding.key_id.as_deref()) else {
            continue;
        };
        let alias = if binding.alias.trim().is_empty() {
            crate::agent::default_alias(supplier, &binding.model)
        } else {
            binding.alias.trim().to_string()
        };
        let supported_reasoning_efforts =
            binding.supported_reasoning_efforts.clone().or_else(|| {
                supplier
                    .models
                    .iter()
                    .find(|m| m.model == binding.model.trim())
                    .and_then(|m| m.reasoning_efforts.clone())
            });
        out.push(ResolvedRoute {
            binding_id: binding.id.clone(),
            display_name: format!("{} ({})", binding.model.trim(), supplier.name.trim()),
            alias,
            real_model: binding.model.trim().to_string(),
            protocol: binding.protocol,
            base_url: supplier.base_url.trim().trim_end_matches('/').to_string(),
            api_key: key.api_key.trim().to_string(),
            supplier_name: supplier.name.trim().to_string(),
            reasoning_effort: binding.reasoning_effort_level().map(str::to_string),
            supported_reasoning_efforts,
            context_tokens: binding.context_tokens(),
            compact_token_limit: binding.compact_token_limit(),
            claude_auth_mode: binding.claude_auth_mode.unwrap_or_default(),
            claude_behaves_as: binding.claude_behaves_as.clone(),
        });
    }
    out
}

fn strip_1m_case_insensitive(model: &str) -> Option<&str> {
    let bytes = model.as_bytes();
    if bytes.len() >= 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b"[1m]") {
        Some(&model[..model.len() - 4])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{AgentConfig, AgentSlot};
    use crate::config::ProxyConfig;
    use crate::supplier::{SupplierInput, add_supplier};

    fn make_binding(
        id: &str,
        supplier_id: &str,
        proto: Protocol,
        model: &str,
        alias: &str,
        enabled: bool,
    ) -> AgentConfig {
        AgentConfig {
            id: id.to_string(),
            supplier_id: supplier_id.to_string(),
            key_id: None,
            protocol: proto,
            model: model.to_string(),
            alias: alias.to_string(),
            enabled,
            reasoning_effort: Some("high".to_string()),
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

    #[test]
    fn resolves_same_model_across_suppliers_and_skips_disabled() {
        let mut cfg = Config {
            proxy: ProxyConfig {
                token: "cxc_local_test".to_string(),
                ..ProxyConfig::default()
            },
            ..Config::default()
        };
        let s1 = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "Relay A".to_string(),
                "https://a.example.com/v1".to_string(),
                "sk-a".to_string(),
                None,
                Some(vec![Protocol::Responses]),
            ),
        )
        .unwrap();
        let s2 = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "Relay B".to_string(),
                "https://b.example.com/v1".to_string(),
                "sk-b".to_string(),
                None,
                Some(vec![Protocol::Responses]),
            ),
        )
        .unwrap();

        cfg.agent_mut(AgentKind::Codex).set(
            Env::Wsl,
            Some(AgentSlot {
                connected: true,
                default_binding_id: Some("b1".to_string()),
                antigravity_wire_protocol: None,
                bindings: vec![
                    make_binding(
                        "b1",
                        &s1.id,
                        Protocol::Responses,
                        "gpt-5.4",
                        "relay-a/gpt-5.4",
                        true,
                    ),
                    make_binding(
                        "b2",
                        &s2.id,
                        Protocol::Responses,
                        "gpt-5.4",
                        "relay-b/gpt-5.4",
                        true,
                    ),
                    make_binding(
                        "b3",
                        &s2.id,
                        Protocol::Responses,
                        "gpt-5.4-off",
                        "relay-b/gpt-5.4-off",
                        false,
                    ),
                ],
            }),
        );

        let table = RouteTable::from_config(&cfg);
        let r1 = table
            .resolve(
                AgentKind::Codex,
                Env::Wsl,
                Protocol::Responses,
                "relay-a/gpt-5.4",
            )
            .unwrap();
        assert_eq!(r1.real_model, "gpt-5.4");
        assert_eq!(r1.api_key, "sk-a");

        let r2 = table
            .resolve(
                AgentKind::Codex,
                Env::Wsl,
                Protocol::Responses,
                "relay-b/gpt-5.4",
            )
            .unwrap();
        assert_eq!(r2.real_model, "gpt-5.4");
        assert_eq!(r2.api_key, "sk-b");

        assert!(
            table
                .resolve(
                    AgentKind::Codex,
                    Env::Wsl,
                    Protocol::Responses,
                    "relay-b/gpt-5.4-off"
                )
                .is_none()
        );
    }

    #[test]
    fn merges_antigravity_and_agy_routes_for_shared_protocol() {
        let mut cfg = Config::default();
        let s1 = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "Relay".to_string(),
                "https://relay.example.com".to_string(),
                "sk-1".to_string(),
                None,
                Some(vec![Protocol::ChatCompletions, Protocol::Genai]),
            ),
        )
        .unwrap();

        cfg.agent_mut(AgentKind::Antigravity).set(
            Env::Windows,
            Some(AgentSlot {
                connected: true,
                default_binding_id: Some("a1".to_string()),
                antigravity_wire_protocol: Some(Protocol::Genai),
                bindings: vec![
                    make_binding(
                        "a1",
                        &s1.id,
                        Protocol::Genai,
                        "gemini-2.5-pro",
                        "relay/gemini-2.5-pro",
                        true,
                    ),
                    make_binding(
                        "a2",
                        &s1.id,
                        Protocol::ChatCompletions,
                        "gpt-4o",
                        "relay/gpt-4o",
                        true,
                    ),
                ],
            }),
        );
        cfg.agent_mut(AgentKind::Agy).set(
            Env::Windows,
            Some(AgentSlot {
                connected: true,
                default_binding_id: Some("g1".to_string()),
                antigravity_wire_protocol: None,
                bindings: vec![make_binding(
                    "g1",
                    &s1.id,
                    Protocol::Genai,
                    "gemini-2.5-flash",
                    "relay/gemini-2.5-flash",
                    true,
                )],
            }),
        );

        let table = RouteTable::from_config(&cfg);
        let list = table.list(AgentKind::Antigravity, Env::Windows, Protocol::Genai);
        assert_eq!(list.len(), 2);
        assert!(
            table
                .resolve(
                    AgentKind::Antigravity,
                    Env::Windows,
                    Protocol::Genai,
                    "relay/gemini-2.5-flash"
                )
                .is_some()
        );
        assert!(
            table
                .resolve(
                    AgentKind::Antigravity,
                    Env::Windows,
                    Protocol::Genai,
                    "relay/gpt-4o"
                )
                .is_none()
        );
    }

    #[test]
    fn claude_strips_trailing_1m_when_resolving() {
        let mut cfg = Config::default();
        let s1 = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "Relay".to_string(),
                "https://relay.example.com".to_string(),
                "sk-1".to_string(),
                None,
                Some(vec![Protocol::Messages]),
            ),
        )
        .unwrap();
        cfg.agent_mut(AgentKind::Claude).set(
            Env::Wsl,
            Some(AgentSlot {
                connected: true,
                default_binding_id: Some("c1".to_string()),
                antigravity_wire_protocol: None,
                bindings: vec![make_binding(
                    "c1",
                    &s1.id,
                    Protocol::Messages,
                    "claude-sonnet-4-6",
                    "relay/claude-sonnet-4-6",
                    true,
                )],
            }),
        );

        let table = RouteTable::from_config(&cfg);
        assert!(
            table
                .resolve(
                    AgentKind::Claude,
                    Env::Wsl,
                    Protocol::Messages,
                    "relay/claude-sonnet-4-6[1M]"
                )
                .is_some()
        );
    }
}
