use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::agent::AgentKind;
use crate::config::{Config, Env};
use crate::target;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgentDetectStatus {
    Ready,
    InstalledUnconfigured,
    ConfigOnly,
    #[default]
    NotFound,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConfigSource {
    EnvVar,
    #[default]
    Default,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ManagedState {
    Active,
    #[default]
    Disconnected,
    Drifted,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct DetectedAgent {
    pub kind: AgentKind,
    pub env: Env,
    pub installed: bool,
    pub status: AgentDetectStatus,
    pub binary: Option<String>,
    pub version: Option<String>,
    pub install_source: Option<String>,
    pub config_dir: Option<String>,
    pub config_path: Option<String>,
    pub config_source: ConfigSource,
    pub config_source_detail: Option<String>,
    pub configured: bool,
    pub managed_state: ManagedState,
    pub drift_reason: Option<String>,
    pub warnings: Vec<String>,
}

/// 界面上环境的展示信息。`host` 表示当前进程直接运行在这个环境里。
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct EnvInfo {
    pub env: Env,
    pub label: String,
    pub host: bool,
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Debug, Default)]
struct WslProbeSnapshot {
    distro: Option<String>,
    home: Option<PathBuf>,
    env_vars: HashMap<String, String>,
    env_win_dirs: HashMap<String, PathBuf>,
    binaries: HashMap<AgentKind, (PathBuf, Option<String>)>,
}

pub fn env_infos() -> Vec<EnvInfo> {
    let envs = reachable_envs();
    let distro = if envs.contains(&Env::Wsl) {
        wsl_distro_name()
    } else {
        None
    };
    envs.into_iter()
        .map(|env| EnvInfo {
            env,
            label: env_label(env, distro.as_deref()),
            host: is_host_env(env),
        })
        .collect()
}

pub fn is_host_env(env: Env) -> bool {
    #[cfg(target_os = "windows")]
    {
        env == Env::Windows
    }
    #[cfg(not(target_os = "windows"))]
    {
        env == Env::Wsl
    }
}

fn env_label(env: Env, distro: Option<&str>) -> String {
    match env {
        Env::Windows => "Windows".to_string(),
        Env::Wsl => {
            #[cfg(target_os = "macos")]
            {
                let _ = distro;
                "macOS".to_string()
            }
            #[cfg(target_os = "linux")]
            {
                match distro.map(str::trim).filter(|name| !name.is_empty()) {
                    Some(name) => format!("WSL ({name})"),
                    None => "Linux".to_string(),
                }
            }
            #[cfg(target_os = "windows")]
            {
                match distro.map(str::trim).filter(|name| !name.is_empty()) {
                    Some(name) => format!("WSL ({name})"),
                    None => "WSL".to_string(),
                }
            }
            #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
            {
                let _ = distro;
                "Local".to_string()
            }
        }
    }
}

fn wsl_distro_name() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        probe_wsl_once().and_then(|snap| snap.distro)
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var("WSL_DISTRO_NAME")
            .ok()
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
    }
}

/// 当前机器能访问到的环境。不可达的环境不会出现在界面上。
pub fn reachable_envs() -> Vec<Env> {
    #[cfg(target_os = "linux")]
    {
        let mut envs = vec![Env::Wsl];
        if Path::new("/mnt/c/Windows/System32/cmd.exe").exists() {
            envs.push(Env::Windows);
        }
        envs
    }

    #[cfg(target_os = "windows")]
    {
        let mut envs = vec![Env::Windows];
        if wsl_available() {
            envs.insert(0, Env::Wsl);
        }
        envs
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        vec![Env::Wsl]
    }
}

pub fn detect_all(config: &Config) -> Vec<DetectedAgent> {
    let envs = reachable_envs();
    #[cfg(target_os = "windows")]
    let wsl_snap = if envs.contains(&Env::Wsl) {
        probe_wsl_once()
    } else {
        None
    };
    #[cfg(not(target_os = "windows"))]
    let wsl_snap: Option<WslProbeSnapshot> = None;

    let mut detected = Vec::new();
    for env in envs {
        for kind in AgentKind::ALL {
            detected.push(detect_one_with_snapshot(
                kind,
                env,
                config,
                wsl_snap.as_ref(),
            ));
        }
    }
    detected
}

pub fn detect_one(kind: AgentKind, env: Env) -> DetectedAgent {
    let cfg = Config::default();
    detect_one_with_snapshot(kind, env, &cfg, None)
}

fn detect_one_with_snapshot(
    kind: AgentKind,
    env: Env,
    config: &Config,
    wsl_snap: Option<&WslProbeSnapshot>,
) -> DetectedAgent {
    let (binary_path, version_hint) = find_binary_and_version(kind, env, wsl_snap);
    let install_source = binary_path.as_deref().map(infer_install_source);
    let version = version_hint.or_else(|| {
        binary_path
            .as_deref()
            .and_then(|p| probe_version(kind, p, env))
    });

    let (config_dir, config_source, config_source_detail) =
        match resolve_dir_with_snapshot(kind, env, wsl_snap) {
            Some((dir, source, detail)) => (Some(dir), source, detail),
            None => (None, ConfigSource::Default, None),
        };

    let adapter = target::adapter_for(kind);
    let config_path = adapter
        .config_path(env, config_dir.as_deref())
        .ok()
        .map(|path| path.to_string_lossy().to_string());
    let configured = config_dir.as_ref().map(|dir| dir.exists()).unwrap_or(false);

    let installed = binary_path.is_some();
    let status = match (installed, configured) {
        (true, true) => AgentDetectStatus::Ready,
        (true, false) => AgentDetectStatus::InstalledUnconfigured,
        (false, true) => AgentDetectStatus::ConfigOnly,
        (false, false) => AgentDetectStatus::NotFound,
    };

    let is_connected = config
        .agent(kind)
        .get(env)
        .is_some_and(|slot| slot.connected);
    let expected = if is_connected {
        target::build_slot_view(config, kind, env).ok()
    } else {
        None
    };

    let (managed_state, drift_reason, warnings) = match expected.as_ref() {
        Some(view) if view.routes.is_empty() => {
            let (_, _, warnings) = adapter.inspect_slot(None, config_dir.as_deref(), env);
            (
                ManagedState::Drifted,
                Some("当前没有已启用的模型绑定".to_string()),
                warnings,
            )
        }
        other => adapter.inspect_slot(other, config_dir.as_deref(), env),
    };

    DetectedAgent {
        kind,
        env,
        installed,
        status,
        binary: binary_path.map(|path| path.to_string_lossy().to_string()),
        version,
        install_source,
        config_dir: config_dir.map(|path| path.to_string_lossy().to_string()),
        config_path,
        config_source,
        config_source_detail,
        configured,
        managed_state,
        drift_reason,
        warnings,
    }
}

