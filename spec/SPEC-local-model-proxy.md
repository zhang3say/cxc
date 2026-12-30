# Spec: CXC 本地纯模型转发代理 — V1

> 状态：已批准（Approved, 2026-12-30）  
> 需求意图：[docs/intent/local-model-proxy.md](../docs/intent/local-model-proxy.md)  
> 调研依据：六大 Agent 一手官方文档/源码与本机实测（2026-12-30）

## 1. Objective（目标与用户故事）

将 CXC 从“单绑定直写官方配置文件”全面重构为**极致干净的本地纯模型转发代理**。用户一次性为某个 `(Agent, Env)` 接入 CXC 本地代理并配置多个模型路由后，日常只需在 Agent 会话内执行 `/model` 即可在相同或不同中转站的模型与推理强度之间零重启切换，真实上游 API Key 始终留在 CXC 本地配置中，不再散落进各 Agent 配置文件。

### 核心用户故事与验收场景

1. **首次接入代理**：用户在中转站管理页维护好中转站与多把 API Key 后，在某个 Agent 槽位添加多个模型绑定（可来自不同中转站、不同账号），点击「接入代理」并预览脱敏变更；CXC 将该 Agent 的官方配置统一指向 `http://127.0.0.1:<port>/a/<agent>/<env>/...` 并仅写入本机代理 Token，原配置自动备份至 `.cxc-origin.bak`。
2. **同/跨中转站 `/model` 秒切与推理强度切换**：在已打开的 Codex / Claude Code / OpenCode / Grok CLI / `agy` 会话内敲 `/model`，直接切换任意已绑定模型（含 Codex 推理强度选项与 Claude Code effort/thinking），无需回到 CXC、无需重启 Agent。
3. **同名模型跨中转站切换**：当用户在同一个 Agent 下绑定中转站 A 的 `gpt-5.4` 与中转站 B 的 `gpt-5.4` 时，`/model` 中分别显示 `relay-a/gpt-5.4` 与 `relay-b/gpt-5.4`（均支持手动修改别名）；代理收到请求后精准路由到对应中转站与账号，并将转发给上游的真实模型名还原为 `gpt-5.4`。
4. **一键断开还原与热更新路由**：在 CXC 中修改某条绑定的上游账号、真实模型名或新增中转站 Key 后，内存路由表原子热更新且**不中断在途 SSE 流**；用户点击「断开代理」时，按精准移除/还原规则清理 CXC 托管字段并保留用户其他自定义配置（同时保留 `.cxc-origin.bak`）。

---

## 2. Capability Map（4 模块架构与依赖）

| 模块 ID | 职责边界 | 代码落点 | 依赖 |
| :--- | :--- | :--- | :--- |
| `proxy-engine` | `127.0.0.1` 纯同协议 HTTP/SSE 透传代理、内存路由表原子热更新、本地 Token 鉴权、6 Agent 协议模型发现端点（含 Codex 原生 Catalog） | `cxc-core/src/proxy/` | — |
| `agent-proxy-adapters` | 配置结构升级（`v5 → v6`）、别名生成与校验、6 个 Agent 适配器全面改指本地代理、脱敏预览、漂移检测与断开还原 | `cxc-core/src/config.rs`、`agent.rs`、`target/*.rs`、`sync/` | `proxy-engine` |
| `desktop-lifecycle` | Tauri 应用内代理随启停、关闭缩至托盘、单实例聚焦、托盘实时状态与端口显示、Windows ↔ WSL 连通探测与 NAT 回环转发桥、可选开机自启 | `cxc-core/src/proxy/wsl_bridge.rs`、`cxc-desktop/src-tauri/` | `proxy-engine` |
| `desktop-ui` | 重构 Agent 页为多模型路由管理与代理接入控制台、顶部代理状态指示灯、设置页代理端口/Token/自启管理、Gist 同步脱敏提示 | `cxc-desktop/src/` | `agent-proxy-adapters`, `desktop-lifecycle` |

**构建顺序**：`proxy-engine` → `agent-proxy-adapters`、`desktop-lifecycle` → `desktop-ui`

---

## 3. Tech Stack（技术栈与新增依赖）

- **Rust Workspace**：`cxc-core`（Rust edition 2024）、`cxc-desktop/src-tauri`（Tauri v2，edition 2021）
- **前端**：React 19、TypeScript、Tailwind CSS v4、Vite
- **需新增的依赖及用途**（实施前须按 Boundaries 确认）：

| Crate / Package | 推荐版本 | 所在包 | 用途 |
| :--- | :--- | :--- | :--- |
| `axum` | `0.8` | `cxc-core` | 轻量异步 HTTP 服务与通配符路由（含 `{*rest}` 路径捕获） |
| `tower` | `0.5` | `cxc-core` | 代理中间件与服务组合 |
| `futures-util` | `0.3` | `cxc-core` | SSE 字节流适配器 |
| `reqwest` `stream` feature | 沿用 `0.12` | `cxc-core` | 启用 `Response::bytes_stream()` 做零缓冲流式透传 |
| `tauri-plugin-autostart` | `2` | `cxc-desktop` | 可选开机自启（带 `--autostart` 静默驻托盘） |

