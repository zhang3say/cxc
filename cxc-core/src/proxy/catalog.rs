use serde_json::{Value, json};

use super::route_table::ResolvedRoute;

fn effort_label(effort: &str) -> &'static str {
    match effort {
        "none" => "None",
        "minimal" => "Minimal",
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        "xhigh" => "X-High",
        "max" => "Max",
        "ultra" => "Ultra",
        _ => "Medium",
    }
}

fn codex_effort_description(effort: &str) -> &'static str {
    match effort {
        "none" => "No reasoning",
        "minimal" => "Minimal reasoning overhead",
        "low" => "Fast responses with lighter reasoning",
        "medium" => "Balances speed and reasoning depth",
        "high" => "Greater reasoning depth",
        "xhigh" => "Extra high reasoning depth",
        _ => "Balanced reasoning depth",
    }
}

/// 生成 OpenAI / Grok / Antigravity `openai` 线协议兼容的 `/v1/models` 响应。
/// 当模型已探测支持推理档位时，附带 Grok CLI 识别的 `reasoning_efforts` 与 `capabilities` 字段。
pub fn openai_models_response(routes: &[ResolvedRoute]) -> Value {
    const GROK_ALLOWED: [&str; 6] = ["minimal", "low", "medium", "high", "xhigh", "max"];
    let data: Vec<Value> = routes
        .iter()
        .map(|route| {
            let mut item = json!({
                "id": route.alias,
                "object": "model",
                "owned_by": route.supplier_name,
            });
            if let Some(levels) = route.supported_reasoning_efforts.as_deref() {
                let filtered: Vec<&str> = GROK_ALLOWED
                    .iter()
                    .copied()
                    .filter(|allowed| levels.iter().any(|l| l == allowed))
                    .collect();
                if filtered.is_empty() {
                    item["supports_reasoning_effort"] = json!(false);
                } else {
                    let default_effort = route
                        .reasoning_effort
                        .as_deref()
                        .filter(|e| filtered.contains(e))
                        .or_else(|| filtered.iter().copied().find(|e| *e == "medium"))
                        .unwrap_or(filtered[0]);
                    let options: Vec<Value> = filtered
                        .iter()
                        .map(|&lvl| {
                            let mut opt = json!({
                                "value": lvl,
                                "label": effort_label(lvl),
                            });
                            if lvl == default_effort {
                                opt["default"] = json!(true);
                            }
                            opt
                        })
                        .collect();
                    item["supports_reasoning_effort"] = json!(true);
                    item["reasoning_efforts"] = Value::Array(options);
                    item["capabilities"] = json!({
                        "reasoning_effort": filtered,
                        "default_reasoning_effort": default_effort,
                    });
                }
            }
            item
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
/// 每条模型包含 `base_instructions` 与按探测结果过滤的 `supported_reasoning_levels`。
pub fn codex_models_response(routes: &[ResolvedRoute]) -> Value {
    const CODEX_ALLOWED: [&str; 6] = ["none", "minimal", "low", "medium", "high", "xhigh"];
    const CODEX_DEFAULT_LEVELS: [&str; 5] = ["none", "low", "medium", "high", "xhigh"];

    let models: Vec<Value> = routes
        .iter()
        .enumerate()
        .map(|(index, route)| {
            let context_window = route.context_tokens.unwrap_or(272_000);
            let auto_compact = route
                .compact_token_limit
                .unwrap_or_else(|| (context_window.saturating_mul(90) / 100).max(100_000));

            let levels: Vec<&str> = match route.supported_reasoning_efforts.as_deref() {
                Some(detected) => CODEX_ALLOWED
                    .iter()
                    .copied()
                    .filter(|allowed| detected.iter().any(|l| l == allowed))
                    .collect(),
                None => CODEX_DEFAULT_LEVELS.to_vec(),
            };
            let level_entries: Vec<Value> = levels
                .iter()
                .map(|&lvl| {
                    json!({
                        "effort": lvl,
                        "description": codex_effort_description(lvl),
                    })
                })
                .collect();
            let default_effort = route
                .reasoning_effort
                .as_deref()
                .filter(|e| levels.is_empty() || levels.contains(e))
                .or_else(|| levels.iter().copied().find(|e| *e == "medium"))
                .or_else(|| levels.first().copied())
                .unwrap_or("none");

            json!({
                "slug": route.alias,
                "display_name": route.display_name,
                "description": format!("经由 CXC 转发至 {}（上游模型：{}）", route.supplier_name, route.real_model),
                "base_instructions": "You are a helpful coding assistant.",
                "default_reasoning_level": default_effort,
                "supported_reasoning_levels": level_entries,
                "shell_type": "shell_command",
                "visibility": "list",
                "supported_in_api": true,
                "priority": index,
                "context_window": context_window,
                "max_context_window": context_window,
                "auto_compact_token_limit": auto_compact,
                "effective_context_window_percent": 95,
                "default_reasoning_summary": "auto",
                "supports_reasoning_summary_parameter": !levels.is_empty(),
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
            supported_reasoning_efforts: None,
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
    fn catalogs_reflect_detected_reasoning_efforts() {
        let mut route = sample_route("relay-a/gpt-6.2-sol", "gpt-6.2-sol");
        route.supported_reasoning_efforts = Some(vec![
            "low".to_string(),
            "medium".to_string(),
            "high".to_string(),
            "max".to_string(),
        ]);

        // Codex 目录过滤掉 max，仅保留 Codex 原生枚举并对齐 default。
        let codex = codex_models_response(std::slice::from_ref(&route));
        let codex_levels: Vec<&str> = codex["models"][0]["supported_reasoning_levels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["effort"].as_str().unwrap())
            .collect();
        assert_eq!(codex_levels, vec!["low", "medium", "high"]);

        // OpenAI/Grok 目录保留 max 并写入 reasoning_efforts 选项对象。
        let openai = openai_models_response(&[route]);
        assert_eq!(openai["data"][0]["supports_reasoning_effort"], true);
        assert_eq!(
            openai["data"][0]["reasoning_efforts"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        assert_eq!(
            openai["data"][0]["capabilities"]["default_reasoning_effort"],
            "high"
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
