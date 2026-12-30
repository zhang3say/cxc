# Task List: CXC 本地纯模型转发代理 — V1

关联计划：[`tasks/plan.md`](./plan.md)  
关联规格：[`spec/SPEC-local-model-proxy.md`](../spec/SPEC-local-model-proxy.md)

---

### Phase 1: 配置 v6 与本地代理引擎（Foundation）

## Task 1: 配置结构 `v5 → v6` 升级、别名生成与校验、`sync` v6 适配

**Description:** 将 `CONFIG_VERSION` 与 `CURRENT_SYNC_VERSION` 升级至 `6`，新增本机 `ProxyConfig`（默认端口 `52033`，首次加载/迁移自动生成 256-bit 随机 Token `cxc_local_<64位hex>`）、`AgentConfig.{alias, enabled, claude_behaves_as}` 与 `AgentSlot.{connected, default_binding_id, antigravity_wire_protocol}`，移除 `AgyMode`；实现默认别名 `<supplier_slug>/<model>` 生成、字符校验与冲突自动消解；补齐 `LegacyConfigV5` / `LegacySyncPayloadV5` 自动备份迁移，确保 Gist 同步严禁携带 `proxy` 且不覆写本机 `connected` 状态。

**Acceptance criteria:**
- [x] `CONFIG_VERSION == 6`、`extract_version` 白名单支持 `2..=6`；`v5` 配置升级前自动生成 `0o600` 备份，`agy_mode` 静默忽略，`active → default_binding_id`、`connected = false`、`alias` 唯一且合法、`proxy.port == 52033`、生成非空 `cxc_local_` Token。
- [x] `alias` 校验拒绝空白、`#`、`:` 与同槽位重名；允许单个 `/`、`-`、`_`、`.`、`@`；自动冲突消解稳定可测。
- [x] `SyncPayload`（v6）序列化结果不含 `proxy` / `proxy.token`，`LegacySyncPayloadV5` 可正常解包；`merge` 时保留本机 `AgentSlot.connected` 状态。

**Verification:**
- [x] Tests pass: `cargo test -p cxc-core config sync agent`
- [x] Build succeeds: `cargo check -p cxc-core`
- [x] Manual check: 检查迁移单测覆盖 v5→v6 备份与 Gist 载荷不包含 `token` 字段。

**Dependencies:** None

**Files likely touched:**
- `cxc-core/src/config.rs`
- `cxc-core/src/agent.rs`
- `cxc-core/src/sync/mod.rs`
- `cxc-core/src/sync/merge.rs`

**Estimated scope:** Medium (4 files)

---

## Task 2: 代理核心骨架、路由表热更新与本地 Token 鉴权中间件

**Description:** 在 `cxc-core` 引入 `axum 0.8`、`tower 0.5`、`futures-util 0.3` 并为 `reqwest` 开启 `stream` feature；创建 `cxc-core/src/proxy/` 模块骨架，实现仅绑定 `127.0.0.1:<port>` 的 `ProxyManager` / `ProxyHandle`、进程级随机 `instance_id`、`GET /health` 免鉴权端点、`Arc<RwLock<RouteTable>>` 原子热更新（含 Antigravity 与 `agy` 同环境同协议路由合并）、以及支持 `Authorization: Bearer` / `x-api-key` / `x-goog-api-key` / `?key=` 的常量时间本地 Token 鉴权中间件。

**Acceptance criteria:**
- [x] 仅监听 `127.0.0.1:<port>`，端口冲突时返回明确中文 `ProxyError::BindFailed`（不随机换端口）。
- [x] `GET /health` 免鉴权且仅返回 `{ ok, instance_id, port }`，零敏感信息。
- [x] `/a/...` 缺失或错误 Token 一律返回协议对应的 `401 Unauthorized`；校验使用常量时间字节比对；`RouteTable` 支持热更新且锁不跨越网络 `.await`。

**Verification:**
- [x] Tests pass: `cargo test -p cxc-core proxy`
- [x] Build succeeds: `cargo check -p cxc-core`
- [x] Manual check: 确认 `ProxyManager` 支持优雅关闭与重新绑定新端口。

**Dependencies:** Task 1