> 明确不引入任何数据库、日志采集、指标上报或协议翻译库。

---

## 4. 核心架构与接口契约

### 4.1 模块 1：`proxy-engine`（`cxc-core/src/proxy/`）

#### 监听与安全约束
- 仅绑定 `127.0.0.1:<port>`（默认端口 `52033`，用户可在设置修改；**绝不**监听 `0.0.0.0` 或局域网地址）。
- 端口冲突时返回明确错误（不静默随机换端口，避免各 Agent 配置文件失效）。
- 代理启动时生成进程级随机 `instance_id`（用于 WSL 连通探测防误认其他进程）。

#### 内存路由表热更新
- 持有 `Arc<RwLock<RouteTable>>`（建议读写锁仅在匹配路由时短持，拿到拥有的 `ResolvedRoute` 快照后立即释放，**绝不**跨越网络 `.await`）。
- 每次修改 `suppliers`、`agents` 或重置 `proxy.token` 后调用 `ProxyHandle::reload(&cfg)` 原子替换整张 `RouteTable`：
  - 零重启；
  - 已建立并正在传输的 SSE 流继续使用旧快照直至自然结束，零中断；
  - 后续新请求立即使用新路由与新上游 Key。

#### 本地鉴权中间件
- `GET /health` **免鉴权**：仅返回 `{ "ok": true, "instance_id": "<uuid>", "port": 52033 }`，不含任何配置、供应商、模型或 Token 信息。
- **所有 `/a/...` 路由强制校验**本地 256-bit 随机 Token（格式 `cxc_local_<64位hex>`）：
  - 提取顺序：`Authorization: Bearer <token>` → `x-api-key` → `x-goog-api-key` → Query `?key=`。
  - 使用**常量时间字节比对**（避免时序侧信道）。
  - 校验失败返回对应协议格式的 `401 Unauthorized`；校验通过后剥离本地鉴权头与本地 `?key=` 参数，再注入真实上游凭据。

#### 按 `(agent, env)` 隔离的 URL 路由布局

按 `(agent, env)` 隔离可彻底避免不同 Agent 之间模型别名冲突，以及 `/model` 列表串味：

| 目标 Agent | 协议 | 模型发现 / 健康端点 | 推理与辅助透传端点 |
| :--- | :--- | :--- | :--- |
| **Codex** | `responses` | `GET /a/codex/{env}/v1/models`（返回 Codex 原生 `{"models": [ModelInfo]}`） | `POST /a/codex/{env}/v1/responses`、`POST /a/codex/{env}/v1/responses/{*subpath}`（如 `/responses/compact`） |
| **Claude Code** | `messages` | `GET /a/claude/{env}/v1/models`（Anthropic `{"data":[...]}`）<br>`HEAD /a/claude/{env}/api/hello`（返回 `200 OK`） | `POST /a/claude/{env}/v1/messages`（保留 `?beta=true`）<br>`POST /a/claude/{env}/v1/messages/count_tokens` |
| **通用 OpenAI Chat**（OpenCode / Grok / Antigravity） | `chat_completions` | `GET /a/{agent}/{env}/chat/v1/models`（OpenAI `{"object":"list","data":[...]}`） | `POST /a/{agent}/{env}/chat/v1/chat/completions` |
| **通用 OpenAI Responses**（OpenCode / Grok） | `responses` | `GET /a/{agent}/{env}/responses/v1/models` | `POST /a/{agent}/{env}/responses/v1/responses` 及 `/responses/{*subpath}` |
| **通用 Anthropic Messages**（OpenCode / Grok） | `messages` | `GET /a/{agent}/{env}/anthropic/v1/models` | `POST /a/{agent}/{env}/anthropic/v1/messages`、`POST /a/{agent}/{env}/anthropic/v1/messages/count_tokens` |
| **Google Gemini GenAI**（OpenCode / Antigravity / `agy`） | `genai` | `GET /a/{agent}/{env}/genai/v1beta/models`（及 `/v1/models` 回退） | `POST /a/{agent}/{env}/genai/v1beta/models/{*rest}` |

> 说明：
> - `{env}` 取值仅限 `wsl` | `windows`。
> - Codex `GET /a/codex/{env}/v1/models` 必须输出合法的 Codex 原生 `ModelInfo`：必填 `slug`（等于绑定 `alias`）、`display_name`、`base_instructions`（提供简洁默认编码助手指令以满足反序列化必填约束）、`visibility: "list"`、`supported_in_api: true`、`priority`、`supported_reasoning_levels`、`default_reasoning_level`、`shell_type: "shell_command"`、`context_window`、`auto_compact_token_limit`、`input_modalities: ["text", "image"]`、`truncation_policy`。
> - Antigravity / `agy` 共享槽位路由：`/a/antigravity/{env}/openai/v1/...`（等价 `chat/v1`）与 `/a/antigravity/{env}/genai/...`。
> - GenAI `{*rest}` 解析规范：先对路径段做百分号解码（兼容 `%2F`），再按**最后一个 `:`** 拆分为 `<alias>` 与 `<action>`（如 `generateContent`、`streamGenerateContent`、`countTokens`），完整保留 `?alt=sse` 等 Query 参数（仅剥离本地 `?key=`），按 `Protocol::Genai` 规则拼接上游 URL 并还原真实模型名。
> - Claude Code `[1m]` 后缀兼容：查找路由时若原始 `model` 不直接命中且大小写不敏感以 `[1m]` 结尾，自动剥离 `[1m]` 再匹配别名（同时保留请求头中的 `context-1m-2025-08-07`）。

