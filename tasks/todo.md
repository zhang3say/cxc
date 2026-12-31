# Task List: 官方登录 Agent 额度（Usage）轻展示 — V1

Source plan: [`tasks/plan.md`](./plan.md)  
Source spec: [`SPEC-agent-usage.md`](../SPEC-agent-usage.md)

## Task 1: 建立 `cxc-core/src/usage/` 基础模型、缓存、跨环境执行器与 `agy` 适配器

**Description:** 在 `cxc-core` 中建立 `usage` 模块，定义统一的 `AgentUsageSnapshot` / `UsageGroup` / `UsageWindow` / `UsageAvailability` 结构、60 秒内存缓存（`agy` 与 `antigravity` 同 `Env` 共享键）、支持 Windows/WSL 的 `tokio` 子进程执行器（含 `CREATE_NO_WINDOW` 与 8 秒超时），并实现 `agy usage --json` 解析器与单元测试。

**Acceptance criteria:**
- [x] `cxc-core/src/usage/mod.rs` 导出 `get_agent_usage(agent, env, force_refresh)`，对 `Claude` / `ClaudeDesktop` / `OpenCode` 直接零开销返回 `Unsupported`。
- [x] 60 秒内同 `(canonical_agent, env)` 重复调用命中缓存；`force_refresh = true` 绕过缓存。
- [x] `agy.rs` 正确解析 `command.data.groups[].buckets[]`，将 `remaining_fraction` 换算为 `0.0..=100.0` 剩余百分比并保留 `reset_time`；单元测试覆盖正常多组、缺失 `reset_time`、非 `SUCCESS` 状态与非法 JSON。

**Verification:**
- [x] Tests pass: `cargo test -p cxc-core usage`
- [x] Build succeeds: `cargo clippy -p cxc-core --all-targets -- -D warnings`

**Dependencies:** None

**Files likely touched:**
- `cxc-core/src/lib.rs`
- `cxc-core/src/process.rs`
- `cxc-core/src/usage/mod.rs`
- `cxc-core/src/usage/agy.rs`

**Estimated scope:** Medium (4 files)

---

## Task 2: 实现 `codex`（`app-server` JSON-RPC）与 `grok`（优雅降级）适配器及单测

**Description:** 在 `cxc-core/src/usage/` 中补全 `codex.rs` 与 `grok.rs`：`codex.rs` 启动短生命周期 `codex app-server --stdio` 发送 `initialize`、`initialized` 与 `account/rateLimits/read` 并立即回收进程，将 `usedPercent` 转为剩余百分比；`grok.rs` 调用 `grok usage --json`，将当前版本非 JSON 提示静默归类为 `Unsupported`，同时兼容未来结构化 JSON 输出。

**Acceptance criteria:**
- [x] `codex.rs` 能从 JSON-RPC 混合输出流中准确提取 `account/rateLimits/read` 响应，解析 `primary` / `secondary` 窗口、`planType` 与 `resetsAt`（Unix 秒转为 RFC3339），未登录或 API Key 无订阅限额时返回 `NotLoggedIn` / `Unsupported`。
- [x] `grok.rs` 遇到 `can't show your plan's usage here yet` 返回 `Unsupported`（`error: None`），遇到合法 JSON 时正常映射为 `Available`。
- [x] 两个模块均具备离线单元测试（不依赖本机登录态或外部网络）。

**Verification:**
- [x] Tests pass: `cargo test -p cxc-core usage`
- [x] Build succeeds: `cargo fmt --all -- --check && cargo clippy -p cxc-core --all-targets -- -D warnings`

**Dependencies:** Task 1

**Files likely touched:**
- `cxc-core/src/usage/codex.rs`
- `cxc-core/src/usage/grok.rs`
- `cxc-core/src/usage/mod.rs`

**Estimated scope:** Medium (3 files)

---