**Files likely touched:**
- `cxc-core/Cargo.toml`
- `cxc-core/src/lib.rs`
- `cxc-core/src/proxy/mod.rs`
- `cxc-core/src/proxy/route_table.rs`
- `cxc-core/src/proxy/auth.rs`

**Estimated scope:** Medium (5 files)

---

## Task 3: 无损同协议流式转发与 6 Agent 协议模型发现端点

**Description:** 实现 `forward.rs` 与 `catalog.rs` 并在 `proxy/mod.rs` 注册全部按 `(agent, env)` 隔离的路由：Codex 原生 `ModelsResponse`（必填 `base_instructions`、`supported_reasoning_levels` 等）与 `/v1/responses` 子路径；Claude Code `/v1/models`、`HEAD /api/hello`、`/v1/messages`（兼容 `?beta=true` 与 `[1m]` 后缀）与 `count_tokens`；通用 OpenAI Chat / Responses / Anthropic Messages 端点；Google GenAI `/v1beta/models`（及 `/v1/models`）与 `models/{*rest}` 通配符解码及末冒号拆分。严格遵循无损透传铁律并编写 `wiremock` 端到端测试。

**Acceptance criteria:**
- [ ] 挂载 `DefaultBodyLimit::disable()`；上游 `reqwest::Client` 显式调用 `.no_gzip().no_brotli().no_deflate().no_zstd()`，禁设总 `timeout`，配置 `connect_timeout(15s)` + `read_timeout(600s)` + `tcp_keepalive(30s)` + `tcp_nodelay(true)`。
- [ ] 黑名单剔除 RFC 9110 hop-by-hop、`host`、改写 Body 时的 `content-length` 与本地鉴权头/本地 `?key=`；其余头部（含 `anthropic-beta` 单头逗号分隔）与未知 JSON 字段原样保留；仅对顶层 JSON `"model"` 就地替换并还原真实模型名。
- [ ] 上游非 2xx 响应原样透传；未知/禁用别名返回协议格式 `404`；上游建连失败返回协议格式 `502`；`wiremock` 端到端测试覆盖 4 协议、同名跨站路由、>2MB 大包、SSE 逐块流式、本地 Token 不泄露至上游、路由热更新不中断在途响应。

**Verification:**
- [ ] Tests pass: `cargo test -p cxc-core proxy`
- [ ] Build succeeds: `cargo check -p cxc-core`
- [ ] Manual check: 检查 `catalog.rs` 输出符合 Codex `openai_models.rs` 必填字段与 Claude `/v1/models` 格式。

**Dependencies:** Task 2

**Files likely touched:**
- `cxc-core/src/proxy/forward.rs`
- `cxc-core/src/proxy/catalog.rs`
- `cxc-core/src/proxy/mod.rs`

**Estimated scope:** Medium (3 files)

---

### Checkpoint 1: Foundation
- [ ] `cargo fmt --all -- --check` 通过
- [ ] `cargo clippy -p cxc-core --all-targets -- -D warnings` 零警告通过
- [ ] `cargo test -p cxc-core` 全部通过

---

### Phase 2: 六大 Agent 代理适配器切换

## Task 4: 新增 `ProxySlotView` 契约并实现 Codex & Claude Code 代理适配器

**Description:** 在 `target/mod.rs` 新增 `ProxyRouteView`、`ProxySlotView` 与 `apply_slot` / `preview_slot` / `inspect_slot` 契约方法（保持与后续 Task 5/6 渐进衔接）；将 Codex 适配器改写为指向 `/a/codex/{env}/v1`（`model_provider = "cxc"`, `supports_websockets = false`, `model_catalog_url`, `auth.json` 仅写本地 Token）；将 Claude Code 适配器改写为指向 `/a/claude/{env}`（本地 Token、`CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY = "1"`、`modelPicker` 含 `behavesAs`、保留 Desktop 告警）。补全 `tempfile` 单元测试。