fn resolve_dir_with_snapshot(
    kind: AgentKind,
    env: Env,
    wsl_snap: Option<&WslProbeSnapshot>,
) -> Option<(PathBuf, ConfigSource, Option<String>)> {
    #[cfg(target_os = "windows")]
    if env == Env::Wsl
        && let Some(snap) = wsl_snap
    {
        if kind == AgentKind::Antigravity
            && let Some(linked_distro) = target::windows_antigravity_wsl_distro()
            && !snap
                .distro
                .as_deref()
                .is_some_and(|cur| cur.eq_ignore_ascii_case(&linked_distro))
        {
            return target::resolve_config_dir_with_source(kind, env, None).ok();
        }
        let env_pair = match kind {
            AgentKind::Codex => snap.env_vars.get("CODEX_HOME").map(|v| (v, "CODEX_HOME")),
            AgentKind::Claude => snap
                .env_vars
                .get("CLAUDE_CONFIG_DIR")
                .map(|v| (v, "CLAUDE_CONFIG_DIR")),
            AgentKind::Grok => snap.env_vars.get("GROK_HOME").map(|v| (v, "GROK_HOME")),
            AgentKind::OpenCode => snap
                .env_vars
                .get("OPENCODE_CONFIG")
                .map(|v| (v, "OPENCODE_CONFIG"))
                .or_else(|| {
                    snap.env_vars
                        .get("XDG_CONFIG_HOME")
                        .map(|v| (v, "XDG_CONFIG_HOME"))
                }),
            AgentKind::Agy | AgentKind::Antigravity => None,
        };
        if let Some((_, var)) = env_pair
            && let Some(win_dir) = snap.env_win_dirs.get(var)
        {
            return Some((win_dir.clone(), ConfigSource::EnvVar, Some(var.to_string())));
        }
        if let Some(home) = &snap.home {
            return Some((
                target::default_dir_in_home(kind, home),
                ConfigSource::Default,
                None,
            ));
        }
    }
    let _ = wsl_snap;
    target::resolve_config_dir_with_source(kind, env, None).ok()
}

fn find_binary_and_version(
    kind: AgentKind,
    env: Env,
    wsl_snap: Option<&WslProbeSnapshot>,
) -> (Option<PathBuf>, Option<String>) {
    #[cfg(target_os = "linux")]
    if env == Env::Windows {
        return (find_windows_binary_from_wsl(kind), None);
    }
    #[cfg(target_os = "windows")]
    if env == Env::Wsl {
        if kind == AgentKind::Antigravity {
            let wsl_state_distro = target::windows_antigravity_wsl_distro();
            let same_distro = match (
                &wsl_state_distro,
                wsl_snap.and_then(|s| s.distro.as_deref()),
            ) {
                (Some(linked), Some(snap_distro)) => linked.eq_ignore_ascii_case(snap_distro),
                (None, _) => true,
                (Some(_), None) => false,
            };
            if same_distro
                && let Some(snap) = wsl_snap
                && let Some((path, version)) = snap.binaries.get(&kind)
            {
                return (Some(path.clone()), version.clone());
            }
            let wsl_home = if same_distro {
                wsl_snap.and_then(|s| s.home.clone())
            } else {
                target::wsl_home_for_distro(wsl_state_distro.as_deref())
            };
            if let Some(home) = wsl_home
                && let Some((path, version)) = find_antigravity_wsl_server(&home)
            {
                return (Some(path), Some(version));
            }
            return (None, None);
        }
        if let Some(snap) = wsl_snap
            && let Some((path, version)) = snap.binaries.get(&kind)
        {
            return (Some(path.clone()), version.clone());
        }
        if let Some(home) = wsl_snap.and_then(|s| s.home.as_deref()) {
            match kind {
                AgentKind::Codex => {
                    if let Some((path, version)) = find_wsl_codex_package_bin(home) {
                        return (Some(path), version);
                    }
                }
                AgentKind::Claude => {
                    if let Some((path, version)) = find_claude_wsl_ccd_cli(home) {
                        return (Some(path), version);
                    }
                }
                _ => {}
            }
        }
        return (None, None);
    }
    let _ = (env, wsl_snap);

    if kind == AgentKind::Antigravity {
        if let Some(path) = find_antigravity_desktop() {
            return (Some(path), None);
        }
        #[cfg(target_os = "linux")]
        if env == Env::Wsl
            && let Some(home) = dirs::home_dir()
            && let Some((server_path, version)) = find_antigravity_wsl_server(&home)
        {
            return (Some(server_path), Some(version));
        }
        return (None, None);
    }

    let name = kind.binary_name();
    let path = which::which(name).ok().or_else(|| {
        let home = dirs::home_dir()?;
        find_in_candidates(name, &home)
    });
    if let Some(path) = path {
        return (Some(path), None);
    }
    if let Some(home) = dirs::home_dir() {
        #[cfg(target_os = "windows")]
        if env == Env::Windows {
            match kind {
                AgentKind::Codex => return (find_windows_codex_desktop_bin(&home), None),
                AgentKind::Claude => return (find_windows_claude_desktop(&home), None),
                _ => {}
            }
        }
        #[cfg(target_os = "linux")]
        if env == Env::Wsl {
            match kind {
                AgentKind::Codex => {
                    if let Some((p, v)) = find_wsl_codex_package_bin(&home) {
                        return (Some(p), v);
                    }
                }
                AgentKind::Claude => {
                    if let Some((p, v)) = find_claude_wsl_ccd_cli(&home) {
                        return (Some(p), v);
                    }
                }
                _ => {}
            }
        }
    }
    (None, None)
}

