use serde_json::{Value, json};

use super::route_table::ResolvedRoute;

/// 生成 OpenAI / Grok / Antigravity `openai` 线协议兼容的 `/v1/models` 响应。
pub fn openai_models_response(routes: &[ResolvedRoute]) -> Value {
    let data: Vec<Value> = routes
        .iter()
        .map(|route| {
            json!({
                "id": route.alias,
                "object": "model",
                "owned_by": route.supplier_name,
            })
        })
        .collect();
    json!({
        "object": "list",
        "data": data,
    })
}

/// 生成 Anthropic Claude Code `/v1/models` 响应。
pub fn anthropic_models_response(routes: &[ResolvedRoute]) -> Value {
    let data: Vec<Value> = routes
        .iter()
        .map(|route| {
            json!({
                "id": route.alias,
                "type": "model",
                "display_name": route.display_name,
            })
        })
        .collect();
    json!({
        "data": data,
        "has_more": false,
    })
}

/// 生成 Google Gemini GenAI `/v1beta/models` 响应。
pub fn genai_models_response(routes: &[ResolvedRoute]) -> Value {
    let models: Vec<Value> = routes
        .iter()
        .map(|route| {
            json!({
                "name": format!("models/{}", route.alias),
                "displayName": route.display_name,
                "supportedGenerationMethods": [
                    "generateContent",
                    "streamGenerateContent",
                    "countTokens"
                ],
            })
        })
        .collect();
    json!({ "models": models })
}

/// 生成 Codex 原生 `ModelsResponse` 目录（`/a/codex/{env}/v1/models`）。
/// 每条模型包含 `base_instructions` 与完整 `supported_reasoning_levels` 以满足 Codex 反序列化与 `/model` 选择器要求。
pub fn codex_models_response(routes: &[ResolvedRoute]) -> Value {
    let models: Vec<Value> = routes
        .iter()
        .enumerate()
        .map(|(index, route)| {
            let context_window = route.context_tokens.unwrap_or(272_000);
            let auto_compact = route
                .compact_token_limit
                .unwrap_or_else(|| (context_window.saturating_mul(90) / 100).max(100_000));
            let default_effort = route
                .reasoning_effort
                .as_deref()
                .unwrap_or("medium");

            json!({
                "slug": route.alias,
                "display_name": route.display_name,
                "description": format!("经由 CXC 转发至 {}（上游模型：{}）", route.supplier_name, route.real_model),
                "base_instructions": "You are a helpful coding assistant.",
                "default_reasoning_level": default_effort,
                "supported_reasoning_levels": [
                    { "effort": "none", "description": "No reasoning" },
                    { "effort": "low", "description": "Fast responses with lighter reasoning" },
                    { "effort": "medium", "description": "Balances speed and reasoning depth" },
                    { "effort": "high", "description": "Greater reasoning depth" },
                    { "effort": "xhigh", "description": "Extra high reasoning depth" }
                ],
                "shell_type": "shell_command",
                "visibility": "list",
                "supported_in_api": true,
                "priority": index,
                "context_window": context_window,
                "max_context_window": context_window,
                "auto_compact_token_limit": auto_compact,
                "effective_context_window_percent": 95,
                "default_reasoning_summary": "auto",
                "supports_reasoning_summary_parameter": true,
                "support_verbosity": false,
                "default_verbosity": null,
                "apply_patch_tool_type": "freeform",
                "web_search_tool_type": "text",
                "truncation_policy": { "mode": "tokens", "limit": 10000 },
                "supports_parallel_tool_calls": true,
                "supports_image_detail_original": false,
                "supports_search_tool": false,
                "input_modalities": ["text", "image"],
                "experimental_supported_tools": [],
                "upgrade": null
            })
        })
        .collect();
    json!({ "models": models })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::ClaudeAuthMode;
    use crate::protocol::Protocol;

    fn sample_route(alias: &str, real_model: &str) -> ResolvedRoute {
        ResolvedRoute {
            binding_id: "b1".to_string(),
            alias: alias.to_string(),
            display_name: format!("{real_model} (Relay A)"),
            real_model: real_model.to_string(),
            protocol: Protocol::Responses,
            base_url: "https://a.example.com/v1".to_string(),
            api_key: "sk-secret".to_string(),
            supplier_name: "Relay A".to_string(),
            reasoning_effort: Some("high".to_string()),
            context_tokens: Some(400_000),
            compact_token_limit: Some(360_000),
            claude_auth_mode: ClaudeAuthMode::AuthToken,
            claude_behaves_as: None,
        }
    }

    #[test]
    fn codex_catalog_contains_required_fields_and_no_secret() {
        let route = sample_route("relay-a/gpt-5.4", "gpt-5.4");
        let resp = codex_models_response(&[route]);
        let serialized = resp.to_string();
        assert!(!serialized.contains("sk-secret"));
        let model = &resp["models"][0];
        assert_eq!(model["slug"], "relay-a/gpt-5.4");
        assert_eq!(model["visibility"], "list");
        assert_eq!(model["supported_in_api"], true);
        assert_eq!(model["default_reasoning_level"], "high");
        assert_eq!(model["context_window"], 400_000);
        assert_eq!(model["auto_compact_token_limit"], 360_000);
        assert!(
            model["base_instructions"]
                .as_str()
                .is_some_and(|s| !s.is_empty())
        );
        assert!(
            model["supported_reasoning_levels"]
                .as_array()
                .is_some_and(|arr| arr.len() >= 4)
        );
    }

    #[test]
    fn other_catalogs_format_correctly() {
        let route = sample_route("relay-a/gemini-2.5-pro", "gemini-2.5-pro");
        let openai = openai_models_response(std::slice::from_ref(&route));
        assert_eq!(openai["object"], "list");
        assert_eq!(openai["data"][0]["id"], "relay-a/gemini-2.5-pro");

        let anthropic = anthropic_models_response(std::slice::from_ref(&route));
        assert_eq!(anthropic["data"][0]["id"], "relay-a/gemini-2.5-pro");
        assert_eq!(anthropic["has_more"], false);

        let genai = genai_models_response(&[route]);
        assert_eq!(genai["models"][0]["name"], "models/relay-a/gemini-2.5-pro");
    }
}