**Acceptance criteria:**
- [ ] Codex 写入/预览/漂移检测/断开还原完全基于 `ProxySlotView`，`auth.json` 不含真实上游 Key，预览中 Token 脱敏展示。
- [ ] Claude Code 写入/预览/漂移检测/断开还原包含 `modelPicker.replaceBuiltInOptions = true`、`options[].behavesAs` 与 `CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY = "1"`；断开时精准清理托管项且保留用户自有设置与 `.cxc-origin.bak`。
- [ ] 所有单测均使用 `tempfile` 隔离目录，绝不触碰真实 `~/.codex` / `~/.claude`。

**Verification:**
- [ ] Tests pass: `cargo test -p cxc-core target::codex target::claude`
- [ ] Build succeeds: `cargo check -p cxc-core`
- [ ] Manual check: 检查生成配置中无任何真实上游 API Key。

**Dependencies:** Task 1, Task 3

**Files likely touched:**
- `cxc-core/src/target/mod.rs`
- `cxc-core/src/target/codex.rs`
- `cxc-core/src/target/claude.rs`

**Estimated scope:** Medium (3 files)

---

## Task 5: 实现 OpenCode & Grok CLI 代理适配器

**Description:** 解锁 OpenCode 的 `Protocol::Genai` 支持；将 OpenCode 适配器改写为按启用路由实际协议动态生成最多 4 个 `cxc-*` provider（`cxc-chat`、`cxc-responses`、`cxc-anthropic`、`cxc-genai`），兼容 V2 `providers` + `discovery` + `models`/`variants` 与 V1 `provider`；将 Grok CLI 适配器改写为按协议写入 `[model_providers.cxc-<proto>]` 并为每条启用绑定写入 `[model."<alias>"]` 与 `[models].default`。补全 `tempfile` 单元测试。

**Acceptance criteria:**
- [ ] OpenCode 按绑定协议动态生成 provider，兼容 V2 与 V1 不混写，正确写入 `cxc-<proto>/<default_alias>`，断开时精准移除 `cxc-*`。
- [ ] Grok CLI 按协议写 provider 且 `api_key` 仅含本地 Token，列出全部启用 `[model."<alias>"]`，断开时精准移除托管项。
- [ ] `AgentKind::OpenCode.capabilities().protocols` 包含 `Protocol::Genai`。

**Verification:**
- [ ] Tests pass: `cargo test -p cxc-core target::opencode target::grok`
- [ ] Build succeeds: `cargo check -p cxc-core`
- [ ] Manual check: 检查 V1/V2 OpenCode 预览均提示 JSONC 注释损耗且 Token 脱敏。

**Dependencies:** Task 4

**Files likely touched:**
- `cxc-core/src/target/opencode.rs`
- `cxc-core/src/target/grok.rs`
- `cxc-core/src/agent.rs`

**Estimated scope:** Medium (3 files)

---

## Task 6: 实现 Antigravity & `agy` 共享代理适配器并全面切换 `agent.rs` / `detect.rs` 移除旧直写模式

**Description:** 彻底移除 `StandaloneGemini` 与旧单绑定直写方法；实现 Antigravity 与 `agy` 同环境共享 `~/.gemini/config/config.json` 的合并写入（单 `wireProtocol`、`gateway.url` 指向 `/a/antigravity/{env}/<openai/v1 | genai>`、`gateway.apiKey` 写本地 Token、`models.list` ≤ 32 条）与独立断开；在 `agent.rs` 完成 `connect_agent`、`disconnect_agent`、`set_default_binding`、`set_binding_enabled`、`set_antigravity_wire_protocol`、以及**已接入槽位自动透明重写**助手（写盘失败返回告警并标为漂移）；更新 `detect.rs` 基于 `ProxySlotView` 执行状态检测。

**Acceptance criteria:**
- [ ] 代码中不再存在旧“直写单一绑定切换”双模式与 `AgyMode::StandaloneGemini`。
- [ ] Antigravity 与 `agy` 同环境合并模型不互相覆盖，断开其中一个时保留另一个托管模型；两者均断开后清理 `gateway` 与 `models` 并保留 plugins/sidecars/userSettings。
- [ ] `agent.rs` 的绑定增删改启停、默认模型切换、线协议切换、供应商/Key 变更均可触发已接入槽位自动透明重写，并收集逐槽位重写结果/告警供上层展示。