#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
fn find_windows_codex_desktop_bin(win_home: &Path) -> Option<PathBuf> {
    let bin_root = win_home.join("AppData/Local/OpenAI/Codex/bin");
    let entries = std::fs::read_dir(bin_root).ok()?;
    let mut best: Option<(Option<std::time::SystemTime>, PathBuf)> = None;
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let exe = dir.join("codex.exe");
        if !exe.is_file() {
            continue;
        }
        let mtime = std::fs::metadata(&exe).ok().and_then(|m| m.modified().ok());
        let replace = match &best {
            None => true,
            Some((best_mtime, best_path)) => match (&mtime, best_mtime) {
                (Some(a), Some(b)) => (a, &exe) > (b, best_path),
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => exe > *best_path,
            },
        };
        if replace {
            best = Some((mtime, exe));
        }
    }
    best.map(|(_, path)| path)
}

#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
fn find_wsl_codex_package_bin(home: &Path) -> Option<(PathBuf, Option<String>)> {
    let standalone = home.join(".codex/packages/standalone/current/bin/codex");
    if is_executable(&standalone) {
        return Some((standalone, None));
    }
    let releases = home.join(".codex/packages/app-server-daemon/releases");
    let entries = std::fs::read_dir(releases).ok()?;
    let mut best: Option<(Vec<u64>, String, PathBuf)> = None;
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let bin = dir.join("bin/codex");
        if !is_executable(&bin) {
            continue;
        }
        let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let ver = name.split('-').next().unwrap_or(name).trim();
        if ver.is_empty() {
            continue;
        }
        let key = parse_version_key(ver);
        let replace = match &best {
            None => true,
            Some((best_key, best_ver, _)) => (&key, ver) > (best_key, best_ver.as_str()),
        };
        if replace {
            best = Some((key, ver.to_string(), bin));
        }
    }
    best.map(|(_, ver, path)| (path, Some(ver)))
}

#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
fn find_claude_wsl_ccd_cli(home: &Path) -> Option<(PathBuf, Option<String>)> {
    let ccd_dir = home.join(".claude/remote/ccd-cli");
    let entries = std::fs::read_dir(ccd_dir).ok()?;
    let mut best: Option<(Vec<u64>, String, PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !is_executable(&path) {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let ver = name.split('-').next().unwrap_or(name).trim();
        if ver.is_empty() {
            continue;
        }
        let key = parse_version_key(ver);
        let replace = match &best {
            None => true,
            Some((best_key, best_ver, _)) => (&key, ver) > (best_key, best_ver.as_str()),
        };
        if replace {
            best = Some((key, ver.to_string(), path));
        }
    }
    best.map(|(_, ver, path)| (path, Some(ver)))
}

pub(crate) fn find_windows_claude_desktop(win_home: &Path) -> Option<PathBuf> {
    let exe = win_home.join("AppData/Local/AnthropicClaude/claude.exe");
    if exe.is_file() {
        return Some(exe);
    }
    let packages_dir = win_home.join("AppData/Local/Packages");
    if let Ok(entries) = std::fs::read_dir(packages_dir) {
        let mut matches: Vec<PathBuf> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let name = entry.file_name();
                let name_str = name.to_str()?;
                (path.is_dir() && name_str.starts_with("AnthropicPBC.Claude_")).then_some(path)
            })
            .collect();
        matches.sort();
        if let Some(pkg) = matches.into_iter().next() {
            return Some(pkg);
        }
    }
    for rel in [
        "AppData/Local/Claude/claude_desktop_config.json",
        "AppData/Roaming/Claude/claude_desktop_config.json",
    ] {
        let cfg = win_home.join(rel);
        if cfg.is_file() {
            return Some(cfg);
        }
    }
    None
}

pub(crate) fn has_claude_desktop_in_env(env: Env) -> bool {
    match env {
        Env::Windows => {
            #[cfg(target_os = "linux")]
            {
                target::windows_home_from_wsl()
                    .and_then(|h| find_windows_claude_desktop(&h))
                    .is_some()
            }
            #[cfg(target_os = "windows")]
            {
                dirs::home_dir()
                    .and_then(|h| find_windows_claude_desktop(&h))
                    .is_some()
            }
            #[cfg(not(any(target_os = "linux", target_os = "windows")))]
            {
                false
            }
        }
        Env::Wsl => {
            #[cfg(target_os = "linux")]
            {
                dirs::home_dir().is_some_and(|home| {
                    home.join(".claude/remote/ccd-cli").exists()
                        || home.join(".claude/remote/srv").exists()
                })
            }
            #[cfg(target_os = "macos")]
            {
                Path::new("/Applications/Claude.app").exists()
                    || dirs::home_dir()
                        .is_some_and(|home| home.join("Applications/Claude.app").exists())
            }
            #[cfg(target_os = "windows")]
            {
                target::wsl_home_from_windows().is_some_and(|home| {
                    home.join(".claude/remote/ccd-cli").exists()
                        || home.join(".claude/remote/srv").exists()
                })
            }
            #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
            {
                false
            }
        }
    }
}

fn parse_version_key(raw: &str) -> Vec<u64> {
    raw.split('.')
        .map(|part| {
            let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u64>().unwrap_or(0)
        })
        .collect()
}