#### 无损同协议透传铁律
1. **请求体上限**：在代理转发路由上挂载 `DefaultBodyLimit::disable()`（或 `DefaultBodyLimit::max(128 * 1024 * 1024)`），避免 `axum` 默认 2MB 限制导致多模态/长上下文 `413`。
2. **禁用自动解压**：构建上游 `reqwest::Client` 时显式调用 `.no_gzip().no_brotli().no_deflate().no_zstd()`，避免 `Content-Encoding` 与 `Content-Length` 失配或触发流式缓冲。
3. **长空闲超时策略**：**严禁**调用 `ClientBuilder::timeout(...)`；固定配置：
   - `.connect_timeout(Duration::from_secs(15))`
   - `.read_timeout(Duration::from_secs(600))`
   - `.tcp_keepalive(Duration::from_secs(30))`
   - `.tcp_nodelay(true)`
4. **Header 过滤（黑名单机制，其余全量原样透传）**：
   - 剔除 RFC 9110 §7.6.1 hop-by-hop 头：`connection`、`keep-alive`、`proxy-authenticate`、`proxy-authorization`、`te`、`trailer`、`transfer-encoding`、`upgrade`、`proxy-connection`，以及 `Connection` 头值里点名的自定义头名。
   - 请求端额外剔除：`host`、`content-length`（只要改写 Body 就必须剔除）、下游本地鉴权头（`authorization`、`x-api-key`、`x-goog-api-key`）。
   - 响应端额外剔除 hop-by-hop 头，其余状态码、响应头（含 `content-type: text/event-stream`、`x-request-id` 等）及 `bytes_stream()` 字节流零缓冲直出 `axum::body::Body::from_stream(...)`。
   - `anthropic-beta` 等开放头部保持原样（多值维持逗号分隔单头），绝不做白名单过滤。
5. **无损 Body 改写**：
   - **严禁**通过强类型 Rust struct 反序列化/序列化请求体。
   - 非 GenAI JSON 请求用 `serde_json::from_slice::<Value>` 解析，仅当顶层为 `Object` 且存在 `"model"` 时将 `"model"` 就地替换为上游真实模型名（保留所有未知字段如 `reasoning`、`thinking`、`previous_response_id`、`cache_control`、`store` 等）；若真实模型名与传入完全一致，则直接透传原始字节。
6. **上游鉴权与错误边界**：
   - 按目标绑定 `protocol` 与账号 `api_key`（沿用现有 `Protocol::apply_headers` / Claude `ClaudeAuthMode` 语义）注入上游凭据。
   - **上游非 2xx 响应**（如 400/401/429/500/503）：原样透传状态码、响应头与响应体，**不做重试、不做故障转移**。
   - 仅当**未知模型别名 / 绑定已禁用**时由代理返回本协议格式的 `404 Not Found`（明确说明别名未在 CXC 配置或已禁用）；上游 DNS/建连/TLS 失败时返回本协议格式的 `502 Bad Gateway`。

---

### 4.2 模块 2：`agent-proxy-adapters`（配置 `v5 → v6` 与 6 大适配器）

#### 配置结构升级（`CONFIG_VERSION: 5 -> 6`）
- `extract_version` 白名单扩展为 `2..=6`；任何版本升级前自动调用 `backup_file(path)` 备份原 `config.yaml`（`0o600`）。
- **`Config` 新增本机代理配置**：
  ```rust
  pub struct ProxyConfig {
      #[serde(default = "default_proxy_port")]
      pub port: u16, // 默认 52033
      #[serde(default)]
      pub token: String, // 首次加载/迁移时自动生成 cxc_local_<64位hex>
      #[serde(default = "default_true")]
      pub auto_start_wsl_bridge: bool,
  }
  ```
- **Gist 同步安全边界与版本升级**：
  - `CURRENT_SYNC_VERSION` 同步升级为 `6`（新增 `LegacySyncPayloadV5` 兼容拉取旧版云端载荷）。
  - `sync/` 模块序列化同步载荷时**严禁**包含 `proxy` 字段（绝不上传 `proxy.token` 或本机端口），仅同步 `suppliers` 与 `agents`。
  - `AgentSlot.connected` 属于**本机接入状态**：同步推/拉时不覆写另一台设备的本机接入状态；本机已接入槽位在 `sync_pull`/`sync_merge` 完成后自动热更新内存 `RouteTable` 并自动透明重写对应 Agent 配置文件。
