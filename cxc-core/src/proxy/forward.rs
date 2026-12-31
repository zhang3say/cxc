use std::time::Duration;

use axum::Json;
use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use crate::agent::ClaudeAuthMode;
use crate::protocol::Protocol;

use super::ProxyError;
use super::route_table::ResolvedRoute;

const HOP_BY_HOP_HEADERS: [&str; 9] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "proxy-connection",
];

const REQUEST_STRIP_HEADERS: [&str; 5] = [
    "host",
    "content-length",
    "authorization",
    "x-api-key",
    "x-goog-api-key",
];

/// 构建用于无损流式透传的共享上游 HTTP 客户端。
/// 严禁设置总截止 `timeout`；显式禁用自动解压以防 `Content-Encoding` / `Content-Length` 失配或流缓冲。
pub fn build_streaming_client() -> Result<reqwest::Client, ProxyError> {
    reqwest::Client::builder()
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd()
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(600))
        .tcp_keepalive(Duration::from_secs(30))
        .tcp_nodelay(true)
        .build()
        .map_err(|err| ProxyError::ClientBuild(err.to_string()))
}

/// 轻量百分号解码（兼容 GenAI 路径中的 `%2F`、`%40` 等）。
pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// 解析 GenAI 路径 `models/{*rest}`：兼容百分号编码 `/`，按最后一个 `:` 拆分别名与动作。
pub fn parse_genai_model_action(raw_rest: &str) -> Result<(String, String), ProxyError> {
    let decoded = percent_decode(raw_rest);
    let trimmed = decoded.strip_prefix('/').unwrap_or(&decoded);
    let trimmed = trimmed.strip_prefix("models/").unwrap_or(trimmed);
    let (alias, action) = trimmed
        .rsplit_once(':')
        .ok_or_else(|| ProxyError::UnknownAlias(trimmed.to_string()))?;
    if alias.is_empty() || action.is_empty() {
        return Err(ProxyError::UnknownAlias(trimmed.to_string()));
    }
    Ok((alias.to_string(), action.to_string()))
}

/// 从原始 Query 字符串中剔除本地代理鉴权参数 `key=...`，保留其他参数（如 `alt=sse`、`beta=true`）。
pub fn strip_local_query_key(query: Option<&str>) -> Option<String> {
    let q = query?;
    let kept: Vec<&str> = q
        .split('&')
        .filter(|pair| !pair.is_empty() && !pair.starts_with("key="))
        .collect();
    if kept.is_empty() {
        None
    } else {
        Some(kept.join("&"))
    }
}

/// 就地替换 JSON 请求体顶层的 `"model"` 字段，保留其余全部未知字段与嵌套结构。
/// 若传入模型名与真实模型名完全一致，则直接返回原始字节避免无谓重序列化。
pub fn rewrite_model_in_json(body: Bytes, requested: &str, real_model: &str) -> Bytes {
    if requested == real_model {
        return body;
    }
    let Ok(mut value) = serde_json::from_slice::<Value>(&body) else {
        return body;
    };
    if let Some(map) = value.as_object_mut()
        && map.contains_key("model")
    {
        map.insert("model".to_string(), Value::String(real_model.to_string()));
        if let Ok(encoded) = serde_json::to_vec(&value) {
            return Bytes::from(encoded);
        }
    }
    body
}

