use cxc_core::agent::{
    self, AgentConfigInput, AgentKind, AgentSlotOptionsInput, RouteOverrideInput,
    SupplierBindingInput,
};
use cxc_core::config::{self, Config, Env};
use cxc_core::connectivity::{self, ModelTestOutcome, ModelTestResult, ReasoningProbeReport};
use cxc_core::detect::{self, DetectedAgent};
use cxc_core::protocol::{self, ProbeReport, Protocol};
use cxc_core::proxy::wsl_bridge::{WslBridgeManager, WslBridgeStatus};
use cxc_core::proxy::ProxyManager;
use cxc_core::supplier::{self, SupplierInput, SupplierModelDefaultsInput};
use cxc_core::sync::{self, merge::MergeReport, SyncConfig};
use cxc_core::target;
use serde::Serialize;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as AutostartManagerExt};

struct AppState {
    config_lock: tokio::sync::Mutex<()>,
    http: reqwest::Client,
    proxy: ProxyManager,
    wsl_bridge: WslBridgeManager,
    tray_status_item: std::sync::Mutex<Option<MenuItem<tauri::Wry>>>,
    bulk_test_cancels: std::sync::Mutex<
        std::collections::HashMap<String, std::sync::Arc<std::sync::atomic::AtomicBool>>,
    >,
}

#[derive(Serialize, Clone)]
struct ProxyStatusSnapshot {
    running: bool,
    port: u16,
    instance_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    wsl_bridge: WslBridgeStatus,
    auto_start_wsl_bridge: bool,
}

#[derive(Serialize)]
struct ConfigActionResponse {
    config: Config,
    warnings: Vec<String>,
}

#[derive(Serialize)]
struct ProbeResponse {
    config: Config,
    report: ProbeReport,
}

#[derive(Serialize)]
struct ModelsResponse {
    config: Config,
    models: Vec<String>,
    warnings: Vec<String>,
}

#[derive(Serialize)]
struct ModelTestResponse {
    config: Config,
    result: ModelTestResult,
}

#[derive(Serialize)]
struct BulkTestResponse {
    config: Config,
    outcomes: Vec<ModelTestOutcome>,
    total: usize,
    skipped: usize,
    cancelled: bool,
}

#[derive(Serialize)]
struct ReasoningProbeResponse {
    config: Config,
    report: ReasoningProbeReport,
    warnings: Vec<String>,
}

#[derive(Serialize, Clone)]
struct BulkTestProgress {
    supplier_id: String,
    done: usize,
    total: usize,
    skipped: usize,
    outcome: ModelTestOutcome,
}

#[derive(Serialize)]
struct SyncResponse {
    config: Config,
    report: MergeReport,
    warnings: Vec<String>,
}

#[derive(Serialize)]
struct UpdateAsset {
    name: String,
    url: String,
    size: u64,
}

#[derive(Serialize)]
struct UpdateInfo {
    current_version: String,
    latest_version: String,
    has_update: bool,
    release_name: String,
    release_url: String,
    release_notes: String,
    published_at: String,
    /// 当前平台最合适的安装包；没有匹配时为 None。
    download_url: Option<String>,
    assets: Vec<UpdateAsset>,
}

const RELEASES_API: &str = "https://api.github.com/repos/zhang3say/cxc/releases/latest";