- **已接入槽位自动透明重写策略**：
  - 当某个 `(Agent, Env)` 槽位处于「已接入（`connected == true`）」状态时，发生以下任意变更均会**立即热更新内存 `RouteTable` 并自动透明重写对应已接入 Agent 的官方配置文件**（无需用户再手动点击「同步配置」）：新增/编辑/删除/启停绑定、修改默认模型、切换 Antigravity 线协议、修改供应商/Key、同步拉取合并、修改代理端口或重置本地 Token。
  - 若自动写盘失败（如目标文件被占用或无写权限），**不静默吞错、不回滚已更新的内存路由表**，而是向用户返回清晰告警并将该槽位状态标记为 `Drifted`，供一键重试。
- **`AgentConfig` 变更**：
  - 新增 `alias: String`：默认生成规则 `<supplier_slug>/<model>`（`supplier_slug` 由供应商名称转小写 ASCII 字母/数字/连字符；若含非 ASCII 或空则退回 `s-<short_id>`）。支持用户手动编辑。
    - 校验规则：同 `(agent, env)` 槽位内唯一；禁止包含空白字符、`#`、`:`；允许单个 `/`、`-`、`_`、`.`、`@`（与 Codex 命名空间兜底、OpenCode `provider/model[#variant]` 及 GenAI 通配符解析全面兼容）。
    - 自动冲突消解：若用户在同一中转站同一模型下绑定不同账号且未手动改别名，自动追加 `-<key_short_id>` 或递增序号确保唯一。
  - 新增 `enabled: bool`（默认 `true`）：禁用后立即从代理路由表与 `/models` 发现列表中下线，但保留配置记录。
  - 新增 `claude_behaves_as: Option<String>`：映射到 Claude Code `modelPicker.options[].behavesAs`（解决非 Claude 命名别名丢失能力匹配的问题）。
  - **移除 `agy_mode` 与 `AgyMode` 枚举**（旧 v5 配置中的 `agy_mode` 在迁移时静默忽略）。
- **`AgentSlot` 变更**：
  ```rust
  pub struct AgentSlot {
      #[serde(default)]
      pub connected: bool,
      #[serde(default, skip_serializing_if = "Option::is_none")]
      pub default_binding_id: Option<String>,
      /// 仅 Antigravity / agy 槽位使用：限制为 Protocol::ChatCompletions 或 Protocol::Genai。
      #[serde(default, skip_serializing_if = "Option::is_none")]
      pub antigravity_wire_protocol: Option<Protocol>,
      #[serde(default)]
      pub bindings: Vec<AgentConfig>,
  }
  ```
- **`v5 → v6` 迁移策略**：
  - 保留全部原 `bindings`，为每条补齐 `enabled: true` 与合法唯一的 `alias`。
  - `default_binding_id = legacy.active`。
  - `connected = false`（诚实反映尚未接入本地代理，引导用户点击一次「接入代理」）。
  - 若 `Config.proxy.token` 为空则生成新随机 Token，端口默认为 `52033`。

#### `ProxySlotView` 适配器边界契约
所有适配器从单绑定 `apply(supplier, account, config, ...)` 重构为基于槽位快照的 `apply_slot(slot_view, ...)` / `preview_slot(slot_view, ...)` / `inspect_slot(slot_view, ...)` / `disconnect(...)`：

```rust
pub struct ProxyRouteView {
    pub binding_id: String,
    pub alias: String,
    pub display_name: String,
    pub protocol: Protocol,
    pub reasoning_effort: Option<String>,
    pub plan_reasoning_effort: Option<String>,
    pub context_tokens: Option<u64>,
    pub compact_ratio: Option<u8>,
    pub compact_token_limit: Option<u64>,
    pub claude_models: Option<ClaudeModels>,
    pub claude_lock_effort_env: Option<bool>,
    pub claude_auth_mode: Option<ClaudeAuthMode>,
    pub claude_behaves_as: Option<String>,
    pub grok_web_search: Option<GrokWebSearch>,
}

pub struct ProxySlotView {
    pub kind: AgentKind,
    pub env: Env,
    pub port: u16,
    pub token: String,
    pub default_route: Option<ProxyRouteView>,
    pub routes: Vec<ProxyRouteView>, // 仅包含 enabled == true 的绑定
    pub antigravity_wire_protocol: Option<Protocol>,
}
```

#### 六大 Agent 写入、漂移检测与断开规范

