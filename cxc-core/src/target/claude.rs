use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

use crate::agent::{
    AgentConfig, AgentKind, ClaudeAuthMode, ClaudeModels, claude_model_for_context,
};
use crate::config::Env;
use crate::detect::ManagedState;
use crate::supplier::{Supplier, SupplierKey};

use super::{
    AgentAdapter, ApplyPreview, PreviewChange, PreviewFile, ProxyRouteView, ProxySlotView,
    TargetError, backup, mask_secret, read_to_string, resolve_config_dir, write_secure_file,
};

const CLAUDE_MANAGED_ENV_KEYS: [&str; 13] = [
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "ANTHROPIC_DEFAULT_FABLE_MODEL",
    "CLAUDE_CODE_SUBAGENT_MODEL",
    "CLAUDE_CODE_EFFORT_LEVEL",
    "CLAUDE_CODE_AUTO_COMPACT_WINDOW",
    "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE",
    "CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY",
];

pub struct ClaudeAdapter;

impl ClaudeAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ClaudeAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentAdapter for ClaudeAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Claude
    }

    fn config_path(&self, env: Env, custom_dir: Option<&Path>) -> Result<PathBuf, TargetError> {
        Ok(resolve_config_dir(AgentKind::Claude, env, custom_dir)?.join("settings.json"))
    }

    fn apply(
        &self,
        supplier: &Supplier,
        account: &SupplierKey,
        config: &AgentConfig,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> Result<(), TargetError> {
        if config.protocol != crate::protocol::Protocol::Messages {
            return Err(TargetError::ParseError(
                "Claude 只支持 Anthropic Messages 协议".to_string(),
            ));
        }

        let dir = resolve_config_dir(AgentKind::Claude, env, custom_dir)?;
        fs::create_dir_all(&dir).map_err(|error| TargetError::WriteError {
            path: dir.clone(),
            source: error,
        })?;
        let settings_path = dir.join("settings.json");
        backup(&settings_path)?;

        let mut settings: Value = if settings_path.exists() {
            let data = read_to_string(&settings_path)?;
            serde_json::from_str(&data).map_err(|error| {
                TargetError::ParseError(format!("settings.json 解析失败: {error}"))
            })?
        } else {
            json!({})
        };

        if !settings.get("env").map(Value::is_object).unwrap_or(false) {
            settings["env"] = json!({});
        }
        let env_obj = settings["env"].as_object_mut().unwrap();

        env_obj.insert(
            "ANTHROPIC_BASE_URL".to_string(),
            json!(supplier.base_url.trim()),
        );
        match config.claude_auth_mode.unwrap_or_default() {
            ClaudeAuthMode::AuthToken => {
                env_obj.insert(
                    "ANTHROPIC_AUTH_TOKEN".to_string(),
                    json!(account.api_key.trim()),
                );
                env_obj.remove("ANTHROPIC_API_KEY");
            }
            ClaudeAuthMode::ApiKey => {
                env_obj.insert(
                    "ANTHROPIC_API_KEY".to_string(),
                    json!(account.api_key.trim()),
                );
                env_obj.remove("ANTHROPIC_AUTH_TOKEN");
            }
        }

        let context = config.context_tokens();
        let main = config.model.trim();
        let opus = tier_model(
            config.claude_models.as_ref(),
            |models| models.opus.as_ref(),
            main,
            context,
        );
        let sonnet = tier_model(
            config.claude_models.as_ref(),
            |models| models.sonnet.as_ref(),
            main,
            context,
        );
        let haiku = tier_model(
            config.claude_models.as_ref(),
            |models| models.haiku.as_ref(),
            main,
            context,
        );
        let fable = tier_model(
            config.claude_models.as_ref(),
            |models| models.fable.as_ref(),
            main,
            context,
        );
        let subagent = tier_model(
            config.claude_models.as_ref(),
            |models| models.subagent.as_ref(),
            main,
            context,
        );

        env_obj.insert(
            "ANTHROPIC_MODEL".to_string(),
            json!(claude_model_for_context(main, context)),
        );
        env_obj.insert("ANTHROPIC_DEFAULT_OPUS_MODEL".to_string(), json!(opus));
        env_obj.insert("ANTHROPIC_DEFAULT_SONNET_MODEL".to_string(), json!(sonnet));
        env_obj.insert("ANTHROPIC_DEFAULT_HAIKU_MODEL".to_string(), json!(haiku));
        env_obj.insert("ANTHROPIC_DEFAULT_FABLE_MODEL".to_string(), json!(fable));
        env_obj.insert("CLAUDE_CODE_SUBAGENT_MODEL".to_string(), json!(subagent));

        apply_reasoning_effort(&mut settings, config);
        apply_compact_window(&mut settings, config);

        let output = serde_json::to_string_pretty(&settings)
            .map_err(|error| TargetError::SerializeError(error.to_string()))?;
        write_secure_file(&settings_path, output.as_bytes()).map_err(|error| {
            TargetError::WriteError {
                path: settings_path.clone(),
                source: error,
            }
        })?;
        Ok(())
    }

    fn disconnect(&self, custom_dir: Option<&Path>, env: Env) -> Result<(), TargetError> {
        let settings_path = self.config_path(env, custom_dir)?;
        if !settings_path.exists() {
            return Ok(());
        }
        backup(&settings_path)?;
        let data = read_to_string(&settings_path)?;
        let mut settings: Value = serde_json::from_str(&data)
            .map_err(|error| TargetError::ParseError(format!("settings.json 解析失败: {error}")))?;
        if let Some(obj) = settings.as_object_mut() {
            obj.remove("effortLevel");
            obj.remove("modelPicker");
        }
        if let Some(env_obj) = settings.get_mut("env").and_then(Value::as_object_mut) {
            for key in CLAUDE_MANAGED_ENV_KEYS {
                env_obj.remove(key);
            }
            if env_obj.is_empty()
                && let Some(obj) = settings.as_object_mut()
            {
                obj.remove("env");
            }
        }
        let output = serde_json::to_string_pretty(&settings)
            .map_err(|error| TargetError::SerializeError(error.to_string()))?;
        write_secure_file(&settings_path, output.as_bytes()).map_err(|error| {
            TargetError::WriteError {
                path: settings_path,
                source: error,
            }
        })
    }

    fn inspect_state(
        &self,
        expected: Option<(&Supplier, &AgentConfig)>,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> (ManagedState, Option<String>, Vec<String>) {
        let mut warnings = Vec::new();
        if let Some(warning) =
            format_claude_desktop_warning(env, crate::detect::has_claude_desktop_in_env(env))
        {
            warnings.push(warning);
        }
        let Some((supplier, config)) = expected else {
            return (ManagedState::Disconnected, None, warnings);
        };
        let Ok(path) = self.config_path(env, custom_dir) else {
            return (
                ManagedState::Drifted,
                Some("无法定位 settings.json".to_string()),
                warnings,
            );
        };
        let Ok(data) = fs::read_to_string(&path) else {
            return (
                ManagedState::Drifted,
                Some("settings.json 不存在".to_string()),
                warnings,
            );
        };
        let Ok(settings) = serde_json::from_str::<Value>(&data) else {
            return (
                ManagedState::Drifted,
                Some("settings.json 解析失败".to_string()),
                warnings,
            );
        };
        let actual_url = settings
            .pointer("/env/ANTHROPIC_BASE_URL")
            .and_then(Value::as_str)
            .unwrap_or("");
        if actual_url != supplier.base_url.trim() {
            return (
                ManagedState::Drifted,
                Some(format!("ANTHROPIC_BASE_URL 已变更为 \"{actual_url}\"")),
                warnings,
            );
        }
        let expected_model = claude_model_for_context(config.model.trim(), config.context_tokens());
        let actual_model = settings
            .pointer("/env/ANTHROPIC_MODEL")
            .and_then(Value::as_str)
            .unwrap_or("");
        if actual_model != expected_model {
            return (
                ManagedState::Drifted,
                Some(format!("ANTHROPIC_MODEL 已变更为 \"{actual_model}\"")),
                warnings,
            );
        }
        (ManagedState::Active, None, warnings)
    }

    fn preview_apply(
        &self,
        supplier: &Supplier,
        account: &SupplierKey,
        config: &AgentConfig,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> Result<ApplyPreview, TargetError> {
        let path = self.config_path(env, custom_dir)?;
        let context = config.context_tokens();
        let main = claude_model_for_context(config.model.trim(), context);
        let auth_key = match config.claude_auth_mode.unwrap_or_default() {
            ClaudeAuthMode::AuthToken => "env.ANTHROPIC_AUTH_TOKEN",
            ClaudeAuthMode::ApiKey => "env.ANTHROPIC_API_KEY",
        };
        let mut changes = vec![
            PreviewChange {
                key: "env.ANTHROPIC_BASE_URL".to_string(),
                value: supplier.base_url.trim().to_string(),
            },
            PreviewChange {
                key: auth_key.to_string(),
                value: mask_secret(&account.api_key),
            },
            PreviewChange {
                key: "env.ANTHROPIC_MODEL".to_string(),
                value: main,
            },
        ];
        if let Some(level) = config.reasoning_effort_level() {
            let key = if config.claude_lock_effort_env == Some(true) {
                "env.CLAUDE_CODE_EFFORT_LEVEL"
            } else {
                "effortLevel"
            };
            changes.push(PreviewChange {
                key: key.to_string(),
                value: level.to_string(),
            });
        }
        if let Some(tokens) = config.compact_token_limit() {
            changes.push(PreviewChange {
                key: "env.CLAUDE_CODE_AUTO_COMPACT_WINDOW".to_string(),
                value: tokens.to_string(),
            });
        } else if let Some(ratio) = config.compact_ratio_percent() {
            changes.push(PreviewChange {
                key: "env.CLAUDE_AUTOCOMPACT_PCT_OVERRIDE".to_string(),
                value: ratio.to_string(),
            });
        }
        let mut notes = Vec::new();
        if let Some(warning) =
            format_claude_desktop_warning(env, crate::detect::has_claude_desktop_in_env(env))
        {
            notes.push(warning);
        }
        Ok(ApplyPreview {
            files: vec![PreviewFile {
                path: path.to_string_lossy().to_string(),
                exists: path.exists(),
                changes,
            }],
            notes,
        })
    }

    fn apply_slot(
        &self,
        slot: &ProxySlotView,
        custom_dir: Option<&Path>,
    ) -> Result<(), TargetError> {
        let default_route = slot.default_route.as_ref().ok_or_else(|| {
            TargetError::ParseError(
                "Claude Code 至少需要一条已启用的模型绑定才能接入本地代理".to_string(),
            )
        })?;
        for route in &slot.routes {
            if route.protocol != crate::protocol::Protocol::Messages {
                return Err(TargetError::ParseError(
                    "Claude Code 仅支持 Anthropic Messages 协议".to_string(),
                ));
            }
        }

        let dir = resolve_config_dir(AgentKind::Claude, slot.env, custom_dir)?;
        fs::create_dir_all(&dir).map_err(|error| TargetError::WriteError {
            path: dir.clone(),
            source: error,
        })?;
        let settings_path = dir.join("settings.json");
        backup(&settings_path)?;

        let mut settings: Value = if settings_path.exists() {
            let data = read_to_string(&settings_path)?;
            serde_json::from_str(&data).map_err(|error| {
                TargetError::ParseError(format!("settings.json 解析失败: {error}"))
            })?
        } else {
            json!({})
        };

        if !settings.get("env").map(Value::is_object).unwrap_or(false) {
            settings["env"] = json!({});
        }
        let env_obj = settings["env"].as_object_mut().unwrap();

        env_obj.insert("ANTHROPIC_BASE_URL".to_string(), json!(slot.claude_base_url()));
        env_obj.insert(
            "CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY".to_string(),
            json!("1"),
        );
        match default_route.claude_auth_mode.unwrap_or_default() {
            ClaudeAuthMode::AuthToken => {
                env_obj.insert("ANTHROPIC_AUTH_TOKEN".to_string(), json!(slot.token));
                env_obj.remove("ANTHROPIC_API_KEY");
            }
            ClaudeAuthMode::ApiKey => {
                env_obj.insert("ANTHROPIC_API_KEY".to_string(), json!(slot.token));
                env_obj.remove("ANTHROPIC_AUTH_TOKEN");
            }
        }

        let context = default_route.context_tokens;
        let main = default_route.alias.as_str();
        let opus = tier_model(
            default_route.claude_models.as_ref(),
            |models| models.opus.as_ref(),
            main,
            context,
        );
        let sonnet = tier_model(
            default_route.claude_models.as_ref(),
            |models| models.sonnet.as_ref(),
            main,
            context,
        );
        let haiku = tier_model(
            default_route.claude_models.as_ref(),
            |models| models.haiku.as_ref(),
            main,
            context,
        );
        let fable = tier_model(
            default_route.claude_models.as_ref(),
            |models| models.fable.as_ref(),
            main,
            context,
        );
        let subagent = tier_model(
            default_route.claude_models.as_ref(),
            |models| models.subagent.as_ref(),
            main,
            context,
        );

        env_obj.insert(
            "ANTHROPIC_MODEL".to_string(),
            json!(claude_model_for_context(main, context)),
        );
        env_obj.insert("ANTHROPIC_DEFAULT_OPUS_MODEL".to_string(), json!(opus));
        env_obj.insert("ANTHROPIC_DEFAULT_SONNET_MODEL".to_string(), json!(sonnet));
        env_obj.insert("ANTHROPIC_DEFAULT_HAIKU_MODEL".to_string(), json!(haiku));
        env_obj.insert("ANTHROPIC_DEFAULT_FABLE_MODEL".to_string(), json!(fable));
        env_obj.insert("CLAUDE_CODE_SUBAGENT_MODEL".to_string(), json!(subagent));

        // 写入 Claude Code v2.1.242+ 原生 modelPicker，支持任意别名与 behavesAs 能力映射。
        let picker_options: Vec<Value> = slot
            .routes
            .iter()
            .map(|r| {
                let mut item = json!({
                    "model": claude_model_for_context(&r.alias, r.context_tokens),
                    "label": r.display_name,
                });
                if let Some(behaves) = r
                    .claude_behaves_as
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    item["behavesAs"] = json!(behaves);
                }
                item
            })
            .collect();
        settings["modelPicker"] = json!({
            "replaceBuiltInOptions": true,
            "options": picker_options,
        });

        apply_reasoning_effort_view(&mut settings, default_route);
        apply_compact_window_view(&mut settings, default_route);

        let output = serde_json::to_string_pretty(&settings)
            .map_err(|error| TargetError::SerializeError(error.to_string()))?;
        write_secure_file(&settings_path, output.as_bytes()).map_err(|error| {
            TargetError::WriteError {
                path: settings_path.clone(),
                source: error,
            }
        })?;
        Ok(())
    }

    fn inspect_slot(
        &self,
        expected: Option<&ProxySlotView>,
        custom_dir: Option<&Path>,
        env: Env,
    ) -> (ManagedState, Option<String>, Vec<String>) {
        let mut warnings = Vec::new();
        if let Some(warning) =
            format_claude_desktop_warning(env, crate::detect::has_claude_desktop_in_env(env))
        {
            warnings.push(warning);
        }
        let Some(slot) = expected else {
            return (ManagedState::Disconnected, None, warnings);
        };
        let Ok(path) = self.config_path(env, custom_dir) else {
            return (
                ManagedState::Drifted,
                Some("无法定位 settings.json".to_string()),
                warnings,
            );
        };
        let Ok(data) = fs::read_to_string(&path) else {
            return (
                ManagedState::Drifted,
                Some("settings.json 不存在".to_string()),
                warnings,
            );
        };
        let Ok(settings) = serde_json::from_str::<Value>(&data) else {
            return (
                ManagedState::Drifted,
                Some("settings.json 解析失败".to_string()),
                warnings,
            );
        };
        let expected_url = slot.claude_base_url();
        let actual_url = settings
            .pointer("/env/ANTHROPIC_BASE_URL")
            .and_then(Value::as_str)
            .unwrap_or("");
        if actual_url != expected_url {
            return (
                ManagedState::Drifted,
                Some(format!("ANTHROPIC_BASE_URL 已变更为 \"{actual_url}\"")),
                warnings,
            );
        }
        let auth_mode = slot
            .default_route
            .as_ref()
            .and_then(|r| r.claude_auth_mode)
            .unwrap_or_default();
        let token_ptr = match auth_mode {
            ClaudeAuthMode::AuthToken => "/env/ANTHROPIC_AUTH_TOKEN",
            ClaudeAuthMode::ApiKey => "/env/ANTHROPIC_API_KEY",
        };
        let actual_token = settings
            .pointer(token_ptr)
            .and_then(Value::as_str)
            .unwrap_or("");
        if actual_token != slot.token {
            return (
                ManagedState::Drifted,
                Some("settings.json 中的本地代理令牌不匹配".to_string()),
                warnings,
            );
        }
        let discovery = settings
            .pointer("/env/CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY")
            .and_then(Value::as_str)
            .unwrap_or("");
        if discovery != "1" {
            return (
                ManagedState::Drifted,
                Some("未开启 CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY".to_string()),
                warnings,
            );
        }
        let actual_picker: Vec<&str> = settings
            .pointer("/modelPicker/options")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| item.get("model").and_then(Value::as_str))
                    .collect()
            })
            .unwrap_or_default();
        let expected_picker: Vec<String> = slot
            .routes
            .iter()
            .map(|r| claude_model_for_context(&r.alias, r.context_tokens))
            .collect();
        if actual_picker.len() != expected_picker.len()
            || !expected_picker
                .iter()
                .all(|m| actual_picker.contains(&m.as_str()))
        {
            return (
                ManagedState::Drifted,
                Some("modelPicker 模型清单与当前 CXC 绑定不一致".to_string()),
                warnings,
            );
        }
        (ManagedState::Active, None, warnings)
    }

    fn preview_slot(
        &self,
        slot: &ProxySlotView,
        custom_dir: Option<&Path>,
    ) -> Result<ApplyPreview, TargetError> {
        let default_route = slot.default_route.as_ref().ok_or_else(|| {
            TargetError::ParseError(
                "Claude Code 至少需要一条已启用的模型绑定才能接入本地代理".to_string(),
            )
        })?;
        let path = self.config_path(slot.env, custom_dir)?;
        let main = claude_model_for_context(&default_route.alias, default_route.context_tokens);
        let auth_key = match default_route.claude_auth_mode.unwrap_or_default() {
            ClaudeAuthMode::AuthToken => "env.ANTHROPIC_AUTH_TOKEN（本地代理令牌）",
            ClaudeAuthMode::ApiKey => "env.ANTHROPIC_API_KEY（本地代理令牌）",
        };
        let mut changes = vec![
            PreviewChange {
                key: "env.ANTHROPIC_BASE_URL".to_string(),
                value: slot.claude_base_url(),
            },
            PreviewChange {
                key: auth_key.to_string(),
                value: mask_secret(&slot.token),
            },
            PreviewChange {
                key: "env.CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY".to_string(),
                value: "1".to_string(),
            },
            PreviewChange {
                key: "env.ANTHROPIC_MODEL".to_string(),
                value: main,
            },
            PreviewChange {
                key: "modelPicker.options".to_string(),
                value: slot
                    .routes
                    .iter()
                    .map(|r| r.alias.as_str())
                    .collect::<Vec<_>>()
                    .join("、"),
            },
        ];
        if let Some(level) = default_route.reasoning_effort.as_deref() {
            let key = if default_route.claude_lock_effort_env == Some(true) {
                "env.CLAUDE_CODE_EFFORT_LEVEL"
            } else {
                "effortLevel"
            };
            changes.push(PreviewChange {
                key: key.to_string(),
                value: level.to_string(),
            });
        }
        let mut notes = Vec::new();
        if let Some(warning) = format_claude_desktop_warning(
            slot.env,
            crate::detect::has_claude_desktop_in_env(slot.env),
        ) {
            notes.push(warning);
        }
        Ok(ApplyPreview {
            files: vec![PreviewFile {
                path: path.to_string_lossy().to_string(),
                exists: path.exists(),
                changes,
            }],
            notes,
        })
    }
}

