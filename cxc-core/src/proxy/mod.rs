pub mod auth;
pub mod route_table;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router, middleware};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::{Mutex, RwLock, oneshot};
use tokio::task::JoinHandle;

use crate::config::Config;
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

        let state = ProxyState {
            instance_id: instance_id.clone(),
            port: actual_port,
            routes: routes.clone(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ProxyConfig;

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
}