/// 从 GitHub 标签里取出版本号：`cxc-desktop-v1.0.1` / `v1.0.1` / `1.0.1` → `1.0.1`。
/// 取第一个数字开始、连续的数字与点；遇到其它字符停止，所以 `v1.0.1-beta.1` → `1.0.1`。
fn parse_tag_version(tag: &str) -> String {
    let Some(start) = tag.find(|c: char| c.is_ascii_digit()) else {
        return String::new();
    };
    tag[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect::<String>()
        .trim_end_matches('.')
        .to_string()
}

/// 按平台挑安装包：Windows 优先 `-setup.exe`，macOS 按架构选 dmg，Linux 不发布安装包。
fn pick_asset_for(assets: &[UpdateAsset], os: &str, arch: &str) -> Option<String> {
    let find = |suffix: &str| {
        assets
            .iter()
            .find(|asset| asset.name.to_lowercase().ends_with(suffix))
            .map(|asset| asset.url.clone())
    };
    match os {
        "windows" => find("-setup.exe").or_else(|| find(".msi")),
        "macos" => match arch {
            "aarch64" => find("aarch64.dmg").or_else(|| find(".dmg")),
            _ => find("x64.dmg").or_else(|| find(".dmg")),
        },
        _ => None,
    }
}

fn version_parts(value: &str) -> Vec<u64> {
    value
        .split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

fn version_gt(left: &str, right: &str) -> bool {
    let left = version_parts(left);
    let right = version_parts(right);
    for index in 0..left.len().max(right.len()) {
        let a = left.get(index).copied().unwrap_or(0);
        let b = right.get(index).copied().unwrap_or(0);
        if a != b {
            return a > b;
        }
    }
    false
}

#[derive(serde::Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(serde::Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

async fn fetch_update_info(current: &str) -> Result<UpdateInfo, String> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("CXC/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|error| format!("无法创建网络请求：{error}"))?;
    let response = client
        .get(RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| format!("连接 GitHub 失败：{error}"))?;
    let status = response.status();
    if status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::TOO_MANY_REQUESTS
    {
        return Err("GitHub API 访问受限（未登录每小时 60 次），请稍后再试".to_string());
    }
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err("还没有可用的发布版本".to_string());
    }
    if !status.is_success() {
        return Err(format!("HTTP {status}"));
    }

    let release: GithubRelease = response
        .json()
        .await
        .map_err(|error| format!("解析发布信息失败：{error}"))?;
    let assets: Vec<UpdateAsset> = release
        .assets
        .into_iter()
        .map(|asset| UpdateAsset {
            name: asset.name,
            url: asset.browser_download_url,
            size: asset.size,
        })
        .collect();
    let latest = parse_tag_version(&release.tag_name);
    let download_url = pick_asset_for(&assets, std::env::consts::OS, std::env::consts::ARCH);
    Ok(UpdateInfo {
        has_update: !latest.is_empty() && version_gt(&latest, current),
        current_version: current.to_string(),
        latest_version: if latest.is_empty() {
            release.tag_name.clone()
        } else {
            latest
        },
        release_name: release.name.unwrap_or_else(|| release.tag_name.clone()),
        release_url: release.html_url,
        release_notes: release.body.unwrap_or_default(),
        published_at: release.published_at.unwrap_or_default(),
        download_url,
        assets,
    })
}

fn load_config() -> Result<Config, String> {
    config::load().map_err(|error| error.to_string())
}

fn save_config(cfg: &Config) -> Result<(), String> {
    config::save(cfg).map_err(|error| error.to_string())
}

fn parse_agent(value: &str) -> Result<AgentKind, String> {
    AgentKind::parse(value).ok_or_else(|| format!("未知 Agent：{value}"))
}

fn parse_protocol(value: &str) -> Result<Protocol, String> {
    Protocol::parse(value).ok_or_else(|| format!("未知协议：{value}"))
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(concat!("CXC/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| error.to_string())
}

fn format_tray_status_text(snapshot: &ProxyStatusSnapshot) -> String {
    if !snapshot.running {
        return match snapshot.error.as_deref() {
            Some(err) if !err.trim().is_empty() => {
                format!("代理未启动 · 端口 {} 异常", snapshot.port)
            }
            _ => format!("代理未启动 · 127.0.0.1:{}", snapshot.port),
        };
    }

    let wsl_suffix = match &snapshot.wsl_bridge {
        WslBridgeStatus::NotApplicable => String::new(),
        WslBridgeStatus::DirectMirrored => " · WSL Mirrored".to_string(),
        WslBridgeStatus::Bridged { distro } => format!(" · WSL 已桥接 ({distro})"),
        WslBridgeStatus::Unavailable { .. } => " · WSL 未连通".to_string(),
    };
    format!("代理运行中 · 127.0.0.1:{}{wsl_suffix}", snapshot.port)
}

async fn current_proxy_snapshot(state: &AppState) -> ProxyStatusSnapshot {
    let runtime = state.proxy.status().await;
    let wsl_bridge = state.wsl_bridge.status().await;
    let auto_start_wsl_bridge = load_config()
        .map(|cfg| cfg.proxy.auto_start_wsl_bridge)
        .unwrap_or(true);
    ProxyStatusSnapshot {
        running: runtime.running,
        port: runtime.port,
        instance_id: runtime.instance_id,
        error: runtime.error,
        wsl_bridge,
        auto_start_wsl_bridge,
    }
}

fn refresh_tray_status_text(app: &tauri::AppHandle, snapshot: &ProxyStatusSnapshot) {
    let text = format_tray_status_text(snapshot);
    let state = app.state::<AppState>();
    let item = state
        .tray_status_item
        .lock()
        .ok()
        .and_then(|guard| guard.clone());
    if let Some(item) = item {
        let _ = item.set_text(text);
    }
}

async fn emit_proxy_status(app: &tauri::AppHandle) -> ProxyStatusSnapshot {
    let state = app.state::<AppState>();
    let snapshot = current_proxy_snapshot(&state).await;
    refresh_tray_status_text(app, &snapshot);
    let _ = app.emit("proxy-status-updated", &snapshot);
    snapshot
}

#[tauri::command]
fn get_config() -> Result<Config, String> {
    load_config()
}

#[tauri::command]
async fn get_envs() -> Vec<Env> {
    tokio::task::spawn_blocking(detect::reachable_envs)
        .await
        .unwrap_or_default()
}

#[tauri::command]
async fn get_env_infos() -> Vec<detect::EnvInfo> {
    tokio::task::spawn_blocking(detect::env_infos)
        .await
        .unwrap_or_default()
}

#[tauri::command]
async fn detect_agents() -> Result<Vec<DetectedAgent>, String> {
    tokio::task::spawn_blocking(|| {
        let cfg = load_config()?;
        Ok(detect::detect_all(&cfg))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn get_path_env() -> String {
    detect::current_path()
}

#[tauri::command]
async fn get_proxy_status(
    state: tauri::State<'_, AppState>,
) -> Result<ProxyStatusSnapshot, String> {
    Ok(current_proxy_snapshot(&state).await)
}

#[tauri::command]
async fn save_proxy_port(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    port: u16,
) -> Result<ConfigActionResponse, String> {
    if port < 1024 {
        return Err("代理端口必须大于等于 1024（推荐使用 1024–65535）".to_string());
    }
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let old_port = cfg.proxy.port;

    if let Err(err) = state.proxy.start(port, &cfg).await {
        // 新端口绑定失败时尽力恢复旧端口监听，避免代理彻底中断。
        if old_port != port {
            let _ = state.proxy.start(old_port, &cfg).await;
        }
        let _ = emit_proxy_status(&app).await;
        return Err(err.to_string());
    }

    cfg.proxy.port = port;
    save_config(&cfg)?;

    let runtime = state.proxy.status().await;
    if runtime.running {
        let _ = state
            .wsl_bridge
            .sync(
                runtime.port,
                &runtime.instance_id,
                cfg.proxy.auto_start_wsl_bridge,
            )
            .await;
    }

    let warnings = agent::sync_all_connected_slots(&cfg);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = emit_proxy_status(&app).await;
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn reset_proxy_token(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    cfg.proxy.token = config::generate_proxy_token();
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_all_connected_slots(&cfg);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn set_wsl_bridge_enabled(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    enabled: bool,
) -> Result<ProxyStatusSnapshot, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    cfg.proxy.auto_start_wsl_bridge = enabled;
    save_config(&cfg)?;

    let runtime = state.proxy.status().await;
    if runtime.running {
        let _ = state
            .wsl_bridge
            .sync(runtime.port, &runtime.instance_id, enabled)
            .await;
    } else {
        state.wsl_bridge.stop().await;
    }
    let _ = app.emit("config-updated", &cfg);
    Ok(emit_proxy_status(&app).await)
}

#[tauri::command]
async fn reprobe_wsl_bridge(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<ProxyStatusSnapshot, String> {
    let _guard = state.config_lock.lock().await;
    let cfg = load_config()?;
    let runtime = state.proxy.status().await;
    if runtime.running {
        let _ = state
            .wsl_bridge
            .sync(
                runtime.port,
                &runtime.instance_id,
                cfg.proxy.auto_start_wsl_bridge,
            )
            .await;
    } else {
        state.wsl_bridge.stop().await;
    }
    Ok(emit_proxy_status(&app).await)
}

#[tauri::command]
fn get_autostart_enabled(app: tauri::AppHandle) -> Result<bool, String> {
    app.autolaunch()
        .is_enabled()
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn set_autostart_enabled(app: tauri::AppHandle, enabled: bool) -> Result<bool, String> {
    let autolaunch = app.autolaunch();
    if enabled {
        autolaunch.enable().map_err(|error| error.to_string())?;
    } else {
        autolaunch.disable().map_err(|error| error.to_string())?;
    }
    autolaunch.is_enabled().map_err(|error| error.to_string())
}

#[tauri::command]
async fn add_supplier(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    input: SupplierInput,
) -> Result<Config, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    supplier::add_supplier(&mut cfg, input).map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(cfg)
}

#[tauri::command]
async fn edit_supplier(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
    input: SupplierInput,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    supplier::edit_supplier(&mut cfg, &id, input).map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_all_connected_slots(&cfg);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn delete_supplier(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    supplier::remove_supplier(&mut cfg, &id).map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_all_connected_slots(&cfg);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn probe_supplier(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<ProbeResponse, String> {
    let (supplier, api_key) = {
        let cfg = load_config()?;
        let supplier = cfg
            .supplier(&id)
            .cloned()
            .ok_or_else(|| format!("供应商不存在：{id}"))?;
        let key = supplier
            .default_key()
            .ok_or_else(|| format!("中转站没有可用账号：{id}"))?
            .api_key
            .clone();
        (supplier, key)
    };
    let report = protocol::probe_supplier(&supplier, &api_key, &state.http).await;

    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    if let Some(target) = cfg.supplier_mut(&id) {
        target.protocols = report.protocols.clone();
        target.last_probe = Some(chrono::Local::now());
    }
    save_config(&cfg)?;
    let _ = update_tray_menu_with_config(&app, &cfg);
    Ok(ProbeResponse {
        config: cfg,
        report,
    })
}

#[tauri::command]
async fn fetch_supplier_models(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<ModelsResponse, String> {
    let (base_url, api_key) = {
        let cfg = load_config()?;
        let supplier = cfg
            .supplier(&id)
            .cloned()
            .ok_or_else(|| format!("供应商不存在：{id}"))?;
        let key = supplier
            .default_key()
            .ok_or_else(|| format!("中转站没有可用账号：{id}"))?
            .api_key
            .clone();
        (supplier.base_url, key)
    };
    let models = connectivity::fetch_models(&base_url, &api_key, &state.http)
        .await
        .map_err(|error| error.to_string())?;

    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    if let Some(target) = cfg.supplier_mut(&id) {
        supplier::replace_discovered_models(target, models.clone());
    }
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_all_connected_slots(&cfg);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ModelsResponse {
        config: cfg,
        models,
        warnings,
    })
}

#[tauri::command]
async fn set_supplier_model_enabled(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
    model: String,
    enabled: bool,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    supplier::set_model_enabled(&mut cfg, &id, &model, enabled)
        .map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_all_connected_slots(&cfg);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn update_supplier_model_defaults(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
    model: String,
    input: SupplierModelDefaultsInput,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    supplier::update_model_defaults(&mut cfg, &id, &model, input)
        .map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_all_connected_slots(&cfg);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn test_supplier_model(
    state: tauri::State<'_, AppState>,
    id: String,
    model: String,
    protocol: String,
    key_id: Option<String>,
) -> Result<ModelTestResponse, String> {
    let protocol = parse_protocol(&protocol)?;
    let (supplier, key_id_resolved, api_key) = {
        let cfg = load_config()?;
        let supplier = cfg
            .supplier(&id)
            .cloned()
            .ok_or_else(|| format!("供应商不存在：{id}"))?;
        let (key_id_resolved, api_key) = {
            let key = supplier::effective_key(&supplier, key_id.as_deref())
                .ok_or_else(|| format!("中转站没有可用账号：{id}"))?;
            (key.id.clone(), key.api_key.clone())
        };
        (supplier, key_id_resolved, api_key)
    };
    let result = connectivity::test_model(&supplier, &api_key, &model, protocol, &state.http).await;

    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    supplier::record_model_test(
        &mut cfg,
        &id,
        &model,
        protocol,
        Some(&key_id_resolved),
        result.ok,
        result.latency_ms,
        result.error.clone(),
    )
    .map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    Ok(ModelTestResponse {
        config: cfg,
        result,
    })
}

#[tauri::command]
async fn test_supplier_models(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
    key_id: Option<String>,
) -> Result<BulkTestResponse, String> {
    let (supplier, key_id_resolved, api_key) = {
        let cfg = load_config()?;
        let supplier = cfg
            .supplier(&id)
            .cloned()
            .ok_or_else(|| format!("供应商不存在：{id}"))?;
        let (key_id_resolved, api_key) = {
            let key = supplier::effective_key(&supplier, key_id.as_deref())
                .ok_or_else(|| format!("中转站没有可用账号：{id}"))?;
            (key.id.clone(), key.api_key.clone())
        };
        (supplier, key_id_resolved, api_key)
    };

    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    {
        if let Ok(mut map) = state.bulk_test_cancels.lock() {
            if let Some(prev) = map.insert(id.clone(), cancel.clone()) {
                prev.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }

    let progress_app = app.clone();
    let progress_supplier_id = id.clone();
    let summary = connectivity::test_supplier_models_with_progress(
        &supplier,
        &api_key,
        &state.http,
        cancel.clone(),
        move |done, total, skipped, outcome| {
            let _ = progress_app.emit(
                "supplier-test-progress",
                &BulkTestProgress {
                    supplier_id: progress_supplier_id.clone(),
                    done,
                    total,
                    skipped,
                    outcome: outcome.clone(),
                },
            );
        },
    )
    .await;

    if let Ok(mut map) = state.bulk_test_cancels.lock() {
        let should_remove = map
            .get(&id)
            .map(|entry| std::sync::Arc::ptr_eq(entry, &cancel))
            .unwrap_or(false);
        if should_remove {
            map.remove(&id);
        }
    }

    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let _ =
        supplier::record_model_outcomes(&mut cfg, &id, Some(&key_id_resolved), &summary.outcomes);
    save_config(&cfg)?;
    let _ = app.emit("config-updated", &cfg);
    Ok(BulkTestResponse {
        config: cfg,
        outcomes: summary.outcomes,
        total: summary.total,
        skipped: summary.skipped,
        cancelled: summary.cancelled,
    })
}

#[tauri::command]
fn cancel_supplier_test(state: tauri::State<'_, AppState>, id: String) -> bool {
    let flag = state
        .bulk_test_cancels
        .lock()
        .ok()
        .and_then(|map| map.get(&id).cloned());
    if let Some(cancel) = flag {
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[tauri::command]
async fn test_supplier_model_all(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
    model: String,
    protocols: Vec<String>,
    key_id: Option<String>,
) -> Result<BulkTestResponse, String> {
    let mut parsed_protocols = Vec::with_capacity(protocols.len());
    for raw in protocols {
        parsed_protocols.push(parse_protocol(&raw)?);
    }

    let (supplier, key_id_resolved, api_key) = {
        let cfg = load_config()?;
        let supplier = cfg
            .supplier(&id)
            .cloned()
            .ok_or_else(|| format!("供应商不存在：{id}"))?;
        let (key_id_resolved, api_key) = {
            let key = supplier::effective_key(&supplier, key_id.as_deref())
                .ok_or_else(|| format!("中转站没有可用账号：{id}"))?;
            (key.id.clone(), key.api_key.clone())
        };
        (supplier, key_id_resolved, api_key)
    };

    let outcomes = connectivity::test_model_protocols(
        &supplier,
        &api_key,
        &model,
        &parsed_protocols,
        &state.http,
    )
    .await;

    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let _ = supplier::record_model_outcomes(&mut cfg, &id, Some(&key_id_resolved), &outcomes);
    save_config(&cfg)?;
    let _ = app.emit("config-updated", &cfg);
    let total = outcomes.len();
    Ok(BulkTestResponse {
        config: cfg,
        outcomes,
        total,
        skipped: 0,
        cancelled: false,
    })
}

#[tauri::command]
async fn probe_model_reasoning(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
    model: String,
    protocol: String,
    key_id: Option<String>,
) -> Result<ReasoningProbeResponse, String> {
    let protocol = parse_protocol(&protocol)?;
    let (supplier, api_key) = {
        let cfg = load_config()?;
        let supplier = cfg
            .supplier(&id)
            .cloned()
            .ok_or_else(|| format!("供应商不存在：{id}"))?;
        let key = supplier::effective_key(&supplier, key_id.as_deref())
            .ok_or_else(|| format!("中转站没有可用账号：{id}"))?
            .api_key
            .clone();
        (supplier, key)
    };

    let report = connectivity::probe_model_reasoning_efforts(
        &supplier,
        &api_key,
        &model,
        protocol,
        &state.http,
    )
    .await;

    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    supplier::record_model_reasoning_efforts(&mut cfg, &id, &model, report.supported.clone())
        .map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_all_connected_slots(&cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ReasoningProbeResponse {
        config: cfg,
        report,
        warnings,
    })
}

#[tauri::command]
async fn add_binding(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    input: AgentConfigInput,
    set_default: bool,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    let auto_connect = input.enabled.unwrap_or(true);
    agent::add_binding(&mut cfg, kind, env, input, set_default)
        .map_err(|error| error.to_string())?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::reconcile_slot_connection(&mut cfg, kind, env, auto_connect);
    save_config(&cfg)?;
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn edit_binding(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    id: String,
    input: AgentConfigInput,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::edit_binding(&mut cfg, kind, env, &id, input).map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_connected_slot(&cfg, kind, env);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn delete_binding(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    id: String,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::delete_binding(&mut cfg, kind, env, &id).map_err(|error| error.to_string())?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::reconcile_slot_connection(&mut cfg, kind, env, false);
    save_config(&cfg)?;
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn set_default_binding(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    id: String,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::set_default_binding(&mut cfg, kind, env, &id).map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_connected_slot(&cfg, kind, env);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn set_default_route_alias(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    alias: String,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::set_default_alias(&mut cfg, kind, env, &alias).map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_connected_slot(&cfg, kind, env);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn add_supplier_binding(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    input: SupplierBindingInput,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::add_supplier_binding(&mut cfg, kind, env, input).map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_connected_slot(&cfg, kind, env);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn edit_supplier_binding(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    id: String,
    input: SupplierBindingInput,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::edit_supplier_binding(&mut cfg, kind, env, &id, input)
        .map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_connected_slot(&cfg, kind, env);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn delete_supplier_binding(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    id: String,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::delete_supplier_binding(&mut cfg, kind, env, &id).map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_connected_slot(&cfg, kind, env);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn set_supplier_binding_enabled(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    id: String,
    enabled: bool,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::set_supplier_binding_enabled(&mut cfg, kind, env, &id, enabled)
        .map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_connected_slot(&cfg, kind, env);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn upsert_route_override(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    input: RouteOverrideInput,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::upsert_route_override(&mut cfg, kind, env, input).map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_connected_slot(&cfg, kind, env);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn reset_route_override(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    binding_id: String,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::reset_route_override(&mut cfg, kind, env, &binding_id)
        .map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_connected_slot(&cfg, kind, env);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn update_agent_slot_options(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    input: AgentSlotOptionsInput,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::update_slot_options(&mut cfg, kind, env, input).map_err(|error| error.to_string())?;
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_connected_slot(&cfg, kind, env);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn toggle_agent_model(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    supplier_id: String,
    model: String,
    enabled: bool,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::toggle_agent_model(&mut cfg, kind, env, &supplier_id, &model, enabled)
        .map_err(|error| error.to_string())?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::reconcile_slot_connection(&mut cfg, kind, env, enabled);
    save_config(&cfg)?;
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn set_agent_supplier_models(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    supplier_id: String,
    enabled: bool,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::set_agent_supplier_models(&mut cfg, kind, env, &supplier_id, enabled)
        .map_err(|error| error.to_string())?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::reconcile_slot_connection(&mut cfg, kind, env, enabled);
    save_config(&cfg)?;
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn set_agent_all_models(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    enabled: bool,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::set_agent_all_models(&mut cfg, kind, env, enabled).map_err(|error| error.to_string())?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::reconcile_slot_connection(&mut cfg, kind, env, enabled);
    save_config(&cfg)?;
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn set_binding_enabled(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    id: String,
    enabled: bool,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    agent::set_binding_enabled(&mut cfg, kind, env, &id, enabled)
        .map_err(|error| error.to_string())?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::reconcile_slot_connection(&mut cfg, kind, env, enabled);
    save_config(&cfg)?;
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn set_antigravity_wire_protocol(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
    protocol: String,
) -> Result<ConfigActionResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    let protocol = parse_protocol(&protocol)?;
    agent::set_antigravity_wire_protocol(&mut cfg, kind, env, protocol)
        .map_err(|error| error.to_string())?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::reconcile_slot_connection(&mut cfg, kind, env, true);
    save_config(&cfg)?;
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(ConfigActionResponse {
        config: cfg,
        warnings,
    })
}

#[tauri::command]
async fn connect_agent(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
) -> Result<Config, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    {
        let adapter = target::adapter_for(kind);
        agent::connect_agent(&mut cfg, kind, env, adapter.as_ref())
            .map_err(|error| error.to_string())?;
    }
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let _ = update_tray_menu_with_config(&app, &cfg);
    notify_written(kind, env, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(cfg)
}

#[tauri::command]
async fn rewrite_agent(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
) -> Result<Config, String> {
    let _guard = state.config_lock.lock().await;
    let cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    {
        let adapter = target::adapter_for(kind);
        agent::rewrite(&cfg, kind, env, adapter.as_ref()).map_err(|error| error.to_string())?;
    }
    state.proxy.reload(&cfg).await;
    notify_written(kind, env, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(cfg)
}

#[tauri::command]
async fn disconnect_agent(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    agent: String,
    env: String,
) -> Result<Config, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    {
        let adapter = target::adapter_for(kind);
        agent::disconnect_agent(&mut cfg, kind, env, adapter.as_ref())
            .map_err(|error| error.to_string())?;
    }
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(cfg)
}

#[tauri::command]
fn preview_agent_apply(agent: String, env: String) -> Result<target::ApplyPreview, String> {
    let cfg = load_config()?;
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    let adapter = target::adapter_for(kind);
    agent::preview_slot(&cfg, kind, env, adapter.as_ref()).map_err(|error| error.to_string())
}

#[tauri::command]
async fn get_agent_usage(
    agent: String,
    env: String,
    force_refresh: Option<bool>,
) -> Result<cxc_core::usage::AgentUsageSnapshot, String> {
    let kind = parse_agent(&agent)?;
    let env = Env::parse(&env);
    Ok(cxc_core::usage::get_agent_usage(kind, env, force_refresh.unwrap_or(false)).await)
}

#[tauri::command]
fn get_sync_config() -> Result<SyncConfig, String> {
    Ok(config::get_sync_config(&load_config()?))
}

#[tauri::command]
fn save_sync_config(sync: SyncConfig) -> Result<Config, String> {
    let mut cfg = load_config()?;
    config::update_sync_config(&mut cfg, sync);
    save_config(&cfg)?;
    Ok(cfg)
}

#[tauri::command]
async fn test_gist_connection(token: String, gist_id: Option<String>) -> Result<String, String> {
    sync::test_gist_connection(&token, gist_id.as_deref())
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn sync_push(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<SyncResponse, String> {
    let (snapshot_cfg, mut sync_config) = {
        let cfg = load_config()?;
        let sc = config::get_sync_config(&cfg);
        (cfg, sc)
    };
    sync::push_to_gist(&snapshot_cfg, &mut sync_config)
        .await
        .map_err(|error| error.to_string())?;

    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    config::update_sync_config(&mut cfg, sync_config);
    save_config(&cfg)?;
    let _ = update_tray_menu_with_config(&app, &cfg);
    Ok(SyncResponse {
        config: cfg,
        report: MergeReport::default(),
        warnings: Vec::new(),
    })
}

#[tauri::command]
async fn sync_pull(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<SyncResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let mut sync_config = config::get_sync_config(&cfg);
    let report = sync::pull_from_gist(&mut cfg, &mut sync_config, sync::merge::SyncMode::Overwrite)
        .await
        .map_err(|error| error.to_string())?;
    config::update_sync_config(&mut cfg, sync_config);
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_all_connected_slots(&cfg);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(SyncResponse {
        config: cfg,
        report,
        warnings,
    })
}

#[tauri::command]
async fn sync_merge(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<SyncResponse, String> {
    let _guard = state.config_lock.lock().await;
    let mut cfg = load_config()?;
    let mut sync_config = config::get_sync_config(&cfg);
    let report = sync::pull_from_gist(&mut cfg, &mut sync_config, sync::merge::SyncMode::Merge)
        .await
        .map_err(|error| error.to_string())?;
    config::update_sync_config(&mut cfg, sync_config);
    save_config(&cfg)?;
    state.proxy.reload(&cfg).await;
    let warnings = agent::sync_all_connected_slots(&cfg);
    let _ = update_tray_menu_with_config(&app, &cfg);
    let _ = app.emit("config-updated", &cfg);
    Ok(SyncResponse {
        config: cfg,
        report,
        warnings,
    })
}

#[tauri::command]
fn get_app_version(app: tauri::AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
async fn check_update(app: tauri::AppHandle) -> Result<UpdateInfo, String> {
    let current = app.package_info().version.to_string();
    fetch_update_info(&current).await
}

fn agent_label(kind: AgentKind, env: Env) -> String {
    format!("{} ({})", kind.display_name(), env.label())
}

fn update_tray_menu_with_config(app: &tauri::AppHandle, cfg: &Config) -> Result<(), String> {
    let menu = Menu::new(app).map_err(|error| error.to_string())?;

    let state = app.state::<AppState>();
    let existing_status_text = state
        .tray_status_item
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().and_then(|item| item.text().ok()))
        .unwrap_or_else(|| format!("代理启动中 · 127.0.0.1:{}", cfg.proxy.port));
    let status_item = MenuItem::with_id(
        app,
        "proxy_status",
        existing_status_text,
        false,
        None::<&str>,
    )
    .map_err(|error| error.to_string())?;
    menu.append(&status_item)
        .map_err(|error| error.to_string())?;
    if let Ok(mut guard) = state.tray_status_item.lock() {
        *guard = Some(status_item);
    }

    let top_sep = PredefinedMenuItem::separator(app).map_err(|error| error.to_string())?;
    menu.append(&top_sep).map_err(|error| error.to_string())?;

    let mut has_connected = false;
    for env in detect::reachable_envs() {
        for kind in AgentKind::ALL {
            let Some(slot) = cfg.slot_of(kind, env) else {
                continue;
            };
            if !slot.connected {
                continue;
            }
            has_connected = true;
            let default_alias = agent::default_route_alias(cfg, kind, env);
            let alias = default_alias.as_deref().unwrap_or("无启用模型");
            let label = format!("{} · {}", agent_label(kind, env), alias);
            let item = CheckMenuItem::with_id(
                app,
                format!("rewrite:{}:{}", kind.as_str(), env.as_str()),
                label,
                true,
                true,
                None::<&str>,
            )
            .map_err(|error| error.to_string())?;
            menu.append(&item).map_err(|error| error.to_string())?;
        }
    }

    if has_connected {
        let separator = PredefinedMenuItem::separator(app).map_err(|error| error.to_string())?;
        menu.append(&separator).map_err(|error| error.to_string())?;
    }

    let show = MenuItem::with_id(
        app,
        "show_window",
        "打开 CXC / Open CXC",
        true,
        None::<&str>,
    )
    .map_err(|error| error.to_string())?;
    menu.append(&show).map_err(|error| error.to_string())?;
    let quit = MenuItem::with_id(app, "quit", "退出 / Quit", true, None::<&str>)
        .map_err(|error| error.to_string())?;
    menu.append(&quit).map_err(|error| error.to_string())?;

    if let Some(tray) = app.tray_by_id("cxc_tray") {
        tray.set_menu(Some(menu))
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn update_tray_menu(app: &tauri::AppHandle) -> Result<(), String> {
    let cfg = load_config()?;
    update_tray_menu_with_config(app, &cfg)
}

fn notify_written(kind: AgentKind, env: Env, cfg: &Config) {
    let Some(display) = agent::default_route_alias(cfg, kind, env) else {
        return;
    };
    let title = agent_label(kind, env);
    let body = format!("已接入本地代理 · 默认 {display}");
    std::thread::spawn(move || {
        let _ = notify_rust::Notification::new()
            .summary(&title)
            .body(&body)
            .show();
    });
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

// 与 tauri.conf.json 的 identifier 保持一致，供任务栏分组与系统通知使用。
#[cfg(target_os = "windows")]
fn set_app_user_model_id() {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
    }

    let app_id: Vec<u16> = "com.cxc.desktop\0".encode_utf16().collect();
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(app_id.as_ptr());
    }
}

// Tauri 只设置小图标，任务栏按钮读取的是大图标。这里从 exe 资源里再补一次。
#[cfg(target_os = "windows")]
fn apply_taskbar_icon(window: &tauri::WebviewWindow) {
    const WM_SETICON: u32 = 0x0080;
    const ICON_BIG: usize = 1;
    const IMAGE_ICON: u32 = 1;
    const LR_DEFAULTSIZE: u32 = 0x0040;
    const LR_SHARED: u32 = 0x8000;
    const ICON_RESOURCE_ID: usize = 32512;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn LoadImageW(
            instance: isize,
            name: *const u16,
            kind: u32,
            cx: i32,
            cy: i32,
            load: u32,
        ) -> isize;
        fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    }

    let Ok(hwnd) = window.hwnd() else {
        return;
    };

    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        if instance == 0 {
            return;
        }
        let icon = LoadImageW(
            instance,
            ICON_RESOURCE_ID as *const u16,
            IMAGE_ICON,
            0,
            0,
            LR_DEFAULTSIZE | LR_SHARED,
        );
        if icon != 0 {
            SendMessageW(hwnd.0 as isize, WM_SETICON, ICON_BIG, icon);
        }
    }
}

fn rewrite_from_tray(app: &tauri::AppHandle, agent: &str, env: &str) {
    let Ok(kind) = parse_agent(agent) else {
        return;
    };
    let env = Env::parse(env);
    let Ok(cfg) = load_config() else {
        return;
    };
    let adapter = target::adapter_for(kind);
    if agent::rewrite(&cfg, kind, env, adapter.as_ref()).is_ok() {
        notify_written(kind, env, &cfg);
        let _ = app.emit("config-updated", &cfg);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "windows")]
    set_app_user_model_id();

    let http = http_client().unwrap_or_default();
    tauri::Builder::default()
        .manage(AppState {
            config_lock: tokio::sync::Mutex::new(()),
            http,
            proxy: ProxyManager::new(),
            wsl_bridge: WslBridgeManager::new(),
            tray_status_item: std::sync::Mutex::new(None),
            bulk_test_cancels: std::sync::Mutex::new(std::collections::HashMap::new()),
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .setup(|app| {
            let handle = app.handle().clone();

            #[cfg(target_os = "macos")]
            const TRAY_ICON_BYTES: &[u8] = include_bytes!("../icons/tray_iconTemplate.png");
            #[cfg(not(target_os = "macos"))]
            const TRAY_ICON_BYTES: &[u8] = include_bytes!("../icons/tray_icon.png");

            let tray_icon =
                tauri::image::Image::from_bytes(TRAY_ICON_BYTES).expect("Failed to load tray icon");

            let _tray = TrayIconBuilder::with_id("cxc_tray")
                .icon(tray_icon)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                })
                .on_menu_event(|app, event| {
                    let id = event.id.as_ref();
                    if id == "quit" {
                        let app_handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = app_handle.state::<AppState>();
                            state.wsl_bridge.stop().await;
                            state.proxy.stop().await;
                            app_handle.exit(0);
                        });
                    } else if id == "show_window" {
                        show_main_window(app);
                    } else if let Some(rest) = id.strip_prefix("rewrite:") {
                        let mut parts = rest.splitn(2, ':');
                        if let (Some(agent), Some(env)) = (parts.next(), parts.next()) {
                            rewrite_from_tray(app, agent, env);
                        }
                    }
                })
                .build(app)?;

            let _ = update_tray_menu(&handle);

            // 启动时自动拉起本地代理与 WSL 探测/桥接；端口冲突绝不 panic。
            let boot_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                let state = boot_handle.state::<AppState>();
                let cfg = load_config().unwrap_or_default();
                if let Ok(runtime) = state.proxy.start(cfg.proxy.port, &cfg).await {
                    let _ = state
                        .wsl_bridge
                        .sync(
                            runtime.port,
                            &runtime.instance_id,
                            cfg.proxy.auto_start_wsl_bridge,
                        )
                        .await;
                }
                let _ = emit_proxy_status(&boot_handle).await;
            });

            // 仅非开机自启模式显示主窗口；开机自启静默驻留托盘。
            let is_autostart = std::env::args().any(|arg| arg == "--autostart");
            if let Some(window) = app.get_webview_window("main") {
                if let Some(icon) = app.default_window_icon() {
                    let _ = window.set_icon(icon.clone());
                }
                #[cfg(target_os = "windows")]
                apply_taskbar_icon(&window);
                if !is_autostart {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            get_envs,
            get_env_infos,
            detect_agents,
            get_path_env,
            get_proxy_status,
            save_proxy_port,
            reset_proxy_token,
            set_wsl_bridge_enabled,
            reprobe_wsl_bridge,
            get_autostart_enabled,
            set_autostart_enabled,
            add_supplier,
            edit_supplier,
            delete_supplier,
            probe_supplier,
            fetch_supplier_models,
            set_supplier_model_enabled,
            update_supplier_model_defaults,
            test_supplier_model,
            test_supplier_model_all,
            test_supplier_models,
            cancel_supplier_test,
            probe_model_reasoning,
            add_binding,
            edit_binding,
            delete_binding,
            set_default_binding,
            set_default_route_alias,
            set_binding_enabled,
            add_supplier_binding,
            edit_supplier_binding,
            delete_supplier_binding,
            set_supplier_binding_enabled,
            toggle_agent_model,
            set_agent_supplier_models,
            set_agent_all_models,
            upsert_route_override,
            reset_route_override,
            update_agent_slot_options,
            set_antigravity_wire_protocol,
            connect_agent,
            rewrite_agent,
            disconnect_agent,
            preview_agent_apply,
            get_agent_usage,
            get_sync_config,
            save_sync_config,
            test_gist_connection,
            sync_push,
            sync_pull,
            sync_merge,
            get_app_version,
            check_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running CXC");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> UpdateAsset {
        UpdateAsset {
            name: name.to_string(),
            url: format!("https://example.com/{name}"),
            size: 1,
        }
    }

    #[test]
    fn parses_release_tag_versions() {
        assert_eq!(parse_tag_version("cxc-desktop-v1.0.1"), "1.0.1");
        assert_eq!(parse_tag_version("v1.0.1"), "1.0.1");
        assert_eq!(parse_tag_version("1.0.1"), "1.0.1");
        assert_eq!(parse_tag_version("v1.0.1-beta.1"), "1.0.1");
        assert_eq!(parse_tag_version("cxc-desktop-v2.0.0."), "2.0.0");
        assert_eq!(parse_tag_version("no-version"), "");
    }

    #[test]
    fn compares_versions_numerically() {
        assert!(version_gt("1.0.10", "1.0.9"));
        assert!(version_gt("1.1.0", "1.0.9"));
        assert!(!version_gt("1.0.1", "1.0.1"));
        assert!(!version_gt("1.0", "1.0.0"));
        assert!(version_gt("1.0.1", "1.0"));
        assert!(!version_gt("0.9.9", "1.0.0"));
    }

    #[test]
    fn picks_windows_installer() {
        let assets = vec![
            asset("CXC_1.0.1_x64_en-US.msi"),
            asset("CXC_1.0.1_x64-setup.exe"),
            asset("CXC_1.0.1_aarch64.dmg"),
        ];
        assert_eq!(
            pick_asset_for(&assets, "windows", "x86_64").as_deref(),
            Some("https://example.com/CXC_1.0.1_x64-setup.exe")
        );
    }

    #[test]
    fn falls_back_to_msi_on_windows() {
        let assets = vec![asset("CXC_1.0.1_x64_en-US.msi")];
        assert_eq!(
            pick_asset_for(&assets, "windows", "x86_64").as_deref(),
            Some("https://example.com/CXC_1.0.1_x64_en-US.msi")
        );
    }

    #[test]
    fn picks_macos_dmg_by_arch() {
        let assets = vec![asset("CXC_1.0.1_x64.dmg"), asset("CXC_1.0.1_aarch64.dmg")];
        assert_eq!(
            pick_asset_for(&assets, "macos", "aarch64").as_deref(),
            Some("https://example.com/CXC_1.0.1_aarch64.dmg")
        );
        assert_eq!(
            pick_asset_for(&assets, "macos", "x86_64").as_deref(),
            Some("https://example.com/CXC_1.0.1_x64.dmg")
        );
    }

    #[test]
    fn matches_asset_names_case_insensitively() {
        let assets = vec![asset("CXC_1.0.1_X64-SETUP.EXE")];
        assert_eq!(
            pick_asset_for(&assets, "windows", "x86_64").as_deref(),
            Some("https://example.com/CXC_1.0.1_X64-SETUP.EXE")
        );
    }

    #[test]
    fn returns_none_without_matching_asset() {
        let assets = vec![asset("CXC_1.0.1_aarch64.dmg")];
        assert_eq!(pick_asset_for(&assets, "linux", "x86_64"), None);
        assert_eq!(pick_asset_for(&[], "windows", "x86_64"), None);
    }

    #[tokio::test]
    #[ignore = "需要网络，手动执行 cargo test -p cxc-desktop live_check_update -- --ignored"]
    async fn live_check_update() {
        let info = fetch_update_info("0.1.1").await.expect("请求 GitHub 失败");
        assert!(!info.latest_version.is_empty());
        assert!(info.latest_version.chars().next().unwrap().is_ascii_digit());
        assert!(info.has_update);
        assert!(!info.release_notes.is_empty());
    }
}