**Verification:**
- [ ] Tests pass: `cargo test -p cxc-core`
- [ ] Build succeeds: `cargo check -p cxc-core`
- [ ] Manual check: 确认 `git grep -n "StandaloneGemini\|agy_mode"` 在源码中无残留（迁移遗留字段测试除外）。

**Dependencies:** Task 4, Task 5

**Files likely touched:**
- `cxc-core/src/target/antigravity.rs`
- `cxc-core/src/target/agy.rs`
- `cxc-core/src/target/mod.rs`
- `cxc-core/src/agent.rs`
- `cxc-core/src/detect.rs`

**Estimated scope:** Medium (5 files)

---

### Checkpoint 2: Core & Adapters
- [ ] `cargo fmt --all -- --check` 通过
- [ ] `cargo clippy -p cxc-core --all-targets -- -D warnings` 零警告通过
- [ ] `cargo test -p cxc-core` 全部通过

---

### Phase 3: Windows ↔ WSL 互通与 Tauri 桌面后台生命周期

## Task 7: 实现 Windows ↔ WSL 回环探测与 NAT 模式 stdio 多路复用转发桥

**Description:** 在 `cxc-core/src/proxy/wsl_bridge.rs` 实现 `WslBridgeStatus`（`NotApplicable` / `DirectMirrored` / `Bridged { distro }` / `Unavailable { reason }`）、WSL 内 `http://127.0.0.1:<port>/health` `instance_id` 探测、二进制多路复用帧协议 `[channel_id: u32 BE][kind: u8][len: u32 BE][payload]`、内嵌轻量 Python 3 `asyncio` 回环转发器（仅绑 WSL `127.0.0.1:<port>`，stdio EOF 自动退出）及 Windows 端异步多路复用管理与端口切换重探/优雅停止。

**Acceptance criteria:**
- [ ] 帧协议编解码与异常截断/未知帧类型处理通过完整单元测试。
- [ ] 使用本地回环 TCP mock 端到端验证双向流式多路复用转发（多并发连接、大帧与正常关闭）。
- [ ] 非 Windows 宿主稳定返回 `NotApplicable`；Windows Mirrored 探测命中同一 `instance_id` 返回 `DirectMirrored` 且不拉起子进程；`python3` 缺失时返回可操作中文 `Unavailable`。

**Verification:**
- [ ] Tests pass: `cargo test -p cxc-core proxy::wsl_bridge`
- [ ] Build succeeds: `cargo check -p cxc-core`
- [ ] Manual check: 检查桥接子进程在 `Drop`/stop 时关闭 stdin 并回收句柄，无僵尸进程。

**Dependencies:** Task 2

**Files likely touched:**
- `cxc-core/src/proxy/wsl_bridge.rs`
- `cxc-core/src/proxy/mod.rs`

**Estimated scope:** Small (2 files)

---

## Task 8: 集成 Tauri 后台代理随启停、动态托盘状态、开机自启与新版 Tauri 命令

**Description:** 在 `cxc-desktop/src-tauri` 接入 `tauri-plugin-autostart`（传入 `--autostart` 实现开机静默驻托盘）；在 `AppState` 管理 `ProxyManager` 与 `WslBridgeManager`；`.setup()` 自动启动代理（默认 `52033`，冲突时报错不崩溃）与 WSL 探测/桥接；托盘保留只读状态 `MenuItem` 句柄，随状态/端口/WSL 模式变化调用 `set_text(...)` 就地刷新；暴露新版命令（`get_proxy_status`、`save_proxy_port`、`reset_proxy_token`、`set_wsl_bridge_enabled`、`reprobe_wsl_bridge`、`connect_agent`、`disconnect_agent`、`set_default_binding`、`set_binding_enabled`、`set_antigravity_wire_protocol`、`preview_agent_apply`），并在配置/中转站/同步变更时统一热更新 `RouteTable` + 自动透明重写已接入槽位 + 推送 `config-updated` / `proxy-status-updated` 事件。

**Acceptance criteria:**
- [ ] 端口冲突时不 panic，托盘与 `get_proxy_status` 如实返回中文错误。
- [ ] 任意绑定/供应商/Key/同步/端口/Token 变更均在 `config_lock` 保护下热更新内存 `RouteTable` 并自动透明重写已接入槽位；重写失败时保留已更新内存路由并在响应中返回 `warnings`。
- [ ] `tauri-plugin-autostart` 权限与 `--autostart` 隐藏启动逻辑配置完整。

