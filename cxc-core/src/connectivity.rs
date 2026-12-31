use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::protocol::{self, Protocol};
use crate::supplier::Supplier;

pub use crate::protocol::fetch_models;

/// 单次模型连通性测试超时（缩短长尾拖慢）。
pub const TEST_TIMEOUT: Duration = Duration::from_secs(10);
/// 批量模型测试默认并发度（按模型粒度）。
pub const BULK_TEST_CONCURRENCY: usize = 16;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ModelTestResult {
    pub ok: bool,
    pub latency_ms: i64,
    pub status: Option<u16>,
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ModelTestOutcome {
    pub model: String,
    pub protocol: Protocol,
    pub result: ModelTestResult,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BulkTestSummary {
    pub outcomes: Vec<ModelTestOutcome>,
    pub total: usize,
    pub skipped: usize,
    pub cancelled: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ReasoningEffortProbeItem {
    pub effort: String,
    pub ok: bool,
    pub status: Option<u16>,
    pub latency_ms: i64,
    pub has_reasoning_output: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ReasoningProbeReport {
    pub model: String,
    pub protocol: Protocol,
    pub supported: Vec<String>,
    pub has_reasoning_signal: bool,
    pub strict: bool,
    pub items: Vec<ReasoningEffortProbeItem>,
}

fn reasoning_probe_candidates(protocol: Protocol) -> &'static [&'static str] {
    match protocol {
        Protocol::Responses | Protocol::ChatCompletions => {
            &["minimal", "low", "medium", "high", "xhigh", "max"]
        }
        Protocol::Messages => &["low", "medium", "high", "xhigh", "max"],
        Protocol::Genai => &["low", "medium", "high"],
    }
}

fn reasoning_probe_body(protocol: Protocol, model: &str, effort: &str) -> Value {
    match protocol {
        Protocol::Responses => serde_json::json!({
            "model": model,
            "input": "hi",
            "max_output_tokens": 16,
            "stream": false,
            "reasoning": { "effort": effort }
        }),
        Protocol::ChatCompletions => serde_json::json!({
            "model": model,
            "messages": [{ "role": "user", "content": "hi" }],
            "max_tokens": 16,
            "stream": false,
            "reasoning_effort": effort
        }),
        Protocol::Messages => serde_json::json!({
            "model": model,
            "max_tokens": 16,
            "messages": [{ "role": "user", "content": "hi" }],
            "output_config": { "effort": effort }
        }),
        Protocol::Genai => serde_json::json!({
            "contents": [{ "role": "user", "parts": [{ "text": "hi" }] }],
            "generationConfig": {
                "maxOutputTokens": 16,
                "thinkingConfig": { "thinkingLevel": effort.to_ascii_uppercase() }
            }
        }),
    }
}

fn detect_reasoning_signal(body: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return false;
    };
    if let Some(choices) = v.get("choices").and_then(Value::as_array) {
        for choice in choices {
            if let Some(msg) = choice.get("message") {
                for key in ["reasoning_content", "reasoning"] {
                    if msg
                        .get(key)
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.trim().is_empty())
                    {
                        return true;
                    }
                }
            }
        }
    }
    if let Some(output) = v.get("output").and_then(Value::as_array)
        && output
            .iter()
            .any(|item| item.get("type").and_then(Value::as_str) == Some("reasoning"))
    {
        return true;
    }
    if let Some(content) = v.get("content").and_then(Value::as_array)
        && content
            .iter()
            .any(|block| block.get("type").and_then(Value::as_str) == Some("thinking"))
    {
        return true;
    }
    let reasoning_tokens = v
        .pointer("/usage/output_tokens_details/reasoning_tokens")
        .or_else(|| v.pointer("/usage/completion_tokens_details/reasoning_tokens"))
        .or_else(|| v.pointer("/usageMetadata/thoughtsTokenCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    reasoning_tokens > 0
}

/// 并发探测某个模型在指定协议下实际支持的推理档位列表。
pub async fn probe_model_reasoning_efforts(
    supplier: &Supplier,
    api_key: &str,
    model: &str,
    protocol: Protocol,
    client: &reqwest::Client,
) -> ReasoningProbeReport {
    let candidates = reasoning_probe_candidates(protocol);
    let url = protocol.endpoint_for_model(&supplier.base_url, model);
    let mut set = JoinSet::new();

    for &effort in candidates {
        let client = client.clone();
        let url = url.clone();
        let api_key = api_key.to_string();
        let model = model.to_string();
        let effort_str = effort.to_string();
        set.spawn(async move {
            let started = Instant::now();
            let req = client
                .post(&url)
                .timeout(TEST_TIMEOUT)
                .json(&reasoning_probe_body(protocol, &model, &effort_str));
            let req = protocol.apply_headers(req, &api_key);
            match req.send().await {
                Ok(resp) => {
                    let status = resp.status();
                    let code = status.as_u16();
                    let body = resp.text().await.unwrap_or_default();
                    let latency_ms = started.elapsed().as_millis() as i64;
                    let has_reasoning_output = detect_reasoning_signal(&body);
                    if status.is_success() && extract_text(protocol, &body).is_some() {
                        ReasoningEffortProbeItem {
                            effort: effort_str,
                            ok: true,
                            status: Some(code),
                            latency_ms,
                            has_reasoning_output,
                            error: None,
                        }
                    } else {
                        let error = if status.is_success() {
                            "响应中没有文本或思考内容".to_string()
                        } else {
                            categorize_api_error(code, &body)
                        };
                        ReasoningEffortProbeItem {
                            effort: effort_str,
                            ok: false,
                            status: Some(code),
                            latency_ms,
                            has_reasoning_output,
                            error: Some(error),
                        }
                    }
                }
                Err(err) => ReasoningEffortProbeItem {
                    effort: effort_str,
                    ok: false,
                    status: None,
                    latency_ms: started.elapsed().as_millis() as i64,
                    has_reasoning_output: false,
                    error: Some(protocol::categorize_network_error(&err)),
                },
            }
        });
    }

    let mut items = Vec::new();
    while let Some(res) = set.join_next().await {
        if let Ok(item) = res {
            items.push(item);
        }
    }
    items.sort_by_key(|item| {
        candidates
            .iter()
            .position(|c| *c == item.effort.as_str())
            .unwrap_or(usize::MAX)
    });

    let supported: Vec<String> = items
        .iter()
        .filter(|item| item.ok)
        .map(|item| item.effort.clone())
        .collect();
    let has_reasoning_signal = items.iter().any(|item| item.has_reasoning_output);
    let has_rejected_param = items
        .iter()
        .any(|item| matches!(item.status, Some(400 | 422)));
    let strict = !supported.is_empty() && has_rejected_param;

    ReasoningProbeReport {
        model: model.to_string(),
        protocol,
        supported,
        has_reasoning_signal,
        strict,
        items,
    }
}

/// 识别明显的非文本对话模型（生图 / 语音 / 视频 / 向量 / 审核），避免批量探测浪费请求与触发超时。
pub fn is_non_chat_model(model: &str) -> bool {
    let lower = model.trim().to_ascii_lowercase();
    const KEYWORDS: &[&str] = &[
        "gpt-image",
        "dall-e",
        "imagen",
        "flux",
        "midjourney",
        "seedream",
        "stable-diffusion",
        "image-01",
        "speech-",
        "tts",
        "whisper",
        "transcribe",
        "audio-",
        "sora",
        "veo",
        "seedance",
        "hailuo",
        "kling",
        "vidu",
        "video-",
        "embedding",
        "embed-",
        "bge-",
        "rerank",
        "moderation",
    ];
    KEYWORDS.iter().any(|kw| lower.contains(kw))
}

/// 为模型生成按家族优化的协议探测顺序。
/// 若模型已有已确认协议，直接返回去重副本；否则按模型名将最可能命中的协议排在最前。
pub fn preferred_protocols_for_model(
    model: &str,
    entry_protocols: &[Protocol],
    supplier_protocols: &[Protocol],
) -> Vec<Protocol> {
    if !entry_protocols.is_empty() {
        return Protocol::normalize_all(entry_protocols.iter().copied());
    }

    let pool = if supplier_protocols.is_empty() {
        Protocol::ALL.to_vec()
    } else {
        Protocol::normalize_all(supplier_protocols.iter().copied())
    };

    let lower = model.trim().to_ascii_lowercase();
    let priority: &[Protocol] = if lower.contains("claude") {
        &[
            Protocol::Messages,
            Protocol::ChatCompletions,
            Protocol::Responses,
            Protocol::Genai,
        ]
    } else if lower.contains("gemini") {
        &[
            Protocol::Genai,
            Protocol::ChatCompletions,
            Protocol::Responses,
            Protocol::Messages,
        ]
    } else if lower.contains("gpt")
        || lower.contains("codex")
        || lower.contains("o1")
        || lower.contains("o3")
        || lower.contains("o4")
    {
        &[
            Protocol::Responses,
            Protocol::ChatCompletions,
            Protocol::Messages,
            Protocol::Genai,
        ]
    } else {
        &[
            Protocol::ChatCompletions,
            Protocol::Responses,
            Protocol::Messages,
            Protocol::Genai,
        ]
    };

    let mut ordered = Vec::with_capacity(pool.len());
    for p in priority {
        if pool.contains(p) && !ordered.contains(p) {
            ordered.push(*p);
        }
    }
    for p in pool {
        if !ordered.contains(&p) {
            ordered.push(p);
        }
    }
    ordered
}

pub async fn test_model(
    supplier: &Supplier,
    api_key: &str,
    model: &str,
    protocol: Protocol,
    client: &reqwest::Client,
) -> ModelTestResult {
    let started = Instant::now();
    let url = protocol.endpoint_for_model(&supplier.base_url, model);
    let request = client
        .post(&url)
        .timeout(TEST_TIMEOUT)
        .json(&protocol.request_body(model, false));
    let request = protocol.apply_headers(request, api_key);

    match request.send().await {
        Ok(response) => {
            let status = response.status();
            let code = status.as_u16();
            let body = response.text().await.unwrap_or_default();
            let latency_ms = started.elapsed().as_millis() as i64;

            if status.is_success() {
                if extract_text(protocol, &body).is_some() {
                    ModelTestResult {
                        ok: true,
                        latency_ms,
                        status: Some(code),
                        error: None,
                    }
                } else {
                    ModelTestResult {
                        ok: false,
                        latency_ms,
                        status: Some(code),
                        error: Some("响应中没有文本或思考内容".to_string()),
                    }
                }
            } else {
                ModelTestResult {
                    ok: false,
                    latency_ms,
                    status: Some(code),
                    error: Some(categorize_api_error(code, &body)),
                }
            }
        }
        Err(error) => ModelTestResult {
            ok: false,
            latency_ms: started.elapsed().as_millis() as i64,
            status: None,
            error: Some(protocol::categorize_network_error(&error)),
        },
    }
}

/// 对单个模型的多个协议真正并行执行连通性测试。
pub async fn test_model_protocols(
    supplier: &Supplier,
    api_key: &str,
    model: &str,
    protocols: &[Protocol],
    client: &reqwest::Client,
) -> Vec<ModelTestOutcome> {
    let normalized = Protocol::normalize_all(protocols.iter().copied());
    if normalized.is_empty() {
        return Vec::new();
    }

    let mut set = JoinSet::new();
    for protocol in normalized {
        let supplier = supplier.clone();
        let api_key = api_key.to_string();
        let model = model.to_string();
        let client = client.clone();
        set.spawn(async move {
            let result = test_model(&supplier, &api_key, &model, protocol, &client).await;
            ModelTestOutcome {
                model,
                protocol,
                result,
            }
        });
    }

    let mut outcomes = Vec::new();
    while let Some(res) = set.join_next().await {
        if let Ok(outcome) = res {
            outcomes.push(outcome);
        }
    }
    outcomes.sort_by_key(|item| item.protocol);
    outcomes
}

/// 批量并发测试供应商模型（并发度 16、单模型首协议命中短路、跳过非对话模型、支持取消与实时进度回调）。
pub async fn test_supplier_models_with_progress<F>(
    supplier: &Supplier,
    api_key: &str,
    client: &reqwest::Client,
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> BulkTestSummary
where
    F: FnMut(usize, usize, usize, &ModelTestOutcome),
{
    let mut skipped = 0usize;
    let mut tasks: Vec<(String, Vec<Protocol>)> = Vec::new();
    for entry in &supplier.models {
        if is_non_chat_model(&entry.model) {
            skipped += 1;
            continue;
        }
        let protocols =
            preferred_protocols_for_model(&entry.model, &entry.protocols, &supplier.protocols);
        if !protocols.is_empty() {
            tasks.push((entry.model.clone(), protocols));
        }
    }

    let total = tasks.len();
    if total == 0 {
        return BulkTestSummary {
            outcomes: Vec::new(),
            total: 0,
            skipped,
            cancelled: false,
        };
    }

    let semaphore = Arc::new(Semaphore::new(BULK_TEST_CONCURRENCY));
    let mut set = JoinSet::new();
    for (model, protocols) in tasks {
        let permit_sem = semaphore.clone();
        let supplier = supplier.clone();
        let api_key = api_key.to_string();
        let client = client.clone();
        let cancel_flag = cancel.clone();
        set.spawn(async move {
            let Ok(_permit) = permit_sem.acquire_owned().await else {
                return None;
            };
            if cancel_flag.load(Ordering::Relaxed) {
                return None;
            }
            let mut last_failure: Option<ModelTestOutcome> = None;
            for protocol in protocols {
                if cancel_flag.load(Ordering::Relaxed) {
                    return None;
                }
                let result = test_model(&supplier, &api_key, &model, protocol, &client).await;
                let ok = result.ok;
                let outcome = ModelTestOutcome {
                    model: model.clone(),
                    protocol,
                    result,
                };
                if ok {
                    return Some(outcome);
                }
                last_failure = Some(outcome);
            }
            last_failure
        });
    }

    let mut outcomes = Vec::new();
    let mut done = 0usize;
    let mut cancelled = false;
    loop {
        if !cancelled && cancel.load(Ordering::Relaxed) {
            cancelled = true;
            set.abort_all();
        }
        match set.join_next().await {
            Some(Ok(Some(outcome))) => {
                done += 1;
                on_progress(done, total, skipped, &outcome);
                outcomes.push(outcome);
            }
            Some(_) => {}
            None => break,
        }
    }
    if cancel.load(Ordering::Relaxed) {
        cancelled = true;
    }

    outcomes.sort_by(|left, right| {
        left.model
            .cmp(&right.model)
            .then(left.protocol.cmp(&right.protocol))
    });
    BulkTestSummary {
        outcomes,
        total,
        skipped,
        cancelled,
    }
}

/// 批量测试供应商模型（无回调便捷包装）。
pub async fn test_supplier_models(
    supplier: &Supplier,
    api_key: &str,
    client: &reqwest::Client,
) -> Vec<ModelTestOutcome> {
    let cancel = Arc::new(AtomicBool::new(false));
    test_supplier_models_with_progress(supplier, api_key, client, cancel, |_, _, _, _| {})
        .await
        .outcomes
}

pub fn extract_text(protocol: Protocol, body: &str) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    let text = match protocol {
        Protocol::ChatCompletions => chat_text(&value),
        Protocol::Responses => responses_text(&value),
        Protocol::Messages => messages_text(&value),
        Protocol::Genai => genai_text(&value),
    };
    text.filter(|text| !text.trim().is_empty())
}

fn genai_text(value: &Value) -> Option<String> {
    let parts = value
        .get("candidates")?
        .as_array()?
        .first()?
        .get("content")?
        .get("parts")?
        .as_array()?;
    let mut combined = String::new();
    for part in parts {
        if let Some(text) = part.get("text").and_then(Value::as_str) {
            combined.push_str(text);
        }
    }
    if combined.trim().is_empty() {
        None
    } else {
        Some(combined)
    }
}

fn chat_text(value: &Value) -> Option<String> {
    let choice = value.get("choices")?.as_array()?.first()?;
    if let Some(message) = choice.get("message") {
        if let Some(text) = message.get("content").and_then(content_text) {
            return Some(text);
        }
        for key in ["reasoning_content", "reasoning"] {
            if let Some(text) = message.get(key).and_then(|value| value.as_str())
                && !text.trim().is_empty()
            {
                return Some(text.to_string());
            }
        }
    }
    choice
        .get("text")
        .and_then(|value| value.as_str())
        .map(str::to_string)
}

fn responses_text(value: &Value) -> Option<String> {
    if let Some(text) = value.get("output_text").and_then(|value| value.as_str())
        && !text.trim().is_empty()
    {
        return Some(text.to_string());
    }
    let output = value.get("output")?.as_array()?;
    let mut reasoning = None;
    for item in output {
        if let Some(content) = item.get("content").and_then(|value| value.as_array()) {
            for part in content {
                if let Some(text) = part.get("text").and_then(|value| value.as_str())
                    && !text.trim().is_empty()
                {
                    return Some(text.to_string());
                }
            }
        }
        if let Some(summary) = item.get("summary").and_then(|value| value.as_array()) {
            for part in summary {
                if let Some(text) = part.get("text").and_then(|value| value.as_str())
                    && !text.trim().is_empty()
                {
                    reasoning = Some(text.to_string());
                }
            }
        }
    }
    reasoning
}

fn messages_text(value: &Value) -> Option<String> {
    if let Some(text) = value.get("completion").and_then(|value| value.as_str())
        && !text.trim().is_empty()
    {
        return Some(text.to_string());
    }
    let content = value.get("content")?.as_array()?;
    let mut thinking = None;
    for block in content {
        let kind = block
            .get("type")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        if kind == "text"
            && let Some(text) = block.get("text").and_then(|value| value.as_str())
            && !text.trim().is_empty()
        {
            return Some(text.to_string());
        }
        if kind == "thinking"
            && let Some(text) = block.get("thinking").and_then(|value| value.as_str())
            && !text.trim().is_empty()
        {
            thinking = Some(text.to_string());
        }
    }
    thinking
}

fn content_text(value: &Value) -> Option<String> {
    if let Some(text) = value.as_str() {
        return Some(text.to_string());
    }
    let parts = value.as_array()?;
    let mut result = String::new();
    for part in parts {
        if let Some(text) = part.get("text").and_then(|value| value.as_str()) {
            result.push_str(text);
        }
    }
    if result.is_empty() {
        None
    } else {
        Some(result)
    }
}

fn categorize_api_error(status: u16, body: &str) -> String {
    let detail = truncate(body, 200);
    match status {
        401 | 403 => "鉴权失败，请检查 API Key".to_string(),
        404 => "模型或端点不存在".to_string(),
        429 => "请求过于频繁，稍后重试".to_string(),
        _ => {
            if detail.is_empty() {
                format!("HTTP {status}")
            } else {
                format!("HTTP {status}: {detail}")
            }
        }
    }
}

fn truncate(value: &str, limit: usize) -> String {
    let value = value.trim();
    if value.chars().count() <= limit {
        value.to_string()
    } else {
        let truncated: String = value.chars().take(limit).collect();
        format!("{truncated}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supplier::{Supplier, SupplierModel};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn test_supplier(base_url: String) -> Supplier {
        Supplier {
            id: "supplier-1".to_string(),
            name: "relay".to_string(),
            base_url,
            keys: vec![crate::supplier::SupplierKey {
                id: "k1".to_string(),
                name: "默认".to_string(),
                api_key: "sk-test".to_string(),
                remark: None,
            }],
            default_key_id: Some("k1".to_string()),
            protocols: vec![Protocol::ChatCompletions],
            remark: None,
            last_probe: None,
            models: Vec::new(),
        }
    }

    #[tokio::test]
    async fn test_model_accepts_chat_text() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "choices": [{ "message": { "content": "hello" } }]
            })))
            .mount(&server)
            .await;

        let result = test_model(
            &test_supplier(server.uri()),
            "sk-test",
            "test-model",
            Protocol::ChatCompletions,
            &reqwest::Client::new(),
        )
        .await;
        assert!(result.ok);
        assert_eq!(result.status, Some(200));
        assert!(result.latency_ms >= 0);
    }

    #[tokio::test]
    async fn test_model_reports_auth_error() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(
                ResponseTemplate::new(401).set_body_json(serde_json::json!({"error": "no"})),
            )
            .mount(&server)
            .await;

        let result = test_model(
            &test_supplier(server.uri()),
            "sk-test",
            "test-model",
            Protocol::ChatCompletions,
            &reqwest::Client::new(),
        )
        .await;
        assert!(!result.ok);
        assert!(result.error.unwrap().contains("鉴权"));
    }

    #[test]
    fn non_chat_model_filter_skips_media_and_embedding_models() {
        assert!(is_non_chat_model("gpt-image-2.6-flare"));
        assert!(is_non_chat_model("speech-2.8-hd"));
        assert!(is_non_chat_model("doubao-seedance-2-5-260628"));
        assert!(is_non_chat_model("text-embedding-3-large"));
        assert!(!is_non_chat_model("gpt-6.3-astra"));
        assert!(!is_non_chat_model("claude-sonnet-4-5"));
        assert!(!is_non_chat_model("gemini-4-neon"));
    }

    #[test]
    fn preferred_protocols_orders_by_model_family() {
        let all = &[
            Protocol::ChatCompletions,
            Protocol::Responses,
            Protocol::Messages,
            Protocol::Genai,
        ];
        assert_eq!(
            preferred_protocols_for_model("claude-sonnet-4-5", &[], all)[0],
            Protocol::Messages
        );
        assert_eq!(
            preferred_protocols_for_model("gemini-4-neon", &[], all)[0],
            Protocol::Genai
        );
        assert_eq!(
            preferred_protocols_for_model("gpt-6.3-astra", &[], all)[0],
            Protocol::Responses
        );
        assert_eq!(
            preferred_protocols_for_model("deepseek-v4.1-flash", &[], all)[0],
            Protocol::ChatCompletions
        );
    }

    #[tokio::test]
    async fn bulk_test_short_circuits_on_first_ok_and_skips_non_chat() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/responses"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "output_text": "ok"
            })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "choices": [{ "message": { "content": "ok" } }]
            })))
            .expect(0)
            .mount(&server)
            .await;

        let mut supplier = test_supplier(server.uri());
        supplier.protocols = vec![Protocol::ChatCompletions, Protocol::Responses];
        supplier.models = vec![
            SupplierModel {
                model: "gpt-6.3-astra".to_string(),
                ..SupplierModel::default()
            },
            SupplierModel {
                model: "gpt-image-2.6-flare".to_string(),
                ..SupplierModel::default()
            },
        ];

        let mut progress_hits = 0usize;
        let summary = test_supplier_models_with_progress(
            &supplier,
            "sk-test",
            &reqwest::Client::new(),
            Arc::new(AtomicBool::new(false)),
            |done, total, skipped, outcome| {
                progress_hits += 1;
                assert_eq!(done, 1);
                assert_eq!(total, 1);
                assert_eq!(skipped, 1);
                assert!(outcome.result.ok);
                assert_eq!(outcome.protocol, Protocol::Responses);
            },
        )
        .await;

        assert_eq!(progress_hits, 1);
        assert_eq!(summary.total, 1);
        assert_eq!(summary.skipped, 1);
        assert!(!summary.cancelled);
        assert_eq!(summary.outcomes.len(), 1);
    }

    #[tokio::test]
    async fn bulk_test_respects_cancel_flag() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "choices": [{ "message": { "content": "ok" } }]
            })))
            .expect(0)
            .mount(&server)
            .await;

        let mut supplier = test_supplier(server.uri());
        supplier.models = vec![SupplierModel {
            model: "deepseek-v4".to_string(),
            ..SupplierModel::default()
        }];
        let cancel = Arc::new(AtomicBool::new(true));
        let summary = test_supplier_models_with_progress(
            &supplier,
            "sk-test",
            &reqwest::Client::new(),
            cancel,
            |_, _, _, _| {},
        )
        .await;
        assert!(summary.cancelled);
        assert!(summary.outcomes.is_empty());
    }

    #[tokio::test]
    async fn test_model_protocols_runs_all_requested_protocols() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "choices": [{ "message": { "content": "ok" } }]
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/responses"))
            .respond_with(ResponseTemplate::new(404).set_body_string("not found"))
            .mount(&server)
            .await;

        let outcomes = test_model_protocols(
            &test_supplier(server.uri()),
            "sk-test",
            "demo-model",
            &[Protocol::ChatCompletions, Protocol::Responses],
            &reqwest::Client::new(),
        )
        .await;
        assert_eq!(outcomes.len(), 2);
        assert!(outcomes[0].result.ok);
        assert!(!outcomes[1].result.ok);
    }

    #[tokio::test]
    async fn reasoning_probe_detects_strict_subset() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/responses"))
            .respond_with(|req: &wiremock::Request| {
                let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
                let effort = body
                    .pointer("/reasoning/effort")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if matches!(effort, "low" | "medium" | "high") {
                    ResponseTemplate::new(200).set_body_json(serde_json::json!({
                        "output_text": "ok",
                        "usage": { "output_tokens_details": { "reasoning_tokens": 12 } }
                    }))
                } else {
                    ResponseTemplate::new(400).set_body_json(serde_json::json!({
                        "error": { "message": "unsupported effort" }
                    }))
                }
            })
            .mount(&server)
            .await;

        let report = probe_model_reasoning_efforts(
            &test_supplier(server.uri()),
            "sk-test",
            "gpt-6.2-sol",
            Protocol::Responses,
            &reqwest::Client::new(),
        )
        .await;
        assert_eq!(report.supported, vec!["low", "medium", "high"]);
        assert!(report.strict);
        assert!(report.has_reasoning_signal);
    }

    #[tokio::test]
    async fn reasoning_probe_returns_empty_when_all_rejected() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
                "error": { "message": "reasoning_effort unsupported" }
            })))
            .mount(&server)
            .await;

        let report = probe_model_reasoning_efforts(
            &test_supplier(server.uri()),
            "sk-test",
            "plain-model",
            Protocol::ChatCompletions,
            &reqwest::Client::new(),
        )
        .await;
        assert!(report.supported.is_empty());
        assert!(!report.strict);
    }

    #[test]
    fn extracts_chat_text_and_reasoning() {
        let body = r#"{"choices":[{"message":{"content":"hello"}}]}"#;
        assert_eq!(
            extract_text(Protocol::ChatCompletions, body).as_deref(),
            Some("hello")
        );
        let body = r#"{"choices":[{"message":{"content":null,"reasoning_content":"think"}}]}"#;
        assert_eq!(
            extract_text(Protocol::ChatCompletions, body).as_deref(),
            Some("think")
        );
    }

    #[test]
    fn extracts_messages_text_and_thinking() {
        let body = r#"{"content":[{"type":"text","text":"hello"}]}"#;
        assert_eq!(
            extract_text(Protocol::Messages, body).as_deref(),
            Some("hello")
        );
        let body = r#"{"content":[{"type":"thinking","thinking":"think"}]}"#;
        assert_eq!(
            extract_text(Protocol::Messages, body).as_deref(),
            Some("think")
        );
    }

    #[test]
    fn extracts_responses_output() {
        let body = r#"{"output":[{"content":[{"type":"output_text","text":"hello"}]}]}"#;
        assert_eq!(
            extract_text(Protocol::Responses, body).as_deref(),
            Some("hello")
        );
    }

    #[test]
    fn extracts_genai_candidates_text() {
        let body = r#"{"candidates":[{"content":{"parts":[{"text":"hel"},{"text":"lo"}]}}]}"#;
        assert_eq!(
            extract_text(Protocol::Genai, body).as_deref(),
            Some("hello")
        );
    }
}