fn find_antigravity_wsl_server(home: &Path) -> Option<(PathBuf, String)> {
    let bin_root = home.join(".antigravity-server/bin");
    let entries = std::fs::read_dir(bin_root).ok()?;
    let mut best: Option<(Vec<u64>, String, PathBuf)> = None;
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let server_path = dir.join("language_server");
        if !is_executable(&server_path) {
            continue;
        }
        let Some(ver) = dir
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
        else {
            continue;
        };
        let key = parse_version_key(&ver);
        let replace = match &best {
            None => true,
            Some((best_key, best_ver, _)) => (&key, &ver) > (best_key, best_ver),
        };
        if replace {
            best = Some((key, ver, server_path));
        }
    }
    best.map(|(_, ver, path)| (path, ver))
}

fn find_antigravity_desktop() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let mut candidates = vec![PathBuf::from("/Applications/Antigravity.app")];
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join("Applications/Antigravity.app"));
        }
        candidates.into_iter().find(|p| p.exists())
    }
    #[cfg(target_os = "windows")]
    {
        let mut candidates = Vec::new();
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            candidates.push(PathBuf::from(local).join("Programs/Antigravity/Antigravity.exe"));
        }
        if let Ok(pf) = std::env::var("ProgramFiles") {
            candidates.push(PathBuf::from(pf).join("Antigravity/Antigravity.exe"));
        }
        if let Ok(pf86) = std::env::var("ProgramFiles(x86)") {
            candidates.push(PathBuf::from(pf86).join("Antigravity/Antigravity.exe"));
        }
        candidates.into_iter().find(|p| p.is_file())
    }
    #[cfg(target_os = "linux")]
    {
        let mut candidates = vec![
            PathBuf::from("/usr/bin/antigravity"),
            PathBuf::from("/usr/local/bin/antigravity"),
            PathBuf::from("/opt/Antigravity/antigravity"),
        ];
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".local/bin/antigravity"));
            candidates.push(home.join(".local/share/applications/antigravity.desktop"));
        }
        candidates.into_iter().find(|p| p.exists())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        None
    }
}

/// 各家安装脚本与包管理器常用路径，避免非登录/GUI 环境里 `which` 找不到。
fn candidate_bins(name: &str) -> &'static [&'static str] {
    match name {
        "codex" => &[
            "$HOME/.local/bin/codex",
            "$HOME/.codex/bin/codex",
            "/opt/homebrew/bin/codex",
            "/usr/local/bin/codex",
            "$HOME/.volta/bin/codex",
            "$HOME/.bun/bin/codex",
            "$HOME/.local/share/pnpm/codex",
            "$HOME/.fnm/aliases/default/bin/codex",
            "$HOME/.local/share/mise/shims/codex",
        ],
        "claude" => &[
            "$HOME/.local/bin/claude",
            "$HOME/.claude/local/claude",
            "/opt/homebrew/bin/claude",
            "/usr/local/bin/claude",
            "$HOME/.volta/bin/claude",
            "$HOME/.bun/bin/claude",
            "$HOME/.local/share/pnpm/claude",
            "$HOME/.fnm/aliases/default/bin/claude",
            "$HOME/.local/share/mise/shims/claude",
        ],
        "grok" => &[
            "$HOME/.grok/bin/grok",
            "$HOME/.local/bin/grok",
            "/opt/homebrew/bin/grok",
            "/usr/local/bin/grok",
            "/usr/bin/grok",
            "$HOME/.volta/bin/grok",
            "$HOME/.bun/bin/grok",
            "$HOME/.local/share/pnpm/grok",
            "$HOME/.fnm/aliases/default/bin/grok",
            "$HOME/.local/share/mise/shims/grok",
        ],
        "opencode" => &[
            "$HOME/.opencode/bin/opencode",
            "$HOME/.local/bin/opencode",
            "/opt/homebrew/bin/opencode",
            "/usr/local/bin/opencode",
            "$HOME/.volta/bin/opencode",
            "$HOME/.bun/bin/opencode",
            "$HOME/.local/share/pnpm/opencode",
            "$HOME/.fnm/aliases/default/bin/opencode",
            "$HOME/.local/share/mise/shims/opencode",
        ],
        "agy" => &[
            "$HOME/.local/bin/agy",
            "$HOME/.gemini/antigravity-cli/bin/agy",
            "/opt/homebrew/bin/agy",
            "/usr/local/bin/agy",
        ],
        _ => &[],
    }
}

fn candidate_paths(name: &str, home: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = candidate_bins(name)
        .iter()
        .map(|raw| match raw.strip_prefix("$HOME/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(raw),
        })
        .collect();

    // 扫描 nvm 下的 node 版本（按版本倒序，优先最新版本）。
    let nvm_root = home.join(".nvm/versions/node");
    if let Ok(entries) = std::fs::read_dir(nvm_root) {
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path().join("bin").join(name))
            .collect();
        versions.sort_by(|a, b| b.cmp(a));
        paths.extend(versions);
    }

    #[cfg(target_os = "windows")]
    {
        if name == "agy" {
            if let Ok(local) = std::env::var("LOCALAPPDATA") {
                paths.push(PathBuf::from(local).join("agy/bin/agy.exe"));
            }
            paths.push(home.join(".local/bin/agy.exe"));
            paths.push(home.join(".gemini/antigravity-cli/bin/agy.exe"));
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            paths.push(PathBuf::from(&appdata).join(format!("npm/{name}.cmd")));
            paths.push(PathBuf::from(&appdata).join(format!("npm/{name}.exe")));
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            paths.push(PathBuf::from(&local).join(format!("npm/{name}.cmd")));
            paths.push(PathBuf::from(&local).join(format!("npm/{name}.exe")));
        }
        paths.push(home.join(format!("scoop/shims/{name}.exe")));
        paths.push(home.join(format!("scoop/shims/{name}.cmd")));
        paths.push(home.join(format!(".bun/bin/{name}.exe")));
    }

    paths
}