| Agent | 写入目标文件 | 关键写入内容 | 断开还原规则 |
| :--- | :--- | :--- | :--- |
| **Codex** | `config.toml` + `auth.json` | `model_provider = "cxc"`、`model = <default_alias>`、`[model_providers.cxc]` 写入 `base_url = "http://127.0.0.1:{port}/a/codex/{env}/v1"`、`wire_api = "responses"`、`supports_websockets = false`、`model_catalog_url = "http://127.0.0.1:{port}/a/codex/{env}/v1/models"`、`requires_openai_auth = true`；`auth.json` 的 `OPENAI_API_KEY` 仅写本地 `token` | 移除 `model_provider == "cxc"`、`[model_providers.cxc]` 及历史 `cxc-*`；清理 `auth.json` 中 `OPENAI_API_KEY` 与 `auth_mode: "apikey"` |
| **Claude Code** | `settings.json` | `env.ANTHROPIC_BASE_URL = "http://127.0.0.1:{port}/a/claude/{env}"`、`env.ANTHROPIC_AUTH_TOKEN`（或 `ANTHROPIC_API_KEY`）写本地 `token`、`env.CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY = "1"`、`env.ANTHROPIC_MODEL`；写入 `modelPicker: { replaceBuiltInOptions: true, options: [...] }`（含 `model`、`label`、`behavesAs`）；保留 effort/compact 与 tiers 配置；保留 Claude Desktop 警告并在 UI 提供复制代理 URL 与 Token | 移除 `CLAUDE_MANAGED_ENV_KEYS`、`CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY`、`effortLevel` 与 CXC 写入的 `modelPicker` |
| **OpenCode** | `opencode.json(c)` | 按 `routes` 实际存在的协议动态生成最多 4 个 provider：`cxc-chat`（`/chat/v1`）、`cxc-responses`（`/responses/v1`）、`cxc-anthropic`（`/anthropic/v1`）、`cxc-genai`（`/genai/v1beta`，新增支持 `Protocol::Genai`）；V2 格式写入 `providers` + `discovery` + `models`（含 `variants`），V1 兼容写入 `provider` + `models`（含 `options`/`variants`）；设置 `model = "<provider>/<default_alias>"` | 移除 `cxc-*` provider 与指向 `cxc-*` 的 `model` |
| **Grok CLI** | `~/.grok/config.toml` | 按实际协议写 `[model_providers.cxc-<proto>]`（`api_key` 写本地 `token`），为每条启用路由写 `[model."<alias>"]`（指向对应 `cxc-<proto>`），设 `[models].default = <default_alias>` | 移除 `cxc-*` providers 与对应 `[model.*]`，及指向它们的 `[models].default` |
| **Antigravity & `agy` CLI** | 共享 `~/.gemini/config/config.json` + `~/.gemini/antigravity-cli/settings.json` | **彻底移除 `StandaloneGemini`**。同环境下合并 Antigravity 与 `agy` 同协议启用模型写入共享 `config.json`（避免互相覆盖），`gateway = { enabled: true, url: "http://127.0.0.1:{port}/a/antigravity/{env}/<openai/v1 | genai>", apiKey: <local_token>, wireProtocol: <openai | genai> }`，`models.defaultModelId` 与 `models.list`（最多 32 条）；`agy` 同步写 `~/.gemini/antigravity-cli/settings.json` 的 `model` | 仅移除当前槽位贡献的托管项；若两者均断开，移除 `gateway` 与 `models` 并保留 plugins/sidecars/userSettings |

> 保留原则：所有适配器继续调用 `ensure_origin_backup` 生成 `.cxc-origin.bak` 与 `.bak`，全部写入使用原子 `write_secure_file`（Unix `0o600`），且提供脱敏 `ApplyPreview`（Token 掩码展示，绝不打印真实上游 API Key）。

---

### 4.3 模块 3：`desktop-lifecycle`（代理生命周期、托盘与 WSL 桥接）

#### 代理随应用启停与托盘
- `AppState` 新增 `proxy: Arc<ProxyManager>` 与 `wsl_bridge: Arc<tokio::sync::Mutex<WslBridgeState>>`。
- Tauri `.setup()` 内启动本地代理（监听 `127.0.0.1:<port>`）并装载最新 `RouteTable`；端口启动失败时不崩溃退出，记录错误并在 UI 顶部与托盘展示红色提示，引导修改端口。
- 关窗退托盘：保留现有 `CloseRequested` → `prevent_close()` + `window.hide()` 行为；单实例聚焦主窗口。
- 托盘菜单增强：保留只读状态 `MenuItem` 句柄，代理状态、端口或 WSL 连通模式变化时调用 `set_text(...)` 就地刷新（例：`代理运行中 :52033 · WSL 直连` / `代理运行中 :52033 · WSL 桥接 (Ubuntu)` / `代理未启动：端口被占用`）。
- 可选开机自启：接入 `tauri-plugin-autostart`，传入 `"--autostart"` 参数；若检测到该参数启动，保持主窗口隐藏、仅驻留托盘与后台代理。