## Checkpoint 1: After Tasks 1–2
- [x] `cargo fmt --all -- --check` 通过
- [x] `cargo clippy --all-targets -- -D warnings` 通过
- [x] `cargo test -p cxc-core` 全部通过

---

## Task 3: 注册 Tauri 命令 `get_agent_usage` 并补全前端类型、API、Mock 与 i18n

**Description:** 在 `cxc-desktop/src-tauri/src/lib.rs` 中新增 `get_agent_usage(agent, env, force_refresh)` Tauri 异步命令（严格遵守 Edition 2021），并在前端 `types.ts`、`api.ts`、`mock.ts`、`i18n.ts` 中补全对应类型定义、IPC 调用、预览 Mock 数据与中英文文案。

**Acceptance criteria:**
- [x] Tauri 命令签名与前端 `api.getAgentUsage(agent, env, forceRefresh?)` 100% 一致，已注册进 `tauri::generate_handler!`。
- [x] `mock.ts` 返回逼真的 Antigravity 双组额度、Codex 5h/周额度及 Grok `unsupported`，支持浏览器直接预览。
- [x] `i18n.ts` 中英文键完整对齐，无 TypeScript 报错。

**Verification:**
- [x] Tests pass: `cargo test -p cxc-desktop`
- [x] Build succeeds: `cd cxc-desktop && npx tsc --noEmit`

**Dependencies:** Task 2

**Files likely touched:**
- `cxc-desktop/src-tauri/src/lib.rs`
- `cxc-desktop/src/lib/types.ts`
- `cxc-desktop/src/lib/api.ts`
- `cxc-desktop/src/lib/mock.ts`
- `cxc-desktop/src/lib/i18n.ts`

**Estimated scope:** Medium (5 files)

---

## Task 4: 实现 `UsageBar` 紧凑进度条并在 `AgentPage` 接入懒加载、侧栏与头部并行展示

**Description:** 新增 `UsageBar.tsx` 紧凑额度展示组件，并在 `AgentPage.tsx` 中集成应用打开后的单次懒加载（含 `agy`/`antigravity` 前端同源共享）、侧栏紧凑余量指示与详情页头部单行并行进度条（如 `Gemini 49% · Claude/GPT 88%`），悬停 Tooltip 显示完整 `5h` / `周` 分组与重置时间，支持手动刷新且无后台轮询。

**Acceptance criteria:**
- [x] 已开启 CXC 转发与未开启转发时均展示官方额度（若 `availability === "available"`）。
- [x] Antigravity 多模型组在头部一行并行展示，单组（Codex）一行展示 `5h` 与 `周` 剩余百分比及迷你进度条；`Unsupported` / `NotLoggedIn` 静默不渲染噪声。
- [x] 悬停 Tooltip 显示全部分组、窗口百分比与格式化重置时间；点击刷新按钮传 `forceRefresh: true` 重新拉取。
- [x] 严格遵守精密仪器冷中性 Token、最小字号 `12px`、零 `transition-all`、零卡片嵌套。

**Verification:**
- [x] Build succeeds: `cd cxc-desktop && npx tsc --noEmit && npm run build`
- [x] Manual check: 在浏览器中检查浅/深色下的侧栏、详情页头部并行进度条、悬停 Tooltip 与手动刷新。

**Dependencies:** Task 3

**Files likely touched:**
- `cxc-desktop/src/components/agents/UsageBar.tsx`
- `cxc-desktop/src/components/agents/AgentPage.tsx`

**Estimated scope:** Small (2 files)

---

## Checkpoint 2: Complete
- [x] `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test -p cxc-core && cargo test -p cxc-desktop` 全部通过
- [x] `cd cxc-desktop && npx tsc --noEmit && npm run build` 0 报错通过
- [x] 样式卫生静态审计 0 处违规
- [x] 将 `SPEC-agent-usage.md` 标记为 `Status: implemented` 并按 `AGENTS.md` 完成精确暂存与中文 Git 提交
