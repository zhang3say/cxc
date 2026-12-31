pub mod auth;
pub mod catalog;
pub mod forward;
pub mod route_table;
pub mod wsl_bridge;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, head, post};
use axum::{Json, Router, middleware};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::{Mutex, RwLock, oneshot};
use tokio::task::JoinHandle;

use crate::agent::AgentKind;
use crate::config::{Config, Env};
use crate::protocol::Protocol;
use route_table::RouteTable;

/// 本地代理核心错误。
#[derive(Error, Debug)]
pub enum ProxyError {
    #[error("端口 {port} 已被占用或无法绑定，请在设置中更换代理端口：{source}")]
    BindFailed { port: u16, source: std::io::Error },
    #[error("构建上游 HTTP 客户端失败：{0}")]
    ClientBuild(String),
    #[error("未知模型别名：{0}")]
    UnknownAlias(String),
    #[error("上游连接失败：{0}")]
    UpstreamConnect(String),
}

/// 代理运行状态快照（不含敏感 Token）。
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ProxyRuntimeStatus {
    pub running: bool,
    pub port: u16,
    pub instance_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// 共享给 axum handler 的轻量状态。
#[derive(Clone)]
pub struct ProxyState {
    pub instance_id: String,
    pub port: u16,
    pub routes: Arc<RwLock<RouteTable>>,
    pub client: reqwest::Client,
}

struct RunningProxy {
    port: u16,
    instance_id: String,
    routes: Arc<RwLock<RouteTable>>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
}

/// 管理内嵌于 Tokio 运行时的本地代理实例（支持热更新与换端口重启）。
pub struct ProxyManager {
    inner: Mutex<Option<RunningProxy>>,
    last_error: Mutex<Option<String>>,
    last_port: Mutex<u16>,
}

impl Default for ProxyManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ProxyManager {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
            last_error: Mutex::new(None),
            last_port: Mutex::new(crate::config::DEFAULT_PROXY_PORT),
        }
    }

    /// 绑定 `127.0.0.1:<port>` 并启动本地代理。
    pub async fn start(&self, port: u16, cfg: &Config) -> Result<ProxyRuntimeStatus, ProxyError> {
        self.stop().await;
        *self.last_port.lock().await = port;

        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let listener = TcpListener::bind(addr).await.map_err(|source| {
            let msg = format!("端口 {port} 已被占用或无法绑定：{source}");
            if let Ok(mut err) = self.last_error.try_lock() {
                *err = Some(msg);
            }
            ProxyError::BindFailed { port, source }
        })?;
        let actual_port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
        let instance_id = crate::supplier::new_id();
        let routes = Arc::new(RwLock::new(RouteTable::from_config(cfg)));
        let client = forward::build_streaming_client()?;

        let state = ProxyState {
            instance_id: instance_id.clone(),
            port: actual_port,
            routes: routes.clone(),
            client,
        };
        let app = build_router(state);

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = shutdown_rx.await;
                })
                .await;
        });

        *self.last_error.lock().await = None;
        *self.last_port.lock().await = actual_port;
        *self.inner.lock().await = Some(RunningProxy {
            port: actual_port,
            instance_id: instance_id.clone(),
            routes,
            shutdown_tx: Some(shutdown_tx),
            task,
        });

        Ok(ProxyRuntimeStatus {
            running: true,
            port: actual_port,
            instance_id,
            error: None,
        })
    }

    /// 原子替换内存路由表，不重启监听也不中断在途 SSE 流。
    pub async fn reload(&self, cfg: &Config) {
        let routes_arc = {
            let guard = self.inner.lock().await;
            guard.as_ref().map(|running| running.routes.clone())
        };
        if let Some(routes) = routes_arc {
            let new_table = RouteTable::from_config(cfg);
            let mut write_guard = routes.write().await;
            *write_guard = new_table;
        }
    }

    /// 优雅停止本地代理。
    pub async fn stop(&self) {
        let running = self.inner.lock().await.take();
        if let Some(mut r) = running {
            if let Some(tx) = r.shutdown_tx.take() {
                let _ = tx.send(());
            }
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), &mut r.task).await;
        }
    }

    /// 返回当前运行状态快照。
    pub async fn status(&self) -> ProxyRuntimeStatus {
        let guard = self.inner.lock().await;
        if let Some(running) = guard.as_ref() {
            ProxyRuntimeStatus {
                running: true,
                port: running.port,
                instance_id: running.instance_id.clone(),
                error: None,
            }
        } else {
            ProxyRuntimeStatus {
                running: false,
                port: *self.last_port.lock().await,
                instance_id: String::new(),
                error: self.last_error.lock().await.clone(),
            }
        }
    }
}