#### Windows ↔ WSL 连通探测与 NAT 回环转发桥（`cxc-core/src/proxy/wsl_bridge.rs`）
定义连通状态枚举：
```rust
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum WslBridgeStatus {
    /// 非 Windows 宿主（如 Linux/macOS 开发环境），不适用。
    NotApplicable,
    /// Mirrored 模式：WSL 内可直接访问 http://127.0.0.1:<port>，零开销直通。
    DirectMirrored,
    /// NAT 模式：已通过 wsl.exe stdio 拉起轻量回环转发桥，监听 WSL 127.0.0.1:<port>。
    Bridged { distro: String },
    /// 不可用（附可操作中文原因与开启 Mirrored 指引）。
    Unavailable { reason: String },
}
```
探测与桥接流程（仅 Windows 宿主且检测到 WSL 存在时执行）：
1. 在 WSL 内执行轻量探测请求 `http://127.0.0.1:<port>/health`，比对返回的 `instance_id` 是否等于当前 CXC 进程 `instance_id`。
2. 命中 → 状态置为 `DirectMirrored`，不拉起任何桥接进程。
3. 未命中且 `proxy.auto_start_wsl_bridge == true`：
   - 检测目标发行版是否有 `python3`（无则置为 `Unavailable` 并提示安装 `python3` 或开启 `networkingMode=mirrored`）。
   - 通过 `wsl.exe -d <distro> -- python3 -c "<内嵌多路复用脚本>" <port>` 建立 stdin/stdout 二进制帧管道（协议格式：`[channel_id: u32 BE][kind: u8 (Open/Data/Close)][len: u32 BE][payload]`）。
   - WSL 端脚本仅绑定 WSL `127.0.0.1:<port>`，将每个入站 TCP 连接复用进 stdio；Windows 端 Rust 为每个 `Open` 建连到本机 `127.0.0.1:<port>` 并双向泵送字节。
   - **安全与生命周期**：零防火墙规则、零管理员权限、零 LAN 暴露、完整满足 Antigravity 仅允许回环明文 `http://` 的硬约束；当 CXC 退出时 stdio 关闭触发 EOF，WSL 端桥接进程自动退出，无僵尸进程。
4. 端口修改时先停止旧桥接，重启本地代理后再重新探测/拉起新端口桥接。

---

### 4.4 模块 4：`desktop-ui`（Tauri 命令与 React 界面）

- **保留**：中转站管理页（多账号 Key、协议探测、模型连通测试）与 Gist 加密同步整体流程。
- **Agent 页重构**：
  - 顶部状态栏：显示代理接入状态（未接入 / 已接入 / 配置漂移）、本机代理 URL 摘要、一键「接入代理 / 重新写入」（异常漂移时重试）、「预览变更」、「断开还原」；已接入后增删改绑定、切换默认模型或线协议时自动透明重写配置文件，无需每次手动点同步。
  - Antigravity / `agy` 槽位额外展示线协议单选开关（`OpenAI` / `GenAI`），并提示仅暴露匹配该协议的模型及最多 32 个自定义模型限制。
  - 模型路由列表：每行展示 `/model` **别名**（附一键复制按钮）、来源中转站与账号、真实模型名、协议贴纸标签、推理强度摘要、「设为默认」标记、启用/禁用开关、编辑/删除按钮。
  - 新增/编辑绑定弹窗：选择中转站 + 账号 + 协议 + 模型后，自动填充默认别名 `<supplier_slug>/<model>`（支持自定义编辑并实时校验）；Claude Code 槽位额外提供 `behavesAs` 选填项（用于自定义别名继承能力匹配）。
  - Claude Desktop 警告卡片附带快捷复制本地代理 URL 与本地 Token 的按钮（方便填入 Developer 第三方网关设置）。
- **顶部 Chrome / Header 状态指示灯**：紧凑显示代理状态与端口（如 `:52033`），悬浮 Tooltip 展示 WSL 连通模式（直连 / 桥接 / 不可用原因）。
- **设置页**：新增「本地代理」分组：
  - 代理端口输入与保存（提示变更端口将自动重写所有已接入 Agent 配置）；
  - 本地代理 Token（掩码显示、一键复制、一键重置并确认将重写已接入 Agent）；
  - Windows 下展示 WSL 自动回环桥接开关与实时状态；
  - 开机自启开关（调用 `@tauri-apps/plugin-autostart`）。
- **同步提示**：在 Gist 同步说明中明确标注「本地代理端口与本地 Token 仅保存在本机，不参与云端同步」。

---

## 5. Commands（完整可执行命令）

```bash
# 格式化检查
cargo fmt --all -- --check

# Rust 静态检查（零警告门禁）
cargo clippy --all-targets -- -D warnings

# 运行 cxc-core 全部单元与端到端代理测试
cargo test -p cxc-core

# 编译桌面端 Rust 后端
cargo build -p cxc-desktop

# 前端类型检查与生产构建
cd cxc-desktop && npx tsc --noEmit && npm run build

# 启动桌面端开发预览（注意：先检查 1420 端口是否已有 Vite 进程）
cd cxc-desktop && npm run dev
```

---

## 6. Project Structure（目录结构变更）

