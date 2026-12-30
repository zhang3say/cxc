pub mod agy;
pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod grok;
pub mod opencode;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use thiserror::Error;
use url::Url;

use crate::agent::{AgentConfig, AgentKind, ClaudeAuthMode, ClaudeModels, GrokWebSearch};
use crate::config::{Config, Env};
use crate::detect::{ConfigSource, ManagedState};
use crate::protocol::Protocol;
use crate::supplier::{Supplier, SupplierKey};

#[derive(Error, Debug)]
pub enum TargetError {
    #[error("读取配置文件失败 {path}: {source}")]
    ReadError {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("解析配置失败: {0}")]
    ParseError(String),
    #[error("序列化配置失败: {0}")]
    SerializeError(String),
    #[error("写入配置文件失败 {path}: {source}")]
    WriteError {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("找不到用户家目录")]
    NoHomeDir,
    #[error("找不到 {agent} 在 {env} 环境下的配置目录：{path}")]
    ConfigDirNotFound {
        agent: &'static str,
        env: &'static str,
        path: String,
    },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PreviewChange {
    pub key: String,
    pub value: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PreviewFile {
    pub path: String,
    pub exists: bool,
    pub changes: Vec<PreviewChange>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ApplyPreview {
    pub files: Vec<PreviewFile>,
    pub notes: Vec<String>,
}

/// 单条暴露给 Agent 配置文件的代理路由视图（绝不含真实上游 API Key）。
#[derive(Debug, Clone, PartialEq)]
pub struct ProxyRouteView {
    pub binding_id: String,
    pub alias: String,
    pub display_name: String,
    pub protocol: Protocol,
    pub reasoning_effort: Option<String>,
    pub plan_reasoning_effort: Option<String>,
    pub context_tokens: Option<u64>,
    pub compact_ratio: Option<u8>,
    pub compact_token_limit: Option<u64>,
    pub claude_models: Option<ClaudeModels>,
    pub claude_lock_effort_env: Option<bool>,
    pub claude_auth_mode: Option<ClaudeAuthMode>,
    pub claude_behaves_as: Option<String>,
    pub grok_web_search: Option<GrokWebSearch>,
}

/// 单个 `(Agent, Env)` 槽位写入本地代理配置所需的完整视图。
#[derive(Debug, Clone, PartialEq)]
pub struct ProxySlotView {
    pub kind: AgentKind,
    pub env: Env,
    pub port: u16,
    pub token: String,
    pub default_route: Option<ProxyRouteView>,
    /// 仅包含 `enabled == true` 且配置有效的路由。
    pub routes: Vec<ProxyRouteView>,
    /// 仅 Antigravity / agy 槽位使用。
    pub antigravity_wire_protocol: Option<Protocol>,
}

impl ProxySlotView {
    pub fn codex_base_url(&self) -> String {
        format!("http://127.0.0.1:{}/a/codex/{}/v1", self.port, self.env.as_str())
    }

    pub fn codex_catalog_url(&self) -> String {
        format!("{}/models", self.codex_base_url())
    }

    pub fn claude_base_url(&self) -> String {
        format!("http://127.0.0.1:{}/a/claude/{}", self.port, self.env.as_str())
    }

    pub fn protocol_base_url(&self, protocol: Protocol) -> String {
        let agent = self.kind.as_str();
        let env = self.env.as_str();
        match protocol {
            Protocol::ChatCompletions => {
                format!("http://127.0.0.1:{}/a/{agent}/{env}/chat/v1", self.port)
            }
            Protocol::Responses => {
                format!("http://127.0.0.1:{}/a/{agent}/{env}/responses/v1", self.port)
            }
            Protocol::Messages => {
                format!("http://127.0.0.1:{}/a/{agent}/{env}/anthropic", self.port)
            }
            Protocol::Genai => {
                format!("http://127.0.0.1:{}/a/{agent}/{env}/genai/v1beta", self.port)
            }
        }
    }

    pub fn antigravity_gateway_url(&self, wire: Protocol) -> String {
        let env = self.env.as_str();
        match wire {
            Protocol::Genai => format!("http://127.0.0.1:{}/a/antigravity/{env}/genai", self.port),
            _ => format!("http://127.0.0.1:{}/a/antigravity/{env}/openai/v1", self.port),
        }
    }
}

fn route_view_from_binding(cfg: &Config, binding: &AgentConfig) -> Option<ProxyRouteView> {
    if !binding.enabled {
        return None;
    }
    let supplier = cfg.supplier(&binding.supplier_id)?;
    crate::supplier::effective_key(supplier, binding.key_id.as_deref())?;
    let alias = if binding.alias.trim().is_empty() {
        crate::agent::default_alias(supplier, &binding.model)
    } else {
        binding.alias.trim().to_string()
    };
    Some(ProxyRouteView {
        binding_id: binding.id.clone(),
        alias,
        display_name: format!("{} ({})", binding.model.trim(), supplier.name.trim()),
        protocol: binding.protocol,
        reasoning_effort: binding.reasoning_effort_level().map(str::to_string),
        plan_reasoning_effort: binding.plan_reasoning_effort_level().map(str::to_string),
        context_tokens: binding.context_tokens(),
        compact_ratio: binding.compact_ratio_percent(),
        compact_token_limit: binding.compact_token_limit(),
        claude_models: binding.claude_models.clone(),
        claude_lock_effort_env: binding.claude_lock_effort_env,
        claude_auth_mode: binding.claude_auth_mode,
        claude_behaves_as: binding.claude_behaves_as.clone(),
        grok_web_search: binding.grok_web_search.clone(),
    })
}

/// 从完整配置构建某个 `(Agent, Env)` 槽位的代理视图。
/// 对于 Antigravity / `agy`，会按共享线协议合并同环境两者的启用模型，避免互相覆盖。
pub fn build_slot_view(cfg: &Config, kind: AgentKind, env: Env) -> Result<ProxySlotView, TargetError> {
    let token = cfg.proxy.token.trim().to_string();
    if token.is_empty() {
        return Err(TargetError::ParseError(
            "本地代理访问令牌尚未初始化，请重新保存或重置令牌".to_string(),
        ));
    }
    let port = if cfg.proxy.port == 0 {
        crate::config::DEFAULT_PROXY_PORT
    } else {
        cfg.proxy.port
    };

    if matches!(kind, AgentKind::Antigravity | AgentKind::Agy) {
        let wire = crate::proxy::route_table::resolve_antigravity_wire_protocol(cfg, env);
        let mut routes = Vec::new();
        let mut push_from = |k: AgentKind| {
            if let Some(slot) = cfg.agent(k).get(env) {
                for binding in &slot.bindings {
                    if binding.protocol != wire {
                        continue;
                    }
                    if let Some(view) = route_view_from_binding(cfg, binding)
                        && !routes.iter().any(|r: &ProxyRouteView| r.alias == view.alias)
                    {
                        routes.push(view);
                    }
                }
            }
        };
        push_from(kind);
        let partner = if kind == AgentKind::Antigravity {
            AgentKind::Agy
        } else {
            AgentKind::Antigravity
        };
        if cfg
            .agent(partner)
            .get(env)
            .is_some_and(|slot| slot.connected)
        {
            push_from(partner);
        }

        let default_route = cfg
            .agent(kind)
            .get(env)
            .and_then(|slot| slot.default_binding_id.as_deref())
            .and_then(|id| routes.iter().find(|r| r.binding_id == id).cloned())
            .or_else(|| routes.first().cloned());

        return Ok(ProxySlotView {
            kind,
            env,
            port,
            token,
            default_route,
            routes,
            antigravity_wire_protocol: Some(wire),
        });
    }

    let slot = cfg.agent(kind).get(env);
    let routes: Vec<ProxyRouteView> = slot
        .map(|s| {
            s.bindings
                .iter()
                .filter_map(|b| route_view_from_binding(cfg, b))
                .collect()
        })
        .unwrap_or_default();
    let default_route = slot
        .and_then(|s| s.default_binding_id.as_deref())
        .and_then(|id| routes.iter().find(|r| r.binding_id == id).cloned())
        .or_else(|| routes.first().cloned());

    Ok(ProxySlotView {
        kind,
        env,
        port,
        token,
        default_route,
        routes,
        antigravity_wire_protocol: None,
    })
}

pub trait AgentAdapter {
    fn kind(&self) -> AgentKind;
    fn config_path(&self, env: Env, custom_dir: Option<&Path>) -> Result<PathBuf, TargetError>;
    fn apply(
        &self,
        supplier: &Supplier,
        account: &SupplierKey,
        config: &AgentConfig,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> Result<(), TargetError>;
    fn disconnect(&self, custom_dir: Option<&Path>, env: Env) -> Result<(), TargetError>;
    fn inspect_state(
        &self,
        expected: Option<(&Supplier, &AgentConfig)>,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> (ManagedState, Option<String>, Vec<String>);
    fn preview_apply(
        &self,
        supplier: &Supplier,
        account: &SupplierKey,
        config: &AgentConfig,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> Result<ApplyPreview, TargetError>;

    /// 新版代理槽位写入（Task 6 全面切换后将取代 `apply`）。
    fn apply_slot(
        &self,
        _slot: &ProxySlotView,
        _custom_dir: Option<&Path>,
    ) -> Result<(), TargetError> {
        Err(TargetError::ParseError("该适配器尚未实现代理槽位写入".to_string()))
    }

    /// 新版代理槽位漂移检测（Task 6 全面切换后将取代 `inspect_state`）。
    fn inspect_slot(
        &self,
        _expected: Option<&ProxySlotView>,
        _custom_dir: Option<&Path>,
        _env: Env,
    ) -> (ManagedState, Option<String>, Vec<String>) {
        (ManagedState::Disconnected, None, Vec::new())
    }

    /// 新版代理槽位脱敏预览（Task 6 全面切换后将取代 `preview_apply`）。
    fn preview_slot(
        &self,
        _slot: &ProxySlotView,
        _custom_dir: Option<&Path>,
    ) -> Result<ApplyPreview, TargetError> {
        Err(TargetError::ParseError("该适配器尚未实现代理槽位预览".to_string()))
    }
}

pub fn adapter_for(kind: AgentKind) -> Box<dyn AgentAdapter> {
    match kind {
        AgentKind::Codex => Box::new(codex::CodexAdapter::new()),
        AgentKind::Claude => Box::new(claude::ClaudeAdapter::new()),
        AgentKind::Grok => Box::new(grok::GrokAdapter::new()),
        AgentKind::OpenCode => Box::new(opencode::OpenCodeAdapter::new()),
        AgentKind::Agy => Box::new(agy::AgyAdapter::new()),
        AgentKind::Antigravity => Box::new(antigravity::AntigravityAdapter::new()),
    }
}

/// 解析 agent 在指定环境下的配置目录。
/// 优先级：官方环境变量（宿主环境） > 平台默认目录；`dir_override` 仅用于内部测试与共享目录定位。
pub fn resolve_config_dir(
    kind: AgentKind,
    env: Env,
    dir_override: Option<&Path>,
) -> Result<PathBuf, TargetError> {
    resolve_config_dir_with_source(kind, env, dir_override).map(|(path, _, _)| path)
}

pub fn resolve_config_dir_with_source(
    kind: AgentKind,
    env: Env,
    dir_override: Option<&Path>,
) -> Result<(PathBuf, ConfigSource, Option<String>), TargetError> {
    if let Some(dir) = dir_override {
        return Ok((dir.to_path_buf(), ConfigSource::Default, None));
    }

    if crate::detect::is_host_env(env)
        && let Some((dir, var_name)) = config_dir_from_host_env(kind)
    {
        return Ok((dir, ConfigSource::EnvVar, Some(var_name.to_string())));
    }

    #[cfg(target_os = "linux")]
    {
        match env {
            Env::Wsl => {
                let home = dirs::home_dir().ok_or(TargetError::NoHomeDir)?;
                Ok((
                    default_dir_in_home(kind, &home),
                    ConfigSource::Default,
                    None,
                ))
            }
            Env::Windows => {
                let home =
                    windows_home_from_wsl().ok_or_else(|| TargetError::ConfigDirNotFound {
                        agent: kind.display_name(),
                        env: env.label(),
                        path: "Windows 用户目录".to_string(),
                    })?;
                Ok((
                    default_dir_in_home(kind, &home),
                    ConfigSource::Default,
                    None,
                ))
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        match env {
            Env::Windows => {
                let home = dirs::home_dir().ok_or(TargetError::NoHomeDir)?;
                Ok((
                    default_dir_in_home(kind, &home),
                    ConfigSource::Default,
                    None,
                ))
            }
            Env::Wsl => {
                let home = if kind == AgentKind::Antigravity
                    && let Some(distro) = windows_antigravity_wsl_distro()
                {
                    wsl_home_for_distro(Some(&distro)).or_else(wsl_home_from_windows)
                } else {
                    wsl_home_from_windows()
                }
                .ok_or_else(|| TargetError::ConfigDirNotFound {
                    agent: kind.display_name(),
                    env: env.label(),
                    path: "WSL 用户目录".to_string(),
                })?;
                Ok((
                    default_dir_in_home(kind, &home),
                    ConfigSource::Default,
                    None,
                ))
            }
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        match env {
            Env::Wsl => {
                let home = dirs::home_dir().ok_or(TargetError::NoHomeDir)?;
                Ok((
                    default_dir_in_home(kind, &home),
                    ConfigSource::Default,
                    None,
                ))
            }
            Env::Windows => Err(TargetError::ConfigDirNotFound {
                agent: kind.display_name(),
                env: env.label(),
                path: "Windows 用户目录".to_string(),
            }),
        }
    }
}

fn config_dir_from_host_env(kind: AgentKind) -> Option<(PathBuf, &'static str)> {
    match kind {
        AgentKind::Codex => non_empty_env("CODEX_HOME").map(|v| (PathBuf::from(v), "CODEX_HOME")),
        AgentKind::Claude => {
            non_empty_env("CLAUDE_CONFIG_DIR").map(|v| (PathBuf::from(v), "CLAUDE_CONFIG_DIR"))
        }
        AgentKind::Grok => non_empty_env("GROK_HOME").map(|v| (PathBuf::from(v), "GROK_HOME")),
        AgentKind::OpenCode => {
            if let Some(cfg_file) = non_empty_env("OPENCODE_CONFIG") {
                let path = PathBuf::from(cfg_file);
                let dir = path.parent().map(Path::to_path_buf).unwrap_or(path);
                return Some((dir, "OPENCODE_CONFIG"));
            }
            non_empty_env("XDG_CONFIG_HOME")
                .map(|v| (PathBuf::from(v).join("opencode"), "XDG_CONFIG_HOME"))
        }
        AgentKind::Agy | AgentKind::Antigravity => None,
    }
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// 各 Agent 在用户家目录下的官方默认配置目录（全平台统一，含 Windows OpenCode）。
pub fn default_dir_in_home(kind: AgentKind, home: &Path) -> PathBuf {
    match kind {
        AgentKind::Codex => home.join(".codex"),
        AgentKind::Claude => home.join(".claude"),
        AgentKind::Grok => home.join(".grok"),
        // 官方文档：OpenCode 在全平台（含 Windows）默认均使用 ~/.config/opencode
        AgentKind::OpenCode => home.join(".config").join("opencode"),
        AgentKind::Agy => home.join(".gemini").join("antigravity-cli"),
        AgentKind::Antigravity => home.join(".gemini").join("config"),
    }
}

/// 从 WSL 获取 Windows 用户家目录：优先 `cmd.exe /c echo %USERPROFILE%`，再回退 `/mnt/c/Users/$USER`。
#[cfg(target_os = "linux")]
pub(crate) fn windows_home_from_wsl() -> Option<PathBuf> {
    static CACHE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    CACHE
        .get_or_init(|| {
            let cmd = if Path::new("/mnt/c/Windows/System32/cmd.exe").exists() {
                "/mnt/c/Windows/System32/cmd.exe"
            } else {
                "cmd.exe"
            };
            if let Ok(output) = crate::process::command(cmd)
                .args(["/c", "echo", "%USERPROFILE%"])
                .output()
                && output.status.success()
            {
                let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !raw.is_empty()
                    && !raw.contains('%')
                    && let Some(wsl_path) = windows_path_to_wsl(&raw)
                    && wsl_path.exists()
                {
                    return Some(wsl_path);
                }
            }

            let username = std::env::var("USER").ok()?;
            [
                PathBuf::from(format!("/mnt/c/Users/{username}")),
                PathBuf::from(format!("/mnt/c/Users/{}", username.to_lowercase())),
            ]
            .into_iter()
            .find(|candidate| candidate.exists())
        })
        .clone()
}

#[cfg(target_os = "linux")]
pub(crate) fn windows_path_to_wsl(win_path: &str) -> Option<PathBuf> {
    let trimmed = win_path.trim().trim_matches('"');
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 3 && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/') {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        let rest = trimmed[3..].replace('\\', "/");
        return Some(PathBuf::from(format!("/mnt/{drive}/{rest}")));
    }
    let output = crate::process::command("wslpath")
        .args(["-u", trimmed])
        .output()
        .ok()?;
    if output.status.success() {
        let converted = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !converted.is_empty() {
            return Some(PathBuf::from(converted));
        }
    }
    None
}

/// 解析 Windows Antigravity 的 `wsl_state.json`，提取当前连接的 WSL 发行版名称。
pub(crate) fn parse_wsl_state_distro(content: &str) -> Option<String> {
    let doc: Value = serde_json::from_str(content).ok()?;
    doc.get("distro")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// 读取 Windows 侧 `%APPDATA%\Antigravity\wsl_state.json` 中记录的 WSL 发行版。
pub(crate) fn windows_antigravity_wsl_distro() -> Option<String> {
    #[cfg(target_os = "windows")]
    let path = non_empty_env("APPDATA")
        .map(|v| PathBuf::from(v).join("Antigravity").join("wsl_state.json"))
        .or_else(|| {
            dirs::home_dir().map(|home| home.join("AppData/Roaming/Antigravity/wsl_state.json"))
        })?;
    #[cfg(target_os = "linux")]
    let path = windows_home_from_wsl()?.join("AppData/Roaming/Antigravity/wsl_state.json");
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        return None;
    }
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        let content = fs::read_to_string(path).ok()?;
        parse_wsl_state_distro(&content)
    }
}

/// 解析 Windows Codex `.codex-global-state.json` 中已连接的 `remote-wsl:<distro>` 发行版列表。
pub(crate) fn parse_codex_wsl_distros(content: &str) -> Vec<String> {
    let Ok(doc) = serde_json::from_str::<Value>(content) else {
        return Vec::new();
    };
    let Some(root) = doc.as_object() else {
        return Vec::new();
    };
    let mut distros = std::collections::BTreeSet::new();
    let mut push_host = |host_id: &str| {
        if let Some(name) = host_id.strip_prefix("remote-wsl:") {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                distros.insert(trimmed.to_string());
            }
        }
    };

    if let Some(projects) = root.get("remote-projects").and_then(Value::as_array) {
        for item in projects {
            if let Some(host_id) = item.get("hostId").and_then(Value::as_str) {
                push_host(host_id);
            }
        }
    }
    if let Some(analytics) = root
        .get("remote-connection-analytics-id-by-host-id")
        .and_then(Value::as_object)
    {
        for host_id in analytics.keys() {
            push_host(host_id);
        }
    }
    for (key, value) in root {
        if key.contains("remote-connection-auto-connect-by-host-id")
            && let Some(map) = value.as_object()
        {
            for (host_id, enabled) in map {
                if enabled.as_bool() == Some(true) {
                    push_host(host_id);
                }
            }
        }
    }
    distros.into_iter().collect()
}

/// 读取 Windows 侧 `%USERPROFILE%\.codex\.codex-global-state.json` 中记录的 WSL 发行版。
pub(crate) fn windows_codex_wsl_distros() -> Vec<String> {
    #[cfg(target_os = "windows")]
    let path = dirs::home_dir().map(|home| home.join(".codex/.codex-global-state.json"));
    #[cfg(target_os = "linux")]
    let path = windows_home_from_wsl().map(|home| home.join(".codex/.codex-global-state.json"));
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let path: Option<PathBuf> = None;

    let Some(path) = path else {
        return Vec::new();
    };
    let Ok(content) = fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_codex_wsl_distros(&content)
}

#[cfg(target_os = "windows")]
pub(crate) fn wsl_home_for_distro(distro: Option<&str>) -> Option<PathBuf> {
    let mut cmd = crate::process::command("wsl");
    if let Some(d) = distro.map(str::trim).filter(|d| !d.is_empty()) {
        cmd.args(["-d", d]);
    }
    let output = cmd
        .args(["-e", "sh", "-lc", "wslpath -w \"$HOME\""])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn wsl_home_from_windows() -> Option<PathBuf> {
    wsl_home_for_distro(None)
}

/// 首次接管前保存一份只读原始备份 `.cxc-origin.bak`，此后不再覆盖。
pub fn ensure_origin_backup(path: &Path) -> Result<(), TargetError> {
    if !path.exists() {
        return Ok(());
    }
    let Some(name) = path.file_name() else {
        return Ok(());
    };
    let mut origin_name = name.to_os_string();
    origin_name.push(".cxc-origin.bak");
    let mut origin_path = path.to_path_buf();
    origin_path.set_file_name(origin_name);
    if origin_path.exists() {
        return Ok(());
    }
    let data = fs::read(path).map_err(|source| TargetError::ReadError {
        path: path.to_path_buf(),
        source,
    })?;
    write_secure_file(&origin_path, &data).map_err(|source| TargetError::WriteError {
        path: origin_path,
        source,
    })
}

pub fn backup(path: &Path) -> Result<(), TargetError> {
    if !path.exists() {
        return Ok(());
    }
    ensure_origin_backup(path)?;
    let data = fs::read(path).map_err(|source| TargetError::ReadError {
        path: path.to_path_buf(),
        source,
    })?;
    let mut backup_path = path.to_path_buf();
    let name = match path.file_name() {
        Some(name) => {
            let mut name = name.to_os_string();
            name.push(".bak");
            name
        }
        None => return Ok(()),
    };
    backup_path.set_file_name(name);
    write_secure_file(&backup_path, &data).map_err(|source| TargetError::WriteError {
        path: backup_path,
        source,
    })
}

pub fn write_secure_file(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    if !parent.exists() {
        fs::create_dir_all(parent)?;
    }

    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_else(|| "file".into());
    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".{file_name}.{pid}.{seq}.cxc.tmp"));

    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let write_res = (|| -> std::io::Result<()> {
        let mut file = options.open(&tmp_path)?;
        file.write_all(contents)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    let rename_res = match fs::rename(&tmp_path, path) {
        Ok(()) => Ok(()),
        #[cfg(windows)]
        Err(err) if path.exists() => {
            // Windows 上 rename 覆盖已存在文件可能失败；先移至备份名，失败时回滚。
            let prev_path = parent.join(format!(".{file_name}.{pid}.{seq}.cxc.prev"));
            if fs::rename(path, &prev_path).is_err() {
                return Err(err);
            }
            match fs::rename(&tmp_path, path) {
                Ok(()) => {
                    let _ = fs::remove_file(&prev_path);
                    Ok(())
                }
                Err(rename_err) => {
                    let _ = fs::rename(&prev_path, path);
                    Err(rename_err)
                }
            }
        }
        Err(err) => Err(err),
    };
    if let Err(err) = rename_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

pub fn read_to_string(path: &Path) -> Result<String, TargetError> {
    fs::read_to_string(path).map_err(|source| TargetError::ReadError {
        path: path.to_path_buf(),
        source,
    })
}

pub fn provider_key(supplier: &Supplier) -> String {
    format!("cxc-{}", crate::supplier::short_id(&supplier.id))
}

pub fn mask_secret(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 8 {
        return "••••".to_string();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

/// 校验 Antigravity / `agy` 网关 URL：非回环地址禁止明文 `http://`。
pub fn validate_gateway_url(raw: &str) -> Result<String, TargetError> {
    let normalized = normalize_gateway_url(raw);
    let parsed = Url::parse(&normalized)
        .map_err(|_| TargetError::ParseError(format!("无效的网关地址：{normalized}")))?;
    match parsed.scheme() {
        "https" => Ok(normalized),
        "http" => {
            let host = parsed.host_str().unwrap_or("");
            let is_loopback = host.eq_ignore_ascii_case("localhost")
                || host == "::1"
                || host == "[::1]"
                || host
                    .trim_matches(|c| c == '[' || c == ']')
                    .parse::<IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback());
            if is_loopback {
                Ok(normalized)
            } else {
                Err(TargetError::ParseError(
                    "Antigravity 仅允许 HTTPS 或回环地址（localhost / 127.0.0.1 / ::1）"
                        .to_string(),
                ))
            }
        }
        other => Err(TargetError::ParseError(format!(
            "Antigravity 网关不支持协议 {other}，请使用 https:// 或回环 http://"
        ))),
    }
}

pub fn normalize_gateway_url(raw: &str) -> String {
    let mut base = raw.trim().trim_end_matches('/').to_string();
    if let Some(stripped) = base.strip_suffix("/v1beta") {
        base = stripped.trim_end_matches('/').to_string();
    }
    base
}

/// 轻量无依赖 JSONC 解析：移除 `//` 行注释、`/* */` 块注释及尾逗号。
pub fn parse_jsonc(input: &str) -> Result<Value, String> {
    let stripped = strip_jsonc_comments(input);
    let cleaned = strip_trailing_commas(&stripped);
    serde_json::from_str(&cleaned).map_err(|err| err.to_string())
}

fn strip_jsonc_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    let mut in_string = false;
    let mut escape = false;

    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }

        if ch == '"' {
            in_string = true;
            out.push(ch);
        } else if ch == '/' {
            match chars.peek() {
                Some('/') => {
                    chars.next();
                    for next in chars.by_ref() {
                        if next == '\n' {
                            out.push('\n');
                            break;
                        }
                    }
                }
                Some('*') => {
                    chars.next();
                    let mut prev = '\0';
                    for next in chars.by_ref() {
                        if next == '\n' {
                            out.push('\n');
                        }
                        if prev == '*' && next == '/' {
                            break;
                        }
                        prev = next;
                    }
                }
                _ => out.push(ch),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn strip_trailing_commas(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut in_string = false;
    let mut escape = false;

    for (idx, &ch) in chars.iter().enumerate() {
        if in_string {
            out.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }

        if ch == '"' {
            in_string = true;
            out.push(ch);
        } else if ch == ',' {
            let mut next_idx = idx + 1;
            while next_idx < chars.len() && chars[next_idx].is_whitespace() {
                next_idx += 1;
            }
            if next_idx < chars.len() && matches!(chars[next_idx], '}' | ']') {
                continue;
            }
            out.push(ch);
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jsonc_with_comments_and_trailing_commas() {
        let raw = r#"{
            // 行注释
            "url": "https://example.com//not-comment", /* 块注释 */
            "items": [1, 2, 3,],
            "nested": { "a": true, },
        }"#;
        let value = parse_jsonc(raw).unwrap();
        assert_eq!(value["url"], "https://example.com//not-comment");
        assert_eq!(value["items"].as_array().unwrap().len(), 3);
        assert_eq!(value["nested"]["a"], true);
    }

    #[test]
    fn validates_antigravity_gateway_urls() {
        assert!(validate_gateway_url("https://relay.example.com/v1beta/").is_ok());
        assert_eq!(
            validate_gateway_url("https://relay.example.com/v1beta/").unwrap(),
            "https://relay.example.com"
        );
        assert!(validate_gateway_url("http://127.0.0.1:3425").is_ok());
        assert!(validate_gateway_url("http://localhost:8080/v1").is_ok());
        assert!(validate_gateway_url("http://[::1]:3425").is_ok());
        assert!(validate_gateway_url("http://relay.example.com").is_err());
    }

    #[test]
    fn masks_secret_properly() {
        assert_eq!(mask_secret("sk-1234567890abcd"), "sk-1…abcd");
        assert_eq!(mask_secret("short"), "••••");
        assert_eq!(mask_secret(""), "");
    }

    #[test]
    fn origin_backup_is_created_once_and_never_overwritten() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.json");
        fs::write(&path, r#"{"origin":true}"#).unwrap();
        backup(&path).unwrap();
        fs::write(&path, r#"{"changed":true}"#).unwrap();
        backup(&path).unwrap();
        let origin = fs::read_to_string(temp.path().join("config.json.cxc-origin.bak")).unwrap();
        let latest = fs::read_to_string(temp.path().join("config.json.bak")).unwrap();
        assert_eq!(origin, r#"{"origin":true}"#);
        assert_eq!(latest, r#"{"changed":true}"#);
    }

    #[test]
    fn parses_codex_wsl_distros() {
        let sample = r#"{
            "remote-projects": [
                {"hostId": "remote-wsl:Ubuntu", "remotePath": "/home/u/a"},
                {"hostId": "remote-ssh-discovered:dev-38", "remotePath": "/srv/b"},
                {"hostId": "remote-wsl:Ubuntu", "remotePath": "/home/u/c"}
            ],
            "remote-connection-analytics-id-by-host-id": {
                "remote-wsl:Debian": "id-1",
                "remote-ssh-discovered:prod": "id-2"
            },
            "electron-account-remote-preference:remote-connection-auto-connect-by-host-id:signed-out": {
                "remote-wsl:Ubuntu": true,
                "remote-wsl:Alpine": false,
                "remote-wsl:Fedora": true
            }
        }"#;
        assert_eq!(
            parse_codex_wsl_distros(sample),
            vec![
                "Debian".to_string(),
                "Fedora".to_string(),
                "Ubuntu".to_string()
            ]
        );
        assert!(parse_codex_wsl_distros(r#"{"remote-projects":[]}"#).is_empty());
        assert!(parse_codex_wsl_distros(r#"{invalid json"#).is_empty());
    }

    #[test]
    fn parses_wsl_state_distro() {
        assert_eq!(
            parse_wsl_state_distro(r#"{"distro":"Ubuntu"}"#),
            Some("Ubuntu".to_string())
        );
        assert_eq!(
            parse_wsl_state_distro(r#"{"distro":"  Debian  "}"#),
            Some("Debian".to_string())
        );
        assert_eq!(parse_wsl_state_distro(r#"{"distro":""}"#), None);
        assert_eq!(parse_wsl_state_distro(r#"{"distro":null}"#), None);
        assert_eq!(parse_wsl_state_distro(r#"{invalid json"#), None);
    }

    #[test]
    fn opencode_default_dir_is_dot_config_opencode() {
        let home = Path::new("/home/tester");
        assert_eq!(
            default_dir_in_home(AgentKind::OpenCode, home),
            home.join(".config").join("opencode")
        );
        assert_eq!(
            default_dir_in_home(AgentKind::Agy, home),
            home.join(".gemini").join("antigravity-cli")
        );
        assert_eq!(
            default_dir_in_home(AgentKind::Antigravity, home),
            home.join(".gemini").join("config")
        );
    }
}