/// 从 JSON 请求体读取顶层 `"model"` 字段。
pub fn extract_json_model(body: &[u8]) -> Option<String> {
    let value: Value = serde_json::from_slice(body).ok()?;
    value
        .get("model")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 按协议与子路径拼装上游目标 URL。
pub fn build_upstream_url(route: &ResolvedRoute, subpath: &str, query: Option<&str>) -> String {
    let base = route.base_url.trim().trim_end_matches('/');
    let path = match route.protocol {
        Protocol::ChatCompletions => format!("{base}/chat/completions"),
        Protocol::Responses => {
            if subpath.is_empty() {
                format!("{base}/responses")
            } else {
                format!("{base}/responses/{}", subpath.trim_start_matches('/'))
            }
        }
        Protocol::Messages => {
            let suffix = if subpath.is_empty() {
                "messages"
            } else {
                subpath.trim_start_matches('/')
            };
            if base.ends_with("/v1/messages") && suffix == "messages" {
                base.to_string()
            } else if base.ends_with("/v1") {
                format!("{base}/{suffix}")
            } else {
                format!("{base}/v1/{suffix}")
            }
        }
        Protocol::Genai => {
            let model = route
                .real_model
                .trim()
                .strip_prefix("models/")
                .unwrap_or(route.real_model.trim());
            let action = if subpath.is_empty() {
                "generateContent"
            } else {
                subpath.trim_start_matches(':')
            };
            if base.ends_with("/v1beta/models") {
                format!("{base}/{model}:{action}")
            } else if base.ends_with("/v1beta") {
                format!("{base}/models/{model}:{action}")
            } else {
                let root = base
                    .strip_suffix("/v1")
                    .map(|s| s.trim_end_matches('/'))
                    .unwrap_or(base);
                format!("{root}/v1beta/models/{model}:{action}")
            }
        }
    };

    if let Some(q) = strip_local_query_key(query) {
        format!("{path}?{q}")
    } else {
        path
    }
}

fn collect_connection_nominated_headers(headers: &HeaderMap) -> Vec<String> {
    let mut nominated = Vec::new();
    for value in headers.get_all("connection") {
        if let Ok(text) = value.to_str() {
            for item in text.split(',') {
                let name = item.trim().to_ascii_lowercase();
                if !name.is_empty() {
                    nominated.push(name);
                }
            }
        }
    }
    nominated
}

fn filter_request_headers(src: &HeaderMap) -> HeaderMap {
    let nominated = collect_connection_nominated_headers(src);
    let mut out = HeaderMap::new();
    for (name, value) in src {
        let lower = name.as_str().to_ascii_lowercase();
        if HOP_BY_HOP_HEADERS.contains(&lower.as_str())
            || REQUEST_STRIP_HEADERS.contains(&lower.as_str())
            || nominated.contains(&lower)
        {
            continue;
        }
        out.append(name.clone(), value.clone());
    }
    out
}

fn filter_response_headers(src: &reqwest::header::HeaderMap) -> HeaderMap {
    let nominated = collect_connection_nominated_headers(src);
    let mut out = HeaderMap::new();
    for (name, value) in src {
        let lower = name.as_str().to_ascii_lowercase();
        if HOP_BY_HOP_HEADERS.contains(&lower.as_str()) || nominated.contains(&lower) {
            continue;
        }
        out.append(name.clone(), value.clone());
    }
    out
}

fn inject_upstream_auth(headers: &mut HeaderMap, route: &ResolvedRoute) {
    let key = route.api_key.trim();
    match route.protocol {
        Protocol::Messages => {
            if !headers.contains_key("anthropic-version") {
                headers.insert(
                    HeaderName::from_static("anthropic-version"),
                    HeaderValue::from_static("2023-06-01"),
                );
            }
            if matches!(route.claude_auth_mode, ClaudeAuthMode::ApiKey) {
                if let Ok(val) = HeaderValue::from_str(key) {
                    headers.insert(HeaderName::from_static("x-api-key"), val);
                }
            } else if let Ok(val) = HeaderValue::from_str(&format!("Bearer {key}")) {
                headers.insert(axum::http::header::AUTHORIZATION, val);
            }
        }
        Protocol::Genai => {
            if let Ok(val) = HeaderValue::from_str(key) {
                headers.insert(HeaderName::from_static("x-goog-api-key"), val);
            }
        }
        Protocol::ChatCompletions | Protocol::Responses => {
            if let Ok(val) = HeaderValue::from_str(&format!("Bearer {key}")) {
                headers.insert(axum::http::header::AUTHORIZATION, val);
            }
        }
    }
}

/// 生成按协议格式化的错误响应。
pub fn protocol_error_response(protocol: Protocol, status: StatusCode, message: &str) -> Response {
    let body = match protocol {
        Protocol::Messages => json!({
            "type": "error",
            "error": {
                "type": if status == StatusCode::NOT_FOUND { "not_found_error" } else { "api_error" },
                "message": message
            }
        }),
        Protocol::Genai => json!({
            "error": {
                "code": status.as_u16(),
                "message": message,
                "status": status.canonical_reason().unwrap_or("ERROR")
            }
        }),
        Protocol::ChatCompletions | Protocol::Responses => json!({
            "error": {
                "message": message,
                "type": if status == StatusCode::NOT_FOUND { "not_found_error" } else { "proxy_error" }
            }
        }),
    };
    (status, Json(body)).into_response()
}

/// 执行无损上游请求转发与 SSE 零缓冲流式回传。
pub async fn forward_request(
    client: &reqwest::Client,
    route: &ResolvedRoute,
    subpath: &str,
    query: Option<&str>,
    incoming_headers: &HeaderMap,
    body: Bytes,
) -> Response {
    let url = build_upstream_url(route, subpath, query);
    let mut headers = filter_request_headers(incoming_headers);
    inject_upstream_auth(&mut headers, route);

    let upstream_resp = match client.post(&url).headers(headers).body(body).send().await {
        Ok(resp) => resp,
        Err(err) => {
            return protocol_error_response(
                route.protocol,
                StatusCode::BAD_GATEWAY,
                &format!("无法连接上游中转站（{}）：{err}", route.supplier_name),
            );
        }
    };

    let status = upstream_resp.status();
    let resp_headers = filter_response_headers(upstream_resp.headers());
    let stream = upstream_resp.bytes_stream();

    let mut builder = Response::builder().status(status);
    if let Some(target_headers) = builder.headers_mut() {
        *target_headers = resp_headers;
    }
    builder
        .body(Body::from_stream(stream))
        .unwrap_or_else(|err| {
            protocol_error_response(
                route.protocol,
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("构建透传响应失败：{err}"),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::ClaudeAuthMode;

    fn sample_route(proto: Protocol, base_url: &str, real_model: &str) -> ResolvedRoute {
        ResolvedRoute {
            binding_id: "b1".to_string(),
            alias: "relay/alias".to_string(),
            display_name: "alias".to_string(),
            real_model: real_model.to_string(),
            protocol: proto,
            base_url: base_url.to_string(),
            api_key: "sk-upstream".to_string(),
            supplier_name: "Relay".to_string(),
            reasoning_effort: None,
            supported_reasoning_efforts: None,
            context_tokens: None,
            compact_token_limit: None,
            claude_auth_mode: ClaudeAuthMode::AuthToken,
            claude_behaves_as: None,
        }
    }

    #[test]
    fn parses_genai_model_action_with_slash_and_percent_encoding() {
        assert_eq!(
            parse_genai_model_action("relay-a/gemini-2.5-pro:streamGenerateContent").unwrap(),
            (
                "relay-a/gemini-2.5-pro".to_string(),
                "streamGenerateContent".to_string()
            )
        );
        assert_eq!(
            parse_genai_model_action("relay-a%2Fgemini-2.5-pro:generateContent").unwrap(),
            (
                "relay-a/gemini-2.5-pro".to_string(),
                "generateContent".to_string()
            )
        );
        assert_eq!(
            parse_genai_model_action(
                "river/deepseek-ai/DeepSeek-V4.1-Flash-1214:streamGenerateContent"
            )
            .unwrap(),
            (
                "river/deepseek-ai/DeepSeek-V4.1-Flash-1214".to_string(),
                "streamGenerateContent".to_string()
            )
        );
        assert_eq!(
            parse_genai_model_action("relay@claude-sonnet:countTokens").unwrap(),
            ("relay@claude-sonnet".to_string(), "countTokens".to_string())
        );
        assert!(parse_genai_model_action("no-action").is_err());
    }

    #[test]
    fn rewrites_only_top_level_model_and_preserves_unknown_fields() {
        let raw = br#"{"model":"relay-a/gpt-5.4","reasoning":{"effort":"xhigh"},"store":false,"extra":{"nested":123}}"#;
        let out = rewrite_model_in_json(Bytes::from_static(raw), "relay-a/gpt-5.4", "gpt-5.4");
        let v: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["model"], "gpt-5.4");
        assert_eq!(v["reasoning"]["effort"], "xhigh");
        assert_eq!(v["store"], false);
        assert_eq!(v["extra"]["nested"], 123);
    }

    #[test]
    fn strips_hop_by_hop_and_local_auth_headers() {
        let mut h = HeaderMap::new();
        h.insert("host", HeaderValue::from_static("127.0.0.1:52033"));
        h.insert(
            "connection",
            HeaderValue::from_static("keep-alive, x-custom-hop"),
        );
        h.insert("x-custom-hop", HeaderValue::from_static("drop-me"));
        h.insert(
            "authorization",
            HeaderValue::from_static("Bearer cxc_local_123"),
        );
        h.insert("content-length", HeaderValue::from_static("999"));
        h.insert("anthropic-beta", HeaderValue::from_static("a-beta,b-beta"));
        h.insert("anthropic-version", HeaderValue::from_static("2023-06-01"));

        let filtered = filter_request_headers(&h);
        assert!(filtered.get("host").is_none());
        assert!(filtered.get("connection").is_none());
        assert!(filtered.get("x-custom-hop").is_none());
        assert!(filtered.get("authorization").is_none());
        assert!(filtered.get("content-length").is_none());
        assert_eq!(filtered.get("anthropic-beta").unwrap(), "a-beta,b-beta");
        assert_eq!(filtered.get("anthropic-version").unwrap(), "2023-06-01");
    }

    #[test]
    fn builds_upstream_urls_and_strips_local_query_key() {
        let genai = sample_route(
            Protocol::Genai,
            "https://g.example.com/v1",
            "gemini-2.5-pro",
        );
        assert_eq!(
            build_upstream_url(
                &genai,
                "streamGenerateContent",
                Some("alt=sse&key=cxc_local_x")
            ),
            "https://g.example.com/v1beta/models/gemini-2.5-pro:streamGenerateContent?alt=sse"
        );
        let msg = sample_route(
            Protocol::Messages,
            "https://c.example.com",
            "claude-sonnet-4-6",
        );
        assert_eq!(
            build_upstream_url(&msg, "messages", Some("beta=true")),
            "https://c.example.com/v1/messages?beta=true"
        );
        let resp = sample_route(Protocol::Responses, "https://o.example.com/v1", "gpt-5.4");
        assert_eq!(
            build_upstream_url(&resp, "compact", None),
            "https://o.example.com/v1/responses/compact"
        );
    }
}
