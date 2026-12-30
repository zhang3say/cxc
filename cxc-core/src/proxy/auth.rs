use axum::Json;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::json;

use super::ProxyState;

/// 常量时间字节比对，避免通过提前返回产生时序侧信道。
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let max_len = a.len().max(b.len());
    let mut diff = a.len() ^ b.len();
    for i in 0..max_len {
        let ba = a.get(i).copied().unwrap_or(0);
        let bb = b.get(i).copied().unwrap_or(0);
        diff |= usize::from(ba ^ bb);
    }
    diff == 0
}

/// 从请求头或 Query `?key=` 中提取本地代理 Token。
pub fn extract_local_token(headers: &HeaderMap, query: Option<&str>) -> Option<String> {
    if let Some(auth) = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        let trimmed = auth.trim();
        if let Some(token) = trimmed
            .strip_prefix("Bearer ")
            .or_else(|| trimmed.strip_prefix("bearer "))
        {
            let token = token.trim();
            if !token.is_empty() {
                return Some(token.to_string());
            }
        }
    }

    for name in ["x-api-key", "x-goog-api-key"] {
        if let Some(val) = headers.get(name).and_then(|v| v.to_str().ok()) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }

    if let Some(q) = query {
        for pair in q.split('&') {
            if let Some(raw_val) = pair.strip_prefix("key=") {
                let decoded = raw_val.trim();
                if !decoded.is_empty() {
                    return Some(decoded.to_string());
                }
            }
        }
    }

    None
}

/// 本地代理 Token 鉴权中间件：所有 `/a/...` 路由必须携带匹配的本机 Token。
pub async fn require_local_token(
    State(state): State<ProxyState>,
    request: Request,
    next: Next,
) -> Response {
    let expected = {
        let table = state.routes.read().await;
        table.token.clone()
    };

    if expected.is_empty() {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "error": {
                    "type": "authentication_error",
                    "message": "CXC 本地代理尚未初始化访问令牌"
                }
            })),
        )
            .into_response();
    }

    let provided = extract_local_token(request.headers(), request.uri().query());
    let ok = provided
        .as_deref()
        .is_some_and(|token| constant_time_eq(token.as_bytes(), expected.as_bytes()));

    if !ok {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "error": {
                    "type": "authentication_error",
                    "message": "本地代理访问令牌无效或缺失"
                }
            })),
        )
            .into_response();
    }

    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn constant_time_comparison_works() {
        assert!(constant_time_eq(b"cxc_local_abc", b"cxc_local_abc"));
        assert!(!constant_time_eq(b"cxc_local_abc", b"cxc_local_abd"));
        assert!(!constant_time_eq(b"short", b"longer"));
        assert!(constant_time_eq(b"", b""));
    }

    #[test]
    fn extracts_token_from_supported_sources() {
        let mut headers = HeaderMap::new();
        headers.insert(
            axum::http::header::AUTHORIZATION,
            HeaderValue::from_static("Bearer tok-bearer"),
        );
        assert_eq!(
            extract_local_token(&headers, None).as_deref(),
            Some("tok-bearer")
        );

        headers.clear();
        headers.insert("x-api-key", HeaderValue::from_static("tok-anthropic"));
        assert_eq!(
            extract_local_token(&headers, None).as_deref(),
            Some("tok-anthropic")
        );

        headers.clear();
        headers.insert("x-goog-api-key", HeaderValue::from_static("tok-google"));
        assert_eq!(
            extract_local_token(&headers, None).as_deref(),
            Some("tok-google")
        );

        headers.clear();
        assert_eq!(
            extract_local_token(&headers, Some("alt=sse&key=tok-query")).as_deref(),
            Some("tok-query")
        );
        assert_eq!(extract_local_token(&headers, Some("alt=sse")), None);
    }
}