fn format_claude_desktop_warning(env: Env, has_desktop: bool) -> Option<String> {
    if !has_desktop {
        return None;
    }
    let msg = match env {
        Env::Windows => {
            "检测到 Claude Desktop：此处 settings.json 对终端 claude CLI 与 VS Code 扩展生效；Claude Desktop Code 标签页登录官方账号时会覆盖 ANTHROPIC_BASE_URL，需在 Desktop 的「Developer → Configure Third-Party Inference」中配置网关"
        }
        Env::Wsl => {
            "检测到 Claude Desktop WSL 远端环境：WSL 会话与 WSL 内 claude CLI 均读取此处 ~/.claude/settings.json；但若在 Claude Desktop 中登录官方账号，Code 标签页会覆盖 ANTHROPIC_BASE_URL，需在 Desktop 的「Developer → Configure Third-Party Inference」中配置网关"
        }
    };
    Some(msg.to_string())
}

fn tier_model(
    models: Option<&ClaudeModels>,
    pick: impl Fn(&ClaudeModels) -> Option<&String>,
    main: &str,
    context: Option<u64>,
) -> String {
    let explicit = models
        .and_then(pick)
        .map(|value| value.trim())
        .filter(|value| !value.is_empty());
    claude_model_for_context(explicit.unwrap_or(main), context)
}