pub fn build_router(state: ProxyState) -> Router {
    let protected = Router::new()
        .route("/a/ping", get(|| async { Json(json!({"ok": true})) }))
        // Codex 专属端点（Responses + 原生 Catalog）
        .route("/a/codex/{env}/v1/models", get(codex_models))
        .route("/a/codex/{env}/v1/responses", post(codex_responses))
        .route(
            "/a/codex/{env}/v1/responses/{*subpath}",
            post(codex_responses_subpath),
        )
        // Claude Code 专属端点
        .route("/a/claude/{env}/v1/models", get(claude_models))
        .route("/a/claude/{env}/api/hello", head(claude_hello))
        .route("/a/claude/{env}/v1/messages", post(claude_messages))
        .route(
            "/a/claude/{env}/v1/messages/count_tokens",
            post(claude_count_tokens),
        )
        // Claude Desktop 3P Gateway 专属端点（与 Claude Code 路由隔离）
        .route(
            "/a/claude_desktop/{env}/v1/models",
            get(claude_desktop_models),
        )
        .route("/a/claude_desktop/{env}/api/hello", head(claude_hello))
        .route(
            "/a/claude_desktop/{env}/v1/messages",
            post(claude_desktop_messages),
        )
        .route(
            "/a/claude_desktop/{env}/v1/messages/count_tokens",
            post(claude_desktop_count_tokens),
        )
        // Antigravity OpenAI 别名路径（与 chat/v1 等价）
        .route(
            "/a/antigravity/{env}/openai/v1/models",
            get(antigravity_openai_models),
        )
        .route(
            "/a/antigravity/{env}/openai/v1/chat/completions",
            post(antigravity_openai_chat),
        )
        // 通用 OpenAI Chat
        .route("/a/{agent}/{env}/chat/v1/models", get(generic_chat_models))
        .route(
            "/a/{agent}/{env}/chat/v1/chat/completions",
            post(generic_chat_completions),
        )
        // 通用 OpenAI Responses
        .route(
            "/a/{agent}/{env}/responses/v1/models",
            get(generic_responses_models),
        )
        .route(
            "/a/{agent}/{env}/responses/v1/responses",
            post(generic_responses),
        )
        .route(
            "/a/{agent}/{env}/responses/v1/responses/{*subpath}",
            post(generic_responses_subpath),
        )
        // 通用 Anthropic Messages
        .route(
            "/a/{agent}/{env}/anthropic/v1/models",
            get(generic_anthropic_models),
        )
        .route(
            "/a/{agent}/{env}/anthropic/v1/messages",
            post(generic_anthropic_messages),
        )
        .route(
            "/a/{agent}/{env}/anthropic/v1/messages/count_tokens",
            post(generic_anthropic_count_tokens),
        )
        // 通用 Google Gemini GenAI
        .route(
            "/a/{agent}/{env}/genai/v1beta/models",
            get(generic_genai_models),
        )
        .route(
            "/a/{agent}/{env}/genai/v1/models",
            get(generic_genai_models),
        )
        .route(
            "/a/{agent}/{env}/genai/v1beta/models/{*rest}",
            post(generic_genai_forward),
        )
        // 关闭 axum 默认 2MB 请求体限制，支持多模态与超长上下文透传。
        .layer(DefaultBodyLimit::disable())
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_local_token,
        ));

    Router::new()
        .route("/health", get(health_handler))
        .merge(protected)
        .with_state(state)
}

async fn health_handler(State(state): State<ProxyState>) -> Json<Value> {
    Json(json!({
        "ok": true,
        "instance_id": state.instance_id,
        "port": state.port,
    }))
}

fn parse_env_strict(raw: &str) -> Option<Env> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "wsl" => Some(Env::Wsl),
        "windows" => Some(Env::Windows),
        _ => None,
    }
}

fn bad_target_response() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(
            json!({ "error": { "message": "无效的 Agent 或环境路径", "type": "not_found_error" } }),
        ),
    )
        .into_response()
}

async fn list_routes(
    state: &ProxyState,
    kind: AgentKind,
    env: Env,
    protocol: Protocol,
) -> Vec<route_table::ResolvedRoute> {
    let table = state.routes.read().await;
    table.list(kind, env, protocol)
}