**Verification:**
- [ ] Tests pass: `cargo test -p cxc-desktop`
- [ ] Build succeeds: `cargo build -p cxc-desktop`
- [ ] Manual check: 检查 `capabilities/default.json` 含 `autostart` 最小权限集。

**Dependencies:** Task 6, Task 7

**Files likely touched:**
- `cxc-desktop/src-tauri/Cargo.toml`
- `cxc-desktop/src-tauri/capabilities/default.json`
- `cxc-desktop/src-tauri/tauri.conf.json`
- `cxc-desktop/src-tauri/src/lib.rs`

**Estimated scope:** Medium (4 files)

---

### Checkpoint 3: Backend & Desktop Shell
- [ ] `cargo fmt --all -- --check` 通过
- [ ] `cargo clippy --all-targets -- -D warnings` 零警告通过
- [ ] `cargo test -p cxc-core` 与 `cargo test -p cxc-desktop` 全部通过
- [ ] `cargo build -p cxc-desktop` 编译通过

---

### Phase 4: 桌面前端 UI 重构与整体验收

## Task 9: 更新前端类型契约、API 封装、Mock 与 i18n 文案

**Description:** 在 `cxc-desktop/package.json` 添加 `@tauri-apps/plugin-autostart`；同步更新 `types.ts`（`ProxyConfig`、`ProxyStatus`、`WslBridgeStatus`、`AgentSlot` v6、`AgentConfig.{alias, enabled, claude_behaves_as}`，移除 `AgyMode`）、`api.ts`（对接 Task 8 新版命令与返回 `warnings`）、`mock.ts`（开发浏览器预览完整可用，默认端口 `52033`）与 `i18n.ts` 中文文案。

**Acceptance criteria:**
- [ ] 前端类型与 `cxc-core` / `src-tauri` 序列化字段（`snake_case`）严格一一对应。
- [ ] `mock.ts` 支持模拟代理状态、WSL 模式切换、别名增删改启停与预览，无编译报错。
- [ ] 移除全部失效的旧 `activateBinding` / `AgyMode` 类型与死代码。

**Verification:**
- [ ] Build succeeds: `cd cxc-desktop && npx tsc --noEmit`（允许 Task 10/11 尚未改完的组件暂时在 Task 10/11 收敛后全绿，或同步最小适配）
- [ ] Manual check: 核对 `types.ts` 默认端口文案与 `52033` 一致。

**Dependencies:** Task 8

**Files likely touched:**
- `cxc-desktop/package.json`
- `cxc-desktop/src/lib/types.ts`
- `cxc-desktop/src/lib/api.ts`
- `cxc-desktop/src/lib/mock.ts`
- `cxc-desktop/src/lib/i18n.ts`

**Estimated scope:** Medium (5 files)

---

## Task 10: 重构 Agent 页、路由行与绑定弹窗

**Description:** 按 `docs/design.md` 暖纸蓝调风格重构 Agent 页面：顶部展示代理接入状态（未接入 / 已接入 / 配置漂移）、本机代理 URL 摘要、一键「接入代理 / 重新写入」（异常漂移重试）、「预览变更」、「断开还原」；Antigravity / `agy` 槽位展示线协议单选开关（`OpenAI` / `GenAI`）及 ≤32 模型提示；Claude Desktop 告警卡片附带一键复制本地代理 URL 与本地 Token 按钮；路由列表行展示 `/model` 别名（一键复制）、来源中转站/账号/真实模型、协议贴纸、设为默认、启用开关、编辑/删除；绑定弹窗自动生成 `<supplier_slug>/<model>` 默认别名（实时校验禁止空白/`#`/`:`/重名），Claude 槽位增加 `behavesAs` 选填项，移除 `AgyMode`。

**Acceptance criteria:**
- [ ] 所有绑定变更均反馈自动透明重写结果（成功静默/轻提示；若写盘失败明确展示告警并标为漂移可重试）。
- [ ] `preview_agent_apply` 异步请求使用 `reqId` 防止竞态覆盖，Token 始终掩码展示。
- [ ] 界面清爽无多余旧“切换激活”残留文案，支持复制别名与 Claude Desktop 网关参数。

