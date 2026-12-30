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
    Grok,
    #[serde(rename = "opencode")]
    OpenCode,
    Agy,
    Antigravity,
}

impl AgentKind {
    pub const ALL: [AgentKind; 6] = [
        AgentKind::Codex,
        AgentKind::Claude,
        AgentKind::Grok,
        AgentKind::OpenCode,
        AgentKind::Agy,
        AgentKind::Antigravity,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            AgentKind::Codex => "codex",
            AgentKind::Claude => "claude",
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
            AgentKind::Grok => "Grok CLI",
            AgentKind::OpenCode => "OpenCode",
            AgentKind::Agy => "Antigravity CLI",
            AgentKind::Antigravity => "Antigravity",
        }
    }

    pub fn binary_name(self) -> &'static str {
        match self {
            AgentKind::Codex => "codex",
            AgentKind::Claude => "claude",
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
            AgentKind::Claude => vec!["low", "medium", "high", "xhigh", "max"],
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
            AgentKind::Claude => Protocol::Messages,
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

/// 一个 `(工具, 环境)` 下保存的代理路由集合与本机接入状态。
/// `None` 表示该环境还没配置。
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct AgentSlot {
    /// 本机是否已接入 CXC 本地代理（不参与 Gist 云端同步）。
    #[serde(default)]
    pub connected: bool,
    /// 默认选中的绑定 id。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_binding_id: Option<String>,
    /// 仅 Antigravity / agy 槽位使用：限制为 `ChatCompletions` 或 `Genai`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub antigravity_wire_protocol: Option<Protocol>,
    #[serde(default)]
    pub bindings: Vec<AgentConfig>,
}

impl AgentSlot {
    pub fn binding(&self, id: &str) -> Option<&AgentConfig> {
        self.bindings.iter().find(|binding| binding.id == id)
    }

    pub fn binding_mut(&mut self, id: &str) -> Option<&mut AgentConfig> {
        self.bindings.iter_mut().find(|binding| binding.id == id)
    }

    /// 默认启用绑定：优先 `default_binding_id` 指向的启用项，否则回退第一个启用项。
    pub fn default_binding(&self) -> Option<&AgentConfig> {
        self.default_binding_id
            .as_deref()
            .and_then(|id| self.binding(id))
            .filter(|b| b.enabled)
            .or_else(|| self.bindings.iter().find(|b| b.enabled))
    }

    /// 兼容过渡别名（Task 6 全面切换代理槽位视图后清理）。
    pub fn active_binding(&self) -> Option<&AgentConfig> {
        self.default_binding()
    }

    pub fn is_default(&self, id: &str) -> bool {
        self.default_binding_id.as_deref() == Some(id)
    }

    pub fn is_active(&self, id: &str) -> bool {
        self.is_default(id)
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
    #[error("这条绑定正在使用中，请先启用别的绑定再删除")]
    ActiveBinding,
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

/// 校验模型别名：非空、≤ 128 字符、禁止空白、`#`、`:`。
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
    if alias.contains('#') || alias.contains(':') {
        return Err(AgentError::InvalidAlias("别名不能包含 # 或 :".to_string()));
    }
    if alias.starts_with('/') || alias.ends_with('/') {
        return Err(AgentError::InvalidAlias(
            "别名不能以 / 开头或结尾".to_string(),
        ));
    }
    if alias.matches('/').count() > 1 {
        return Err(AgentError::InvalidAlias(
            "别名最多允许包含一个 /".to_string(),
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
    let mut config = normalize_config(cfg, kind, input)?;
    config.id = new_id();
    Ok(config)
}

/// 新增绑定。`activate` 为真时同时写入目标文件并设为使用中。
pub fn add_binding(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    input: AgentConfigInput,
    activate: bool,
    adapter: &dyn AgentAdapter,
) -> Result<AgentConfig, AgentError> {
    let explicit_alias = input.alias.as_deref().is_some_and(|a| !a.trim().is_empty());
    let mut binding = build_binding(cfg, kind, input)?;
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

    if activate {
        apply_binding(cfg, kind, env, &binding, adapter)?;
    }

    let slot = cfg.agent_mut(kind).slot_mut(env);
    slot.bindings.push(binding.clone());
    if activate {
        slot.default_binding_id = Some(binding.id.clone());
        slot.connected = true;
    }
    Ok(binding)
}

/// 编辑绑定。改的是使用中的那条时，保存后按新参数重写目标文件。
pub fn edit_binding(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    id: &str,
    input: AgentConfigInput,
    adapter: &dyn AgentAdapter,
) -> Result<AgentConfig, AgentError> {
    let explicit_alias = input.alias.as_deref().is_some_and(|a| !a.trim().is_empty());
    let mut updated = normalize_config(cfg, kind, input)?;
    updated.id = id.to_string();

    let (is_active, existing_others) = match cfg.agent(kind).get(env) {
        Some(slot) => (
            slot.is_active(id),
            slot.bindings
                .iter()
                .filter(|b| b.id != id)
                .map(|b| b.alias.clone())
                .collect::<Vec<_>>(),
        ),
        None => (false, Vec::new()),
    };
    let existing_refs: Vec<&str> = existing_others.iter().map(String::as_str).collect();
    if explicit_alias {
        if existing_refs.contains(&updated.alias.as_str()) {
            return Err(AgentError::DuplicateAlias(updated.alias));
        }
    } else {
        updated.alias =
            ensure_unique_alias(&updated.alias, &existing_refs, updated.key_id.as_deref());
    }

    if is_active {
        apply_binding(cfg, kind, env, &updated, adapter)?;
    }

    let slot = cfg
        .agent_mut(kind)
        .get_mut(env)
        .ok_or(AgentError::NotConfigured)?;
    let target = slot
        .binding_mut(id)
        .ok_or_else(|| AgentError::BindingNotFound(id.to_string()))?;
    *target = updated.clone();
    Ok(updated)
}

/// 删除绑定。使用中的绑定不能直接删。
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
    if slot.is_active(id) {
        return Err(AgentError::ActiveBinding);
    }
    let before = slot.bindings.len();
    slot.bindings.retain(|binding| binding.id != id);
    if slot.bindings.len() == before {
        return Err(AgentError::BindingNotFound(id.to_string()));
    }
    Ok(())
}

/// 启用一条绑定：先写目标文件，成功后再记为使用中。
pub fn activate_binding(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    id: &str,
    adapter: &dyn AgentAdapter,
) -> Result<(), AgentError> {
    let binding = cfg
        .agent(kind)
        .get(env)
        .and_then(|slot| slot.binding(id))
        .cloned()
        .ok_or_else(|| AgentError::BindingNotFound(id.to_string()))?;

    apply_binding(cfg, kind, env, &binding, adapter)?;

    cfg.agent_mut(kind)
        .get_mut(env)
        .expect("slot exists after apply")
        .default_binding_id = Some(id.to_string());
    Ok(())
}

/// 按当前使用中的绑定重新写入目标工具。
pub fn rewrite(
    cfg: &Config,
    kind: AgentKind,
    env: Env,
    adapter: &dyn AgentAdapter,
) -> Result<(), AgentError> {
    let binding = cfg
        .agent(kind)
        .get(env)
        .and_then(AgentSlot::active_binding)
        .ok_or(AgentError::NotConfigured)?;
    apply_binding(cfg, kind, env, binding, adapter)
}

/// 断开 CXC 对目标工具的接管：精准移除 CXC 注入的配置字段，并置 `slot.connected = false`。
pub fn disconnect_agent(
    cfg: &mut Config,
    kind: AgentKind,
    env: Env,
    adapter: &dyn AgentAdapter,
) -> Result<(), AgentError> {
    adapter
        .disconnect(None, env)
        .map_err(|error| AgentError::Write(error.to_string()))?;
    if let Some(slot) = cfg.agent_mut(kind).get_mut(env) {
        slot.connected = false;
    }
    match kind {
        AgentKind::Agy => {
            if let Some(slot) = cfg.agent_mut(AgentKind::Antigravity).get_mut(env) {
                slot.connected = false;
            }
        }
        AgentKind::Antigravity => {
            if let Some(slot) = cfg.agent_mut(AgentKind::Agy).get_mut(env) {
                slot.connected = false;
            }
        }
        _ => {}
    }
    Ok(())
}

/// 生成某条绑定写入目标文件后的脱敏预览。
pub fn preview_binding(
    cfg: &Config,
    kind: AgentKind,
    env: Env,
    id: &str,
    adapter: &dyn AgentAdapter,
) -> Result<crate::target::ApplyPreview, AgentError> {
    let binding = cfg
        .agent(kind)
        .get(env)
        .and_then(|slot| slot.binding(id))
        .ok_or_else(|| AgentError::BindingNotFound(id.to_string()))?;
    let supplier = cfg
        .supplier(&binding.supplier_id)
        .ok_or_else(|| AgentError::SupplierNotFound(binding.supplier_id.clone()))?;
    validate_protocol(kind, supplier, binding.protocol)?;
    let key = crate::supplier::effective_key(supplier, binding.key_id.as_deref())
        .ok_or(AgentError::NoKey)?;
    adapter
        .preview_apply(supplier, key, binding, None, env)
        .map_err(|error| AgentError::Write(error.to_string()))
}

fn apply_binding(
    cfg: &Config,
    kind: AgentKind,
    env: Env,
    binding: &AgentConfig,
    adapter: &dyn AgentAdapter,
) -> Result<(), AgentError> {
    let supplier = cfg
        .supplier(&binding.supplier_id)
        .ok_or_else(|| AgentError::SupplierNotFound(binding.supplier_id.clone()))?;
    validate_protocol(kind, supplier, binding.protocol)?;
    let key = crate::supplier::effective_key(supplier, binding.key_id.as_deref())
        .ok_or(AgentError::NoKey)?;
    adapter
        .apply(supplier, key, binding, None, env)
        .map_err(|error| AgentError::Write(error.to_string()))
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
    input: AgentConfigInput,
) -> Result<AgentConfig, AgentError> {
    let supplier = cfg
        .supplier(&input.supplier_id)
        .ok_or_else(|| AgentError::SupplierNotFound(input.supplier_id.clone()))?;
    validate_protocol(kind, supplier, input.protocol)?;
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
            .filter(|length| kind != AgentKind::Claude || length == "1m")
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
    let claude_behaves_as = if kind == AgentKind::Claude {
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

fn normalize_optional(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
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
    use crate::supplier::{SupplierInput, add_supplier};
    use std::path::{Path, PathBuf};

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

        fn apply(
            &self,
            _supplier: &Supplier,
            _account: &crate::supplier::SupplierKey,
            _config: &AgentConfig,
            _custom_dir: Option<&Path>,
            _env: Env,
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

        fn inspect_state(
            &self,
            expected: Option<(&Supplier, &AgentConfig)>,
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

        fn preview_apply(
            &self,
            _supplier: &Supplier,
            _account: &crate::supplier::SupplierKey,
            _config: &AgentConfig,
            _custom_dir: Option<&Path>,
            _env: Env,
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
    fn add_binding_normalizes_settings() {
        let mut cfg = Config::default();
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
            &working(),
        )
        .unwrap();
        assert_eq!(binding.reasoning_effort.as_deref(), Some("high"));
        assert_eq!(binding.plan_reasoning_effort, None);
        assert_eq!(binding.context_length.as_deref(), Some("200k"));
        assert_eq!(binding.compact_ratio, Some(80));
        assert!(!binding.id.is_empty());

        let slot = cfg.agent(AgentKind::Codex).get(Env::Wsl).unwrap();
        assert_eq!(slot.bindings.len(), 1);
        assert!(slot.default_binding_id.is_none());
        assert!(!slot.connected);
        assert_eq!(binding.alias, "relay/gpt-5");
        assert!(binding.enabled);
    }

    #[test]
    fn add_binding_can_activate() {
        let mut cfg = Config::default();
        let supplier = supplier(&mut cfg, vec![Protocol::Responses]);
        let binding = add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            input(&supplier.id, Protocol::Responses, "gpt-5"),
            true,
            &working(),
        )
        .unwrap();
        let slot = cfg.agent(AgentKind::Codex).get(Env::Wsl).unwrap();
        assert_eq!(
            slot.default_binding_id.as_deref(),
            Some(binding.id.as_str())
        );
        assert!(slot.connected);
    }

    #[test]
    fn environments_are_independent() {
        let mut cfg = Config::default();
        let supplier = supplier(&mut cfg, vec![Protocol::Responses]);
        add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            input(&supplier.id, Protocol::Responses, "gpt-5"),
            true,
            &working(),
        )
        .unwrap();
        add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Windows,
            input(&supplier.id, Protocol::Responses, "gpt-5-mini"),
            true,
            &working(),
        )
        .unwrap();

        let wsl = cfg.agent(AgentKind::Codex).get(Env::Wsl).unwrap();
        let windows = cfg.agent(AgentKind::Codex).get(Env::Windows).unwrap();
        assert_eq!(wsl.active_binding().unwrap().model, "gpt-5");
        assert_eq!(windows.active_binding().unwrap().model, "gpt-5-mini");
    }

    #[test]
    fn activate_switches_active_binding() {
        let mut cfg = Config::default();
        let supplier = supplier(&mut cfg, vec![Protocol::Responses]);
        let first = add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            input(&supplier.id, Protocol::Responses, "gpt-5"),
            true,
            &working(),
        )
        .unwrap();
        let second = add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            input(&supplier.id, Protocol::Responses, "gpt-5-mini"),
            false,
            &working(),
        )
        .unwrap();

        activate_binding(&mut cfg, AgentKind::Codex, Env::Wsl, &second.id, &working()).unwrap();
        let slot = cfg.agent(AgentKind::Codex).get(Env::Wsl).unwrap();
        assert_eq!(slot.default_binding_id.as_deref(), Some(second.id.as_str()));
        assert_ne!(slot.default_binding_id.as_deref(), Some(first.id.as_str()));
    }

    #[test]
    fn failed_write_keeps_config_untouched() {
        let mut cfg = Config::default();
        let supplier = supplier(&mut cfg, vec![Protocol::Responses]);
        let failing = FakeAdapter { fail: true };
        assert!(
            add_binding(
                &mut cfg,
                AgentKind::Codex,
                Env::Wsl,
                input(&supplier.id, Protocol::Responses, "gpt-5"),
                true,
                &failing,
            )
            .is_err()
        );
        assert!(cfg.agent(AgentKind::Codex).get(Env::Wsl).is_none());
    }

    #[test]
    fn active_binding_cannot_be_deleted() {
        let mut cfg = Config::default();
        let supplier = supplier(&mut cfg, vec![Protocol::Responses]);
        let binding = add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            input(&supplier.id, Protocol::Responses, "gpt-5"),
            true,
            &working(),
        )
        .unwrap();
        assert!(matches!(
            delete_binding(&mut cfg, AgentKind::Codex, Env::Wsl, &binding.id),
            Err(AgentError::ActiveBinding)
        ));
    }

    #[test]
    fn deleting_inactive_binding_works() {
        let mut cfg = Config::default();
        let supplier = supplier(&mut cfg, vec![Protocol::Responses]);
        add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            input(&supplier.id, Protocol::Responses, "gpt-5"),
            true,
            &working(),
        )
        .unwrap();
        let extra = add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            input(&supplier.id, Protocol::Responses, "gpt-5-mini"),
            false,
            &working(),
        )
        .unwrap();
        delete_binding(&mut cfg, AgentKind::Codex, Env::Wsl, &extra.id).unwrap();
        assert_eq!(
            cfg.agent(AgentKind::Codex)
                .get(Env::Wsl)
                .unwrap()
                .bindings
                .len(),
            1
        );
    }

    #[test]
    fn editing_active_binding_rewrites_and_keeps_id() {
        let mut cfg = Config::default();
        let supplier = supplier(&mut cfg, vec![Protocol::Responses]);
        let binding = add_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            input(&supplier.id, Protocol::Responses, "gpt-5"),
            true,
            &working(),
        )
        .unwrap();

        let updated = edit_binding(
            &mut cfg,
            AgentKind::Codex,
            Env::Wsl,
            &binding.id,
            input(&supplier.id, Protocol::Responses, "gpt-5-mini"),
            &working(),
        )
        .unwrap();
        assert_eq!(updated.id, binding.id);
        assert_eq!(updated.model, "gpt-5-mini");
        assert_eq!(
            cfg.agent(AgentKind::Codex)
                .get(Env::Wsl)
                .unwrap()
                .active_binding()
                .unwrap()
                .model,
            "gpt-5-mini"
        );
    }

    #[test]
    fn claude_only_accepts_messages_and_1m() {
        let mut cfg = Config::default();
        let supplier = supplier(&mut cfg, vec![Protocol::Messages, Protocol::Responses]);
        assert!(matches!(
            add_binding(
                &mut cfg,
                AgentKind::Claude,
                Env::Wsl,
                input(&supplier.id, Protocol::Responses, "claude"),
                false,
                &working(),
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
            &working(),
        )
        .unwrap();
        assert_eq!(binding.context_length, None);
    }

    #[test]
    fn binding_requires_supplier_protocol() {
        let mut cfg = Config::default();
        let supplier = supplier(&mut cfg, vec![Protocol::ChatCompletions]);
        assert!(matches!(
            add_binding(
                &mut cfg,
                AgentKind::Codex,
                Env::Wsl,
                input(&supplier.id, Protocol::Responses, "gpt-5"),
                false,
                &working(),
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
    fn disconnect_shared_agy_clears_antigravity_connected() {
        let mut cfg = Config::default();
        let sup = supplier(&mut cfg, vec![Protocol::Genai]);
        let ok = FakeAdapter { fail: false };

        let agy_b = add_binding(
            &mut cfg,
            AgentKind::Agy,
            Env::Wsl,
            input(&sup.id, Protocol::Genai, "gemini-4-neon"),
            true,
            &ok,
        )
        .unwrap();
        add_binding(
            &mut cfg,
            AgentKind::Antigravity,
            Env::Wsl,
            input(&sup.id, Protocol::Genai, "gemini-4-neon"),
            true,
            &ok,
        )
        .unwrap();
        assert!(
            cfg.agent(AgentKind::Antigravity)
                .get(Env::Wsl)
                .unwrap()
                .connected
        );
        assert_eq!(
            cfg.agent(AgentKind::Agy)
                .get(Env::Wsl)
                .unwrap()
                .default_binding_id
                .as_deref(),
            Some(agy_b.id.as_str())
        );

        disconnect_agent(&mut cfg, AgentKind::Agy, Env::Wsl, &ok).unwrap();
        assert!(!cfg.agent(AgentKind::Agy).get(Env::Wsl).unwrap().connected);
        assert!(
            !cfg.agent(AgentKind::Antigravity)
                .get(Env::Wsl)
                .unwrap()
                .connected
        );
    }

    #[test]
    fn alias_validation_and_uniqueness() {
        let mut cfg = Config::default();
        let sup = supplier(&mut cfg, vec![Protocol::Responses]);
        assert_eq!(default_alias(&sup, "gpt-5.4"), "relay/gpt-5.4");
        assert_eq!(
            validate_alias("relay-a/gpt-5.4").unwrap(),
            "relay-a/gpt-5.4"
        );
        assert_eq!(validate_alias("relay@gpt-5.4").unwrap(), "relay@gpt-5.4");
        assert!(validate_alias("").is_err());
        assert!(validate_alias("a b").is_err());
        assert!(validate_alias("a#b").is_err());
        assert!(validate_alias("a:b").is_err());
        assert!(validate_alias("a/b/c").is_err());
        assert!(validate_alias("/gpt-5").is_err());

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
}