#[allow(clippy::too_many_arguments)]
async fn resolve_json_and_forward(
    state: &ProxyState,
    kind: AgentKind,
    env: Env,
    protocol: Protocol,
    subpath: &str,
    uri: &Uri,
    headers: &HeaderMap,
    body: Bytes,
) -> Response {
    let Some(requested_model) = forward::extract_json_model(&body) else {
        return forward::protocol_error_response(
            protocol,
            StatusCode::BAD_REQUEST,
            "请求体缺少有效的 model 字段",
        );
    };
    let resolved = {
        let table = state.routes.read().await;
        table.resolve(kind, env, protocol, &requested_model)
    };
    let Some(route) = resolved else {
        return forward::protocol_error_response(
            protocol,
            StatusCode::NOT_FOUND,
            &format!("未知或已禁用的模型别名：{requested_model}"),
        );
    };
    let rewritten = forward::rewrite_model_in_json(body, &requested_model, &route.real_model);
    forward::forward_request(
        &state.client,
        &route,
        subpath,
        uri.query(),
        headers,
        rewritten,
    )
    .await
}

async fn codex_models(State(state): State<ProxyState>, Path(env): Path<String>) -> Response {
    let Some(env) = parse_env_strict(&env) else {
        return bad_target_response();
    };
    let routes = list_routes(&state, AgentKind::Codex, env, Protocol::Responses).await;
    Json(catalog::codex_models_response(&routes)).into_response()
}

async fn codex_responses(
    State(state): State<ProxyState>,
    Path(env): Path<String>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(env) = parse_env_strict(&env) else {
        return bad_target_response();
    };
    resolve_json_and_forward(
        &state,
        AgentKind::Codex,
        env,
        Protocol::Responses,
        "",
        &uri,
        &headers,
        body,
    )
    .await
}

async fn codex_responses_subpath(
    State(state): State<ProxyState>,
    Path((env, subpath)): Path<(String, String)>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(env) = parse_env_strict(&env) else {
        return bad_target_response();
    };
    resolve_json_and_forward(
        &state,
        AgentKind::Codex,
        env,
        Protocol::Responses,
        &subpath,
        &uri,
        &headers,
        body,
    )
    .await
}

async fn claude_models(State(state): State<ProxyState>, Path(env): Path<String>) -> Response {
    let Some(env) = parse_env_strict(&env) else {
        return bad_target_response();
    };
    let routes = list_routes(&state, AgentKind::Claude, env, Protocol::Messages).await;
    Json(catalog::anthropic_models_response(&routes)).into_response()
}

async fn claude_hello(Path(env): Path<String>) -> Response {
    if parse_env_strict(&env).is_none() {
        return bad_target_response();
    }
    StatusCode::OK.into_response()
}

async fn claude_messages(
    State(state): State<ProxyState>,
    Path(env): Path<String>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(env) = parse_env_strict(&env) else {
        return bad_target_response();
    };
    resolve_json_and_forward(
        &state,
        AgentKind::Claude,
        env,
        Protocol::Messages,
        "messages",
        &uri,
        &headers,
        body,
    )
    .await
}

async fn claude_count_tokens(
    State(state): State<ProxyState>,
    Path(env): Path<String>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(env) = parse_env_strict(&env) else {
        return bad_target_response();
    };
    resolve_json_and_forward(
        &state,
        AgentKind::Claude,
        env,
        Protocol::Messages,
        "messages/count_tokens",
        &uri,
        &headers,
        body,
    )
    .await
}

async fn claude_desktop_models(
    State(state): State<ProxyState>,
    Path(env): Path<String>,
) -> Response {
    let Some(env) = parse_env_strict(&env) else {
        return bad_target_response();
    };
    let routes = list_routes(&state, AgentKind::ClaudeDesktop, env, Protocol::Messages).await;
    Json(catalog::anthropic_models_response(&routes)).into_response()
}

async fn claude_desktop_messages(
    State(state): State<ProxyState>,
    Path(env): Path<String>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(env) = parse_env_strict(&env) else {
        return bad_target_response();
    };
    resolve_json_and_forward(
        &state,
        AgentKind::ClaudeDesktop,
        env,
        Protocol::Messages,
        "messages",
        &uri,
        &headers,
        body,
    )
    .await
}

async fn claude_desktop_count_tokens(
    State(state): State<ProxyState>,
    Path(env): Path<String>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(env) = parse_env_strict(&env) else {
        return bad_target_response();
    };
    resolve_json_and_forward(
        &state,
        AgentKind::ClaudeDesktop,
        env,
        Protocol::Messages,
        "messages/count_tokens",
        &uri,
        &headers,
        body,
    )
    .await
}

async fn antigravity_openai_models(
    State(state): State<ProxyState>,
    Path(env): Path<String>,
) -> Response {
    let Some(env) = parse_env_strict(&env) else {
        return bad_target_response();
    };
    let routes = list_routes(
        &state,
        AgentKind::Antigravity,
        env,
        Protocol::ChatCompletions,
    )
    .await;
    Json(catalog::openai_models_response(&routes)).into_response()
}