**Verification:**
- [ ] Build succeeds: `cd cxc-desktop && npx tsc --noEmit`
- [ ] Manual check: 检查暗色/亮色与窄宽度下卡片按钮不溢出重叠。

**Dependencies:** Task 9

**Files likely touched:**
- `cxc-desktop/src/components/agents/AgentPage.tsx`
- `cxc-desktop/src/components/agents/BindingRow.tsx`
- `cxc-desktop/src/components/agents/BindingDialog.tsx`

**Estimated scope:** Medium (3 files)

---

## Task 11: 新增顶部代理状态栏与设置页本地代理/自启配置

**Description:** 在 `App.tsx` 订阅 `config-updated` 与 `proxy-status-updated` 事件并维护实时 `ProxyStatus`；在 `Header.tsx` 增加紧凑的代理状态指示灯（如 `:52033` + 悬浮 Tooltip 展示 WSL 连通模式/异常原因）；在 `SettingsDialog.tsx` 新增「本地代理」分组（代理端口修改与保存提示、本地 Token 掩码显示/复制/确认重置、Windows WSL 自动桥接开关与重新探测按钮、开机自启开关），并在「同步」分组补充「本地代理端口与本地 Token 仅存本机，不参与 Gist 同步」的显式说明。

**Acceptance criteria:**
- [ ] 代理未启动或端口占用时，Header 状态灯与 SettingsDialog 明确呈现异常原因与端口修改入口。
- [ ] 重置本地 Token 与修改端口前有明确内联确认（提示将自动重写所有已接入 Agent 配置）。
- [ ] Gist 同步说明清晰标注 `proxy.token` / 端口不同步、本机 `connected` 互不覆盖。

**Verification:**
- [ ] Build succeeds: `cd cxc-desktop && npx tsc --noEmit && npm run build`
- [ ] Manual check: 检查 `App.tsx` 事件监听卸载时正确调用 `unlisten`。

**Dependencies:** Task 9

**Files likely touched:**
- `cxc-desktop/src/App.tsx`
- `cxc-desktop/src/components/layout/Header.tsx`
- `cxc-desktop/src/components/settings/SettingsDialog.tsx`

**Estimated scope:** Medium (3 files)

---

## Task 12: 同步 README 文档与全链路最终回归验收

**Description:** 更新 `README.md` 与 `README_en.md`，准确反映 CXC 纯模型转发代理模式（默认端口 `52033`、配置 v6、6 Agent `/model` 免重启切换、Windows ↔ WSL Mirrored/NAT 桥接、本地 Token 鉴权与 Gist 脱敏同步范围）；执行全链路格式化、clippy、Rust 单测、桌面端编译及前端构建检查，并做本机 `/health` 轻量只读冒烟确认。

**Acceptance criteria:**
- [ ] `README.md` 与 `README_en.md` 无过时“单选直写切换”或 `AgyMode::StandaloneGemini` 描述。
- [ ] 全链路命令全部通过，工作区除预期改动外无临时垃圾文件。

**Verification:**
- [ ] Tests pass: `cargo test -p cxc-core && cargo test -p cxc-desktop`
- [ ] Build succeeds: `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo build -p cxc-desktop && cd cxc-desktop && npx tsc --noEmit && npm run build`
- [ ] Manual check: 检查 `git diff --stat` 与 `git status --short`。

**Dependencies:** Task 10, Task 11

**Files likely touched:**
- `README.md`
- `README_en.md`

**Estimated scope:** Small (2 files)

---

### Checkpoint 4: Complete
- [ ] `cargo fmt --all -- --check` 通过
- [ ] `cargo clippy --all-targets -- -D warnings` 零警告通过
- [ ] `cargo test -p cxc-core && cargo test -p cxc-desktop` 全部通过
- [ ] `cargo build -p cxc-desktop` 编译通过
- [ ] `cd cxc-desktop && npx tsc --noEmit && npm run build` 通过
- [ ] 所有验收标准满足，准备提交与交付