fn apply_compact_window_view(settings: &mut Value, route: &ProxyRouteView) {
    let Some(env_obj) = settings.get_mut("env").and_then(Value::as_object_mut) else {
        return;
    };
    if let Some(tokens) = route.compact_token_limit {
        env_obj.insert(
            "CLAUDE_CODE_AUTO_COMPACT_WINDOW".to_string(),
            json!(tokens.to_string()),
        );
        env_obj.remove("CLAUDE_AUTOCOMPACT_PCT_OVERRIDE");
    } else if let Some(ratio) = route.compact_ratio {
        env_obj.insert(
            "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE".to_string(),
            json!(ratio.to_string()),
        );
        env_obj.remove("CLAUDE_CODE_AUTO_COMPACT_WINDOW");
    } else {
        env_obj.remove("CLAUDE_CODE_AUTO_COMPACT_WINDOW");
        env_obj.remove("CLAUDE_AUTOCOMPACT_PCT_OVERRIDE");
    }
}

fn apply_reasoning_effort_view(settings: &mut Value, route: &ProxyRouteView) {
    let Some(level) = route.reasoning_effort.as_deref() else {
        if let Some(object) = settings.as_object_mut() {
            object.remove("effortLevel");
        }
        if let Some(env_obj) = settings.get_mut("env").and_then(Value::as_object_mut) {
            env_obj.remove("CLAUDE_CODE_EFFORT_LEVEL");
        }
        return;
    };

    if route.claude_lock_effort_env == Some(true) {
        if let Some(object) = settings.as_object_mut() {
            object.remove("effortLevel");
        }
        if let Some(env_obj) = settings.get_mut("env").and_then(Value::as_object_mut) {
            env_obj.insert("CLAUDE_CODE_EFFORT_LEVEL".to_string(), json!(level));
        }
        if let Some(models) = settings
            .get_mut("modelSettings")
            .and_then(Value::as_object_mut)
        {
            for entry in models.values_mut() {
                if let Some(object) = entry.as_object_mut() {
                    object.remove("effortLevel");
                }
            }
        }
    } else {
        if let Some(object) = settings.as_object_mut() {
            object.insert("effortLevel".to_string(), json!(level));
        }
        if let Some(env_obj) = settings.get_mut("env").and_then(Value::as_object_mut) {
            env_obj.remove("CLAUDE_CODE_EFFORT_LEVEL");
        }
    }
}