```text
cxc-core/src/
├── proxy/                    # [新增] 模块 1 & WSL 桥接
│   ├── mod.rs                # ProxyManager, ProxyHandle, axum Router 组装
│   ├── route_table.rs        # RouteTable, ResolvedRoute, 别名生成与校验
│   ├── auth.rs               # 本地 Token 常量时间鉴权中间件
│   ├── catalog.rs            # Codex 原生 ModelInfo / OpenAI / Anthropic / GenAI 模型列表生成
│   ├── forward.rs            # 无损 HTTP/SSE 透传、Hop-by-Hop 剥离、JSON model 就地改写、GenAI 路径拆分
│   └── wsl_bridge.rs         # Windows ↔ WSL 连通探测与 stdio 多路复用回环转发桥
├── config.rs                 # [修改] CONFIG_VERSION = 6, ProxyConfig, v5→v6 迁移
├── agent.rs                  # [修改] AgentSlot(connected/default_binding_id), 别名与启用管理
├── target/                   # [修改] 全部 6 个适配器改用 ProxySlotView，移除 AgyMode::StandaloneGemini
│   ├── mod.rs
│   ├── codex.rs
│   ├── claude.rs
│   ├── opencode.rs           # 新增 Protocol::Genai 适配器映射
│   ├── grok.rs
│   ├── antigravity.rs
│   └── agy.rs
└── sync/                     # [修改] 同步载荷排除 proxy，适配 v6 AgentSlot 字段
cxc-desktop/
├── src-tauri/src/lib.rs      # [修改] 代理随启停、WSL 桥接、动态托盘文本、autostart、新 Tauri 命令
└── src/                      # [修改] 重构 AgentPage / BindingRow / BindingDialog / Header / SettingsDialog / types / api / i18n
docs/intent/
└── local-model-proxy.md      # 已确认需求意图声明
spec/
└── SPEC-local-model-proxy.md # 本文档
```

---

## 7. Code Style（代码风格与约定）

遵循仓库现有 `cxc-core` 约定：所有注释、错误消息、UI 文案与 Git 提交均使用中文；错误使用 `thiserror` 枚举；结构体字段配合 `#[serde(default, skip_serializing_if = "...")]` 保持兼容性。

```rust
use thiserror::Error;

/// 本地代理核心错误。
#[derive(Error, Debug)]
pub enum ProxyError {
    #[error("端口 {port} 已被占用，请在设置中更换代理端口：{source}")]
    BindFailed {
        port: u16,
        source: std::io::Error,
    },
    #[error("未知模型别名：{0}")]
    UnknownAlias(String),
    #[error("上游连接失败：{0}")]
    UpstreamConnect(String),
}

/// 解析 GenAI 路径 `models/{*rest}`：兼容百分号编码 `/`，按最后一个 `:` 拆分别名与动作。
pub fn parse_genai_model_action(raw_rest: &str) -> Result<(String, String), ProxyError> {
    let decoded = urlencoding_decode(raw_rest);
    let trimmed = decoded.strip_prefix("models/").unwrap_or(&decoded);
    let (alias, action) = trimmed
        .rsplit_once(':')
        .ok_or_else(|| ProxyError::UnknownAlias(trimmed.to_string()))?;
    if alias.is_empty() || action.is_empty() {
        return Err(ProxyError::UnknownAlias(trimmed.to_string()));
    }
    Ok((alias.to_string(), action.to_string()))
}
```

- **TypeScript 约定**：所有与 Rust `serde` 交互的字段保持 `snake_case` 与 `cxc-core` 一一对应；异步请求（如预览、连通探测）使用 `reqId` 防止竞态覆盖。

---

## 8. Testing Strategy（测试策略）

1. **`proxy-engine` 单元测试与 `wiremock` 端到端流式测试**：
   - 覆盖 4 种协议（`chat_completions`、`responses`、`messages`、`genai`）的透传与真实模型名还原。
   - 验证同名模型跨不同中转站/不同 Key 通过不同别名精确路由到对应 `wiremock` 实例。
   - 验证 SSE 分块流式即时透传（低缓冲）、>2MB 大请求体不报 `413`、未知嵌套 JSON 字段（`reasoning`、`thinking`、`cache_control`）原样保留、`anthropic-beta` 单头逗号原样透传、Hop-by-Hop 头被剔除。
   - 验证本地 Token 鉴权（缺失/错误返回 `401`，`/health` 免鉴权，真实上游 Key 正确替换且本地 Token 不泄露至上游）。
   - 验证上游 `400`/`429`/`500` 原样透传、未知别名返回 `404`、上游连不通返回 `502`。
   - 验证 Codex `GET /a/codex/{env}/v1/models` 反序列化满足必填字段、Claude `[1m]` 后缀剥离匹配、GenAI `%2F` 与含 `/` 别名路径解析。
   - 验证 `RouteTable` 热更新不中断在途响应。
2. **`agent-proxy-adapters` 单元测试（严格隔离 `tempfile` 目录）**：
   - `v5 → v6` 迁移（含 `agy_mode` 忽略、`active → default_binding_id`、`connected = false`、别名自动去重、备份生成）。
   - 6 个 Agent 的 `apply_slot`、`preview_slot`（脱敏）、`inspect_slot`（Active / Drifted / Disconnected）与 `disconnect` 还原测试；**绝不触碰**真实 `~/.codex` / `~/.claude` / `~/.gemini` / `~/.grok` / `~/.config/opencode`。
   - Antigravity 与 `agy` 共享 `config.json` 合并写入与独立断开测试。
   - Gist 同步序列化测试确认 `proxy` / `proxy.token` 被完全排除。