async fn antigravity_openai_chat(
    State(state): State<ProxyState>,
    Path(env): Path<String>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(env) = parse_env_strict(&env) else {
        return bad_target_response();
    };
    resolve_json_and_forward(
        &state,
        AgentKind::Antigravity,
        env,
        Protocol::ChatCompletions,
        "",
        &uri,
        &headers,
        body,
    )
    .await
}

async fn generic_chat_models(
    State(state): State<ProxyState>,
    Path((agent, env)): Path<(String, String)>,
) -> Response {
    let (Some(kind), Some(env)) = (AgentKind::parse(&agent), parse_env_strict(&env)) else {
        return bad_target_response();
    };
    let routes = list_routes(&state, kind, env, Protocol::ChatCompletions).await;
    Json(catalog::openai_models_response(&routes)).into_response()
}

async fn generic_chat_completions(
    State(state): State<ProxyState>,
    Path((agent, env)): Path<(String, String)>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (Some(kind), Some(env)) = (AgentKind::parse(&agent), parse_env_strict(&env)) else {
        return bad_target_response();
    };
    resolve_json_and_forward(
        &state,
        kind,
        env,
        Protocol::ChatCompletions,
        "",
        &uri,
        &headers,
        body,
    )
    .await
}

async fn generic_responses_models(
    State(state): State<ProxyState>,
    Path((agent, env)): Path<(String, String)>,
) -> Response {
    let (Some(kind), Some(env)) = (AgentKind::parse(&agent), parse_env_strict(&env)) else {
        return bad_target_response();
    };
    let routes = list_routes(&state, kind, env, Protocol::Responses).await;
    Json(catalog::openai_models_response(&routes)).into_response()
}

async fn generic_responses(
    State(state): State<ProxyState>,
    Path((agent, env)): Path<(String, String)>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (Some(kind), Some(env)) = (AgentKind::parse(&agent), parse_env_strict(&env)) else {
        return bad_target_response();
    };
    resolve_json_and_forward(
        &state,
        kind,
        env,
        Protocol::Responses,
        "",
        &uri,
        &headers,
        body,
    )
    .await
}

async fn generic_responses_subpath(
    State(state): State<ProxyState>,
    Path((agent, env, subpath)): Path<(String, String, String)>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (Some(kind), Some(env)) = (AgentKind::parse(&agent), parse_env_strict(&env)) else {
        return bad_target_response();
    };
    resolve_json_and_forward(
        &state,
        kind,
        env,
        Protocol::Responses,
        &subpath,
        &uri,
        &headers,
        body,
    )
    .await
}

async fn generic_anthropic_models(
    State(state): State<ProxyState>,
    Path((agent, env)): Path<(String, String)>,
) -> Response {
    let (Some(kind), Some(env)) = (AgentKind::parse(&agent), parse_env_strict(&env)) else {
        return bad_target_response();
    };
    let routes = list_routes(&state, kind, env, Protocol::Messages).await;
    Json(catalog::anthropic_models_response(&routes)).into_response()
}

async fn generic_anthropic_messages(
    State(state): State<ProxyState>,
    Path((agent, env)): Path<(String, String)>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (Some(kind), Some(env)) = (AgentKind::parse(&agent), parse_env_strict(&env)) else {
        return bad_target_response();
    };
    resolve_json_and_forward(
        &state,
        kind,
        env,
        Protocol::Messages,
        "messages",
        &uri,
        &headers,
        body,
    )
    .await
}

async fn generic_anthropic_count_tokens(
    State(state): State<ProxyState>,
    Path((agent, env)): Path<(String, String)>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (Some(kind), Some(env)) = (AgentKind::parse(&agent), parse_env_strict(&env)) else {
        return bad_target_response();
    };
    resolve_json_and_forward(
        &state,
        kind,
        env,
        Protocol::Messages,
        "messages/count_tokens",
        &uri,
        &headers,
        body,
    )
    .await
}

async fn generic_genai_models(
    State(state): State<ProxyState>,
    Path((agent, env)): Path<(String, String)>,
) -> Response {
    let (Some(kind), Some(env)) = (AgentKind::parse(&agent), parse_env_strict(&env)) else {
        return bad_target_response();
    };
    let routes = list_routes(&state, kind, env, Protocol::Genai).await;
    Json(catalog::genai_models_response(&routes)).into_response()
}