fn apply_compact_window(settings: &mut Value, config: &AgentConfig) {
    let Some(env_obj) = settings.get_mut("env").and_then(Value::as_object_mut) else {
        return;
    };
    if let Some(tokens) = config.compact_token_limit() {
        env_obj.insert(
            "CLAUDE_CODE_AUTO_COMPACT_WINDOW".to_string(),
            json!(tokens.to_string()),
        );
        env_obj.remove("CLAUDE_AUTOCOMPACT_PCT_OVERRIDE");
    } else if let Some(ratio) = config.compact_ratio_percent() {
        env_obj.insert(
            "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE".to_string(),
            json!(ratio.to_string()),
        );
        env_obj.remove("CLAUDE_CODE_AUTO_COMPACT_WINDOW");
    } else {
        env_obj.remove("CLAUDE_CODE_AUTO_COMPACT_WINDOW");
        env_obj.remove("CLAUDE_AUTOCOMPACT_PCT_OVERRIDE");
    }
}

fn apply_reasoning_effort(settings: &mut Value, config: &AgentConfig) {
    let Some(level) = config.reasoning_effort_level() else {
        if let Some(object) = settings.as_object_mut() {
            object.remove("effortLevel");
        }
        if let Some(env_obj) = settings.get_mut("env").and_then(Value::as_object_mut) {
            env_obj.remove("CLAUDE_CODE_EFFORT_LEVEL");
        }
        return;
    };

    if config.claude_lock_effort_env == Some(true) {
        if let Some(object) = settings.as_object_mut() {
            object.remove("effortLevel");
        }
        if let Some(env_obj) = settings.get_mut("env").and_then(Value::as_object_mut) {
            env_obj.insert("CLAUDE_CODE_EFFORT_LEVEL".to_string(), json!(level));
        }
        if let Some(models) = settings
            .get_mut("modelSettings")
            .and_then(Value::as_object_mut)
        {
            for entry in models.values_mut() {
                if let Some(object) = entry.as_object_mut() {
                    object.remove("effortLevel");
                }
            }
        }
    } else {
        // 默认写顶层 effortLevel，避免锁死用户在终端内通过 /effort 临时调整。
        if let Some(object) = settings.as_object_mut() {
            object.insert("effortLevel".to_string(), json!(level));
        }
        if let Some(env_obj) = settings.get_mut("env").and_then(Value::as_object_mut) {
            env_obj.remove("CLAUDE_CODE_EFFORT_LEVEL");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::ClaudeModels;
    use crate::protocol::Protocol;
    use crate::supplier::{Supplier, SupplierKey};
    use tempfile::TempDir;

    fn key() -> SupplierKey {
        SupplierKey {
            id: "k1".to_string(),
            name: "默认".to_string(),
            api_key: "sk-ant-test".to_string(),
            remark: None,
        }
    }

    fn supplier() -> Supplier {
        Supplier {
            id: "abcdef1234567890".to_string(),
            name: "relay".to_string(),
            base_url: "https://api.example.com/v1".to_string(),
            keys: vec![key()],
            default_key_id: Some("k1".to_string()),
            protocols: vec![Protocol::Messages],
            remark: None,
            last_probe: None,
            models: vec![],
        }
    }

    fn config() -> AgentConfig {
        AgentConfig {
            id: "b1".to_string(),
            supplier_id: "abcdef1234567890".to_string(),
            key_id: None,
            protocol: Protocol::Messages,
            model: "claude-sonnet".to_string(),
            reasoning_effort: Some("high".to_string()),
            plan_reasoning_effort: None,
            context_length: Some("1m".to_string()),
            compact_ratio: Some(80),
            claude_models: Some(ClaudeModels {
                opus: Some("claude-opus".to_string()),
                sonnet: None,
                haiku: None,
                fable: Some("claude-fable".to_string()),
                subagent: Some("claude-sub".to_string()),
            }),
            claude_lock_effort_env: None,
            claude_auth_mode: None,
            grok_web_search: None,
            alias: "relay/claude-sonnet-4".to_string(),
            enabled: true,
            claude_behaves_as: None,
        }
    }

    #[test]
    fn writes_top_level_effort_by_default_and_preserves_other_keys() {
        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join("settings.json"),
            r#"{"theme":"dark","env":{"KEEP":"1"},"modelSettings":{"x":{"effortLevel":"low","maxEffortLevel":"high"}}}"#,
        )
        .unwrap();
        ClaudeAdapter::new()
            .apply(&supplier(), &key(), &config(), Some(dir.path()), Env::Wsl)
            .unwrap();

        let settings: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("settings.json")).unwrap())
                .unwrap();
        assert_eq!(settings["theme"], "dark");
        assert_eq!(settings["env"]["KEEP"], "1");
        assert_eq!(
            settings["env"]["ANTHROPIC_BASE_URL"],
            "https://api.example.com/v1"
        );
        assert_eq!(settings["env"]["ANTHROPIC_AUTH_TOKEN"], "sk-ant-test");
        assert_eq!(settings["env"]["ANTHROPIC_MODEL"], "claude-sonnet[1m]");
        assert_eq!(
            settings["env"]["ANTHROPIC_DEFAULT_OPUS_MODEL"],
            "claude-opus[1m]"
        );
        assert_eq!(
            settings["env"]["ANTHROPIC_DEFAULT_FABLE_MODEL"],
            "claude-fable[1m]"
        );
        assert_eq!(
            settings["env"]["ANTHROPIC_DEFAULT_SONNET_MODEL"],
            "claude-sonnet[1m]"
        );
        assert_eq!(
            settings["env"]["CLAUDE_CODE_SUBAGENT_MODEL"],
            "claude-sub[1m]"
        );
        assert_eq!(settings["effortLevel"], "high");
        assert!(settings["env"].get("CLAUDE_CODE_EFFORT_LEVEL").is_none());
        assert_eq!(settings["env"]["CLAUDE_CODE_AUTO_COMPACT_WINDOW"], "800000");

        ClaudeAdapter::new()
            .disconnect(Some(dir.path()), Env::Wsl)
            .unwrap();
        let after: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("settings.json")).unwrap())
                .unwrap();
        assert_eq!(after["theme"], "dark");
        assert_eq!(after["env"]["KEEP"], "1");
        assert!(after.get("effortLevel").is_none());
        assert!(after["env"].get("ANTHROPIC_BASE_URL").is_none());
    }

    #[test]
    fn locks_effort_env_and_supports_pct_override_and_api_key_mode() {
        let dir = TempDir::new().unwrap();
        let mut cfg = config();
        cfg.claude_lock_effort_env = Some(true);
        cfg.claude_auth_mode = Some(ClaudeAuthMode::ApiKey);
        cfg.context_length = None;
        cfg.compact_ratio = Some(75);
        ClaudeAdapter::new()
            .apply(&supplier(), &key(), &cfg, Some(dir.path()), Env::Wsl)
            .unwrap();
        let settings: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("settings.json")).unwrap())
                .unwrap();
        assert_eq!(settings["env"]["CLAUDE_CODE_EFFORT_LEVEL"], "high");
        assert!(settings.get("effortLevel").is_none());
        assert_eq!(settings["env"]["ANTHROPIC_API_KEY"], "sk-ant-test");
        assert!(settings["env"].get("ANTHROPIC_AUTH_TOKEN").is_none());
        assert_eq!(settings["env"]["CLAUDE_AUTOCOMPACT_PCT_OVERRIDE"], "75");
    }

    #[test]
    fn formats_claude_desktop_warning() {
        assert_eq!(format_claude_desktop_warning(Env::Windows, false), None);
        let win = format_claude_desktop_warning(Env::Windows, true).unwrap();
        assert!(win.contains("ANTHROPIC_BASE_URL"));
        assert!(win.contains("Configure Third-Party Inference"));
        let wsl = format_claude_desktop_warning(Env::Wsl, true).unwrap();
        assert!(wsl.contains("WSL 会话与 WSL 内 claude CLI"));
        assert!(wsl.contains("ANTHROPIC_BASE_URL"));
    }

    #[test]
    fn rejects_non_messages_protocol() {
        let dir = TempDir::new().unwrap();
        let mut config = config();
        config.protocol = Protocol::Responses;
        assert!(
            ClaudeAdapter::new()
                .apply(&supplier(), &key(), &config, Some(dir.path()), Env::Wsl)
                .is_err()
        );
    }

    #[test]
    fn proxy_slot_writes_model_picker_behaves_as_and_disconnects() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("settings.json"), r#"{"theme":"light"}"#).unwrap();
        let r1 = ProxyRouteView {
            binding_id: "c1".to_string(),
            alias: "relay-a/claude-sonnet-4-6".to_string(),
            display_name: "claude-sonnet-4-6 (Relay A)".to_string(),
            protocol: Protocol::Messages,
            reasoning_effort: Some("high".to_string()),
            plan_reasoning_effort: None,
            context_tokens: Some(1_000_000),
            compact_ratio: Some(80),
            compact_token_limit: Some(800_000),
            claude_models: None,
            claude_lock_effort_env: None,
            claude_auth_mode: Some(ClaudeAuthMode::AuthToken),
            claude_behaves_as: Some("claude-sonnet-4-6".to_string()),
            grok_web_search: None,
        };
        let r2 = ProxyRouteView {
            binding_id: "c2".to_string(),
            alias: "relay-b/my-opus".to_string(),
            display_name: "my-opus (Relay B)".to_string(),
            protocol: Protocol::Messages,
            reasoning_effort: None,
            plan_reasoning_effort: None,
            context_tokens: None,
            compact_ratio: None,
            compact_token_limit: None,
            claude_models: None,
            claude_lock_effort_env: None,
            claude_auth_mode: None,
            claude_behaves_as: Some("claude-opus-4-6".to_string()),
            grok_web_search: None,
        };
        let slot = ProxySlotView {
            kind: AgentKind::Claude,
            env: Env::Wsl,
            port: 52033,
            token: "cxc_local_claude_tok".to_string(),
            default_route: Some(r1.clone()),
            routes: vec![r1, r2],
            antigravity_wire_protocol: None,
        };

        let adapter = ClaudeAdapter::new();
        let preview = adapter.preview_slot(&slot, Some(dir.path())).unwrap();
        assert!(!format!("{preview:?}").contains("cxc_local_claude_tok"));

        adapter.apply_slot(&slot, Some(dir.path())).unwrap();
        let settings: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("settings.json")).unwrap())
                .unwrap();
        assert_eq!(settings["theme"], "light");
        assert_eq!(
            settings["env"]["ANTHROPIC_BASE_URL"],
            "http://127.0.0.1:52033/a/claude/wsl"
        );
        assert_eq!(
            settings["env"]["ANTHROPIC_AUTH_TOKEN"],
            "cxc_local_claude_tok"
        );
        assert_eq!(
            settings["env"]["CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY"],
            "1"
        );
        assert_eq!(
            settings["env"]["ANTHROPIC_MODEL"],
            "relay-a/claude-sonnet-4-6[1m]"
        );
        assert_eq!(settings["modelPicker"]["replaceBuiltInOptions"], true);
        assert_eq!(
            settings["modelPicker"]["options"][0]["behavesAs"],
            "claude-sonnet-4-6"
        );
        assert_eq!(
            settings["modelPicker"]["options"][1]["model"],
            "relay-b/my-opus"
        );

        let (state, reason, _) = adapter.inspect_slot(Some(&slot), Some(dir.path()), Env::Wsl);
        assert_eq!(state, ManagedState::Active, "reason: {reason:?}");

        adapter.disconnect(Some(dir.path()), Env::Wsl).unwrap();
        let after: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("settings.json")).unwrap())
                .unwrap();
        assert_eq!(after["theme"], "light");
        assert!(after.get("modelPicker").is_none());
        assert!(after.get("env").is_none());
    }
}