fn find_in_candidates(name: &str, home: &Path) -> Option<PathBuf> {
    candidate_paths(name, home)
        .into_iter()
        .find(|path| is_executable(path))
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

pub fn infer_install_source(path: &Path) -> String {
    let raw = path
        .to_string_lossy()
        .to_ascii_lowercase()
        .replace('\\', "/");
    if raw.contains("/.antigravity-server/")
        || raw.contains("/.codex/packages/app-server-daemon/")
        || raw.contains("/.claude/remote/ccd-cli/")
    {
        "wsl_remote".to_string()
    } else if raw.ends_with(".app")
        || raw.contains("programs/antigravity")
        || raw.contains("antigravity.desktop")
        || raw.contains("/appdata/local/openai/codex/")
        || raw.contains("/anthropicclaude/")
        || raw.contains("anthropicpbc.claude_")
        || raw.contains("/appdata/local/claude/")
        || raw.contains("/appdata/roaming/claude/")
    {
        "app_bundle".to_string()
    } else if raw.contains("/homebrew/") || raw.contains("/cellar/") {
        "homebrew".to_string()
    } else if raw.contains("/.nvm/") {
        "nvm".to_string()
    } else if raw.contains("/.fnm/") {
        "fnm".to_string()
    } else if raw.contains("/.volta/") {
        "volta".to_string()
    } else if raw.contains("/mise/") {
        "mise".to_string()
    } else if raw.contains("/.bun/") {
        "bun".to_string()
    } else if raw.contains("/pnpm/") {
        "pnpm".to_string()
    } else if raw.contains("/scoop/") {
        "scoop".to_string()
    } else if raw.contains("\\npm\\") || raw.contains("/npm/") {
        "npm".to_string()
    } else if raw.contains("/.codex/bin")
        || raw.contains("/.codex/packages/standalone/")
        || raw.contains("/.claude/local")
        || raw.contains("/.grok/bin")
        || raw.contains("/.opencode/bin")
        || raw.contains("/.gemini/antigravity-cli/bin")
        || raw.contains("/appdata/local/agy/bin")
    {
        "native".to_string()
    } else {
        "path".to_string()
    }
}

fn probe_version(kind: AgentKind, path: &Path, env: Env) -> Option<String> {
    if kind == AgentKind::Antigravity {
        return read_antigravity_desktop_version(path);
    }
    if path.is_dir()
        || path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        return None;
    }
    if !is_host_env(env) {
        return None;
    }
    let output = crate::process::command(path.as_os_str())
        .arg("--version")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout.lines().next().map(str::trim).unwrap_or("");
    if line.is_empty() {
        None
    } else {
        Some(line.to_string())
    }
}

fn read_antigravity_desktop_version(path: &Path) -> Option<String> {
    let candidates = [
        path.parent().map(|d| d.join("resources/app/package.json")),
        Some(path.join("Contents/Resources/app/package.json")),
    ];
    for candidate in candidates.into_iter().flatten() {
        if let Ok(content) = std::fs::read_to_string(candidate)
            && let Ok(json) = serde_json::from_str::<serde_json::Value>(&content)
            && let Some(ver) = json.get("version").and_then(|v| v.as_str())
            && !ver.trim().is_empty()
        {
            return Some(ver.trim().to_string());
        }
    }
    let asar_candidates = [
        path.parent().map(|d| d.join("resources/app.asar")),
        Some(path.join("Contents/Resources/app.asar")),
    ];
    for asar in asar_candidates.into_iter().flatten() {
        if let Some(ver) = read_asar_package_version(&asar) {
            return Some(ver);
        }
    }
    None
}

fn read_asar_package_version(asar_path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};

    const MAX_MANIFEST_LEN: usize = 16 * 1024 * 1024;
    const MAX_PACKAGE_JSON_LEN: usize = 256 * 1024;

    let mut file = std::fs::File::open(asar_path).ok()?;
    let file_len = file.metadata().ok()?.len();
    if file_len < 16 {
        return None;
    }
    let mut header = [0u8; 16];
    file.read_exact(&mut header).ok()?;

    let _pickle_size = u32::from_le_bytes(header[0..4].try_into().ok()?);
    let payload_size = u32::from_le_bytes(header[4..8].try_into().ok()?);
    let _string_pickle_size = u32::from_le_bytes(header[8..12].try_into().ok()?);
    let json_len_u32 = u32::from_le_bytes(header[12..16].try_into().ok()?);
    let json_len_u64 = u64::from(json_len_u32);
    if json_len_u64 == 0 || json_len_u64 > MAX_MANIFEST_LEN as u64 {
        return None;
    }
    let min_manifest_end = 16u64.checked_add(json_len_u64)?;
    let data_start = 8u64.checked_add(u64::from(payload_size))?;
    if data_start < min_manifest_end || data_start > file_len {
        return None;
    }
    let json_len = usize::try_from(json_len_u64).ok()?;

    let mut manifest_buf = vec![0u8; json_len];
    file.read_exact(&mut manifest_buf).ok()?;
    let manifest: serde_json::Value = serde_json::from_slice(&manifest_buf).ok()?;
    let entry = manifest.pointer("/files/package.json")?;
    let offset = entry.get("offset")?.as_str()?.parse::<u64>().ok()?;
    let size_u64 = entry.get("size")?.as_u64()?;
    if size_u64 == 0 || size_u64 > MAX_PACKAGE_JSON_LEN as u64 {
        return None;
    }
    let pkg_pos = data_start.checked_add(offset)?;
    let pkg_end = pkg_pos.checked_add(size_u64)?;
    if pkg_end > file_len {
        return None;
    }
    let size = usize::try_from(size_u64).ok()?;
    file.seek(SeekFrom::Start(pkg_pos)).ok()?;

    let mut pkg_buf = vec![0u8; size];
    file.read_exact(&mut pkg_buf).ok()?;
    let pkg: serde_json::Value = serde_json::from_slice(&pkg_buf).ok()?;
    pkg.get("version")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