3. **`desktop-lifecycle` 单元测试**：
   - WSL 回环桥接二进制帧编解码与状态机（`DirectMirrored` / `Bridged` / `Unavailable`）单测。
4. **前端与集成验收**：
   - `npx tsc --noEmit && npm run build` 零错误。
   - 本机启动开发态后进行轻量只读冒烟（校验 `/health`、`cargo test -p cxc-core`、`cargo clippy --all-targets -- -D warnings`）。

---

## 9. Boundaries（三层边界）

- **Always（必须做到）**：
  - 始终使用中文交流、写注释、写文档、写 Git 提交信息。
  - 所有改动完成并通过 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test -p cxc-core`、`tsc --noEmit` 与 `npm run build`。
  - 代理与 Agent 配置文件中绝不泄露真实上游 API Key；测试全部在 `tempfile` 隔离目录中运行。
- **Ask First（先征求确认）**：
  - 新增 Rust crate 或 npm 依赖（见第 3 节清单）。
  - 变更配置 Schema 版本（`v5 → v6`）或 Gist 同步结构。
  - 修改默认代理端口（当前已定为 `52033`）。
- **Never（绝不允许）**：
  - 将代理绑定到 `0.0.0.0` 或无鉴权暴露至局域网。
  - 将 `proxy.token` 或本机代理端口写入 Gist 同步数据。
  - 在 V1 中夹带跨协议转换、自动故障转移/重试、请求日志或 Token/费用统计等 Out of Scope 功能。
  - 未经用户同意删除或跳过失败的测试，或在脏工作区执行 `git add -A`。

---

## 10. Success Criteria（可验证成功标准）

1. **全统一纯代理架构**：代码中不存在旧“直写单一绑定切换”双模式，6 个 Agent 均通过 CXC 本地代理接入，Antigravity 与 `agy` 统一走共享网关模式（已移除 `StandaloneGemini`）。
2. **多模型免重启切换**：在已打开的 Codex / Claude Code / OpenCode / Grok CLI / `agy` 会话内通过 `/model` 切换任意已绑定模型（含 Codex 推理强度与跨中转站同名模型别名）时，请求精准抵达对应上游并还原真实模型名，全程无需回 CXC、无需重启。
3. **无损流式透传**：4 种协议的 SSE 流、大请求体（>2MB）、自定义/Beta 头及未知 JSON 字段均原样透传；长静默推理（>60s）不因总超时断开。
4. **安全隔离**：代理仅监听 `127.0.0.1`；未携带有效本地 Token 的 `/a/...` 请求一律 `401`；Agent 配置文件与预览文本中不包含任何真实上游 API Key；Gist 同步载荷不含 `proxy.token`。
5. **Windows ↔ WSL 兼容**：Mirrored 模式下直接通过 `127.0.0.1:<port>` 零开销直通；NAT 模式下自动拉起 stdio 回环转发桥并正常通过 `/health` 与推理流量。
6. **一键断开还原与热更新**：修改绑定/账号后新请求立即生效且不中断在途 SSE 流；点击断开后各 Agent 配置文件精准移除 CXC 托管项且保留用户自有配置与 `.cxc-origin.bak`。
7. **全链路检查全绿**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test -p cxc-core`、`cargo build -p cxc-desktop`、`npx tsc --noEmit && npm run build` 全部通过。

---

## 11. Out of Scope (Deferred / V2 Backlog)

- **保留直连直写双模式**：用户已确认全面替代为纯代理模式，避免维护两套心智与代码分支。
- **跨协议实时翻译**（如在 Codex 内直连原生 Anthropic/Gemini 上游）：易损毁推理强度、thinking、prompt cache 等原生特性。
- **自动故障转移、重试与负载均衡**：用户明确要求极致干净的纯模型转发器。
- **请求日志、Prompt 录制、Token 与费用统计**：超出纯转发职责边界。
- **OpenAI Responses WebSocket 代理**：Codex 无状态 HTTP SSE 路径已稳定可用，暂不引入长连接状态转发复杂度。
- **多用户鉴权与局域网/远程暴露**：定位为本机个人开发者工具，严守回环边界。

---

## 12. 已拍板决策（Resolved, 2026-12-30）

1. **默认端口号**：定为 **`52033`**（可于设置页修改，修改后自动重写已接入 Agent 配置）。
2. **增删模型时的静态配置同步时机**：**自动透明重写**。当 Agent 处于「已接入（`connected == true`）」状态时，变更绑定/默认模型/线协议/供应商/Key 或同步合并后，立即热更新内存路由表并自动透明重写对应已接入 Agent 的静态配置文件；若写盘失败则保留已更新的内存路由表，向用户返回告警并将状态标记为 `Drifted` 供一键重试。
3. **文档提交时机**：已确认将 `docs/intent/local-model-proxy.md` 与 `spec/SPEC-local-model-proxy.md` 单独做一次 `docs:` 提交，随后进入 Phase 2/3 实施计划与任务拆解。