async fn generic_genai_forward(
    State(state): State<ProxyState>,
    Path((agent, env, rest)): Path<(String, String, String)>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (Some(kind), Some(env)) = (AgentKind::parse(&agent), parse_env_strict(&env)) else {
        return bad_target_response();
    };
    let (alias, action) = match forward::parse_genai_model_action(&rest) {
        Ok(pair) => pair,
        Err(err) => {
            return forward::protocol_error_response(
                Protocol::Genai,
                StatusCode::NOT_FOUND,
                &err.to_string(),
            );
        }
    };
    let resolved = {
        let table = state.routes.read().await;
        table.resolve(kind, env, Protocol::Genai, &alias)
    };
    let Some(route) = resolved else {
        return forward::protocol_error_response(
            Protocol::Genai,
            StatusCode::NOT_FOUND,
            &format!("未知或已禁用的模型别名：{alias}"),
        );
    };
    forward::forward_request(&state.client, &route, &action, uri.query(), &headers, body).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{AgentConfig, AgentSlot};
    use crate::config::ProxyConfig;
    use crate::supplier::{SupplierInput, add_supplier};
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn make_binding(
        id: &str,
        supplier_id: &str,
        protocol: Protocol,
        model: &str,
        alias: &str,
    ) -> AgentConfig {
        AgentConfig {
            id: id.to_string(),
            supplier_id: supplier_id.to_string(),
            key_id: None,
            protocol,
            model: model.to_string(),
            alias: alias.to_string(),
            enabled: true,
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

    #[tokio::test]
    async fn health_is_public_and_protected_route_requires_token() {
        let cfg = Config {
            proxy: ProxyConfig {
                port: 0,
                token: "cxc_local_secret_token".to_string(),
                auto_start_wsl_bridge: true,
            },
            ..Config::default()
        };
        let manager = ProxyManager::new();
        let status = manager.start(0, &cfg).await.unwrap();
        assert!(status.running);
        assert!(status.port > 0);

        let client = reqwest::Client::new();
        let health: Value = client
            .get(format!("http://127.0.0.1:{}/health", status.port))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(health["ok"], true);
        assert_eq!(health["instance_id"], status.instance_id);
        assert_eq!(health["port"], status.port);
        assert!(health.get("token").is_none());

        let unauth = client
            .get(format!("http://127.0.0.1:{}/a/ping", status.port))
            .send()
            .await
            .unwrap();
        assert_eq!(unauth.status(), reqwest::StatusCode::UNAUTHORIZED);

        let wrong = client
            .get(format!("http://127.0.0.1:{}/a/ping", status.port))
            .bearer_auth("wrong")
            .send()
            .await
            .unwrap();
        assert_eq!(wrong.status(), reqwest::StatusCode::UNAUTHORIZED);

        let ok = client
            .get(format!("http://127.0.0.1:{}/a/ping", status.port))
            .bearer_auth("cxc_local_secret_token")
            .send()
            .await
            .unwrap();
        assert_eq!(ok.status(), reqwest::StatusCode::OK);

        manager.stop().await;
        assert!(!manager.status().await.running);
    }

    #[tokio::test]
    async fn reload_updates_token_atomically() {
        let mut cfg = Config {
            proxy: ProxyConfig {
                port: 0,
                token: "cxc_local_first".to_string(),
                auto_start_wsl_bridge: true,
            },
            ..Config::default()
        };
        let manager = ProxyManager::new();
        let status = manager.start(0, &cfg).await.unwrap();
        let client = reqwest::Client::new();

        cfg.proxy.token = "cxc_local_second".to_string();
        manager.reload(&cfg).await;

        let old_res = client
            .get(format!("http://127.0.0.1:{}/a/ping", status.port))
            .bearer_auth("cxc_local_first")
            .send()
            .await
            .unwrap();
        assert_eq!(old_res.status(), reqwest::StatusCode::UNAUTHORIZED);

        let new_res = client
            .get(format!("http://127.0.0.1:{}/a/ping", status.port))
            .bearer_auth("cxc_local_second")
            .send()
            .await
            .unwrap();
        assert_eq!(new_res.status(), reqwest::StatusCode::OK);

        manager.stop().await;
    }

    #[tokio::test]
    async fn e2e_routes_same_model_across_suppliers_and_preserves_sse_and_headers() {
        let upstream_a = MockServer::start().await;
        let upstream_b = MockServer::start().await;

        Mock::given(method("POST"))
            .and(path("/v1/responses"))
            .and(header("authorization", "Bearer sk-upstream-a"))
            .respond_with(|req: &wiremock::Request| {
                let body: Value = serde_json::from_slice(&req.body).unwrap();
                assert_eq!(body["model"], "gpt-5.4");
                assert_eq!(body["reasoning"]["effort"], "xhigh");
                assert_eq!(body["custom_field"], "keep-me");
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/event-stream")
                    .set_body_string("data: {\"from\":\"A\"}\n\n")
            })
            .mount(&upstream_a)
            .await;

        Mock::given(method("POST"))
            .and(path("/v1/responses"))
            .and(header("authorization", "Bearer sk-upstream-b"))
            .respond_with(|req: &wiremock::Request| {
                let body: Value = serde_json::from_slice(&req.body).unwrap();
                assert_eq!(body["model"], "gpt-5.4");
                ResponseTemplate::new(429)
                    .set_body_json(json!({"error": {"message": "rate limited upstream"}}))
            })
            .mount(&upstream_b)
            .await;

        let mut cfg = Config {
            proxy: ProxyConfig {
                port: 0,
                token: "cxc_local_e2e_tok".to_string(),
                auto_start_wsl_bridge: true,
            },
            ..Config::default()
        };
        let sa = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "Relay A".to_string(),
                format!("{}/v1", upstream_a.uri()),
                "sk-upstream-a".to_string(),
                None,
                Some(vec![Protocol::Responses]),
            ),
        )
        .unwrap();
        let sb = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "Relay B".to_string(),
                format!("{}/v1", upstream_b.uri()),
                "sk-upstream-b".to_string(),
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
                        &sa.id,
                        Protocol::Responses,
                        "gpt-5.4",
                        "relay-a/gpt-5.4",
                    ),
                    make_binding(
                        "b2",
                        &sb.id,
                        Protocol::Responses,
                        "gpt-5.4",
                        "relay-b/gpt-5.4",
                    ),
                ],
                ..AgentSlot::default()
            }),
        );

        let manager = ProxyManager::new();
        let status = manager.start(0, &cfg).await.unwrap();
        let client = reqwest::Client::new();

        // 校验 Codex 原生目录
        let catalog: Value = client
            .get(format!(
                "http://127.0.0.1:{}/a/codex/wsl/v1/models",
                status.port
            ))
            .bearer_auth("cxc_local_e2e_tok")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(catalog["models"].as_array().unwrap().len(), 2);
        assert_eq!(catalog["models"][0]["slug"], "relay-a/gpt-5.4");
        assert!(catalog["models"][0]["base_instructions"].is_string());

        // 路由至 A（含 >2MB 大请求体测试，验证 axum 默认 2MB 限制已关闭）
        let padding = "x".repeat(2_500_000);
        let res_a = client
            .post(format!(
                "http://127.0.0.1:{}/a/codex/wsl/v1/responses",
                status.port
            ))
            .bearer_auth("cxc_local_e2e_tok")
            .json(&json!({
                "model": "relay-a/gpt-5.4",
                "reasoning": {"effort": "xhigh"},
                "custom_field": "keep-me",
                "input": padding
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(res_a.status(), reqwest::StatusCode::OK);
        assert!(res_a.text().await.unwrap().contains("\"from\":\"A\""));

        // 路由至 B（上游 429 原样透传）
        let res_b = client
            .post(format!(
                "http://127.0.0.1:{}/a/codex/wsl/v1/responses",
                status.port
            ))
            .bearer_auth("cxc_local_e2e_tok")
            .json(&json!({"model": "relay-b/gpt-5.4", "input": "hi"}))
            .send()
            .await
            .unwrap();
        assert_eq!(res_b.status(), reqwest::StatusCode::TOO_MANY_REQUESTS);

        // 未知别名返回 404
        let res_404 = client
            .post(format!(
                "http://127.0.0.1:{}/a/codex/wsl/v1/responses",
                status.port
            ))
            .bearer_auth("cxc_local_e2e_tok")
            .json(&json!({"model": "unknown/model", "input": "hi"}))
            .send()
            .await
            .unwrap();
        assert_eq!(res_404.status(), reqwest::StatusCode::NOT_FOUND);

        manager.stop().await;
    }

    #[tokio::test]
    async fn e2e_claude_1m_and_beta_headers_and_genai_slash_routing() {
        let claude_upstream = MockServer::start().await;
        let genai_upstream = MockServer::start().await;

        Mock::given(method("POST"))
            .and(path("/v1/messages"))
            .and(query_param("beta", "true"))
            .and(header("authorization", "Bearer sk-claude"))
            .respond_with(|req: &wiremock::Request| {
                let beta = req
                    .headers
                    .get("anthropic-beta")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                assert_eq!(
                    beta,
                    "interleaved-thinking-2025-05-14,context-1m-2025-08-07"
                );
                let body: Value = serde_json::from_slice(&req.body).unwrap();
                assert_eq!(body["model"], "claude-sonnet-4-6");
                assert!(req.headers.get("x-cxc-leak").is_none());
                ResponseTemplate::new(200).set_body_json(json!({"id": "msg_1"}))
            })
            .mount(&claude_upstream)
            .await;

        Mock::given(method("POST"))
            .and(path("/v1beta/models/gemini-2.5-pro:streamGenerateContent"))
            .and(query_param("alt", "sse"))
            .and(header("x-goog-api-key", "sk-gemini"))
            .respond_with(|req: &wiremock::Request| {
                assert!(!req.url.to_string().contains("cxc_local_tok"));
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/event-stream")
                    .set_body_string("data: {\"ok\":true}\n\n")
            })
            .mount(&genai_upstream)
            .await;

        let mut cfg = Config {
            proxy: ProxyConfig {
                port: 0,
                token: "cxc_local_tok".to_string(),
                auto_start_wsl_bridge: true,
            },
            ..Config::default()
        };
        let sc = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "ClaudeRelay".to_string(),
                claude_upstream.uri(),
                "sk-claude".to_string(),
                None,
                Some(vec![Protocol::Messages]),
            ),
        )
        .unwrap();
        let sg = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "GenaiRelay".to_string(),
                genai_upstream.uri(),
                "sk-gemini".to_string(),
                None,
                Some(vec![Protocol::Genai]),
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
                    &sc.id,
                    Protocol::Messages,
                    "claude-sonnet-4-6",
                    "relay-c/claude-sonnet-4-6",
                )],
                ..AgentSlot::default()
            }),
        );
        cfg.agent_mut(AgentKind::Antigravity).set(
            Env::Wsl,
            Some(AgentSlot {
                connected: true,
                default_binding_id: Some("g1".to_string()),
                antigravity_wire_protocol: Some(Protocol::Genai),
                bindings: vec![make_binding(
                    "g1",
                    &sg.id,
                    Protocol::Genai,
                    "gemini-2.5-pro",
                    "relay-g/gemini-2.5-pro",
                )],
                ..AgentSlot::default()
            }),
        );

        let manager = ProxyManager::new();
        let status = manager.start(0, &cfg).await.unwrap();
        let client = reqwest::Client::new();

        // Claude [1m] 兼容 + beta 头透传
        let c_res = client
            .post(format!(
                "http://127.0.0.1:{}/a/claude/wsl/v1/messages?beta=true",
                status.port
            ))
            .bearer_auth("cxc_local_tok")
            .header(
                "anthropic-beta",
                "interleaved-thinking-2025-05-14,context-1m-2025-08-07",
            )
            .json(&json!({"model": "relay-c/claude-sonnet-4-6[1m]", "messages": []}))
            .send()
            .await
            .unwrap();
        let c_status = c_res.status();
        let c_body = c_res.text().await.unwrap();
        assert_eq!(c_status, reqwest::StatusCode::OK, "claude body: {c_body}");

        // Claude HEAD /api/hello
        let hello = client
            .head(format!(
                "http://127.0.0.1:{}/a/claude/wsl/api/hello",
                status.port
            ))
            .bearer_auth("cxc_local_tok")
            .send()
            .await
            .unwrap();
        assert_eq!(hello.status(), reqwest::StatusCode::OK);

        // GenAI 含 `/` 别名 + `?key=` 本地鉴权剥离
        let g_res = client
            .post(format!(
                "http://127.0.0.1:{}/a/antigravity/wsl/genai/v1beta/models/relay-g/gemini-2.5-pro:streamGenerateContent?alt=sse&key=cxc_local_tok",
                status.port
            ))
            .json(&json!({"contents": []}))
            .send()
            .await
            .unwrap();
        assert_eq!(g_res.status(), reqwest::StatusCode::OK);

        manager.stop().await;
    }

    #[tokio::test]
    async fn e2e_upstream_connect_failure_returns_502() {
        let mut cfg = Config {
            proxy: ProxyConfig {
                port: 0,
                token: "cxc_local_502_tok".to_string(),
                auto_start_wsl_bridge: true,
            },
            ..Config::default()
        };
        let dead_sup = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "Dead".to_string(),
                "http://127.0.0.1:1".to_string(),
                "sk-dead".to_string(),
                None,
                Some(vec![Protocol::ChatCompletions]),
            ),
        )
        .unwrap();
        cfg.agent_mut(AgentKind::OpenCode).set(
            Env::Wsl,
            Some(AgentSlot {
                connected: true,
                default_binding_id: Some("o1".to_string()),
                antigravity_wire_protocol: None,
                bindings: vec![make_binding(
                    "o1",
                    &dead_sup.id,
                    Protocol::ChatCompletions,
                    "gpt-4o",
                    "dead/gpt-4o",
                )],
                ..AgentSlot::default()
            }),
        );

        let manager = ProxyManager::new();
        let status = manager.start(0, &cfg).await.unwrap();
        let res = reqwest::Client::new()
            .post(format!(
                "http://127.0.0.1:{}/a/opencode/wsl/chat/v1/chat/completions",
                status.port
            ))
            .bearer_auth("cxc_local_502_tok")
            .json(&json!({"model": "dead/gpt-4o", "messages": []}))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), reqwest::StatusCode::BAD_GATEWAY);
        manager.stop().await;
    }

    #[tokio::test]
    async fn e2e_hot_reload_does_not_interrupt_inflight_sse_stream() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        // 用原生 TCP listener 构造慢速分块 SSE 上游，验证流式透传且在途热更新不断流。
        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let upstream_port = upstream.local_addr().unwrap().port();
        let (first_chunk_sent_tx, first_chunk_sent_rx) = oneshot::channel::<()>();
        let (allow_second_chunk_tx, allow_second_chunk_rx) = oneshot::channel::<()>();

        let server_task = tokio::spawn(async move {
            let (mut sock, _) = upstream.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let header = concat!(
                "HTTP/1.1 200 OK\r\n",
                "content-type: text/event-stream\r\n",
                "transfer-encoding: chunked\r\n",
                "\r\n"
            );
            sock.write_all(header.as_bytes()).await.unwrap();
            let chunk1 = b"data: chunk1\n\n";
            sock.write_all(format!("{:x}\r\n", chunk1.len()).as_bytes())
                .await
                .unwrap();
            sock.write_all(chunk1).await.unwrap();
            sock.write_all(b"\r\n").await.unwrap();
            sock.flush().await.unwrap();
            let _ = first_chunk_sent_tx.send(());

            let _ = allow_second_chunk_rx.await;
            let chunk2 = b"data: chunk2\n\n";
            sock.write_all(format!("{:x}\r\n", chunk2.len()).as_bytes())
                .await
                .unwrap();
            sock.write_all(chunk2).await.unwrap();
            sock.write_all(b"\r\n0\r\n\r\n").await.unwrap();
            sock.flush().await.unwrap();
        });

        let mut cfg = Config {
            proxy: ProxyConfig {
                port: 0,
                token: "cxc_local_stream".to_string(),
                auto_start_wsl_bridge: true,
            },
            ..Config::default()
        };
        let sup = add_supplier(
            &mut cfg,
            SupplierInput::single_key(
                "StreamRelay".to_string(),
                format!("http://127.0.0.1:{upstream_port}/v1"),
                "sk-stream".to_string(),
                None,
                Some(vec![Protocol::ChatCompletions]),
            ),
        )
        .unwrap();
        cfg.agent_mut(AgentKind::OpenCode).set(
            Env::Wsl,
            Some(AgentSlot {
                connected: true,
                default_binding_id: Some("s1".to_string()),
                antigravity_wire_protocol: None,
                bindings: vec![make_binding(
                    "s1",
                    &sup.id,
                    Protocol::ChatCompletions,
                    "gpt-4o",
                    "streamrelay/gpt-4o",
                )],
                ..AgentSlot::default()
            }),
        );

        let manager = ProxyManager::new();
        let status = manager.start(0, &cfg).await.unwrap();

        let resp = reqwest::Client::new()
            .post(format!(
                "http://127.0.0.1:{}/a/opencode/wsl/chat/v1/chat/completions",
                status.port
            ))
            .bearer_auth("cxc_local_stream")
            .json(&json!({"model": "streamrelay/gpt-4o", "stream": true, "messages": []}))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::OK);

        use futures_util::StreamExt;
        let mut stream = resp.bytes_stream();
        first_chunk_sent_rx.await.unwrap();
        let first = tokio::time::timeout(std::time::Duration::from_secs(3), stream.next())
            .await
            .expect("首块 SSE 应即时透传而非等待整包完成")
            .unwrap()
            .unwrap();
        assert!(String::from_utf8_lossy(&first).contains("data: chunk1"));

        // 在途流传输期间热更新路由表（清空所有绑定），验证不中断在途流。
        let mut updated_cfg = cfg.clone();
        updated_cfg
            .agent_mut(AgentKind::OpenCode)
            .get_mut(Env::Wsl)
            .unwrap()
            .bindings
            .clear();
        manager.reload(&updated_cfg).await;

        let _ = allow_second_chunk_tx.send(());
        let mut rest = Vec::new();
        while let Some(chunk) = stream.next().await {
            rest.extend_from_slice(&chunk.unwrap());
        }
        assert!(String::from_utf8_lossy(&rest).contains("data: chunk2"));

        // 新请求应按热更新后的路由表返回 404。
        let after = reqwest::Client::new()
            .post(format!(
                "http://127.0.0.1:{}/a/opencode/wsl/chat/v1/chat/completions",
                status.port
            ))
            .bearer_auth("cxc_local_stream")
            .json(&json!({"model": "streamrelay/gpt-4o", "messages": []}))
            .send()
            .await
            .unwrap();
        assert_eq!(after.status(), reqwest::StatusCode::NOT_FOUND);

        let _ = server_task.await;
        manager.stop().await;
    }
}