#[cfg(target_os = "linux")]
fn find_windows_binary_from_wsl(kind: AgentKind) -> Option<PathBuf> {
    let win_home = target::windows_home_from_wsl();
    if kind == AgentKind::Antigravity {
        let mut candidates = Vec::new();
        if let Some(home) = &win_home {
            candidates.push(home.join("AppData/Local/Programs/Antigravity/Antigravity.exe"));
        }
        candidates.push(PathBuf::from(
            "/mnt/c/Program Files/Antigravity/Antigravity.exe",
        ));
        candidates.push(PathBuf::from(
            "/mnt/c/Program Files (x86)/Antigravity/Antigravity.exe",
        ));
        return candidates.into_iter().find(|p| p.exists());
    }

    let name = kind.binary_name();
    if let Some(path) = windows_which(name) {
        return Some(path);
    }
    if let Some(home) = win_home {
        let mut candidates = vec![
            home.join(format!("AppData/Roaming/npm/{name}.cmd")),
            home.join(format!("AppData/Roaming/npm/{name}.exe")),
            home.join(format!(".local/bin/{name}.exe")),
            home.join(format!("scoop/shims/{name}.exe")),
        ];
        if kind == AgentKind::Agy {
            candidates.insert(0, home.join("AppData/Local/agy/bin/agy.exe"));
            candidates.insert(1, home.join(".gemini/antigravity-cli/bin/agy.exe"));
        }
        if let Some(found) = candidates.into_iter().find(|p| p.exists()) {
            return Some(found);
        }
        match kind {
            AgentKind::Codex => {
                if let Some(found) = find_windows_codex_desktop_bin(&home) {
                    return Some(found);
                }
            }
            AgentKind::Claude => {
                if let Some(found) = find_windows_claude_desktop(&home) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn windows_which(name: &str) -> Option<PathBuf> {
    let cmd = if Path::new("/mnt/c/Windows/System32/cmd.exe").exists() {
        "/mnt/c/Windows/System32/cmd.exe"
    } else {
        "cmd.exe"
    };
    let output = crate::process::command(cmd)
        .args(["/c", "where", name])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()?
        .trim()
        .to_string();
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

#[cfg(target_os = "windows")]
fn wsl_available() -> bool {
    crate::process::command("wsl")
        .args(["-e", "true"])
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn probe_wsl_once() -> Option<WslProbeSnapshot> {
    // 一次性在 WSL 内部采集发行版、家目录、关键环境变量与全部 CLI 路径/版本，避免多次拉起 wsl.exe。
    let script = r#"
printf 'DISTRO=%s\n' "${WSL_DISTRO_NAME:-}"
printf 'WIN_HOME=%s\n' "$(wslpath -w "$HOME" 2>/dev/null || true)"
for v in CODEX_HOME CLAUDE_CONFIG_DIR GROK_HOME XDG_CONFIG_HOME OPENCODE_CONFIG; do
  eval "val=\${$v:-}"
  if [ -n "$val" ]; then
    printf 'ENV_%s=%s\n' "$v" "$val"
    target="$val"
    if [ "$v" = "OPENCODE_CONFIG" ]; then target="$(dirname "$val")"; fi
    win_p="$(wslpath -w "$target" 2>/dev/null || true)"
    [ -n "$win_p" ] && printf 'ENVWIN_%s=%s\n' "$v" "$win_p"
  fi
done
find_bin() {
  name="$1"
  shift
  p="$(command -v "$name" 2>/dev/null || true)"
  if [ -z "$p" ]; then
    for c in "$@"; do
      if [ -x "$c" ]; then p="$c"; break; fi
    done
  fi
  if [ -z "$p" ] && [ -d "$HOME/.nvm/versions/node" ]; then
    for c in "$HOME/.nvm/versions/node"/*/bin/"$name"; do
      if [ -x "$c" ]; then p="$c"; fi
    done
  fi
  if [ -n "$p" ]; then
    ver=""
    if [ "$name" != "antigravity" ]; then
      ver="$("$p" --version 2>/dev/null | head -n 1 | tr -d '\r' || true)"
    fi
    printf 'BIN_%s=%s\t%s\n' "$name" "$p" "$ver"
  fi
}
find_bin codex "$HOME/.local/bin/codex" "$HOME/.codex/bin/codex" /usr/local/bin/codex "$HOME/.bun/bin/codex" "$HOME/.volta/bin/codex"
find_bin claude "$HOME/.local/bin/claude" "$HOME/.claude/local/claude" /usr/local/bin/claude "$HOME/.bun/bin/claude" "$HOME/.volta/bin/claude"
find_bin grok "$HOME/.grok/bin/grok" "$HOME/.local/bin/grok" /usr/local/bin/grok /usr/bin/grok
find_bin opencode "$HOME/.opencode/bin/opencode" "$HOME/.local/bin/opencode" /usr/local/bin/opencode "$HOME/.bun/bin/opencode"
find_bin agy "$HOME/.local/bin/agy" "$HOME/.gemini/antigravity-cli/bin/agy" /usr/local/bin/agy
find_bin antigravity /usr/bin/antigravity /usr/local/bin/antigravity /opt/Antigravity/antigravity "$HOME/.local/bin/antigravity"
"#;
    let output = crate::process::command("wsl")
        .args(["-e", "sh", "-lc", script])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut snap = WslProbeSnapshot::default();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(v) = line.strip_prefix("DISTRO=") {
            if !v.trim().is_empty() {
                snap.distro = Some(v.trim().to_string());
            }
        } else if let Some(v) = line.strip_prefix("WIN_HOME=") {
            if !v.trim().is_empty() {
                snap.home = Some(PathBuf::from(v.trim()));
            }
        } else if let Some(rest) = line.strip_prefix("ENVWIN_") {
            if let Some((k, v)) = rest.split_once('=')
                && !v.trim().is_empty()
            {
                snap.env_win_dirs
                    .insert(k.to_string(), PathBuf::from(v.trim()));
            }
        } else if let Some(rest) = line.strip_prefix("ENV_") {
            if let Some((k, v)) = rest.split_once('=') {
                snap.env_vars.insert(k.to_string(), v.to_string());
            }
        } else if let Some(rest) = line.strip_prefix("BIN_") {
            if let Some((name, val)) = rest.split_once('=')
                && let Some(kind) = AgentKind::parse(name)
            {
                let (path_str, ver_str) = val.split_once('\t').unwrap_or((val, ""));
                if !path_str.trim().is_empty() {
                    let ver = (!ver_str.trim().is_empty()).then(|| ver_str.trim().to_string());
                    snap.binaries
                        .insert(kind, (PathBuf::from(path_str.trim()), ver));
                }
            }
        }
    }
    Some(snap)
}

/// 当前进程实际使用的 PATH，用于设置页展示与排查。
pub fn current_path() -> String {
    std::env::var("PATH").unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reachable_envs_always_contains_local_env() {
        let envs = reachable_envs();
        assert!(!envs.is_empty());
        assert!(envs.contains(&Env::Wsl) || envs.contains(&Env::Windows));
    }

    #[test]
    fn detects_every_reachable_agent() {
        let cfg = Config::default();
        let agents = detect_all(&cfg);
        assert_eq!(agents.len(), AgentKind::ALL.len() * reachable_envs().len());
        assert!(agents.iter().any(|agent| agent.kind == AgentKind::Codex));
        assert!(agents.iter().any(|agent| agent.kind == AgentKind::Agy));
        assert!(
            agents
                .iter()
                .any(|agent| agent.kind == AgentKind::Antigravity)
        );
    }

    #[test]
    fn grok_and_agy_candidates_include_installer_location() {
        let home = Path::new("/home/tester");
        assert!(
            candidate_paths("grok", home).contains(&home.join(".grok/bin/grok")),
            "Grok Build 安装脚本默认放在 ~/.grok/bin"
        );
        assert!(
            candidate_paths("agy", home).contains(&home.join(".local/bin/agy")),
            "agy CLI 默认放在 ~/.local/bin/agy"
        );
    }

    #[test]
    fn finds_binary_outside_path() {
        let temp = tempfile::tempdir().unwrap();
        let bin_dir = temp.path().join(".grok/bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        let bin = bin_dir.join("grok");
        std::fs::write(&bin, b"#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert_eq!(find_in_candidates("grok", temp.path()), Some(bin));
    }

    #[cfg(unix)]
    #[test]
    fn ignores_non_executable_candidate() {
        let temp = tempfile::tempdir().unwrap();
        let bin_dir = temp.path().join(".grok/bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        let bin = bin_dir.join("grok");
        std::fs::write(&bin, b"not a binary").unwrap();
        assert_eq!(find_in_candidates("grok", temp.path()), None);
    }

    #[test]
    fn infers_install_sources() {
        assert_eq!(
            infer_install_source(Path::new("/opt/homebrew/bin/codex")),
            "homebrew"
        );
        assert_eq!(
            infer_install_source(Path::new("/home/u/.nvm/versions/node/v22/bin/claude")),
            "nvm"
        );
        assert_eq!(
            infer_install_source(Path::new("/Applications/Antigravity.app")),
            "app_bundle"
        );
        assert_eq!(
            infer_install_source(Path::new(
                r"C:\Users\u\AppData\Local\Programs\Antigravity\Antigravity.exe"
            )),
            "app_bundle"
        );
        assert_eq!(
            infer_install_source(Path::new(
                "/home/u/.antigravity-server/bin/2.43.1/language_server"
            )),
            "wsl_remote"
        );
        assert_eq!(
            infer_install_source(Path::new("/home/u/.grok/bin/grok")),
            "native"
        );
        assert_eq!(
            infer_install_source(Path::new(
                r"C:\Users\u\AppData\Local\OpenAI\Codex\bin\abc123\codex.exe"
            )),
            "app_bundle"
        );
        assert_eq!(
            infer_install_source(Path::new(
                "/home/u/.codex/packages/app-server-daemon/releases/0.171.0-x86_64/bin/codex"
            )),
            "wsl_remote"
        );
        assert_eq!(
            infer_install_source(Path::new(
                "/home/u/.codex/packages/standalone/current/bin/codex"
            )),
            "native"
        );
        assert_eq!(
            infer_install_source(Path::new("/home/u/.claude/remote/ccd-cli/2.1.352-deadbeef")),
            "wsl_remote"
        );
        assert_eq!(
            infer_install_source(Path::new(
                r"C:\Users\u\AppData\Local\Packages\AnthropicPBC.Claude_fnn82j28hfe8t"
            )),
            "app_bundle"
        );
    }

    #[test]
    fn finds_windows_codex_desktop_and_wsl_packages() {
        let win_temp = tempfile::tempdir().unwrap();
        let older_dir = win_temp.path().join("AppData/Local/OpenAI/Codex/bin/aaa");
        let newer_dir = win_temp.path().join("AppData/Local/OpenAI/Codex/bin/bbb");
        std::fs::create_dir_all(&older_dir).unwrap();
        std::fs::create_dir_all(&newer_dir).unwrap();
        std::fs::write(older_dir.join("codex.exe"), b"old").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let newer_exe = newer_dir.join("codex.exe");
        std::fs::write(&newer_exe, b"new").unwrap();
        assert_eq!(
            find_windows_codex_desktop_bin(win_temp.path()),
            Some(newer_exe)
        );

        let wsl_temp = tempfile::tempdir().unwrap();
        for ver in ["0.99.0-x86_64", "0.171.0-x86_64"] {
            let bin_dir = wsl_temp
                .path()
                .join(".codex/packages/app-server-daemon/releases")
                .join(ver)
                .join("bin");
            std::fs::create_dir_all(&bin_dir).unwrap();
            let bin = bin_dir.join("codex");
            std::fs::write(&bin, b"#!/bin/sh\n").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        let (found_daemon, daemon_ver) = find_wsl_codex_package_bin(wsl_temp.path()).unwrap();
        assert_eq!(daemon_ver.as_deref(), Some("0.171.0"));
        assert!(found_daemon.to_string_lossy().contains("0.171.0-x86_64"));

        let standalone_dir = wsl_temp
            .path()
            .join(".codex/packages/standalone/current/bin");
        std::fs::create_dir_all(&standalone_dir).unwrap();
        let standalone = standalone_dir.join("codex");
        std::fs::write(&standalone, b"#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&standalone, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert_eq!(
            find_wsl_codex_package_bin(wsl_temp.path()),
            Some((standalone, None))
        );
    }

    #[test]
    fn finds_claude_wsl_ccd_cli_and_windows_desktop() {
        let wsl_temp = tempfile::tempdir().unwrap();
        let ccd_dir = wsl_temp.path().join(".claude/remote/ccd-cli");
        std::fs::create_dir_all(&ccd_dir).unwrap();
        for name in ["2.1.99-aaa", "2.1.352-bbb"] {
            let bin = ccd_dir.join(name);
            std::fs::write(&bin, b"#!/bin/sh\n").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        let (found, ver) = find_claude_wsl_ccd_cli(wsl_temp.path()).unwrap();
        assert_eq!(ver.as_deref(), Some("2.1.352"));
        assert_eq!(found, ccd_dir.join("2.1.352-bbb"));

        let win_temp = tempfile::tempdir().unwrap();
        assert_eq!(find_windows_claude_desktop(win_temp.path()), None);
        let cfg = win_temp
            .path()
            .join("AppData/Local/Claude/claude_desktop_config.json");
        std::fs::create_dir_all(cfg.parent().unwrap()).unwrap();
        std::fs::write(&cfg, b"{}").unwrap();
        assert_eq!(find_windows_claude_desktop(win_temp.path()), Some(cfg));

        let msix = win_temp
            .path()
            .join("AppData/Local/Packages/AnthropicPBC.Claude_abc123");
        std::fs::create_dir_all(&msix).unwrap();
        assert_eq!(find_windows_claude_desktop(win_temp.path()), Some(msix));

        let exe = win_temp
            .path()
            .join("AppData/Local/AnthropicClaude/claude.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, b"bin").unwrap();
        assert_eq!(find_windows_claude_desktop(win_temp.path()), Some(exe));
    }

    #[test]
    fn finds_latest_antigravity_wsl_server_by_semver() {
        let temp = tempfile::tempdir().unwrap();
        for ver in ["2.9.0", "2.43.1"] {
            let dir = temp.path().join(".antigravity-server/bin").join(ver);
            std::fs::create_dir_all(&dir).unwrap();
            let bin = dir.join("language_server");
            std::fs::write(&bin, b"#!/bin/sh\n").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        let (path, version) = find_antigravity_wsl_server(temp.path()).unwrap();
        assert_eq!(version, "2.43.1");
        assert_eq!(
            path,
            temp.path()
                .join(".antigravity-server/bin/2.43.1/language_server")
        );
    }

    #[test]
    fn reads_version_from_minimal_asar() {
        let temp = tempfile::tempdir().unwrap();
        let pkg_bytes = br#"{"name":"antigravity","version":"2.43.1"}"#;
        let manifest = format!(
            r#"{{"files":{{"package.json":{{"size":{},"offset":"0"}}}}}}"#,
            pkg_bytes.len()
        );
        let manifest_bytes = manifest.as_bytes();
        let pad = (4 - (manifest_bytes.len() % 4)) % 4;
        let string_pickle_size = 4u32 + manifest_bytes.len() as u32 + pad as u32;
        let payload_size = 4u32 + string_pickle_size;
        let asar_path = temp.path().join("app.asar");
        let mut data = Vec::new();
        data.extend_from_slice(&4u32.to_le_bytes());
        data.extend_from_slice(&payload_size.to_le_bytes());
        data.extend_from_slice(&string_pickle_size.to_le_bytes());
        data.extend_from_slice(&(manifest_bytes.len() as u32).to_le_bytes());
        data.extend_from_slice(manifest_bytes);
        data.extend(std::iter::repeat_n(0u8, pad));
        data.extend_from_slice(pkg_bytes);
        std::fs::write(&asar_path, data).unwrap();

        assert_eq!(
            read_asar_package_version(&asar_path),
            Some("2.43.1".to_string())
        );

        // 畸形/截断头部：payload_size=0、超大 json_len、截断文件均须安全返回 None
        let bad_payload = temp.path().join("bad_payload.asar");
        let mut bad = Vec::new();
        bad.extend_from_slice(&4u32.to_le_bytes());
        bad.extend_from_slice(&0u32.to_le_bytes());
        bad.extend_from_slice(&4u32.to_le_bytes());
        bad.extend_from_slice(&16u32.to_le_bytes());
        bad.extend_from_slice(b"0123456789abcdef");
        std::fs::write(&bad_payload, bad).unwrap();
        assert_eq!(read_asar_package_version(&bad_payload), None);

        let huge_manifest = temp.path().join("huge.asar");
        let mut huge = Vec::new();
        huge.extend_from_slice(&4u32.to_le_bytes());
        huge.extend_from_slice(&100u32.to_le_bytes());
        huge.extend_from_slice(&96u32.to_le_bytes());
        huge.extend_from_slice(&90u32.to_le_bytes());
        huge.extend_from_slice(b"tiny");
        std::fs::write(&huge_manifest, huge).unwrap();
        assert_eq!(read_asar_package_version(&huge_manifest), None);
    }

    #[test]
    fn env_label_includes_wsl_distro() {
        #[cfg(target_os = "linux")]
        {
            assert_eq!(env_label(Env::Wsl, Some("Ubuntu")), "WSL (Ubuntu)");
            assert_eq!(env_label(Env::Wsl, Some("  ")), "Linux");
            assert_eq!(env_label(Env::Wsl, None), "Linux");
        }
        assert_eq!(env_label(Env::Windows, Some("Ubuntu")), "Windows");
    }
}
