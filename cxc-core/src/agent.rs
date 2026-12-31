use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::config::{Config, Env};
use crate::protocol::Protocol;
use crate::supplier::Supplier;
use crate::target::AgentAdapter;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Codex,
    Claude,
    ClaudeDesktop,
    Grok,
    #[serde(rename = "opencode")]
    OpenCode,
    Agy,
    Antigravity,
}

impl AgentKind {
    pub const ALL: [AgentKind; 7] = [
        AgentKind::Codex,
        AgentKind::Claude,
        AgentKind::ClaudeDesktop,
        AgentKind::Grok,
        AgentKind::OpenCode,
        AgentKind::Agy,
        AgentKind::Antigravity,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            AgentKind::Codex => "codex",
            AgentKind::Claude => "claude",
            AgentKind::ClaudeDesktop => "claude_desktop",
            AgentKind::Grok => "grok",
            AgentKind::OpenCode => "opencode",
            AgentKind::Agy => "agy",
            AgentKind::Antigravity => "antigravity",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            AgentKind::Codex => "Codex",
            AgentKind::Claude => "Claude Code",
            AgentKind::ClaudeDesktop => "Claude Desktop",
            AgentKind::Grok => "Grok CLI",
            AgentKind::OpenCode => "OpenCode",
            AgentKind::Agy => "Antigravity CLI",
            AgentKind::Antigravity => "Antigravity",
        }
    }

    pub fn binary_name(self) -> &'static str {
        match self {
            AgentKind::Codex => "codex",
            AgentKind::Claude | AgentKind::ClaudeDesktop => "claude",
            AgentKind::Grok => "grok",
            AgentKind::OpenCode => "opencode",
            AgentKind::Agy => "agy",
            AgentKind::Antigravity => "antigravity",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "codex" => Some(AgentKind::Codex),
            "claude" => Some(AgentKind::Claude),
            "claude_desktop" => Some(AgentKind::ClaudeDesktop),
            "grok" => Some(AgentKind::Grok),
            "opencode" => Some(AgentKind::OpenCode),
            "agy" => Some(AgentKind::Agy),
            "antigravity" => Some(AgentKind::Antigravity),
            _ => None,
        }
    }

    pub fn capabilities(self) -> AgentCapabilities {
        match self {
            AgentKind::Codex => AgentCapabilities {
                // 新版 Codex CLI 官方 Schema 仅支持 Responses 协议。
                protocols: vec![Protocol::Responses],
                reasoning_effort: true,
                plan_reasoning_effort: true,
                context_length: true,
                compact_ratio: true,
                claude_models: false,
                claude_effort_lock: false,
                claude_auth_mode: false,
                grok_web_search: false,
            },
            AgentKind::Claude => AgentCapabilities {
                protocols: vec![Protocol::Messages],
                reasoning_effort: true,
                plan_reasoning_effort: false,
                context_length: true,
                compact_ratio: true,
                claude_models: true,
                claude_effort_lock: true,
                claude_auth_mode: true,
                grok_web_search: false,
            },
            AgentKind::ClaudeDesktop => AgentCapabilities {
                protocols: vec![Protocol::Messages],
                reasoning_effort: true,
                plan_reasoning_effort: false,
                context_length: true,
                compact_ratio: false,
                claude_models: false,
                claude_effort_lock: false,
                claude_auth_mode: true,
                grok_web_search: false,
            },
            AgentKind::Grok => AgentCapabilities {
                protocols: vec![
                    Protocol::ChatCompletions,
                    Protocol::Responses,
                    Protocol::Messages,
                ],
                reasoning_effort: true,
                plan_reasoning_effort: false,
                context_length: true,
                compact_ratio: true,
                claude_models: false,
                claude_effort_lock: false,
                claude_auth_mode: false,
                grok_web_search: true,
            },
            AgentKind::OpenCode => AgentCapabilities {
                protocols: vec![
                    Protocol::ChatCompletions,
                    Protocol::Messages,
                    Protocol::Responses,
                    Protocol::Genai,
                ],
                reasoning_effort: true,
                plan_reasoning_effort: false,
                context_length: true,
                compact_ratio: true,
                claude_models: false,
                claude_effort_lock: false,
                claude_auth_mode: false,
                grok_web_search: false,
            },
            AgentKind::Agy => AgentCapabilities {
                protocols: vec![Protocol::ChatCompletions, Protocol::Genai],
                reasoning_effort: false,
                plan_reasoning_effort: false,
                context_length: true,
                compact_ratio: false,
                claude_models: false,
                claude_effort_lock: false,
                claude_auth_mode: false,
                grok_web_search: false,
            },
            AgentKind::Antigravity => AgentCapabilities {
                protocols: vec![Protocol::ChatCompletions, Protocol::Genai],
                reasoning_effort: false,
                plan_reasoning_effort: false,
                context_length: true,
                compact_ratio: false,
                claude_models: false,
                claude_effort_lock: false,
                claude_auth_mode: false,
                grok_web_search: false,
            },
        }
    }

    pub fn reasoning_options(self) -> Vec<&'static str> {
        match self {
            AgentKind::Codex => vec!["low", "medium", "high", "xhigh", "max", "ultra"],
            AgentKind::Claude | AgentKind::ClaudeDesktop => {
                vec!["low", "medium", "high", "xhigh", "max"]
            }
            AgentKind::Grok => vec!["minimal", "low", "medium", "high", "xhigh", "max"],
            AgentKind::OpenCode => vec!["minimal", "low", "medium", "high", "xhigh"],
            AgentKind::Agy => Vec::new(),
            AgentKind::Antigravity => Vec::new(),
        }
    }

    /// 该 agent 默认偏好协议。Claude 固定 messages，Codex 固定 responses。
    pub fn preferred_protocol(self) -> Protocol {
        match self {
            AgentKind::Codex => Protocol::Responses,
            AgentKind::Claude | AgentKind::ClaudeDesktop => Protocol::Messages,
            AgentKind::Grok => Protocol::ChatCompletions,
            AgentKind::OpenCode => Protocol::ChatCompletions,
            AgentKind::Agy => Protocol::ChatCompletions,
            AgentKind::Antigravity => Protocol::ChatCompletions,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AgentCapabilities {
    pub protocols: Vec<Protocol>,
    pub reasoning_effort: bool,
    pub plan_reasoning_effort: bool,
    pub context_length: bool,
    pub compact_ratio: bool,
    pub claude_models: bool,
    pub claude_effort_lock: bool,
    pub claude_auth_mode: bool,
    pub grok_web_search: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeAuthMode {
    #[default]
    AuthToken,
    ApiKey,
}

fn default_true() -> bool {
    true
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct ClaudeModels {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opus: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sonnet: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haiku: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fable: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subagent: Option<String>,
}

impl ClaudeModels {
    pub fn normalize(mut self) -> Option<Self> {
        self.opus = normalize_optional(self.opus);
        self.sonnet = normalize_optional(self.sonnet);
        self.haiku = normalize_optional(self.haiku);
        self.fable = normalize_optional(self.fable);
        self.subagent = normalize_optional(self.subagent);
        if self.opus.is_none()
            && self.sonnet.is_none()
            && self.haiku.is_none()
            && self.fable.is_none()
            && self.subagent.is_none()
        {
            None
        } else {
            Some(self)
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum GrokWebSearch {
    Keep,
    #[default]
    Follow,
    Model {
        model: String,
    },
    Unset,
}

impl GrokWebSearch {
    fn normalize(self) -> Option<Self> {
        match self {
            GrokWebSearch::Model { model } => {
                let model = model.trim().to_string();
                if model.is_empty() {
                    None
                } else {
                    Some(GrokWebSearch::Model { model })
                }
            }
            other => Some(other),
        }
    }
}

/// 某个 Agent（工具 + 环境）下的一条绑定。
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AgentConfig {
    /// 创建时生成，之后不变。启用、编辑、删除都按它定位。
    #[serde(default)]
    pub id: String,
    pub supplier_id: String,
    /// `None` 表示跟随中转站的默认账号。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_id: Option<String>,
    #[serde(default)]
    pub protocol: Protocol,
    pub model: String,
    /// 暴露给 Agent `/model` 的唯一别名（如 `relay-a/gpt-5.4`）。
    #[serde(default)]
    pub alias: String,
    /// 是否启用该模型路由。禁用后从代理路由表与 `/models` 发现列表中下线。
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    /// 该模型支持的推理档位集合（`None` 表示未探测或继承中转站模型目录探测结果，空列表表示不支持推理）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supported_reasoning_efforts: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_reasoning_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_length: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compact_ratio: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_models: Option<ClaudeModels>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_lock_effort_env: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_auth_mode: Option<ClaudeAuthMode>,
    /// Claude Code `modelPicker.options[].behavesAs`，让自定义别名继承标准模型能力。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_behaves_as: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grok_web_search: Option<GrokWebSearch>,
}

impl AgentConfig {
    pub fn reasoning_effort_level(&self) -> Option<&str> {
        trimmed_level(self.reasoning_effort.as_deref())
    }

    pub fn plan_reasoning_effort_level(&self) -> Option<&str> {
        trimmed_level(self.plan_reasoning_effort.as_deref())
    }

    pub fn context_tokens(&self) -> Option<u64> {
        self.context_length
            .as_deref()
            .and_then(parse_context_tokens)
    }

    pub fn compact_ratio_percent(&self) -> Option<u8> {
        self.compact_ratio
            .filter(|ratio| (70..=100).contains(ratio))
    }

    pub fn compact_token_limit(&self) -> Option<u64> {
        let tokens = self.context_tokens()?;
        let ratio = self.compact_ratio_percent()?;
        Some(clamp_compact_tokens(tokens, ratio))
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AgentConfigInput {
    pub supplier_id: String,
    #[serde(default)]
    pub key_id: Option<String>,
    pub protocol: Protocol,
    pub model: String,
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub reasoning_effort: Option<String>,
    #[serde(default)]
    pub supported_reasoning_efforts: Option<Vec<String>>,
    #[serde(default)]
    pub plan_reasoning_effort: Option<String>,
    #[serde(default)]
    pub context_length: Option<String>,
    #[serde(default)]
    pub compact_ratio: Option<u8>,
    #[serde(default)]
    pub claude_models: Option<ClaudeModels>,
    #[serde(default)]
    pub claude_lock_effort_env: Option<bool>,
    #[serde(default)]
    pub claude_auth_mode: Option<ClaudeAuthMode>,
    #[serde(default)]
    pub claude_behaves_as: Option<String>,
    #[serde(default)]
    pub grok_web_search: Option<GrokWebSearch>,
}

impl Default for AgentConfigInput {
    fn default() -> Self {
        Self {
            supplier_id: String::new(),
            key_id: None,
            protocol: Protocol::ChatCompletions,
            model: String::new(),
            alias: None,
            enabled: None,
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
}

/// 某个 Agent（工具 + 环境）下的一条整站绑定：展开该中转站所有已启用的模型。
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SupplierBinding {
    #[serde(default)]
    pub id: String,
    pub supplier_id: String,
    /// `None` 表示跟随中转站的默认账号。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_id: Option<String>,
    #[serde(default)]
    pub protocol: Protocol,
    /// 是否启用该整站绑定。禁用后该整站展开的模型全部下线。
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_reasoning_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_length: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compact_ratio: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_models: Option<ClaudeModels>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_lock_effort_env: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_auth_mode: Option<ClaudeAuthMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_behaves_as: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grok_web_search: Option<GrokWebSearch>,
    /// 该 Agent 槽位下额外排除的模型名（不影响中转站全局启用状态）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excluded_models: Vec<String>,
}

impl SupplierBinding {
    pub fn reasoning_effort_level(&self) -> Option<&str> {
        trimmed_level(self.reasoning_effort.as_deref())
    }

    pub fn plan_reasoning_effort_level(&self) -> Option<&str> {
        trimmed_level(self.plan_reasoning_effort.as_deref())
    }

    pub fn context_tokens(&self) -> Option<u64> {
        self.context_length
            .as_deref()
            .and_then(parse_context_tokens)
    }

    pub fn compact_ratio_percent(&self) -> Option<u8> {
        self.compact_ratio
            .filter(|ratio| (70..=100).contains(ratio))
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SupplierBindingInput {
    pub supplier_id: String,
    #[serde(default)]
    pub key_id: Option<String>,
    pub protocol: Protocol,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub reasoning_effort: Option<String>,
    #[serde(default)]
    pub plan_reasoning_effort: Option<String>,
    #[serde(default)]
    pub context_length: Option<String>,
    #[serde(default)]
    pub compact_ratio: Option<u8>,
    #[serde(default)]
    pub claude_models: Option<ClaudeModels>,
    #[serde(default)]
    pub claude_lock_effort_env: Option<bool>,
    #[serde(default)]
    pub claude_auth_mode: Option<ClaudeAuthMode>,
    #[serde(default)]
    pub claude_behaves_as: Option<String>,
    #[serde(default)]
    pub grok_web_search: Option<GrokWebSearch>,
    #[serde(default)]
    pub excluded_models: Option<Vec<String>>,
}

impl Default for SupplierBindingInput {
    fn default() -> Self {
        Self {
            supplier_id: String::new(),
            key_id: None,
            protocol: Protocol::ChatCompletions,
            enabled: None,
            reasoning_effort: None,
            plan_reasoning_effort: None,
            context_length: None,
            compact_ratio: None,
            claude_models: None,
            claude_lock_effort_env: None,
            claude_auth_mode: None,
            claude_behaves_as: None,
            grok_web_search: None,
            excluded_models: None,
        }
    }
}

/// 统一展开后的单条生效路由（单模型绑定或整站绑定展开），
/// 供 `RouteTable::from_config` 与 `target::build_slot_view` 共享，保证路由与落盘配置零漂移。
#[derive(Debug, Clone, PartialEq)]
pub struct ExpandedRoute {
    pub binding_id: String,
    pub from_supplier_binding: bool,
    pub supplier_binding_id: Option<String>,
    pub supplier_id: String,
    pub supplier_name: String,
    pub base_url: String,
    pub api_key: String,
    pub alias: String,
    pub display_name: String,
    pub real_model: String,
    pub protocol: Protocol,
    pub reasoning_effort: Option<String>,
    pub supported_reasoning_efforts: Option<Vec<String>>,
    pub plan_reasoning_effort: Option<String>,
    pub context_length: Option<String>,
    pub context_tokens: Option<u64>,
    pub compact_ratio: Option<u8>,
    pub compact_token_limit: Option<u64>,
    pub claude_models: Option<ClaudeModels>,
    pub claude_lock_effort_env: Option<bool>,
    pub claude_auth_mode: Option<ClaudeAuthMode>,
    pub claude_behaves_as: Option<String>,
    pub grok_web_search: Option<GrokWebSearch>,
}

/// 一个 `(工具, 环境)` 下保存的代理路由集合与本机接入状态。
/// `None` 表示该环境还没配置。
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct AgentSlot {
    /// 本机是否已接入 CXC 本地代理（不参与 Gist 云端同步）。
    #[serde(default)]
    pub connected: bool,
    /// 默认选中的单模型绑定 id。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_binding_id: Option<String>,
    /// 默认选中的路由别名（用于选中整站展开的模型作为默认模型）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_alias: Option<String>,
    /// 仅 Antigravity / agy 槽位使用：限制为 `ChatCompletions` 或 `Genai`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub antigravity_wire_protocol: Option<Protocol>,
    /// 槽位级 Agent 专属配置（向后兼容 v6，优先级高于历史路由级字段）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_reasoning_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_models: Option<ClaudeModels>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_lock_effort_env: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_auth_mode: Option<ClaudeAuthMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grok_web_search: Option<GrokWebSearch>,
    #[serde(default)]
    pub bindings: Vec<AgentConfig>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supplier_bindings: Vec<SupplierBinding>,
}

/// 槽位级 Agent 专属参数输入。
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct AgentSlotOptionsInput {
    #[serde(default)]
    pub plan_reasoning_effort: Option<String>,
    #[serde(default)]
    pub claude_models: Option<ClaudeModels>,
    #[serde(default)]
    pub claude_lock_effort_env: Option<bool>,
    #[serde(default)]
    pub claude_auth_mode: Option<ClaudeAuthMode>,
    #[serde(default)]
    pub grok_web_search: Option<GrokWebSearch>,
}

/// 行内单路由原子覆写输入。
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct RouteOverrideInput {
    /// 已有单模型绑定时传其 id；整站展开路由时传 `None`（按 `supplier_id` + `model` 定位）。
    #[serde(default)]
    pub binding_id: Option<String>,
    pub supplier_id: String,
    pub model: String,
    #[serde(default)]
    pub protocol: Option<Protocol>,
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub key_id: Option<String>,
    #[serde(default)]
    pub reasoning_effort: Option<String>,
    #[serde(default)]
    pub supported_reasoning_efforts: Option<Vec<String>>,
    #[serde(default)]
    pub context_length: Option<String>,
    #[serde(default)]
    pub compact_ratio: Option<u8>,
    #[serde(default)]
    pub claude_behaves_as: Option<String>,
}

impl AgentSlot {
    pub fn binding(&self, id: &str) -> Option<&AgentConfig> {
        self.bindings.iter().find(|binding| binding.id == id)
    }

    pub fn binding_mut(&mut self, id: &str) -> Option<&mut AgentConfig> {
        self.bindings.iter_mut().find(|binding| binding.id == id)
    }

    pub fn supplier_binding(&self, id: &str) -> Option<&SupplierBinding> {
        self.supplier_bindings
            .iter()
            .find(|binding| binding.id == id)
    }

    pub fn supplier_binding_mut(&mut self, id: &str) -> Option<&mut SupplierBinding> {
        self.supplier_bindings
            .iter_mut()
            .find(|binding| binding.id == id)
    }

    /// 默认启用单模型绑定：优先 `default_binding_id` 指向的启用项，否则回退第一个启用项。
    pub fn default_binding(&self) -> Option<&AgentConfig> {
        self.default_binding_id
            .as_deref()
            .and_then(|id| self.binding(id))
            .filter(|b| b.enabled)
            .or_else(|| self.bindings.iter().find(|b| b.enabled))
    }

    pub fn is_default(&self, id: &str) -> bool {
        self.default_binding_id.as_deref() == Some(id)
    }

    /// 兼容旧调用方（`config_of` 与迁移测试）。
    pub fn active_binding(&self) -> Option<&AgentConfig> {
        self.default_binding()
    }
}

/// 一个工具在两个环境下的绑定。`None` 表示该环境还没配置。
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct AgentEnvs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wsl: Option<AgentSlot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows: Option<AgentSlot>,
}

impl AgentEnvs {
    pub fn get(&self, env: Env) -> Option<&AgentSlot> {
        match env {
            Env::Wsl => self.wsl.as_ref(),
            Env::Windows => self.windows.as_ref(),
        }
    }

    pub fn get_mut(&mut self, env: Env) -> Option<&mut AgentSlot> {
        match env {
            Env::Wsl => self.wsl.as_mut(),
            Env::Windows => self.windows.as_mut(),
        }
    }

    pub fn set(&mut self, env: Env, slot: Option<AgentSlot>) {
        match env {
            Env::Wsl => self.wsl = slot,
            Env::Windows => self.windows = slot,
        }
    }

    /// 取出该环境的 slot，没有就建一个空 slot。
    pub fn slot_mut(&mut self, env: Env) -> &mut AgentSlot {
        match env {
            Env::Wsl => self.wsl.get_or_insert_with(AgentSlot::default),
            Env::Windows => self.windows.get_or_insert_with(AgentSlot::default),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.wsl.is_none() && self.windows.is_none()
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Agents {
    #[serde(default)]
    pub codex: AgentEnvs,
    #[serde(default)]
    pub claude: AgentEnvs,
    #[serde(default)]
    pub claude_desktop: AgentEnvs,
    #[serde(default)]
    pub grok: AgentEnvs,
    #[serde(default)]
    pub opencode: AgentEnvs,
    #[serde(default)]
    pub agy: AgentEnvs,
    #[serde(default)]
    pub antigravity: AgentEnvs,
}

impl Agents {
    pub fn get(&self, kind: AgentKind) -> &AgentEnvs {
        match kind {
            AgentKind::Codex => &self.codex,
            AgentKind::Claude => &self.claude,
            AgentKind::ClaudeDesktop => &self.claude_desktop,
            AgentKind::Grok => &self.grok,
            AgentKind::OpenCode => &self.opencode,
            AgentKind::Agy => &self.agy,
            AgentKind::Antigravity => &self.antigravity,
        }
    }

    pub fn get_mut(&mut self, kind: AgentKind) -> &mut AgentEnvs {
        match kind {
            AgentKind::Codex => &mut self.codex,
            AgentKind::Claude => &mut self.claude,
            AgentKind::ClaudeDesktop => &mut self.claude_desktop,
            AgentKind::Grok => &mut self.grok,
            AgentKind::OpenCode => &mut self.opencode,
            AgentKind::Agy => &mut self.agy,
            AgentKind::Antigravity => &mut self.antigravity,
        }
    }
}

#[derive(Error, Debug)]
pub enum AgentError {
    #[error("Agent 不存在：{0}")]
    UnknownAgent(String),
    #[error("该 Agent 还没有配置")]
    NotConfigured,
    #[error("绑定不存在：{0}")]
    BindingNotFound(String),
    #[error("供应商不存在：{0}")]
    SupplierNotFound(String),
    #[error("账号不存在：{0}")]
    KeyNotFound(String),
    #[error("中转站没有可用账号")]
    NoKey,
    #[error("{agent} 不支持 {protocol} 协议")]
    UnsupportedProtocol {
        agent: &'static str,
        protocol: &'static str,
    },
    #[error("供应商尚未确认支持 {0} 协议，请先探测或勾选协议")]
    SupplierProtocolMissing(&'static str),
    #[error("模型不能为空")]
    EmptyModel,
    #[error("模型别名无效：{0}")]
    InvalidAlias(String),
    #[error("模型别名已存在：{0}")]
    DuplicateAlias(String),
    #[error("没有已启用的模型绑定，请先添加并启用至少一条模型")]
    NoEnabledBindings,
    #[error(
        "当前共享线协议（{wire}）下没有匹配的模型路由（已有 {mismatched} 条其他协议路由），请切换共享线协议或添加支持 {wire} 的模型"
    )]
    NoMatchingWireProtocolRoutes {
        wire: &'static str,
        mismatched: usize,
    },
    #[error("当前共享线协议为 {wire}，不支持绑定 {protocol} 协议；请先切换共享线协议")]
    WireProtocolMismatch {
        wire: &'static str,
        protocol: &'static str,
    },
    #[error(
        "模型「{model}」已指定默认协议 {model_protocol}，与当前槽位有效协议（{expected}）不兼容"
    )]
    ModelProtocolIncompatible {
        model: String,
        model_protocol: &'static str,
        expected: String,
    },
    #[error("该绑定已禁用，无法设为默认模型")]
    DisabledBinding,
    #[error("该 Agent 已绑定中转站：{0}")]
    DuplicateSupplierBinding(String),
    #[error("未找到对应的模型路由别名：{0}")]
    RouteAliasNotFound(String),
    #[error("写入配置失败：{0}")]
    Write(String),
}

/// 生成供应商短标识（小写 ASCII 字母/数字/连字符；非 ASCII 或空时退回 `s-<short_id>`）。
pub fn supplier_slug(name: &str, supplier_id: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if (ch == '-' || ch == '_' || ch.is_ascii_whitespace())
            && !slug.is_empty()
            && !prev_dash
        {
            slug.push('-');
            prev_dash = true;
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        format!("s-{}", crate::supplier::short_id(supplier_id))
    } else {
        slug
    }
}

/// 默认模型别名：`<supplier_slug>/<model>`。
pub fn default_alias(supplier: &Supplier, model: &str) -> String {
    format!(
        "{}/{}",
        supplier_slug(&supplier.name, &supplier.id),
        model.trim()
    )
}

/// 校验模型别名：非空、≤ 128 字符、允许多个 `/`（如 `river/deepseek-ai/DeepSeek-V4.1-Flash-1214`），
/// 禁止空白、`#`、`:`、`\`、`?`、首尾 `/`、连续 `//` 及 `.` / `..` 路径段。
pub fn validate_alias(raw: &str) -> Result<String, AgentError> {
    let alias = raw.trim();
    if alias.is_empty() {
        return Err(AgentError::InvalidAlias("别名不能为空".to_string()));
    }
    if alias.chars().count() > 128 {
        return Err(AgentError::InvalidAlias(
            "别名长度不能超过 128 个字符".to_string(),
        ));
    }
    if alias.chars().any(char::is_whitespace) {
        return Err(AgentError::InvalidAlias("别名不能包含空白字符".to_string()));
    }
    if alias.contains('#') || alias.contains(':') || alias.contains('\\') || alias.contains('?') {
        return Err(AgentError::InvalidAlias(
            "别名不能包含 #、:、\\ 或 ?".to_string(),
        ));
    }
    if alias.starts_with('/') || alias.ends_with('/') {
        return Err(AgentError::InvalidAlias(
            "别名不能以 / 开头或结尾".to_string(),
        ));
    }
    if alias.contains("//") {
        return Err(AgentError::InvalidAlias(
            "别名不能包含连续的 //".to_string(),
        ));
    }
    if alias.split('/').any(|seg| seg == "." || seg == "..") {
        return Err(AgentError::InvalidAlias(
            "别名路径段不能为 . 或 ..".to_string(),
        ));
    }
    Ok(alias.to_string())
}

/// 若候选别名与现有别名冲突，自动在 `/` 前附加账号短标识或数字后缀确保唯一。
pub fn ensure_unique_alias(base: &str, existing: &[&str], key_id: Option<&str>) -> String {
    let cleaned = validate_alias(base).unwrap_or_else(|_| {
        base.trim()
            .chars()
            .map(|c| {
                if c.is_whitespace() || c == '#' || c == ':' {
                    '-'
                } else {
                    c
                }
            })
            .collect::<String>()
            .trim_matches('/')
            .to_string()
    });
    let candidate_base = if cleaned.is_empty() {
        "model".to_string()
    } else {
        cleaned
    };
    if !existing.iter().any(|e| *e == candidate_base) {
        return candidate_base;
    }

    let append_suffix = |base: &str, suffix: &str| -> String {
        if let Some((prefix, rest)) = base.split_once('/') {
            format!("{prefix}-{suffix}/{rest}")
        } else {
            format!("{base}-{suffix}")
        }
    };

    if let Some(kid) = key_id.map(str::trim).filter(|k| !k.is_empty()) {
        let short = crate::supplier::short_id(kid);
        let with_key = append_suffix(&candidate_base, &short);
        if !existing.iter().any(|e| *e == with_key) {
            return with_key;
        }
    }

    for n in 2..=9999 {
        let candidate = append_suffix(&candidate_base, &n.to_string());
        if !existing.iter().any(|e| *e == candidate) {
            return candidate;
        }
    }
    format!("{candidate_base}-{}", &new_id()[..6])
}

/// 校验并生成一条新绑定（带新 id），不保存、不写目标工具。
pub fn build_binding(
    cfg: &Config,
    kind: AgentKind,
    input: AgentConfigInput,
) -> Result<AgentConfig, AgentError> {
    let mut config = normalize_config(cfg, kind, None, input)?;
    config.id = new_id();
    Ok(config)
}

/// 新增绑定。`set_default` 为真（或该槽位尚无默认绑定）时记为默认绑定。
/// 若该槽位已接入代理，调用方应随后触发内存路由热更新与 `sync_connected_slot`。
pub fn add_binding(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    input: AgentConfigInput,
    set_default: bool,
) -> Result<AgentConfig, AgentError> {
    let explicit_alias = input.alias.as_deref().is_some_and(|a| !a.trim().is_empty());
    let mut binding = normalize_config(cfg, kind, Some(env), input)?;
    binding.id = new_id();
    let existing: Vec<String> = cfg
        .agent(kind)
        .get(env)
        .map(|slot| slot.bindings.iter().map(|b| b.alias.clone()).collect())
        .unwrap_or_default();
    let existing_refs: Vec<&str> = existing.iter().map(String::as_str).collect();
    if explicit_alias {
        if existing_refs.contains(&binding.alias.as_str()) {
            return Err(AgentError::DuplicateAlias(binding.alias));
        }
    } else {
        binding.alias =
            ensure_unique_alias(&binding.alias, &existing_refs, binding.key_id.as_deref());
    }

    let slot = cfg.agent_mut(kind).slot_mut(env);
    slot.bindings.push(binding.clone());
    if binding.enabled
        && (set_default || (slot.default_binding_id.is_none() && slot.default_alias.is_none()))
    {
        slot.default_binding_id = Some(binding.id.clone());
        slot.default_alias = None;
    }
    Ok(binding)
}

/// 编辑绑定并保持原 id。
pub fn edit_binding(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    id: &str,
    input: AgentConfigInput,
) -> Result<AgentConfig, AgentError> {
    let explicit_alias = input.alias.as_deref().is_some_and(|a| !a.trim().is_empty());
    let mut updated = normalize_config(cfg, kind, Some(env), input)?;
    updated.id = id.to_string();

    let existing_others: Vec<String> = cfg
        .agent(kind)
        .get(env)
        .ok_or(AgentError::NotConfigured)?
        .bindings
        .iter()
        .filter(|b| b.id != id)
        .map(|b| b.alias.clone())
        .collect();
    let existing_refs: Vec<&str> = existing_others.iter().map(String::as_str).collect();
    if explicit_alias {
        if existing_refs.contains(&updated.alias.as_str()) {
            return Err(AgentError::DuplicateAlias(updated.alias));
        }
    } else {
        updated.alias =
            ensure_unique_alias(&updated.alias, &existing_refs, updated.key_id.as_deref());
    }

    let slot = cfg
        .agent_mut(kind)
        .get_mut(env)
        .ok_or(AgentError::NotConfigured)?;
    let target = slot
        .binding_mut(id)
        .ok_or_else(|| AgentError::BindingNotFound(id.to_string()))?;
    *target = updated.clone();
    reconcile_default_binding(slot);
    Ok(updated)
}

/// 删除绑定。若删除的是默认绑定，自动回退到剩余的第一条启用绑定。
pub fn delete_binding(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    id: &str,
) -> Result<(), AgentError> {
    let slot = cfg
        .agent_mut(kind)
        .get_mut(env)
        .ok_or(AgentError::NotConfigured)?;
    let before = slot.bindings.len();
    slot.bindings.retain(|binding| binding.id != id);
    if slot.bindings.len() == before {
        return Err(AgentError::BindingNotFound(id.to_string()));
    }
    reconcile_default_binding(slot);
    Ok(())
}

/// 设置某条已启用绑定为该槽位的默认模型。
pub fn set_default_binding(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    id: &str,
) -> Result<(), AgentError> {
    let slot = cfg
        .agent_mut(kind)
        .get_mut(env)
        .ok_or(AgentError::NotConfigured)?;
    let binding = slot
        .binding(id)
        .ok_or_else(|| AgentError::BindingNotFound(id.to_string()))?;
    if !binding.enabled {
        return Err(AgentError::DisabledBinding);
    }
    slot.default_binding_id = Some(id.to_string());
    slot.default_alias = None;
    Ok(())
}

/// 按路由别名设置默认模型（支持单模型绑定及整站展开的模型）。
pub fn set_default_alias(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    alias: &str,
) -> Result<(), AgentError> {
    let trimmed = alias.trim();
    let routes = expand_slot_routes(cfg, kind, env, None);
    let matched = routes
        .into_iter()
        .find(|route| route.alias == trimmed)
        .ok_or_else(|| AgentError::RouteAliasNotFound(trimmed.to_string()))?;
    let slot = cfg
        .agent_mut(kind)
        .get_mut(env)
        .ok_or(AgentError::NotConfigured)?;
    if matched.from_supplier_binding {
        slot.default_binding_id = None;
        slot.default_alias = Some(matched.alias);
    } else {
        slot.default_binding_id = Some(matched.binding_id);
        slot.default_alias = None;
    }
    Ok(())
}

/// 新增整站绑定（同一 Agent 槽位内不允许重复绑定同一中转站）。
pub fn add_supplier_binding(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    input: SupplierBindingInput,
) -> Result<SupplierBinding, AgentError> {
    let mut binding = normalize_supplier_binding(cfg, kind, env, input)?;
    binding.id = new_id();
    let duplicate_name = cfg.agent(kind).get(env).is_some_and(|slot| {
        slot.supplier_bindings
            .iter()
            .any(|existing| existing.supplier_id == binding.supplier_id)
    });
    if duplicate_name {
        let name = cfg
            .supplier(&binding.supplier_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| binding.supplier_id.clone());
        return Err(AgentError::DuplicateSupplierBinding(name));
    }
    let slot = cfg.agent_mut(kind).slot_mut(env);
    slot.supplier_bindings.push(binding.clone());
    Ok(binding)
}

/// 编辑整站绑定并保持原 id。
pub fn edit_supplier_binding(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    id: &str,
    input: SupplierBindingInput,
) -> Result<SupplierBinding, AgentError> {
    let mut updated = normalize_supplier_binding(cfg, kind, env, input)?;
    updated.id = id.to_string();

    let slot = cfg.agent(kind).get(env).ok_or(AgentError::NotConfigured)?;
    if slot.supplier_binding(id).is_none() {
        return Err(AgentError::BindingNotFound(id.to_string()));
    }
    let duplicate = slot
        .supplier_bindings
        .iter()
        .any(|existing| existing.id != id && existing.supplier_id == updated.supplier_id);
    if duplicate {
        let name = cfg
            .supplier(&updated.supplier_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| updated.supplier_id.clone());
        return Err(AgentError::DuplicateSupplierBinding(name));
    }

    let slot = cfg
        .agent_mut(kind)
        .get_mut(env)
        .ok_or(AgentError::NotConfigured)?;
    let target = slot
        .supplier_binding_mut(id)
        .ok_or_else(|| AgentError::BindingNotFound(id.to_string()))?;
    *target = updated.clone();
    Ok(updated)
}

/// 删除整站绑定。
pub fn delete_supplier_binding(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    id: &str,
) -> Result<(), AgentError> {
    let slot = cfg
        .agent_mut(kind)
        .get_mut(env)
        .ok_or(AgentError::NotConfigured)?;
    let before = slot.supplier_bindings.len();
    slot.supplier_bindings.retain(|binding| binding.id != id);
    if slot.supplier_bindings.len() == before {
        return Err(AgentError::BindingNotFound(id.to_string()));
    }
    reconcile_default_binding(slot);
    Ok(())
}

/// 启用或禁用某条整站绑定。
pub fn set_supplier_binding_enabled(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    id: &str,
    enabled: bool,
) -> Result<(), AgentError> {
    let slot = cfg
        .agent_mut(kind)
        .get_mut(env)
        .ok_or(AgentError::NotConfigured)?;
    let binding = slot
        .supplier_binding_mut(id)
        .ok_or_else(|| AgentError::BindingNotFound(id.to_string()))?;
    binding.enabled = enabled;
    reconcile_slot_default(cfg, kind, env);
    Ok(())
}

fn preferred_compatible_protocol(
    cfg: &Config,
    kind: AgentKind,
    env: Env,
    supplier: &Supplier,
) -> Option<Protocol> {
    if matches!(kind, AgentKind::Antigravity | AgentKind::Agy) {
        let wire = cfg
            .agent(kind)
            .get(env)
            .and_then(|s| s.antigravity_wire_protocol)
            .or_else(|| {
                let partner = if kind == AgentKind::Antigravity {
                    AgentKind::Agy
                } else {
                    AgentKind::Antigravity
                };
                cfg.agent(partner)
                    .get(env)
                    .and_then(|s| s.antigravity_wire_protocol)
            });
        if let Some(proto) = wire
            && supplier.protocols.contains(&proto)
        {
            return Some(proto);
        }
    }
    let caps = kind.capabilities();
    if supplier.protocols.contains(&kind.preferred_protocol())
        && caps.protocols.contains(&kind.preferred_protocol())
    {
        return Some(kind.preferred_protocol());
    }
    caps.protocols
        .into_iter()
        .find(|p| supplier.protocols.contains(p))
}

fn eligible_supplier_models(supplier: &Supplier) -> Vec<String> {
    supplier
        .models
        .iter()
        .filter(|m| m.enabled && !m.model.trim().is_empty())
        .map(|m| m.model.trim().to_string())
        .collect()
}

fn protocol_display(protocol: Protocol) -> &'static str {
    match protocol {
        Protocol::ChatCompletions => "OpenAI Chat",
        Protocol::Responses => "OpenAI Responses",
        Protocol::Messages => "Anthropic Messages",
        Protocol::Genai => "Google GenAI",
    }
}

fn wire_protocol_display(protocol: Protocol) -> &'static str {
    match protocol {
        Protocol::Genai => "Google GenAI",
        _ => "OpenAI Chat",
    }
}

fn has_explicit_or_active_antigravity_wire(cfg: &Config, env: Env) -> bool {
    for kind in [AgentKind::Antigravity, AgentKind::Agy] {
        if let Some(slot) = cfg.agent(kind).get(env) {
            if slot.antigravity_wire_protocol.is_some()
                || slot.bindings.iter().any(|b| b.enabled)
                || slot.supplier_bindings.iter().any(|sb| sb.enabled)
            {
                return true;
            }
        }
    }
    false
}

/// 槽位当前有效协议列表：Antigravity / `agy` 仅认当前共享线协议，其余 Agent 认自身能力集。
pub fn effective_slot_protocols(cfg: &Config, kind: AgentKind, env: Env) -> Vec<Protocol> {
    if matches!(kind, AgentKind::Antigravity | AgentKind::Agy) {
        vec![crate::proxy::route_table::resolve_antigravity_wire_protocol(cfg, env)]
    } else {
        kind.capabilities().protocols.to_vec()
    }
}

/// 中转站与槽位有效协议的交集（若包含首选协议则排首位）。
pub fn supplier_compatible_protocols(
    cfg: &Config,
    kind: AgentKind,
    env: Env,
    supplier: &Supplier,
) -> Vec<Protocol> {
    let allowed = effective_slot_protocols(cfg, kind, env);
    let mut compat: Vec<Protocol> = allowed
        .into_iter()
        .filter(|p| supplier.protocols.contains(p))
        .collect();
    let preferred = kind.preferred_protocol();
    if let Some(pos) = compat.iter().position(|p| *p == preferred) {
        compat.swap(0, pos);
    }
    compat
}

fn expected_protocols_label(allowed: &[Protocol]) -> String {
    allowed
        .iter()
        .map(|p| protocol_display(*p))
        .collect::<Vec<_>>()
        .join(" / ")
}

fn resolve_model_binding_protocol(
    cfg: &Config,
    kind: AgentKind,
    env: Env,
    supplier: &Supplier,
    model_name: &str,
) -> Result<Protocol, AgentError> {
    let allowed = effective_slot_protocols(cfg, kind, env);
    let compat = supplier_compatible_protocols(cfg, kind, env, supplier);
    if compat.is_empty() {
        if matches!(kind, AgentKind::Antigravity | AgentKind::Agy) {
            let wire = crate::proxy::route_table::resolve_antigravity_wire_protocol(cfg, env);
            let supplier_proto = supplier
                .protocols
                .first()
                .map(|p| protocol_display(*p))
                .unwrap_or("未配置");
            return Err(AgentError::WireProtocolMismatch {
                wire: wire_protocol_display(wire),
                protocol: supplier_proto,
            });
        }
        return Err(AgentError::UnsupportedProtocol {
            agent: kind.display_name(),
            protocol: kind.preferred_protocol().as_str(),
        });
    }
    let model_meta = supplier.models.iter().find(|m| m.model.trim() == model_name);
    if let Some(dp) = model_meta.and_then(|m| m.default_protocol) {
        if compat.contains(&dp) {
            return Ok(dp);
        }
        return Err(AgentError::ModelProtocolIncompatible {
            model: model_name.to_string(),
            model_protocol: protocol_display(dp),
            expected: expected_protocols_label(&allowed),
        });
    }
    Ok(compat[0])
}

fn mismatched_wire_routes(cfg: &Config, kind: AgentKind, env: Env) -> Option<(&'static str, usize)> {
    if !matches!(kind, AgentKind::Antigravity | AgentKind::Agy) {
        return None;
    }
    let mismatched = expand_slot_routes(cfg, kind, env, None).len();
    if mismatched == 0 {
        return None;
    }
    let wire = crate::proxy::route_table::resolve_antigravity_wire_protocol(cfg, env);
    Some((wire_protocol_display(wire), mismatched))
}

fn empty_routes_error(cfg: &Config, kind: AgentKind, env: Env) -> AgentError {
    if let Some((wire, mismatched)) = mismatched_wire_routes(cfg, kind, env) {
        AgentError::NoMatchingWireProtocolRoutes { wire, mismatched }
    } else {
        AgentError::NoEnabledBindings
    }
}

/// 原子切换某个中转站下的单个模型在指定 Agent 槽位中的启用状态。
/// - 复用 `SupplierBinding.excluded_models` 与已有默认别名 `AgentConfig`，不破坏 v6 Schema。
/// - 启用时严格校验当前槽位有效协议（含 Antigravity / `agy` 共享线协议）与模型显式 `default_protocol`。
/// - 关闭时不因协议拦截，确保用户可随时清理历史不匹配绑定。
pub fn toggle_agent_model(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    supplier_id: &str,
    model: &str,
    enabled: bool,
) -> Result<(), AgentError> {
    let model = model.trim();
    if model.is_empty() {
        return Err(AgentError::EmptyModel);
    }
    let supplier = cfg
        .supplier(supplier_id)
        .ok_or_else(|| AgentError::SupplierNotFound(supplier_id.to_string()))?
        .clone();
    let proto = if enabled {
        Some(resolve_model_binding_protocol(
            cfg, kind, env, &supplier, model,
        )?)
    } else {
        None
    };
    let default_model_alias = default_alias(&supplier, model);
    let eligible = eligible_supplier_models(&supplier);

    let is_shared_wire = matches!(kind, AgentKind::Antigravity | AgentKind::Agy);
    let slot = cfg.agent_mut(kind).slot_mut(env);
    let mut matched_default_single = false;
    for binding in &mut slot.bindings {
        if binding.supplier_id == supplier_id
            && binding.model.trim() == model
            && (binding.alias.trim().is_empty() || binding.alias.trim() == default_model_alias)
        {
            binding.enabled = enabled;
            if let Some(p) = proto
                && is_shared_wire
                && binding.protocol != p
            {
                binding.protocol = p;
            }
            matched_default_single = true;
        }
    }

    if enabled {
        let p = proto.expect("enabled == true always resolves protocol");
        if let Some(sb) = slot
            .supplier_bindings
            .iter_mut()
            .find(|sb| sb.supplier_id == supplier_id)
        {
            if is_shared_wire && sb.protocol != p {
                sb.protocol = p;
            }
            if !sb.enabled {
                sb.enabled = true;
                sb.excluded_models = eligible
                    .into_iter()
                    .filter(|candidate| candidate != model)
                    .collect();
            } else {
                sb.excluded_models.retain(|item| item != model);
            }
        } else if !matched_default_single {
            let excluded_models = eligible
                .into_iter()
                .filter(|candidate| candidate != model)
                .collect();
            slot.supplier_bindings.push(SupplierBinding {
                id: new_id(),
                supplier_id: supplier_id.to_string(),
                key_id: None,
                protocol: p,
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
                excluded_models,
            });
        }
    } else if let Some(sb) = slot
        .supplier_bindings
        .iter_mut()
        .find(|sb| sb.supplier_id == supplier_id)
        && sb.enabled
    {
        if !sb.excluded_models.iter().any(|item| item == model) {
            sb.excluded_models.push(model.to_string());
        }
        let any_left = eligible
            .iter()
            .any(|candidate| !sb.excluded_models.iter().any(|ex| ex == candidate));
        if !any_left {
            sb.enabled = false;
            sb.excluded_models.clear();
        }
    }

    reconcile_slot_default(cfg, kind, env);
    Ok(())
}

/// 一键启用或禁用某个中转站下全部兼容模型在指定 Agent 槽位中的可见性。
/// - 启用时校验中转站兼容当前槽位有效协议，并自动排除显式 `default_protocol` 不兼容的模型。
/// - 关闭时不因协议拦截，确保可清理历史不匹配绑定。
pub fn set_agent_supplier_models(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    supplier_id: &str,
    enabled: bool,
) -> Result<(), AgentError> {
    let supplier = cfg
        .supplier(supplier_id)
        .ok_or_else(|| AgentError::SupplierNotFound(supplier_id.to_string()))?
        .clone();

    if !enabled {
        let slot = cfg.agent_mut(kind).slot_mut(env);
        for binding in &mut slot.bindings {
            if binding.supplier_id == supplier_id {
                let def_alias = default_alias(&supplier, binding.model.trim());
                if binding.alias.trim().is_empty() || binding.alias.trim() == def_alias {
                    binding.enabled = false;
                }
            }
        }
        if let Some(sb) = slot
            .supplier_bindings
            .iter_mut()
            .find(|sb| sb.supplier_id == supplier_id)
        {
            sb.enabled = false;
            sb.excluded_models.clear();
        }
        reconcile_slot_default(cfg, kind, env);
        return Ok(());
    }

    let allowed = effective_slot_protocols(cfg, kind, env);
    let compat = supplier_compatible_protocols(cfg, kind, env, &supplier);
    if compat.is_empty() {
        if matches!(kind, AgentKind::Antigravity | AgentKind::Agy) {
            let wire = crate::proxy::route_table::resolve_antigravity_wire_protocol(cfg, env);
            let supplier_proto = supplier
                .protocols
                .first()
                .map(|p| protocol_display(*p))
                .unwrap_or("未配置");
            return Err(AgentError::WireProtocolMismatch {
                wire: wire_protocol_display(wire),
                protocol: supplier_proto,
            });
        }
        return Err(AgentError::UnsupportedProtocol {
            agent: kind.display_name(),
            protocol: kind.preferred_protocol().as_str(),
        });
    }
    let proto = compat[0];

    let mut compatible_models: Vec<String> = Vec::new();
    let mut incompatible_models: Vec<String> = Vec::new();
    let mut first_incompatible: Option<(String, Protocol)> = None;
    for model_meta in &supplier.models {
        if !model_meta.enabled {
            continue;
        }
        let name = model_meta.model.trim();
        if name.is_empty() {
            continue;
        }
        match model_meta.default_protocol {
            Some(dp) if !compat.contains(&dp) => {
                if first_incompatible.is_none() {
                    first_incompatible = Some((name.to_string(), dp));
                }
                incompatible_models.push(name.to_string());
            }
            _ => compatible_models.push(name.to_string()),
        }
    }

    if compatible_models.is_empty()
        && let Some((model_name, dp)) = first_incompatible
    {
        return Err(AgentError::ModelProtocolIncompatible {
            model: model_name,
            model_protocol: protocol_display(dp),
            expected: expected_protocols_label(&allowed),
        });
    }

    let is_shared_wire = matches!(kind, AgentKind::Antigravity | AgentKind::Agy);
    let slot = cfg.agent_mut(kind).slot_mut(env);
    for binding in &mut slot.bindings {
        if binding.supplier_id == supplier_id {
            let model_name = binding.model.trim();
            let def_alias = default_alias(&supplier, model_name);
            if binding.alias.trim().is_empty() || binding.alias.trim() == def_alias {
                if incompatible_models.iter().any(|m| m == model_name) {
                    continue;
                }
                binding.enabled = true;
                if is_shared_wire && binding.protocol != proto {
                    binding.protocol = proto;
                }
            }
        }
    }

    if let Some(sb) = slot
        .supplier_bindings
        .iter_mut()
        .find(|sb| sb.supplier_id == supplier_id)
    {
        if is_shared_wire && sb.protocol != proto {
            sb.protocol = proto;
        }
        sb.enabled = true;
        sb.excluded_models = incompatible_models;
    } else {
        slot.supplier_bindings.push(SupplierBinding {
            id: new_id(),
            supplier_id: supplier_id.to_string(),
            key_id: None,
            protocol: proto,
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
            excluded_models: incompatible_models,
        });
    }

    reconcile_slot_default(cfg, kind, env);
    Ok(())
}

/// 批量启用或隐藏指定 Agent 槽位下所有协议兼容中转站的全部兼容模型。
pub fn set_agent_all_models(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    enabled: bool,
) -> Result<(), AgentError> {
    if !enabled {
        if let Some(slot) = cfg.agent_mut(kind).get_mut(env) {
            for sb in &mut slot.supplier_bindings {
                sb.enabled = false;
                sb.excluded_models.clear();
            }
            for binding in &mut slot.bindings {
                binding.enabled = false;
            }
        }
        reconcile_slot_default(cfg, kind, env);
        return Ok(());
    }

    let compatible_ids: Vec<String> = cfg
        .suppliers
        .iter()
        .filter(|supplier| {
            let compat = supplier_compatible_protocols(cfg, kind, env, supplier);
            !compat.is_empty()
                && supplier.models.iter().any(|m| {
                    m.enabled
                        && !m.model.trim().is_empty()
                        && m.default_protocol.is_none_or(|dp| compat.contains(&dp))
                })
        })
        .map(|supplier| supplier.id.clone())
        .collect();

    for supplier_id in compatible_ids {
        set_agent_supplier_models(cfg, kind, env, &supplier_id, true)?;
    }

    reconcile_slot_default(cfg, kind, env);
    Ok(())
}

/// 更新槽位级 Agent 专属配置（仅写入该 Agent 能力集支持的字段）。
pub fn update_slot_options(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    input: AgentSlotOptionsInput,
) -> Result<(), AgentError> {
    let caps = kind.capabilities();
    let slot = cfg.agent_mut(kind).slot_mut(env);
    if caps.plan_reasoning_effort {
        slot.plan_reasoning_effort =
            trimmed_level(input.plan_reasoning_effort.as_deref()).map(str::to_string);
    }
    if caps.claude_models {
        slot.claude_models = input.claude_models.and_then(ClaudeModels::normalize);
    }
    if caps.claude_effort_lock {
        slot.claude_lock_effort_env = input.claude_lock_effort_env.filter(|locked| *locked);
    }
    if caps.claude_auth_mode {
        slot.claude_auth_mode = input.claude_auth_mode;
    }
    if caps.grok_web_search {
        slot.grok_web_search = input.grok_web_search.and_then(GrokWebSearch::normalize);
    }
    Ok(())
}

/// 原子创建或更新一条路由的参数覆写。
/// - 已有单模型 `AgentConfig` 时原地更新；
/// - 来自整站绑定展开的路由则新建覆写型 `AgentConfig` 并保持默认模型不跳变。
pub fn upsert_route_override(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    input: RouteOverrideInput,
) -> Result<AgentConfig, AgentError> {
    let model = input.model.trim().to_string();
    if model.is_empty() {
        return Err(AgentError::EmptyModel);
    }
    let supplier = cfg
        .supplier(&input.supplier_id)
        .ok_or_else(|| AgentError::SupplierNotFound(input.supplier_id.clone()))?
        .clone();
    let def_alias = default_alias(&supplier, &model);
    let current_routes = expand_slot_routes(cfg, kind, env, None);
    let current_expanded = current_routes
        .iter()
        .find(|r| r.supplier_id == input.supplier_id && r.real_model == model);

    let effective_proto = input
        .protocol
        .or_else(|| current_expanded.map(|r| r.protocol))
        .or_else(|| preferred_compatible_protocol(cfg, kind, env, &supplier))
        .ok_or_else(|| AgentError::UnsupportedProtocol {
            agent: kind.display_name(),
            protocol: kind.preferred_protocol().as_str(),
        })?;
    validate_slot_protocol(cfg, kind, env, &supplier, effective_proto, Some(&model))?;

    let cleaned_key_id = normalize_optional(input.key_id);
    if let Some(ref kid) = cleaned_key_id
        && supplier.key(kid).is_none()
    {
        return Err(AgentError::KeyNotFound(kid.clone()));
    }

    let caps = kind.capabilities();
    let reasoning_effort = if caps.reasoning_effort {
        trimmed_level(input.reasoning_effort.as_deref()).map(str::to_string)
    } else {
        None
    };
    let supported_reasoning_efforts = if caps.reasoning_effort {
        input
            .supported_reasoning_efforts
            .map(|levels| normalize_reasoning_efforts(&levels))
    } else {
        None
    };
    let context_length = if caps.context_length {
        input
            .context_length
            .as_deref()
            .and_then(canonical_context_length)
            .filter(|len| {
                !matches!(kind, AgentKind::Claude | AgentKind::ClaudeDesktop) || len == "1m"
            })
    } else {
        None
    };
    let compact_ratio = if caps.compact_ratio {
        input
            .compact_ratio
            .filter(|ratio| (70..=100).contains(ratio))
    } else {
        None
    };
    let claude_behaves_as = if matches!(kind, AgentKind::Claude | AgentKind::ClaudeDesktop) {
        normalize_optional(input.claude_behaves_as)
    } else {
        None
    };

    let desired_alias = match input
        .alias
        .as_deref()
        .map(str::trim)
        .filter(|a| !a.is_empty())
    {
        Some(raw) => validate_alias(raw)?,
        None => String::new(),
    };

    let existing_index = cfg.agent(kind).get(env).and_then(|slot| {
        if let Some(ref bid) = input.binding_id
            && !bid.starts_with("supplier:")
            && let Some(idx) = slot.bindings.iter().position(|b| b.id == *bid)
        {
            return Some(idx);
        }
        slot.bindings.iter().position(|b| {
            b.supplier_id == input.supplier_id
                && b.model.trim() == model
                && (b.alias.trim().is_empty() || b.alias.trim() == def_alias)
        })
    });

    if let Some(idx) = existing_index {
        let current_id = cfg.agent(kind).get(env).unwrap().bindings[idx].id.clone();
        let final_alias = if desired_alias.is_empty() {
            let cur = cfg.agent(kind).get(env).unwrap().bindings[idx]
                .alias
                .clone();
            if cur.trim().is_empty() {
                def_alias.clone()
            } else {
                cur
            }
        } else {
            desired_alias
        };
        if let Some(slot) = cfg.agent(kind).get(env) {
            let conflict = slot
                .bindings
                .iter()
                .any(|b| b.enabled && b.id != current_id && b.alias.trim() == final_alias);
            if conflict {
                return Err(AgentError::DuplicateAlias(final_alias));
            }
        }
        let slot = cfg.agent_mut(kind).slot_mut(env);
        let binding = &mut slot.bindings[idx];
        binding.protocol = effective_proto;
        binding.alias = final_alias;
        binding.key_id = cleaned_key_id;
        binding.enabled = true;
        binding.reasoning_effort = reasoning_effort;
        if let Some(efforts) = supported_reasoning_efforts {
            binding.supported_reasoning_efforts = Some(efforts);
        }
        binding.context_length = context_length;
        binding.compact_ratio = compact_ratio;
        binding.claude_behaves_as = claude_behaves_as;
        let updated = binding.clone();
        reconcile_slot_default(cfg, kind, env);
        return Ok(updated);
    }

    let final_alias = if desired_alias.is_empty() {
        def_alias.clone()
    } else {
        desired_alias
    };
    if let Some(slot) = cfg.agent(kind).get(env) {
        let conflict = slot
            .bindings
            .iter()
            .any(|b| b.enabled && b.alias.trim() == final_alias);
        if conflict {
            return Err(AgentError::DuplicateAlias(final_alias));
        }
    }

    let was_default = cfg.agent(kind).get(env).is_some_and(|slot| {
        if let Some(alias) = slot.default_alias.as_deref() {
            alias == current_expanded.map_or(def_alias.as_str(), |r| r.alias.as_str())
        } else {
            slot.default_binding_id.is_none()
                && current_routes
                    .first()
                    .is_some_and(|r| r.supplier_id == input.supplier_id && r.real_model == model)
        }
    });

    let created = AgentConfig {
        id: new_id(),
        supplier_id: input.supplier_id,
        key_id: cleaned_key_id,
        protocol: effective_proto,
        model,
        alias: final_alias,
        enabled: true,
        reasoning_effort,
        supported_reasoning_efforts,
        plan_reasoning_effort: None,
        context_length,
        compact_ratio,
        claude_models: None,
        claude_lock_effort_env: None,
        claude_auth_mode: None,
        claude_behaves_as,
        grok_web_search: None,
    };

    let slot = cfg.agent_mut(kind).slot_mut(env);
    slot.bindings.push(created.clone());
    if was_default {
        slot.default_binding_id = Some(created.id.clone());
        slot.default_alias = None;
    }
    reconcile_slot_default(cfg, kind, env);
    Ok(created)
}

/// 恢复单模型路由为跟随中转站默认参数。
/// - 默认别名覆写：移除覆写型 `AgentConfig` 并确保对应 `SupplierBinding` 暴露该模型；
/// - 自定义别名路由：保留该路由与别名，仅清空独立参数覆写字段。
pub fn reset_route_override(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    binding_id: &str,
) -> Result<(), AgentError> {
    let (supplier_id, model, alias, proto, was_default) = {
        let slot = cfg.agent(kind).get(env).ok_or(AgentError::NotConfigured)?;
        let binding = slot
            .binding(binding_id)
            .ok_or_else(|| AgentError::BindingNotFound(binding_id.to_string()))?;
        let was_default = slot.default_binding_id.as_deref() == Some(binding_id);
        (
            binding.supplier_id.clone(),
            binding.model.trim().to_string(),
            binding.alias.trim().to_string(),
            binding.protocol,
            was_default,
        )
    };

    let supplier = cfg
        .supplier(&supplier_id)
        .ok_or_else(|| AgentError::SupplierNotFound(supplier_id.clone()))?
        .clone();
    let def_alias = default_alias(&supplier, &model);
    let is_custom = !alias.is_empty() && alias != def_alias;

    if is_custom {
        let slot = cfg.agent_mut(kind).slot_mut(env);
        let binding = slot
            .binding_mut(binding_id)
            .ok_or_else(|| AgentError::BindingNotFound(binding_id.to_string()))?;
        binding.key_id = None;
        binding.reasoning_effort = None;
        binding.context_length = None;
        binding.compact_ratio = None;
        binding.claude_behaves_as = None;
        reconcile_slot_default(cfg, kind, env);
        return Ok(());
    }

    let eligible = eligible_supplier_models(&supplier);
    let slot = cfg.agent_mut(kind).slot_mut(env);
    slot.bindings.retain(|b| b.id != binding_id);

    if let Some(sb) = slot
        .supplier_bindings
        .iter_mut()
        .find(|sb| sb.supplier_id == supplier_id)
    {
        if !sb.enabled {
            sb.enabled = true;
            sb.excluded_models = eligible.into_iter().filter(|m| m != &model).collect();
        } else {
            sb.excluded_models.retain(|m| m != &model);
        }
    } else {
        let excluded_models = eligible.into_iter().filter(|m| m != &model).collect();
        slot.supplier_bindings.push(SupplierBinding {
            id: new_id(),
            supplier_id,
            key_id: None,
            protocol: proto,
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
            excluded_models,
        });
    }

    if was_default {
        slot.default_binding_id = None;
        slot.default_alias = Some(def_alias);
    }
    reconcile_slot_default(cfg, kind, env);
    Ok(())
}

/// 方案 C 全自动无感接管协调器：
/// - `has_routes && connected`：自动重写已接入配置文件；
/// - `has_routes && !connected && auto_connect`：自动调用 `connect_agent` 接入（失败时保持 `connected = false` 并返回告警）；
/// - `!has_routes && connected`：自动调用 `disconnect_agent` 精准还原原配置；
/// - 其余情况无操作。
pub fn reconcile_slot_connection(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    auto_connect: bool,
) -> Vec<String> {
    let adapter = crate::target::adapter_for(kind);
    let mut warnings =
        reconcile_slot_connection_with_adapter(cfg, kind, env, auto_connect, adapter.as_ref());
    if matches!(kind, AgentKind::Antigravity | AgentKind::Agy) {
        let partner = if kind == AgentKind::Antigravity {
            AgentKind::Agy
        } else {
            AgentKind::Antigravity
        };
        let partner_adapter = crate::target::adapter_for(partner);
        warnings.extend(reconcile_slot_connection_with_adapter(
            cfg,
            partner,
            env,
            false,
            partner_adapter.as_ref(),
        ));
    }
    warnings
}

pub fn reconcile_slot_connection_with_adapter(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    auto_connect: bool,
    adapter: &dyn AgentAdapter,
) -> Vec<String> {
    let connected = cfg.agent(kind).get(env).is_some_and(|slot| slot.connected);
    let has_routes = if matches!(kind, AgentKind::Antigravity | AgentKind::Agy) {
        let wire = crate::proxy::route_table::resolve_antigravity_wire_protocol(cfg, env);
        !expand_slot_routes(cfg, kind, env, Some(wire)).is_empty()
    } else {
        !expand_slot_routes(cfg, kind, env, None).is_empty()
    };

    if has_routes && connected {
        return sync_connected_slot_with_adapter(cfg, kind, env, adapter)
            .into_iter()
            .collect();
    }

    if has_routes && !connected && auto_connect {
        if let Err(error) = connect_agent(cfg, kind, env, adapter) {
            return vec![format!(
                "{}（{}）自动接入本地转发失败：{error}",
                kind.display_name(),
                env.label()
            )];
        }
        return Vec::new();
    }

    if !has_routes && !connected && auto_connect
        && let Some((wire, mismatched)) = mismatched_wire_routes(cfg, kind, env)
    {
        return vec![format!(
            "{}（{}）当前共享线协议为 {wire}，已有 {mismatched} 条其他协议路由未生效，暂未接入；请切换共享线协议或选择支持 {wire} 的模型",
            kind.display_name(),
            env.label()
        )];
    }

    if !has_routes && connected {
        if let Err(error) = disconnect_agent(cfg, kind, env, adapter) {
            return vec![format!(
                "{}（{}）自动还原配置文件失败：{error}",
                kind.display_name(),
                env.label()
            )];
        }
        if let Some((wire, mismatched)) = mismatched_wire_routes(cfg, kind, env) {
            return vec![format!(
                "{}（{}）当前共享线协议为 {wire}，没有匹配的模型路由，已暂时断开代理并保留 {mismatched} 条其他协议路由",
                kind.display_name(),
                env.label()
            )];
        }
        return Vec::new();
    }

    Vec::new()
}

fn reconcile_slot_default(cfg: &mut Config, kind: AgentKind, env: Env) {
    let routes = expand_slot_routes(cfg, kind, env, None);
    let Some(slot) = cfg.agent_mut(kind).get_mut(env) else {
        return;
    };
    if let Some(id) = slot.default_binding_id.as_deref()
        && routes.iter().any(|r| r.binding_id == id)
    {
        return;
    }
    if let Some(alias) = slot.default_alias.as_deref()
        && routes.iter().any(|r| r.alias == alias)
    {
        return;
    }
    if let Some(first) = routes.first() {
        if first.from_supplier_binding {
            slot.default_binding_id = None;
            slot.default_alias = Some(first.alias.clone());
        } else {
            slot.default_binding_id = Some(first.binding_id.clone());
            slot.default_alias = None;
        }
    } else {
        slot.default_binding_id = None;
        slot.default_alias = None;
    }
}

fn normalize_supplier_binding(
    cfg: &Config,
    kind: AgentKind,
    env: Env,
    input: SupplierBindingInput,
) -> Result<SupplierBinding, AgentError> {
    let supplier = cfg
        .supplier(&input.supplier_id)
        .ok_or_else(|| AgentError::SupplierNotFound(input.supplier_id.clone()))?;
    validate_slot_protocol(cfg, kind, env, supplier, input.protocol, None)?;
    if let Some(key_id) = input.key_id.as_deref()
        && supplier.key(key_id).is_none()
    {
        return Err(AgentError::KeyNotFound(key_id.to_string()));
    }

    let capabilities = kind.capabilities();
    let reasoning_effort = if capabilities.reasoning_effort {
        trimmed_level(input.reasoning_effort.as_deref()).map(str::to_string)
    } else {
        None
    };
    let plan_reasoning_effort = if capabilities.plan_reasoning_effort {
        trimmed_level(input.plan_reasoning_effort.as_deref()).map(str::to_string)
    } else {
        None
    };
    let context_length = if capabilities.context_length {
        input
            .context_length
            .as_deref()
            .and_then(canonical_context_length)
            .filter(|length| {
                !matches!(kind, AgentKind::Claude | AgentKind::ClaudeDesktop) || length == "1m"
            })
    } else {
        None
    };
    let compact_ratio = if capabilities.compact_ratio {
        input
            .compact_ratio
            .filter(|ratio| (70..=100).contains(ratio))
    } else {
        None
    };
    let claude_models = if capabilities.claude_models {
        input.claude_models.and_then(ClaudeModels::normalize)
    } else {
        None
    };
    let claude_lock_effort_env = if capabilities.claude_effort_lock {
        input.claude_lock_effort_env.filter(|locked| *locked)
    } else {
        None
    };
    let claude_auth_mode = if capabilities.claude_auth_mode {
        input.claude_auth_mode
    } else {
        None
    };
    let claude_behaves_as = if matches!(kind, AgentKind::Claude | AgentKind::ClaudeDesktop) {
        normalize_optional(input.claude_behaves_as)
    } else {
        None
    };
    let grok_web_search = if capabilities.grok_web_search {
        input.grok_web_search.and_then(GrokWebSearch::normalize)
    } else {
        None
    };
    let mut excluded_models = Vec::new();
    for raw in input.excluded_models.unwrap_or_default() {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && !excluded_models.iter().any(|m: &String| m == trimmed) {
            excluded_models.push(trimmed.to_string());
        }
    }

    Ok(SupplierBinding {
        id: String::new(),
        supplier_id: input.supplier_id,
        key_id: input.key_id,
        protocol: input.protocol,
        enabled: input.enabled.unwrap_or(true),
        reasoning_effort,
        plan_reasoning_effort,
        context_length,
        compact_ratio,
        claude_models,
        claude_lock_effort_env,
        claude_auth_mode,
        claude_behaves_as,
        grok_web_search,
        excluded_models,
    })
}

/// 单一权威路由展开：合并单模型绑定与整站绑定展开的模型，保证代理路由表与落盘配置零漂移。
/// - Pass 1：所有启用的单模型绑定（显式参数 > `SupplierModel` 默认配置），记录占用别名。
/// - Pass 2：所有启用的整站绑定，展开 `enabled == true` 且未被排除的模型；
///   若默认别名已被 Pass 1 单模型绑定占用则跳过（单模型优先覆盖、不重复），否则加入；
///   参数继承优先级：`SupplierModel` 默认配置 > `SupplierBinding` 兜底配置。
pub fn expand_slot_routes(
    cfg: &Config,
    kind: AgentKind,
    env: Env,
    filter_protocol: Option<Protocol>,
) -> Vec<ExpandedRoute> {
    let Some(slot) = cfg.agent(kind).get(env) else {
        return Vec::new();
    };
    let capabilities = kind.capabilities();
    let mut out = Vec::new();
    let mut single_aliases: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut seen_aliases: Vec<String> = Vec::new();

    // Pass 1: 单模型绑定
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
        let Some(key) = crate::supplier::effective_key(supplier, binding.key_id.as_deref()) else {
            continue;
        };
        let model_name = binding.model.trim();
        if model_name.is_empty() {
            continue;
        }
        let model_meta = supplier.models.iter().find(|m| m.model == model_name);
        let alias = if binding.alias.trim().is_empty() {
            default_alias(supplier, model_name)
        } else {
            binding.alias.trim().to_string()
        };

        let reasoning_effort = if capabilities.reasoning_effort {
            binding
                .reasoning_effort_level()
                .map(str::to_string)
                .or_else(|| {
                    model_meta
                        .and_then(|m| trimmed_level(m.reasoning_effort.as_deref()))
                        .map(str::to_string)
                })
        } else {
            None
        };
        let supported_reasoning_efforts = if capabilities.reasoning_effort {
            binding
                .supported_reasoning_efforts
                .clone()
                .or_else(|| model_meta.and_then(|m| m.reasoning_efforts.clone()))
        } else {
            None
        };
        let context_length = if capabilities.context_length {
            binding
                .context_length
                .as_deref()
                .and_then(canonical_context_length)
                .or_else(|| {
                    model_meta
                        .and_then(|m| m.context_length.as_deref())
                        .and_then(canonical_context_length)
                })
                .filter(|len| {
                    !matches!(kind, AgentKind::Claude | AgentKind::ClaudeDesktop) || len == "1m"
                })
        } else {
            None
        };
        let context_tokens = context_length.as_deref().and_then(parse_context_tokens);
        let compact_ratio = if capabilities.compact_ratio {
            binding
                .compact_ratio_percent()
                .or_else(|| model_meta.and_then(|m| m.compact_ratio))
                .filter(|r| (70..=100).contains(r))
        } else {
            None
        };
        let compact_token_limit = context_tokens
            .zip(compact_ratio)
            .map(|(tokens, ratio)| clamp_compact_tokens(tokens, ratio));

        single_aliases.insert(alias.clone());
        seen_aliases.push(alias.clone());
        out.push(ExpandedRoute {
            binding_id: binding.id.clone(),
            from_supplier_binding: false,
            supplier_binding_id: None,
            supplier_id: supplier.id.clone(),
            supplier_name: supplier.name.trim().to_string(),
            base_url: supplier.base_url.trim().trim_end_matches('/').to_string(),
            api_key: key.api_key.trim().to_string(),
            alias,
            display_name: format!("{model_name} ({})", supplier.name.trim()),
            real_model: model_name.to_string(),
            protocol: binding.protocol,
            reasoning_effort,
            supported_reasoning_efforts,
            plan_reasoning_effort: binding.plan_reasoning_effort_level().map(str::to_string),
            context_length,
            context_tokens,
            compact_ratio,
            compact_token_limit,
            claude_models: binding.claude_models.clone(),
            claude_lock_effort_env: binding.claude_lock_effort_env,
            claude_auth_mode: binding.claude_auth_mode,
            claude_behaves_as: binding.claude_behaves_as.clone(),
            grok_web_search: binding.grok_web_search.clone(),
        });
    }

    // Pass 2: 整站绑定展开
    for sb in &slot.supplier_bindings {
        if !sb.enabled {
            continue;
        }
        let Some(supplier) = cfg.supplier(&sb.supplier_id) else {
            continue;
        };
        let Some(key) = crate::supplier::effective_key(supplier, sb.key_id.as_deref()) else {
            continue;
        };
        for model_meta in &supplier.models {
            if !model_meta.enabled {
                continue;
            }
            let model_name = model_meta.model.trim();
            if model_name.is_empty() || sb.excluded_models.iter().any(|m| m == model_name) {
                continue;
            }

            let effective_proto = model_meta.default_protocol.unwrap_or(sb.protocol);
            if !capabilities.protocols.contains(&effective_proto)
                || !supplier.protocols.contains(&effective_proto)
            {
                continue;
            }
            if let Some(expected) = filter_protocol
                && effective_proto != expected
            {
                continue;
            }

            let raw_alias = default_alias(supplier, model_name);
            if single_aliases.contains(&raw_alias) {
                // 已有相同别名的单模型绑定，直接跳过以实现覆盖而不重复。
                continue;
            }
            let alias = if seen_aliases.iter().any(|a| a == &raw_alias) {
                let refs: Vec<&str> = seen_aliases.iter().map(String::as_str).collect();
                ensure_unique_alias(&raw_alias, &refs, sb.key_id.as_deref())
            } else {
                raw_alias
            };

            let reasoning_effort = if capabilities.reasoning_effort {
                trimmed_level(model_meta.reasoning_effort.as_deref())
                    .or_else(|| sb.reasoning_effort_level())
                    .map(str::to_string)
            } else {
                None
            };
            let supported_reasoning_efforts = if capabilities.reasoning_effort {
                model_meta.reasoning_efforts.clone()
            } else {
                None
            };
            let context_length = if capabilities.context_length {
                model_meta
                    .context_length
                    .as_deref()
                    .and_then(canonical_context_length)
                    .or_else(|| {
                        sb.context_length
                            .as_deref()
                            .and_then(canonical_context_length)
                    })
                    .filter(|len| {
                        !matches!(kind, AgentKind::Claude | AgentKind::ClaudeDesktop) || len == "1m"
                    })
            } else {
                None
            };
            let context_tokens = context_length.as_deref().and_then(parse_context_tokens);
            let compact_ratio = if capabilities.compact_ratio {
                model_meta
                    .compact_ratio
                    .or_else(|| sb.compact_ratio_percent())
                    .filter(|r| (70..=100).contains(r))
            } else {
                None
            };
            let compact_token_limit = context_tokens
                .zip(compact_ratio)
                .map(|(tokens, ratio)| clamp_compact_tokens(tokens, ratio));

            seen_aliases.push(alias.clone());
            out.push(ExpandedRoute {
                binding_id: format!("supplier:{}:{model_name}", sb.id),
                from_supplier_binding: true,
                supplier_binding_id: Some(sb.id.clone()),
                supplier_id: supplier.id.clone(),
                supplier_name: supplier.name.trim().to_string(),
                base_url: supplier.base_url.trim().trim_end_matches('/').to_string(),
                api_key: key.api_key.trim().to_string(),
                alias,
                display_name: format!("{model_name} ({})", supplier.name.trim()),
                real_model: model_name.to_string(),
                protocol: effective_proto,
                reasoning_effort,
                supported_reasoning_efforts,
                plan_reasoning_effort: sb.plan_reasoning_effort_level().map(str::to_string),
                context_length,
                context_tokens,
                compact_ratio,
                compact_token_limit,
                claude_models: sb.claude_models.clone(),
                claude_lock_effort_env: sb.claude_lock_effort_env,
                claude_auth_mode: sb.claude_auth_mode,
                claude_behaves_as: sb.claude_behaves_as.clone(),
                grok_web_search: sb.grok_web_search.clone(),
            });
        }
    }

    out
}

/// 解析槽位默认路由：优先 `default_binding_id`，其次 `default_alias`，最后第一条生效路由。
pub fn resolve_default_route(
    slot: Option<&AgentSlot>,
    routes: &[ExpandedRoute],
) -> Option<ExpandedRoute> {
    if let Some(slot) = slot {
        if let Some(id) = slot.default_binding_id.as_deref()
            && let Some(found) = routes.iter().find(|r| r.binding_id == id)
        {
            return Some(found.clone());
        }
        if let Some(alias) = slot.default_alias.as_deref()
            && let Some(found) = routes.iter().find(|r| r.alias == alias)
        {
            return Some(found.clone());
        }
    }
    routes.first().cloned()
}

/// 获取指定 `(Agent, Env)` 槽位当前默认模型的别名（兼容单模型与整站绑定）。
pub fn default_route_alias(cfg: &Config, kind: AgentKind, env: Env) -> Option<String> {
    let slot = cfg.agent(kind).get(env)?;
    let routes = expand_slot_routes(cfg, kind, env, None);
    resolve_default_route(Some(slot), &routes).map(|r| r.alias)
}

/// 启用或禁用某条模型绑定。若禁用当前默认项，自动回退到下一条启用项。
pub fn set_binding_enabled(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    id: &str,
    enabled: bool,
) -> Result<(), AgentError> {
    let slot = cfg
        .agent_mut(kind)
        .get_mut(env)
        .ok_or(AgentError::NotConfigured)?;
    let binding = slot
        .binding_mut(id)
        .ok_or_else(|| AgentError::BindingNotFound(id.to_string()))?;
    binding.enabled = enabled;
    reconcile_default_binding(slot);
    Ok(())
}

/// 切换 Antigravity / `agy` 共享槽位的线协议（仅限 `ChatCompletions` 或 `Genai`），并同步双侧记录。
pub fn set_antigravity_wire_protocol(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    protocol: Protocol,
) -> Result<(), AgentError> {
    if !matches!(kind, AgentKind::Antigravity | AgentKind::Agy) {
        return Err(AgentError::UnsupportedProtocol {
            agent: kind.display_name(),
            protocol: protocol.as_str(),
        });
    }
    if !matches!(protocol, Protocol::ChatCompletions | Protocol::Genai) {
        return Err(AgentError::UnsupportedProtocol {
            agent: kind.display_name(),
            protocol: protocol.as_str(),
        });
    }
    let compatible_suppliers: std::collections::HashSet<String> = cfg
        .suppliers
        .iter()
        .filter(|s| s.protocols.contains(&protocol))
        .map(|s| s.id.clone())
        .collect();

    cfg.agent_mut(kind).slot_mut(env).antigravity_wire_protocol = Some(protocol);
    let partner = if kind == AgentKind::Antigravity {
        AgentKind::Agy
    } else {
        AgentKind::Antigravity
    };
    if let Some(partner_slot) = cfg.agent_mut(partner).get_mut(env) {
        partner_slot.antigravity_wire_protocol = Some(protocol);
    }

    for target_kind in [kind, partner] {
        if let Some(slot) = cfg.agent_mut(target_kind).get_mut(env) {
            for sb in &mut slot.supplier_bindings {
                if compatible_suppliers.contains(&sb.supplier_id) {
                    sb.protocol = protocol;
                }
            }
            for b in &mut slot.bindings {
                if compatible_suppliers.contains(&b.supplier_id) {
                    b.protocol = protocol;
                }
            }
            reconcile_slot_default(cfg, target_kind, env);
        }
    }
    Ok(())
}

fn reconcile_default_binding(slot: &mut AgentSlot) {
    if slot.default_alias.is_some() {
        return;
    }
    let valid = slot
        .default_binding_id
        .as_deref()
        .and_then(|id| slot.binding(id))
        .is_some_and(|b| b.enabled);
    if !valid {
        slot.default_binding_id = slot
            .bindings
            .iter()
            .find(|b| b.enabled)
            .map(|b| b.id.clone());
    }
}

/// 将指定 `(Agent, Env)` 接入 CXC 本地代理：校验至少有一条启用路由并写入官方配置文件，成功后置 `connected = true`。
pub fn connect_agent(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    adapter: &dyn AgentAdapter,
) -> Result<(), AgentError> {
    let view = crate::target::build_slot_view(cfg, kind, env)
        .map_err(|error| AgentError::Write(error.to_string()))?;
    if view.routes.is_empty() || view.default_route.is_none() {
        return Err(empty_routes_error(cfg, kind, env));
    }
    adapter
        .apply_slot(&view, None)
        .map_err(|error| AgentError::Write(error.to_string()))?;
    cfg.agent_mut(kind).slot_mut(env).connected = true;
    Ok(())
}

/// 按当前槽位配置重新写入目标工具官方配置文件。
pub fn rewrite(
    cfg: &Config,
    kind: AgentKind,
    env: Env,
    adapter: &dyn AgentAdapter,
) -> Result<(), AgentError> {
    let view = crate::target::build_slot_view(cfg, kind, env)
        .map_err(|error| AgentError::Write(error.to_string()))?;
    if view.routes.is_empty() || view.default_route.is_none() {
        return Err(empty_routes_error(cfg, kind, env));
    }
    adapter
        .apply_slot(&view, None)
        .map_err(|error| AgentError::Write(error.to_string()))
}

/// 断开 CXC 对目标工具的本地代理接管。
/// Antigravity 与 `agy` 共享 `~/.gemini/config/config.json`：若另一方仍保持接入，则仅移除当前方并按另一方剩余路由重写共享文件。
pub fn disconnect_agent(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    adapter: &dyn AgentAdapter,
) -> Result<(), AgentError> {
    disconnect_agent_with_dir(cfg, kind, env, adapter, None)
}

pub(crate) fn disconnect_agent_with_dir(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    adapter: &dyn AgentAdapter,
    custom_dir: Option<&std::path::Path>,
) -> Result<(), AgentError> {
    let partner_connected = match kind {
        AgentKind::Antigravity => cfg
            .agent(AgentKind::Agy)
            .get(env)
            .is_some_and(|s| s.connected),
        AgentKind::Agy => cfg
            .agent(AgentKind::Antigravity)
            .get(env)
            .is_some_and(|s| s.connected),
        _ => false,
    };

    if matches!(kind, AgentKind::Antigravity | AgentKind::Agy) && partner_connected {
        let mut preview_cfg = cfg.clone();
        if let Some(slot) = preview_cfg.agent_mut(kind).get_mut(env) {
            slot.connected = false;
        }
        let partner = if kind == AgentKind::Antigravity {
            AgentKind::Agy
        } else {
            AgentKind::Antigravity
        };
        let partner_view = crate::target::build_slot_view(&preview_cfg, partner, env)
            .map_err(|error| AgentError::Write(error.to_string()))?;

        if kind == AgentKind::Agy {
            crate::target::agy::AgyAdapter::new()
                .disconnect_settings_only(custom_dir, env)
                .map_err(|error| AgentError::Write(error.to_string()))?;
            let shared_dir = custom_dir
                .and_then(|d| d.parent())
                .map(|p| p.join("config"));
            if partner_view.routes.is_empty() {
                crate::target::antigravity::AntigravityAdapter::new()
                    .disconnect(shared_dir.as_deref(), env)
                    .map_err(|error| AgentError::Write(error.to_string()))?;
            } else {
                crate::target::antigravity::AntigravityAdapter::new()
                    .apply_slot(&partner_view, shared_dir.as_deref())
                    .map_err(|error| AgentError::Write(error.to_string()))?;
            }
        } else if partner_view.routes.is_empty() {
            adapter
                .disconnect(custom_dir, env)
                .map_err(|error| AgentError::Write(error.to_string()))?;
        } else {
            adapter
                .apply_slot(&partner_view, custom_dir)
                .map_err(|error| AgentError::Write(error.to_string()))?;
        }
        if let Some(slot) = cfg.agent_mut(kind).get_mut(env) {
            slot.connected = false;
        }
        return Ok(());
    }

    adapter
        .disconnect(custom_dir, env)
        .map_err(|error| AgentError::Write(error.to_string()))?;
    if let Some(slot) = cfg.agent_mut(kind).get_mut(env) {
        slot.connected = false;
    }
    Ok(())
}

/// 生成槽位接入本地代理后的脱敏预览（绝不含真实上游 API Key）。
pub fn preview_slot(
    cfg: &Config,
    kind: AgentKind,
    env: Env,
    adapter: &dyn AgentAdapter,
) -> Result<crate::target::ApplyPreview, AgentError> {
    let view = crate::target::build_slot_view(cfg, kind, env)
        .map_err(|error| AgentError::Write(error.to_string()))?;
    if view.routes.is_empty() || view.default_route.is_none() {
        return Err(empty_routes_error(cfg, kind, env));
    }
    adapter
        .preview_slot(&view, None)
        .map_err(|error| AgentError::Write(error.to_string()))
}

/// 已接入槽位自动透明重写（不回滚配置；写盘失败时收集清晰告警供上层展示）。
pub fn sync_connected_slot(cfg: &Config, kind: AgentKind, env: Env) -> Vec<String> {
    let adapter = crate::target::adapter_for(kind);
    let mut warnings = Vec::new();
    if let Some(warning) = sync_connected_slot_with_adapter(cfg, kind, env, adapter.as_ref()) {
        warnings.push(warning);
    }
    // Antigravity 与 agy 共享 config.json：一侧变更时若另一侧已接入也同步刷新。
    if matches!(kind, AgentKind::Antigravity | AgentKind::Agy) {
        let partner = if kind == AgentKind::Antigravity {
            AgentKind::Agy
        } else {
            AgentKind::Antigravity
        };
        let partner_adapter = crate::target::adapter_for(partner);
        if let Some(warning) =
            sync_connected_slot_with_adapter(cfg, partner, env, partner_adapter.as_ref())
        {
            warnings.push(warning);
        }
    }
    warnings
}

pub fn sync_connected_slot_with_adapter(
    cfg: &Config,
    kind: AgentKind,
    env: Env,
    adapter: &dyn AgentAdapter,
) -> Option<String> {
    if !cfg.agent(kind).get(env).is_some_and(|slot| slot.connected) {
        return None;
    }
    let view = match crate::target::build_slot_view(cfg, kind, env) {
        Ok(view) => view,
        Err(error) => {
            return Some(format!(
                "{}（{}）自动同步配置失败：{error}",
                kind.display_name(),
                env.label()
            ));
        }
    };
    if view.routes.is_empty() || view.default_route.is_none() {
        if let Some((wire, mismatched)) = mismatched_wire_routes(cfg, kind, env) {
            return Some(format!(
                "{}（{}）当前共享线协议为 {wire}，已有 {mismatched} 条其他协议路由未生效，未自动重写配置文件；请切换共享线协议或添加支持 {wire} 的模型",
                kind.display_name(),
                env.label()
            ));
        }
        return Some(format!(
            "{}（{}）当前没有已启用的模型绑定，未自动重写配置文件；请启用至少一条模型或断开代理",
            kind.display_name(),
            env.label()
        ));
    }
    if let Err(error) = adapter.apply_slot(&view, None) {
        return Some(format!(
            "{}（{}）自动重写配置失败（内存路由已更新，可稍后点击重试）：{error}",
            kind.display_name(),
            env.label()
        ));
    }
    None
}

/// 遍历全部已接入槽位执行自动透明重写，返回所有写盘告警（供应商、代理端口、Token、同步变更后调用）。
pub fn sync_all_connected_slots(cfg: &Config) -> Vec<String> {
    let mut warnings = Vec::new();
    for kind in AgentKind::ALL {
        for env in Env::ALL {
            if cfg.agent(kind).get(env).is_some_and(|slot| slot.connected) {
                let adapter = crate::target::adapter_for(kind);
                if let Some(warning) =
                    sync_connected_slot_with_adapter(cfg, kind, env, adapter.as_ref())
                {
                    warnings.push(warning);
                }
            }
        }
    }
    warnings
}

fn new_id() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// 迁移时给旧配置补一个绑定 id。
pub fn new_binding_id() -> String {
    new_id()
}

fn normalize_config(
    cfg: &Config,
    kind: AgentKind,
    env: Option<Env>,
    input: AgentConfigInput,
) -> Result<AgentConfig, AgentError> {
    let supplier = cfg
        .supplier(&input.supplier_id)
        .ok_or_else(|| AgentError::SupplierNotFound(input.supplier_id.clone()))?;
    let model_trimmed = input.model.trim();
    if let Some(env) = env {
        validate_slot_protocol(
            cfg,
            kind,
            env,
            supplier,
            input.protocol,
            (!model_trimmed.is_empty()).then_some(model_trimmed),
        )?;
    } else {
        validate_protocol(kind, supplier, input.protocol)?;
    }
    if let Some(key_id) = input.key_id.as_deref()
        && supplier.key(key_id).is_none()
    {
        return Err(AgentError::KeyNotFound(key_id.to_string()));
    }

    let model = input.model.trim();
    if model.is_empty() {
        return Err(AgentError::EmptyModel);
    }

    let capabilities = kind.capabilities();
    let reasoning_effort = if capabilities.reasoning_effort {
        trimmed_level(input.reasoning_effort.as_deref()).map(str::to_string)
    } else {
        None
    };
    let supported_reasoning_efforts = if capabilities.reasoning_effort {
        input
            .supported_reasoning_efforts
            .map(|list| normalize_reasoning_efforts(&list))
    } else {
        None
    };
    let plan_reasoning_effort = if capabilities.plan_reasoning_effort {
        trimmed_level(input.plan_reasoning_effort.as_deref()).map(str::to_string)
    } else {
        None
    };
    let context_length = if capabilities.context_length {
        input
            .context_length
            .as_deref()
            .and_then(canonical_context_length)
            .filter(|length| {
                !matches!(kind, AgentKind::Claude | AgentKind::ClaudeDesktop) || length == "1m"
            })
    } else {
        None
    };
    let compact_ratio = if capabilities.compact_ratio {
        input
            .compact_ratio
            .filter(|ratio| (70..=100).contains(ratio))
    } else {
        None
    };
    let claude_models = if capabilities.claude_models {
        input.claude_models.and_then(ClaudeModels::normalize)
    } else {
        None
    };
    let claude_lock_effort_env = if capabilities.claude_effort_lock {
        input.claude_lock_effort_env.filter(|locked| *locked)
    } else {
        None
    };
    let claude_auth_mode = if capabilities.claude_auth_mode {
        input.claude_auth_mode
    } else {
        None
    };
    let grok_web_search = if capabilities.grok_web_search {
        input.grok_web_search.and_then(GrokWebSearch::normalize)
    } else {
        None
    };
    let alias = match input
        .alias
        .as_deref()
        .map(str::trim)
        .filter(|a| !a.is_empty())
    {
        Some(raw) => validate_alias(raw)?,
        None => default_alias(supplier, model),
    };
    let enabled = input.enabled.unwrap_or(true);
    let claude_behaves_as = if matches!(kind, AgentKind::Claude | AgentKind::ClaudeDesktop) {
        normalize_optional(input.claude_behaves_as)
    } else {
        None
    };

    Ok(AgentConfig {
        id: String::new(),
        supplier_id: input.supplier_id,
        key_id: input.key_id,
        protocol: input.protocol,
        model: model.to_string(),
        alias,
        enabled,
        reasoning_effort,
        supported_reasoning_efforts,
        plan_reasoning_effort,
        context_length,
        compact_ratio,
        claude_models,
        claude_lock_effort_env,
        claude_auth_mode,
        claude_behaves_as,
        grok_web_search,
    })
}

fn validate_protocol(
    kind: AgentKind,
    supplier: &Supplier,
    protocol: Protocol,
) -> Result<(), AgentError> {
    if !kind.capabilities().protocols.contains(&protocol) {
        return Err(AgentError::UnsupportedProtocol {
            agent: kind.display_name(),
            protocol: protocol.as_str(),
        });
    }
    if !supplier.protocols.contains(&protocol) {
        return Err(AgentError::SupplierProtocolMissing(protocol.as_str()));
    }
    Ok(())
}

fn validate_slot_protocol(
    cfg: &Config,
    kind: AgentKind,
    env: Env,
    supplier: &Supplier,
    protocol: Protocol,
    model: Option<&str>,
) -> Result<(), AgentError> {
    validate_protocol(kind, supplier, protocol)?;
    let has_active_wire = matches!(kind, AgentKind::Antigravity | AgentKind::Agy)
        && has_explicit_or_active_antigravity_wire(cfg, env);
    if has_active_wire {
        let wire = crate::proxy::route_table::resolve_antigravity_wire_protocol(cfg, env);
        if protocol != wire {
            return Err(AgentError::WireProtocolMismatch {
                wire: wire_protocol_display(wire),
                protocol: protocol_display(protocol),
            });
        }
    }
    if let Some(model_name) = model.map(str::trim).filter(|m| !m.is_empty())
        && let Some(dp) = supplier
            .models
            .iter()
            .find(|m| m.model.trim() == model_name)
            .and_then(|m| m.default_protocol)
    {
        let allowed = if matches!(kind, AgentKind::Antigravity | AgentKind::Agy)
            && !has_active_wire
        {
            kind.capabilities().protocols.to_vec()
        } else {
            effective_slot_protocols(cfg, kind, env)
        };
        if !allowed.contains(&dp) || !supplier.protocols.contains(&dp) {
            return Err(AgentError::ModelProtocolIncompatible {
                model: model_name.to_string(),
                model_protocol: protocol_display(dp),
                expected: expected_protocols_label(&allowed),
            });
        }
    }
    Ok(())
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// 将推理档位列表按标准强度顺序去重归一化。
pub fn normalize_reasoning_efforts(levels: &[String]) -> Vec<String> {
    const ORDER: [&str; 8] = [
        "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
    ];
    let lowered: Vec<String> = levels
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let mut out = Vec::new();
    for canonical in ORDER {
        if lowered.iter().any(|item| item == canonical) {
            out.push(canonical.to_string());
        }
    }
    for item in lowered {
        if !ORDER.contains(&item.as_str()) && !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

fn trimmed_level(value: Option<&str>) -> Option<&str> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("none"))
}

const COMPACT_TOKEN_MIN: u64 = 100_000;
const COMPACT_TOKEN_MAX: u64 = 1_000_000;

pub fn parse_context_tokens(raw: &str) -> Option<u64> {
    let text = raw.trim().to_ascii_lowercase();
    if text.is_empty() || text == "none" {
        return None;
    }
    let (coefficient, multiplier) = if let Some(rest) = text.strip_suffix('k') {
        (rest, 1_000u64)
    } else if let Some(rest) = text.strip_suffix('m') {
        (rest, 1_000_000u64)
    } else {
        (text.as_str(), 1u64)
    };
    if coefficient.is_empty() || !coefficient.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number: u64 = coefficient.parse().ok()?;
    if number == 0 {
        return None;
    }
    number.checked_mul(multiplier)
}

pub fn canonical_context_length(raw: &str) -> Option<String> {
    parse_context_tokens(raw).map(format_context_length)
}

pub fn format_context_length(tokens: u64) -> String {
    if tokens.is_multiple_of(1_000_000) {
        format!("{}m", tokens / 1_000_000)
    } else if tokens.is_multiple_of(1_000) {
        format!("{}k", tokens / 1_000)
    } else {
        tokens.to_string()
    }
}

pub fn clamp_compact_tokens(context_tokens: u64, ratio: u8) -> u64 {
    let raw = context_tokens.saturating_mul(u64::from(ratio)) / 100;
    raw.clamp(COMPACT_TOKEN_MIN, COMPACT_TOKEN_MAX)
}

pub fn strip_trailing_1m(model: &str) -> String {
    model.strip_suffix("[1m]").unwrap_or(model).to_string()
}

pub fn claude_model_for_context(model: &str, context_tokens: Option<u64>) -> String {
    let base = strip_trailing_1m(model);
    if context_tokens == Some(1_000_000) {
        format!("{base}[1m]")
    } else {
        base
    }
}

pub fn connectivity_model(model: &str, is_claude: bool) -> String {
    if is_claude {
        strip_trailing_1m(model)
    } else {
        model.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ProxyConfig;
    use crate::supplier::{SupplierInput, add_supplier};
    use std::path::{Path, PathBuf};

    fn test_config() -> Config {
        Config {
            proxy: ProxyConfig::with_generated_token(),
            ..Config::default()
        }
    }

    fn supplier(cfg: &mut Config, protocols: Vec<Protocol>) -> Supplier {
        add_supplier(
            cfg,
            SupplierInput::single_key(
                "relay".to_string(),
                "https://api.example.com/v1".to_string(),
                "sk-1".to_string(),
                None,
                Some(protocols),
            ),
        )
        .unwrap()
    }

    fn input(supplier_id: &str, protocol: Protocol, model: &str) -> AgentConfigInput {
        AgentConfigInput {
            supplier_id: supplier_id.to_string(),
            protocol,
            model: model.to_string(),
            ..AgentConfigInput::default()
        }
    }

    struct FakeAdapter {
        fail: bool,
    }

    impl AgentAdapter for FakeAdapter {
        fn kind(&self) -> AgentKind {
            AgentKind::Codex
        }

        fn config_path(
            &self,
            _env: Env,
            _custom_dir: Option<&Path>,
        ) -> Result<PathBuf, crate::target::TargetError> {
            Ok(PathBuf::from("/tmp/cxc-test"))
        }

        fn apply_slot(
            &self,
            _slot: &crate::target::ProxySlotView,
            _custom_dir: Option<&Path>,
        ) -> Result<(), crate::target::TargetError> {
            if self.fail {
                Err(crate::target::TargetError::ParseError(
                    "fake write failure".to_string(),
                ))
            } else {
                Ok(())
            }
        }

        fn disconnect(
            &self,
            _custom_dir: Option<&Path>,
            _env: Env,
        ) -> Result<(), crate::target::TargetError> {
            Ok(())
        }

        fn inspect_slot(
            &self,
            expected: Option<&crate::target::ProxySlotView>,
            _custom_dir: Option<&Path>,
            _env: Env,
        ) -> (crate::detect::ManagedState, Option<String>, Vec<String>) {
            let state = if expected.is_some() {
                crate::detect::ManagedState::Active
            } else {
                crate::detect::ManagedState::Disconnected
            };
            (state, None, Vec::new())
        }

        fn preview_slot(
            &self,
            _slot: &crate::target::ProxySlotView,
            _custom_dir: Option<&Path>,
        ) -> Result<crate::target::ApplyPreview, crate::target::TargetError> {
            Ok(crate::target::ApplyPreview {
                files: Vec::new(),
                notes: Vec::new(),
            })
        }
    }

    fn working() -> FakeAdapter {
        FakeAdapter { fail: false }
    }

    #[test]
    fn add_binding_normalizes_settings_and_sets_first_default() {
        let mut cfg = test_config();
        let supplier = supplier(&mut cfg, vec![Protocol::Responses]);
        let binding = add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            AgentConfigInput {
                reasoning_effort: Some(" high ".to_string()),
                plan_reasoning_effort: Some("none".to_string()),
                context_length: Some("200000".to_string()),
                compact_ratio: Some(80),
                ..input(&supplier.id, Protocol::Responses, "gpt-5")
            },
            false,
        )
        .unwrap();
        assert_eq!(binding.reasoning_effort.as_deref(), Some("high"));
        assert_eq!(binding.plan_reasoning_effort, None);
        assert_eq!(binding.context_length.as_deref(), Some("200k"));
        assert_eq!(binding.compact_ratio, Some(80));
        assert!(!binding.id.is_empty());

        let slot = cfg.agent(AgentKind::Codex).get(Env::Wsl).unwrap();
        assert_eq!(slot.bindings.len(), 1);
        assert_eq!(
            slot.default_binding_id.as_deref(),
            Some(binding.id.as_str())
        );
        assert!(!slot.connected);
        assert_eq!(binding.alias, "relay/gpt-5");
        assert!(binding.enabled);
    }

    #[test]
    fn connect_and_auto_sync_reports_write_warning_without_rollback() {
        let mut cfg = test_config();
        let supplier = supplier(&mut cfg, vec![Protocol::Responses]);
        let b1 = add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            input(&supplier.id, Protocol::Responses, "gpt-5"),
            true,
        )
        .unwrap();
        connect_agent(&mut cfg, AgentKind::Codex, Env::Wsl, &working()).unwrap();
        assert!(cfg.agent(AgentKind::Codex).get(Env::Wsl).unwrap().connected);

        let b2 = add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            input(&supplier.id, Protocol::Responses, "gpt-5-mini"),
            false,
        )
        .unwrap();
        let failing = FakeAdapter { fail: true };
        let warn = sync_connected_slot_with_adapter(&cfg, AgentKind::Codex, Env::Wsl, &failing);
        assert!(warn.is_some());
        assert!(warn.unwrap().contains("自动重写配置失败"));
        // 写盘失败不应回滚内存配置中的新绑定。
        assert_eq!(
            cfg.agent(AgentKind::Codex)
                .get(Env::Wsl)
                .unwrap()
                .bindings
                .len(),
            2
        );

        // 禁用默认项后自动回退默认到 b2
        set_binding_enabled(&mut cfg, AgentKind::Codex, Env::Wsl, &b1.id, false).unwrap();
        assert_eq!(
            cfg.agent(AgentKind::Codex)
                .get(Env::Wsl)
                .unwrap()
                .default_binding_id
                .as_deref(),
            Some(b2.id.as_str())
        );
        // 禁用项不能设为默认
        assert!(matches!(
            set_default_binding(&mut cfg, AgentKind::Codex, Env::Wsl, &b1.id),
            Err(AgentError::DisabledBinding)
        ));
    }

    #[test]
    fn deleting_default_binding_falls_back_to_next_enabled() {
        let mut cfg = test_config();
        let supplier = supplier(&mut cfg, vec![Protocol::Responses]);
        let first = add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            input(&supplier.id, Protocol::Responses, "gpt-5"),
            true,
        )
        .unwrap();
        let second = add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            input(&supplier.id, Protocol::Responses, "gpt-5-mini"),
            false,
        )
        .unwrap();
        delete_binding(&mut cfg, AgentKind::Codex, Env::Wsl, &first.id).unwrap();
        let slot = cfg.agent(AgentKind::Codex).get(Env::Wsl).unwrap();
        assert_eq!(slot.bindings.len(), 1);
        assert_eq!(slot.default_binding_id.as_deref(), Some(second.id.as_str()));
    }

    #[test]
    fn editing_binding_keeps_id_and_updates_model() {
        let mut cfg = test_config();
        let supplier = supplier(&mut cfg, vec![Protocol::Responses]);
        let binding = add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            input(&supplier.id, Protocol::Responses, "gpt-5"),
            true,
        )
        .unwrap();

        let updated = edit_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            &binding.id,
            input(&supplier.id, Protocol::Responses, "gpt-5-mini"),
        )
        .unwrap();
        assert_eq!(updated.id, binding.id);
        assert_eq!(updated.model, "gpt-5-mini");
        assert_eq!(updated.alias, "relay/gpt-5-mini");
    }

    #[test]
    fn claude_only_accepts_messages_and_1m() {
        let mut cfg = test_config();
        let supplier = supplier(&mut cfg, vec![Protocol::Messages, Protocol::Responses]);
        assert!(matches!(
            add_binding(
                &mut cfg,
                AgentKind::Claude,
                Env::Wsl,
                input(&supplier.id, Protocol::Responses, "claude"),
                false,
            ),
            Err(AgentError::UnsupportedProtocol { .. })
        ));
        let binding = add_binding(
            &mut cfg,
            AgentKind::Claude,
            Env::Wsl,
            AgentConfigInput {
                context_length: Some("200k".to_string()),
                ..input(&supplier.id, Protocol::Messages, "claude")
            },
            false,
        )
        .unwrap();
        assert_eq!(binding.context_length, None);
    }

    #[test]
    fn binding_requires_supplier_protocol() {
        let mut cfg = test_config();
        let supplier = supplier(&mut cfg, vec![Protocol::ChatCompletions]);
        assert!(matches!(
            add_binding(
                &mut cfg,
                AgentKind::Codex,
                Env::Wsl,
                input(&supplier.id, Protocol::Responses, "gpt-5"),
                false,
            ),
            Err(AgentError::SupplierProtocolMissing(_))
        ));
    }

    #[test]
    fn agent_kind_serde_matches_as_str_and_parse() {
        for kind in AgentKind::ALL {
            let serialized = serde_json::to_string(&kind).unwrap();
            let expected = format!("\"{}\"", kind.as_str());
            assert_eq!(serialized, expected, "AgentKind::{kind:?} serde 不一致");
            let deserialized: AgentKind = serde_json::from_str(&serialized).unwrap();
            assert_eq!(deserialized, kind);
            assert_eq!(AgentKind::parse(kind.as_str()), Some(kind));
        }
    }

    #[test]
    fn antigravity_and_agy_independent_disconnect_preserves_partner_models() {
        let root = tempfile::TempDir::new().unwrap();
        let agy_dir = root.path().join("antigravity-cli");
        let shared_dir = root.path().join("config");
        std::fs::create_dir_all(&agy_dir).unwrap();
        std::fs::create_dir_all(&shared_dir).unwrap();

        let mut cfg = test_config();
        let sup = supplier(&mut cfg, vec![Protocol::Genai]);
        add_binding(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            input(&sup.id, Protocol::Genai, "gemini-2.5-pro"),
            true,
        )
        .unwrap();
        add_binding(
            &mut cfg,
            AgentKind::Agy,
            Env::Wsl,
            input(&sup.id, Protocol::Genai, "gemini-2.5-flash"),
            true,
        )
        .unwrap();
        set_antigravity_wire_protocol(&mut cfg, AgentKind::Antigravity, Env::Wsl, Protocol::Genai)
            .unwrap();
        cfg.agent_mut(AgentKind::Antigravity)
            .get_mut(Env::Wsl)
            .unwrap()
            .connected = true;
        cfg.agent_mut(AgentKind::Agy)
            .get_mut(Env::Wsl)
            .unwrap()
            .connected = true;

        let agy_view = crate::target::build_slot_view(&cfg, AgentKind::Agy, Env::Wsl).unwrap();
        assert_eq!(agy_view.routes.len(), 2);
        crate::target::agy::AgyAdapter::new()
            .apply_slot(&agy_view, Some(&agy_dir))
            .unwrap();

        // 断开 agy 时，Antigravity 仍为 connected，共享 config.json 应保留 Antigravity 模型
        disconnect_agent_with_dir(
            &mut cfg,
            AgentKind::Agy,
            Env::Wsl,
            &crate::target::agy::AgyAdapter::new(),
            Some(&agy_dir),
        )
        .unwrap();
        assert!(!cfg.agent(AgentKind::Agy).get(Env::Wsl).unwrap().connected);
        assert!(
            cfg.agent(AgentKind::Antigravity)
                .get(Env::Wsl)
                .unwrap()
                .connected
        );
        let shared_mid: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(shared_dir.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(shared_mid["gateway"]["enabled"], true);
        assert_eq!(
            shared_mid["models"]["defaultModelId"],
            "relay/gemini-2.5-pro"
        );
        assert_eq!(shared_mid["models"]["list"].as_array().unwrap().len(), 1);

        // 再断开 Antigravity，共享 config.json 彻底清理 gateway & models
        disconnect_agent_with_dir(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            &crate::target::antigravity::AntigravityAdapter::new(),
            Some(&shared_dir),
        )
        .unwrap();
        let shared_end: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(shared_dir.join("config.json")).unwrap())
                .unwrap();
        assert!(shared_end.get("gateway").is_none());
        assert!(shared_end.get("models").is_none());
    }

    #[test]
    fn alias_validation_and_uniqueness() {
        let mut cfg = test_config();
        let sup = supplier(&mut cfg, vec![Protocol::Responses]);
        assert_eq!(default_alias(&sup, "gpt-5.4"), "relay/gpt-5.4");
        assert_eq!(
            validate_alias("relay-a/gpt-5.4").unwrap(),
            "relay-a/gpt-5.4"
        );
        assert_eq!(validate_alias("relay@gpt-5.4").unwrap(), "relay@gpt-5.4");
        assert_eq!(
            validate_alias("river/deepseek-ai/DeepSeek-V4.1-Flash-1214").unwrap(),
            "river/deepseek-ai/DeepSeek-V4.1-Flash-1214"
        );
        assert!(validate_alias("").is_err());
        assert!(validate_alias("a b").is_err());
        assert!(validate_alias("a#b").is_err());
        assert!(validate_alias("a:b").is_err());
        assert!(validate_alias("a?b").is_err());
        assert!(validate_alias("a\\b").is_err());
        assert!(validate_alias("a//b").is_err());
        assert!(validate_alias("a/../b").is_err());
        assert!(validate_alias("a/./b").is_err());
        assert!(validate_alias("/gpt-5").is_err());
        assert!(validate_alias("gpt-5/").is_err());

        let existing = ["relay/gpt-5.4"];
        assert_eq!(
            ensure_unique_alias("relay/gpt-5.4", &existing, Some("abcdef123456")),
            "relay-abcdef12/gpt-5.4"
        );
        let existing2 = ["relay/gpt-5.4", "relay-abcdef12/gpt-5.4"];
        assert_eq!(
            ensure_unique_alias("relay/gpt-5.4", &existing2, Some("abcdef123456")),
            "relay-2/gpt-5.4"
        );
        assert_eq!(supplier_slug("中文站", "1234567890"), "s-12345678");
    }

    #[test]
    fn context_helpers() {
        assert_eq!(parse_context_tokens("1m"), Some(1_000_000));
        assert_eq!(parse_context_tokens("200k"), Some(200_000));
        assert_eq!(canonical_context_length("1000000"), Some("1m".to_string()));
        assert_eq!(clamp_compact_tokens(200_000, 80), 160_000);
        assert_eq!(claude_model_for_context("x[1m]", Some(1_000_000)), "x[1m]");
        assert_eq!(claude_model_for_context("x[1m]", None), "x");
    }

    #[test]
    fn supplier_binding_expansion_inheritance_and_single_override() {
        let mut cfg = test_config();
        let sup = supplier(
            &mut cfg,
            vec![Protocol::ChatCompletions, Protocol::Responses],
        );
        crate::supplier::replace_discovered_models(
            cfg.supplier_mut(&sup.id).unwrap(),
            vec![
                "gpt-5".to_string(),
                "gpt-5-mini".to_string(),
                "gpt-5-skip".to_string(),
                "text-embedding-3-small".to_string(),
            ],
        );
        crate::supplier::update_model_defaults(
            &mut cfg,
            &sup.id,
            "gpt-5",
            crate::supplier::SupplierModelDefaultsInput {
                enabled: true,
                default_protocol: Some(Protocol::Responses),
                reasoning_effort: Some("high".to_string()),
                reasoning_efforts: Some(vec!["low".to_string(), "high".to_string()]),
                context_length: Some("400k".to_string()),
                compact_ratio: Some(85),
            },
        )
        .unwrap();

        let sb = add_supplier_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            SupplierBindingInput {
                supplier_id: sup.id.clone(),
                protocol: Protocol::Responses,
                reasoning_effort: Some("low".to_string()),
                context_length: Some("200k".to_string()),
                compact_ratio: Some(80),
                excluded_models: Some(vec!["gpt-5-skip".to_string()]),
                ..SupplierBindingInput::default()
            },
        )
        .unwrap();
        assert!(!sb.id.is_empty());

        // 重复绑定同一中转站应被拒绝
        assert!(matches!(
            add_supplier_binding(
                &mut cfg,
                AgentKind::Codex,
                Env::Wsl,
                SupplierBindingInput {
                    supplier_id: sup.id.clone(),
                    protocol: Protocol::Responses,
                    ..SupplierBindingInput::default()
                },
            ),
            Err(AgentError::DuplicateSupplierBinding(_))
        ));

        let routes = expand_slot_routes(&cfg, AgentKind::Codex, Env::Wsl, None);
        assert_eq!(routes.len(), 2);
        let r_gpt5 = routes.iter().find(|r| r.alias == "relay/gpt-5").unwrap();
        assert_eq!(r_gpt5.reasoning_effort.as_deref(), Some("high"));
        assert_eq!(r_gpt5.context_length.as_deref(), Some("400k"));
        assert_eq!(r_gpt5.compact_ratio, Some(85));
        let r_mini = routes
            .iter()
            .find(|r| r.alias == "relay/gpt-5-mini")
            .unwrap();
        assert_eq!(r_mini.reasoning_effort.as_deref(), Some("low"));
        assert_eq!(r_mini.context_length.as_deref(), Some("200k"));
        assert_eq!(r_mini.compact_ratio, Some(80));

        // 仅含整站绑定时也可设为默认别名并成功 connect_agent
        set_default_alias(&mut cfg, AgentKind::Codex, Env::Wsl, "relay/gpt-5-mini").unwrap();
        assert_eq!(
            default_route_alias(&cfg, AgentKind::Codex, Env::Wsl).as_deref(),
            Some("relay/gpt-5-mini")
        );
        connect_agent(&mut cfg, AgentKind::Codex, Env::Wsl, &working()).unwrap();
        assert!(cfg.agent(AgentKind::Codex).get(Env::Wsl).unwrap().connected);

        // 单模型同默认别名覆盖不重复；不同自定义别名共存
        add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            AgentConfigInput {
                alias: Some("relay/gpt-5".to_string()),
                reasoning_effort: Some("xhigh".to_string()),
                ..input(&sup.id, Protocol::Responses, "gpt-5")
            },
            false,
        )
        .unwrap();
        add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            AgentConfigInput {
                alias: Some("relay/gpt-5-fast".to_string()),
                reasoning_effort: Some("minimal".to_string()),
                ..input(&sup.id, Protocol::Responses, "gpt-5")
            },
            false,
        )
        .unwrap();

        let merged = expand_slot_routes(&cfg, AgentKind::Codex, Env::Wsl, None);
        assert_eq!(merged.len(), 3);
        let override_route = merged.iter().find(|r| r.alias == "relay/gpt-5").unwrap();
        assert!(!override_route.from_supplier_binding);
        assert_eq!(override_route.reasoning_effort.as_deref(), Some("xhigh"));
        assert_eq!(override_route.context_length.as_deref(), Some("400k"));
        assert!(merged.iter().any(|r| r.alias == "relay/gpt-5-fast"));

        // RouteTable 也应一致
        let table = crate::proxy::route_table::RouteTable::from_config(&cfg);
        assert_eq!(
            table
                .list(AgentKind::Codex, Env::Wsl, Protocol::Responses)
                .len(),
            3
        );
    }

    #[test]
    fn atomic_model_toggle_and_bulk_switches_work_cleanly() {
        let mut cfg = test_config();
        let mut sup_a = supplier(&mut cfg, vec![Protocol::Responses]);
        cfg.supplier_mut(&sup_a.id).unwrap().name = "RelayA".to_string();
        sup_a.name = "RelayA".to_string();
        crate::supplier::replace_discovered_models(
            cfg.supplier_mut(&sup_a.id).unwrap(),
            vec!["gpt-5".to_string(), "gpt-5-mini".to_string()],
        );
        let sup_b = supplier(&mut cfg, vec![Protocol::Responses]);
        cfg.supplier_mut(&sup_b.id).unwrap().name = "RelayB".to_string();
        crate::supplier::replace_discovered_models(
            cfg.supplier_mut(&sup_b.id).unwrap(),
            vec!["o3".to_string()],
        );

        // 首次单选 RelayA 的 gpt-5：应仅暴露 gpt-5，自动排除 gpt-5-mini
        toggle_agent_model(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            &sup_a.id,
            "gpt-5",
            true,
        )
        .unwrap();
        let routes = expand_slot_routes(&cfg, AgentKind::Codex, Env::Wsl, None);
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].alias, "relaya/gpt-5");
        assert_eq!(
            default_route_alias(&cfg, AgentKind::Codex, Env::Wsl).as_deref(),
            Some("relaya/gpt-5")
        );

        // 再勾选 gpt-5-mini：应暴露两条
        toggle_agent_model(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            &sup_a.id,
            "gpt-5-mini",
            true,
        )
        .unwrap();
        assert_eq!(
            expand_slot_routes(&cfg, AgentKind::Codex, Env::Wsl, None).len(),
            2
        );

        // 关掉默认模型 gpt-5：默认应自动回退至 gpt-5-mini
        toggle_agent_model(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            &sup_a.id,
            "gpt-5",
            false,
        )
        .unwrap();
        let routes = expand_slot_routes(&cfg, AgentKind::Codex, Env::Wsl, None);
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].alias, "relaya/gpt-5-mini");
        assert_eq!(
            default_route_alias(&cfg, AgentKind::Codex, Env::Wsl).as_deref(),
            Some("relaya/gpt-5-mini")
        );

        // 关掉最后一个模型：整站绑定应自动关闭且清空 excluded_models
        toggle_agent_model(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            &sup_a.id,
            "gpt-5-mini",
            false,
        )
        .unwrap();
        assert!(expand_slot_routes(&cfg, AgentKind::Codex, Env::Wsl, None).is_empty());
        let sb = &cfg
            .agent(AgentKind::Codex)
            .get(Env::Wsl)
            .unwrap()
            .supplier_bindings[0];
        assert!(!sb.enabled);
        assert!(sb.excluded_models.is_empty());

        // 从禁用态再次单选 gpt-5：只应暴露 gpt-5，不能把 gpt-5-mini 也打开
        toggle_agent_model(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            &sup_a.id,
            "gpt-5",
            true,
        )
        .unwrap();
        let routes = expand_slot_routes(&cfg, AgentKind::Codex, Env::Wsl, None);
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].real_model, "gpt-5");

        // 全部显示 -> 应同时启用 RelayA + RelayB 全部 3 个模型
        set_agent_all_models(&mut cfg, AgentKind::Codex, Env::Wsl, true).unwrap();
        assert_eq!(
            expand_slot_routes(&cfg, AgentKind::Codex, Env::Wsl, None).len(),
            3
        );

        // 关闭 RelayB 整站 -> 剩余 RelayA 的 2 个模型
        set_agent_supplier_models(&mut cfg, AgentKind::Codex, Env::Wsl, &sup_b.id, false).unwrap();
        assert_eq!(
            expand_slot_routes(&cfg, AgentKind::Codex, Env::Wsl, None).len(),
            2
        );

        // 全部隐藏 -> 0 条路由
        set_agent_all_models(&mut cfg, AgentKind::Codex, Env::Wsl, false).unwrap();
        assert!(expand_slot_routes(&cfg, AgentKind::Codex, Env::Wsl, None).is_empty());
    }

    struct StubAdapter {
        fail_apply: bool,
        applied: std::cell::Cell<usize>,
        disconnected: std::cell::Cell<usize>,
    }

    impl StubAdapter {
        fn new(fail_apply: bool) -> Self {
            Self {
                fail_apply,
                applied: std::cell::Cell::new(0),
                disconnected: std::cell::Cell::new(0),
            }
        }
    }

    impl AgentAdapter for StubAdapter {
        fn kind(&self) -> AgentKind {
            AgentKind::Codex
        }

        fn config_path(
            &self,
            _env: Env,
            _custom_dir: Option<&Path>,
        ) -> Result<PathBuf, crate::target::TargetError> {
            Ok(PathBuf::from("/tmp/stub/config.toml"))
        }

        fn apply_slot(
            &self,
            _slot: &crate::target::ProxySlotView,
            _custom_dir: Option<&Path>,
        ) -> Result<(), crate::target::TargetError> {
            if self.fail_apply {
                return Err(crate::target::TargetError::ParseError(
                    "模拟写盘失败".to_string(),
                ));
            }
            self.applied.set(self.applied.get() + 1);
            Ok(())
        }

        fn inspect_slot(
            &self,
            _expected: Option<&crate::target::ProxySlotView>,
            _custom_dir: Option<&Path>,
            _env: Env,
        ) -> (crate::detect::ManagedState, Option<String>, Vec<String>) {
            (crate::detect::ManagedState::Active, None, Vec::new())
        }

        fn preview_slot(
            &self,
            _slot: &crate::target::ProxySlotView,
            _custom_dir: Option<&Path>,
        ) -> Result<crate::target::ApplyPreview, crate::target::TargetError> {
            Ok(crate::target::ApplyPreview {
                files: Vec::new(),
                notes: Vec::new(),
            })
        }

        fn disconnect(
            &self,
            _custom_dir: Option<&Path>,
            _env: Env,
        ) -> Result<(), crate::target::TargetError> {
            self.disconnected.set(self.disconnected.get() + 1);
            Ok(())
        }
    }

    #[test]
    fn upsert_and_reset_route_override_preserves_default_and_restores_defaults() {
        let mut cfg = test_config();
        let mut sup = supplier(&mut cfg, vec![Protocol::Responses]);
        sup.name = "Relay".to_string();
        cfg.supplier_mut(&sup.id).unwrap().name = "Relay".to_string();
        crate::supplier::replace_discovered_models(
            cfg.supplier_mut(&sup.id).unwrap(),
            vec!["gpt-5".to_string(), "gpt-5-mini".to_string()],
        );
        cfg.supplier_mut(&sup.id).unwrap().models[0].reasoning_effort = Some("medium".to_string());
        cfg.supplier_mut(&sup.id).unwrap().models[0].context_length = Some("200k".to_string());

        toggle_agent_model(&mut cfg, AgentKind::Codex, Env::Wsl, &sup.id, "gpt-5", true).unwrap();
        toggle_agent_model(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            &sup.id,
            "gpt-5-mini",
            true,
        )
        .unwrap();
        assert_eq!(
            default_route_alias(&cfg, AgentKind::Codex, Env::Wsl).as_deref(),
            Some("relay/gpt-5")
        );

        let overridden = upsert_route_override(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            RouteOverrideInput {
                binding_id: None,
                supplier_id: sup.id.clone(),
                model: "gpt-5".to_string(),
                protocol: Some(Protocol::Responses),
                alias: None,
                key_id: None,
                reasoning_effort: Some("high".to_string()),
                supported_reasoning_efforts: None,
                context_length: Some("400k".to_string()),
                compact_ratio: Some(85),
                claude_behaves_as: None,
            },
        )
        .unwrap();
        let slot = cfg.agent(AgentKind::Codex).get(Env::Wsl).unwrap();
        assert_eq!(
            slot.default_binding_id.as_deref(),
            Some(overridden.id.as_str())
        );
        assert!(slot.default_alias.is_none());

        let routes = expand_slot_routes(&cfg, AgentKind::Codex, Env::Wsl, None);
        let gpt5 = routes.iter().find(|r| r.real_model == "gpt-5").unwrap();
        assert_eq!(gpt5.reasoning_effort.as_deref(), Some("high"));
        assert_eq!(gpt5.context_length.as_deref(), Some("400k"));
        assert_eq!(gpt5.compact_ratio, Some(85));

        reset_route_override(&mut cfg, AgentKind::Codex, Env::Wsl, &overridden.id).unwrap();
        let slot_after = cfg.agent(AgentKind::Codex).get(Env::Wsl).unwrap();
        assert!(slot_after.bindings.is_empty());
        assert_eq!(slot_after.default_alias.as_deref(), Some("relay/gpt-5"));
        let routes_after = expand_slot_routes(&cfg, AgentKind::Codex, Env::Wsl, None);
        let gpt5_after = routes_after
            .iter()
            .find(|r| r.real_model == "gpt-5")
            .unwrap();
        assert_eq!(gpt5_after.reasoning_effort.as_deref(), Some("medium"));
        assert_eq!(gpt5_after.context_length.as_deref(), Some("200k"));
    }

    #[test]
    fn update_slot_options_overrides_legacy_route_fields_in_slot_view() {
        let mut cfg = test_config();
        let sup = supplier(&mut cfg, vec![Protocol::Messages]);
        add_binding(
            &mut cfg,
            AgentKind::Claude,
            Env::Wsl,
            AgentConfigInput {
                supplier_id: sup.id.clone(),
                protocol: Protocol::Messages,
                model: "claude-sonnet-4-6".to_string(),
                claude_auth_mode: Some(ClaudeAuthMode::ApiKey),
                claude_models: Some(ClaudeModels {
                    opus: Some("legacy-opus".to_string()),
                    ..ClaudeModels::default()
                }),
                ..AgentConfigInput::default()
            },
            true,
        )
        .unwrap();

        update_slot_options(
            &mut cfg,
            AgentKind::Claude,
            Env::Wsl,
            AgentSlotOptionsInput {
                claude_auth_mode: Some(ClaudeAuthMode::AuthToken),
                claude_lock_effort_env: Some(true),
                claude_models: Some(ClaudeModels {
                    opus: Some("slot-opus".to_string()),
                    ..ClaudeModels::default()
                }),
                ..AgentSlotOptionsInput::default()
            },
        )
        .unwrap();

        let view = crate::target::build_slot_view(&cfg, AgentKind::Claude, Env::Wsl).unwrap();
        let def = view.default_route.unwrap();
        assert_eq!(def.claude_auth_mode, Some(ClaudeAuthMode::AuthToken));
        assert_eq!(def.claude_lock_effort_env, Some(true));
        assert_eq!(
            def.claude_models.and_then(|m| m.opus).as_deref(),
            Some("slot-opus")
        );
    }

    #[test]
    fn reconcile_slot_connection_auto_connects_and_auto_disconnects_cleanly() {
        let mut cfg = test_config();
        let sup = supplier(&mut cfg, vec![Protocol::Responses]);
        crate::supplier::replace_discovered_models(
            cfg.supplier_mut(&sup.id).unwrap(),
            vec!["gpt-5".to_string()],
        );

        toggle_agent_model(&mut cfg, AgentKind::Codex, Env::Wsl, &sup.id, "gpt-5", true).unwrap();

        // 写盘失败时不得置为 connected，且必须返回告警
        let failing = StubAdapter::new(true);
        let warn = reconcile_slot_connection_with_adapter(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            true,
            &failing,
        );
        assert_eq!(warn.len(), 1);
        assert!(!cfg.agent(AgentKind::Codex).get(Env::Wsl).unwrap().connected);

        // 0 -> 1 自动接入
        let ok = StubAdapter::new(false);
        let warn =
            reconcile_slot_connection_with_adapter(&mut cfg, AgentKind::Codex, Env::Wsl, true, &ok);
        assert!(warn.is_empty());
        assert_eq!(ok.applied.get(), 1);
        assert!(cfg.agent(AgentKind::Codex).get(Env::Wsl).unwrap().connected);

        // 1 -> 0 自动还原
        toggle_agent_model(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            &sup.id,
            "gpt-5",
            false,
        )
        .unwrap();
        let warn = reconcile_slot_connection_with_adapter(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            false,
            &ok,
        );
        assert!(warn.is_empty());
        assert_eq!(ok.disconnected.get(), 1);
        assert!(!cfg.agent(AgentKind::Codex).get(Env::Wsl).unwrap().connected);
    }

    #[test]
    fn antigravity_wire_mismatch_returns_specific_error() {
        let mut cfg = test_config();
        let sup = supplier(&mut cfg, vec![Protocol::ChatCompletions]);
        add_binding(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            input(&sup.id, Protocol::ChatCompletions, "deepseek-v4"),
            true,
        )
        .unwrap();
        set_antigravity_wire_protocol(&mut cfg, AgentKind::Antigravity, Env::Wsl, Protocol::Genai)
            .unwrap();

        let adapter = StubAdapter::new(false);
        assert!(matches!(
            connect_agent(&mut cfg, AgentKind::Antigravity, Env::Wsl, &adapter),
            Err(AgentError::NoMatchingWireProtocolRoutes {
                wire: "Google GenAI",
                mismatched: 1,
            })
        ));
        assert!(matches!(
            rewrite(&cfg, AgentKind::Antigravity, Env::Wsl, &adapter),
            Err(AgentError::NoMatchingWireProtocolRoutes {
                wire: "Google GenAI",
                mismatched: 1,
            })
        ));
        assert!(matches!(
            preview_slot(&cfg, AgentKind::Antigravity, Env::Wsl, &adapter),
            Err(AgentError::NoMatchingWireProtocolRoutes {
                wire: "Google GenAI",
                mismatched: 1,
            })
        ));
    }

    #[test]
    fn set_antigravity_wire_protocol_migrates_only_compatible_suppliers() {
        let mut cfg = test_config();
        let dual = supplier(&mut cfg, vec![Protocol::ChatCompletions, Protocol::Genai]);
        let chat_only = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "chat-only".to_string(),
                "https://chat.example.com/v1".to_string(),
                "sk-2".to_string(),
                None,
                Some(vec![Protocol::ChatCompletions]),
            ),
        )
        .unwrap();
        crate::supplier::replace_discovered_models(
            cfg.supplier_mut(&dual.id).unwrap(),
            vec!["gemini-2.5-pro".to_string()],
        );
        crate::supplier::replace_discovered_models(
            cfg.supplier_mut(&chat_only.id).unwrap(),
            vec!["deepseek-v4".to_string()],
        );

        toggle_agent_model(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            &dual.id,
            "gemini-2.5-pro",
            true,
        )
        .unwrap();
        add_binding(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            input(&dual.id, Protocol::ChatCompletions, "gemini-2.5-flash"),
            false,
        )
        .unwrap();
        add_binding(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            input(&chat_only.id, Protocol::ChatCompletions, "deepseek-v4"),
            false,
        )
        .unwrap();

        set_antigravity_wire_protocol(&mut cfg, AgentKind::Antigravity, Env::Wsl, Protocol::Genai)
            .unwrap();

        let slot = cfg.agent(AgentKind::Antigravity).get(Env::Wsl).unwrap();
        assert_eq!(slot.antigravity_wire_protocol, Some(Protocol::Genai));
        assert_eq!(
            slot.supplier_bindings
                .iter()
                .find(|sb| sb.supplier_id == dual.id)
                .unwrap()
                .protocol,
            Protocol::Genai
        );
        assert_eq!(
            slot.bindings
                .iter()
                .find(|b| b.supplier_id == dual.id)
                .unwrap()
                .protocol,
            Protocol::Genai
        );
        assert_eq!(
            slot.bindings
                .iter()
                .find(|b| b.supplier_id == chat_only.id)
                .unwrap()
                .protocol,
            Protocol::ChatCompletions
        );
    }

    #[test]
    fn toggle_agent_model_aligns_existing_supplier_binding_protocol() {
        let mut cfg = test_config();
        let dual = supplier(&mut cfg, vec![Protocol::ChatCompletions, Protocol::Genai]);
        crate::supplier::replace_discovered_models(
            cfg.supplier_mut(&dual.id).unwrap(),
            vec!["gemini-2.5-pro".to_string(), "gemini-2.5-flash".to_string()],
        );

        // 先按 ChatCompletions 创建整站绑定，再禁用它
        toggle_agent_model(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            &dual.id,
            "gemini-2.5-pro",
            true,
        )
        .unwrap();
        toggle_agent_model(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            &dual.id,
            "gemini-2.5-pro",
            false,
        )
        .unwrap();

        // 仅修改线协议字段而不迁移历史绑定，模拟旧配置状态
        cfg.agent_mut(AgentKind::Antigravity)
            .slot_mut(Env::Wsl)
            .antigravity_wire_protocol = Some(Protocol::Genai);

        toggle_agent_model(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            &dual.id,
            "gemini-2.5-flash",
            true,
        )
        .unwrap();

        let slot = cfg.agent(AgentKind::Antigravity).get(Env::Wsl).unwrap();
        assert_eq!(
            slot.supplier_bindings
                .iter()
                .find(|sb| sb.supplier_id == dual.id)
                .unwrap()
                .protocol,
            Protocol::Genai
        );
    }

    #[test]
    fn reconcile_warns_when_auto_connect_has_only_mismatched_wire_routes() {
        let mut cfg = test_config();
        let sup = supplier(&mut cfg, vec![Protocol::ChatCompletions]);
        add_binding(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            input(&sup.id, Protocol::ChatCompletions, "deepseek-v4"),
            true,
        )
        .unwrap();
        set_antigravity_wire_protocol(&mut cfg, AgentKind::Antigravity, Env::Wsl, Protocol::Genai)
            .unwrap();

        let adapter = StubAdapter::new(false);
        let warnings = reconcile_slot_connection_with_adapter(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            true,
            &adapter,
        );
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("Google GenAI"));
        assert!(warnings[0].contains("1 条其他协议路由"));
        assert!(
            !cfg.agent(AgentKind::Antigravity)
                .get(Env::Wsl)
                .unwrap()
                .connected
        );
    }

    #[test]
    fn toggle_agent_model_rejects_wire_and_model_protocol_mismatch_but_allows_disable() {
        let mut cfg = test_config();
        let chat_only = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "chat-only".to_string(),
                "https://chat.example.com/v1".to_string(),
                "sk-chat".to_string(),
                None,
                Some(vec![Protocol::ChatCompletions]),
            ),
        )
        .unwrap();
        crate::supplier::replace_discovered_models(
            cfg.supplier_mut(&chat_only.id).unwrap(),
            vec!["deepseek-v4".to_string()],
        );
        let dual = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "dual".to_string(),
                "https://dual.example.com/v1".to_string(),
                "sk-dual".to_string(),
                None,
                Some(vec![Protocol::ChatCompletions, Protocol::Genai]),
            ),
        )
        .unwrap();
        crate::supplier::replace_discovered_models(
            cfg.supplier_mut(&dual.id).unwrap(),
            vec!["chat-pinned".to_string(), "flex-model".to_string()],
        );
        cfg.supplier_mut(&dual.id)
            .unwrap()
            .models
            .iter_mut()
            .find(|m| m.model == "chat-pinned")
            .unwrap()
            .default_protocol = Some(Protocol::ChatCompletions);

        // 先在 ChatCompletions 下启用 chat-only，再切换到 Genai
        toggle_agent_model(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            &chat_only.id,
            "deepseek-v4",
            true,
        )
        .unwrap();
        set_antigravity_wire_protocol(&mut cfg, AgentKind::Antigravity, Env::Wsl, Protocol::Genai)
            .unwrap();

        // 不兼容中转站开启应报错
        assert!(matches!(
            toggle_agent_model(
                &mut cfg,
                AgentKind::Antigravity,
                Env::Wsl,
                &chat_only.id,
                "deepseek-v4",
                true,
            ),
            Err(AgentError::WireProtocolMismatch {
                wire: "Google GenAI",
                ..
            })
        ));
        // 双协议中转站下显式指定 default_protocol = ChatCompletions 的模型应报错
        assert!(matches!(
            toggle_agent_model(
                &mut cfg,
                AgentKind::Antigravity,
                Env::Wsl,
                &dual.id,
                "chat-pinned",
                true,
            ),
            Err(AgentError::ModelProtocolIncompatible { .. })
        ));
        // 未指定 default_protocol 的模型应正常放行
        toggle_agent_model(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            &dual.id,
            "flex-model",
            true,
        )
        .unwrap();
        // 关闭历史不匹配绑定不得被拦截
        toggle_agent_model(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            &chat_only.id,
            "deepseek-v4",
            false,
        )
        .unwrap();
    }

    #[test]
    fn set_agent_supplier_and_all_models_skip_incompatible_wire_and_model_defaults() {
        let mut cfg = test_config();
        let chat_only = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "chat-only".to_string(),
                "https://chat.example.com/v1".to_string(),
                "sk-chat".to_string(),
                None,
                Some(vec![Protocol::ChatCompletions]),
            ),
        )
        .unwrap();
        crate::supplier::replace_discovered_models(
            cfg.supplier_mut(&chat_only.id).unwrap(),
            vec!["deepseek-v4".to_string()],
        );
        let dual = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "dual".to_string(),
                "https://dual.example.com/v1".to_string(),
                "sk-dual".to_string(),
                None,
                Some(vec![Protocol::ChatCompletions, Protocol::Genai]),
            ),
        )
        .unwrap();
        crate::supplier::replace_discovered_models(
            cfg.supplier_mut(&dual.id).unwrap(),
            vec!["chat-pinned".to_string(), "gemini-ok".to_string()],
        );
        cfg.supplier_mut(&dual.id)
            .unwrap()
            .models
            .iter_mut()
            .find(|m| m.model == "chat-pinned")
            .unwrap()
            .default_protocol = Some(Protocol::ChatCompletions);

        set_antigravity_wire_protocol(&mut cfg, AgentKind::Antigravity, Env::Wsl, Protocol::Genai)
            .unwrap();

        assert!(matches!(
            set_agent_supplier_models(&mut cfg, AgentKind::Antigravity, Env::Wsl, &chat_only.id, true),
            Err(AgentError::WireProtocolMismatch { .. })
        ));

        set_agent_all_models(&mut cfg, AgentKind::Antigravity, Env::Wsl, true).unwrap();
        let routes = expand_slot_routes(&cfg, AgentKind::Antigravity, Env::Wsl, None);
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].real_model, "gemini-ok");
    }

    #[test]
    fn add_binding_and_override_enforce_active_antigravity_wire_protocol() {
        let mut cfg = test_config();
        let dual = supplier(&mut cfg, vec![Protocol::ChatCompletions, Protocol::Genai]);
        set_antigravity_wire_protocol(&mut cfg, AgentKind::Antigravity, Env::Wsl, Protocol::Genai)
            .unwrap();

        assert!(matches!(
            add_binding(
                &mut cfg,
                AgentKind::Antigravity,
                Env::Wsl,
                input(&dual.id, Protocol::ChatCompletions, "gemini-2.5-flash"),
                true,
            ),
            Err(AgentError::WireProtocolMismatch {
                wire: "Google GenAI",
                protocol: "OpenAI Chat",
            })
        ));
        add_binding(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            input(&dual.id, Protocol::Genai, "gemini-2.5-flash"),
            true,
        )
        .unwrap();
        assert!(matches!(
            upsert_route_override(
                &mut cfg,
                AgentKind::Antigravity,
                Env::Wsl,
                RouteOverrideInput {
                    binding_id: None,
                    supplier_id: dual.id.clone(),
                    model: "gemini-2.5-flash".to_string(),
                    protocol: Some(Protocol::ChatCompletions),
                    alias: None,
                    key_id: None,
                    reasoning_effort: None,
                    supported_reasoning_efforts: None,
                    context_length: None,
                    compact_ratio: None,
                    claude_behaves_as: None,
                },
            ),
            Err(AgentError::WireProtocolMismatch {
                wire: "Google GenAI",
                protocol: "OpenAI Chat",
            })
        ));
    }

    #[test]
    fn expand_slot_routes_does_not_fallback_incompatible_model_default_protocol() {
        let mut cfg = test_config();
        let multi = supplier(&mut cfg, vec![Protocol::ChatCompletions, Protocol::Responses]);
        crate::supplier::replace_discovered_models(
            cfg.supplier_mut(&multi.id).unwrap(),
            vec!["chat-only-model".to_string(), "responses-model".to_string()],
        );
        cfg.supplier_mut(&multi.id)
            .unwrap()
            .models
            .iter_mut()
            .find(|m| m.model == "chat-only-model")
            .unwrap()
            .default_protocol = Some(Protocol::ChatCompletions);

        add_supplier_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            SupplierBindingInput {
                supplier_id: multi.id.clone(),
                protocol: Protocol::Responses,
                ..SupplierBindingInput::default()
            },
        )
        .unwrap();

        let routes = expand_slot_routes(&cfg, AgentKind::Codex, Env::Wsl, None);
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].real_model, "responses-model");
    }
}
