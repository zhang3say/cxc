# Spec: 官方登录 Agent 额度（Usage）轻展示 — V1

Status: implemented

## Objective

当用户在 Codex、Antigravity（`agy` / 桌面端）或 Grok 中使用**官方账号登录**（未开启 CXC 本地转发，或在切换中转站前查看官方剩余额度）时，在 CXC 桌面端提供**克制、零 Token 消耗、纯按需**的官方剩余额度展示，帮助用户快速判断官方套餐余量，同时严格守住 CXC「Less is More」的定位。

### 核心范围决策（已与用户确认）
- **纳入支持（仅走官方原生 JSON 接口）**：
  1. **Antigravity（`agy` CLI & Antigravity 桌面端）**：调用官方 `agy usage --json`（本机 `agy 1.6.5` 实测可用，`total_tokens: 0`，返回各模型组的 `5h` 与 `weekly` 剩余比例与重置时间；桌面端与 `agy` 共享同一 Google 账号额度，复用同一结果）。
  2. **Codex（`codex`）**：通过官方内置 `codex app-server --stdio` 短生命周期 JSON-RPC 进程依次发送 `initialize` → `account/rateLimits/read` → 优雅退出（本机 `codex 0.180.0` `generate-json-schema` 实测 v2 Schema 包含 `RateLimitSnapshot` 的 `primary` / `secondary` 窗口 `usedPercent`、`windowDurationMins`、`resetsAt` 与 `planType` / `credits`）。
  3. **Grok CLI（`grok`）**：尝试调用 `grok usage --json`，做**优雅降级**（本机 `grok 1.0.122` 实测在无后台 leader 服务或当前版本下返回 `Error: 'grok usage' can't show your plan's usage here yet`；遇到此类非 JSON / 暂不可用输出时静默降级为 `unsupported`，不弹报错红条；未来版本或 leader 就绪返回 JSON 时自动生效）。
- **明确不做**：
  - 不接入 ACP（标准 ACP 稳定规范仅支持消耗 Token 的单轮用量，`quota/status` 仍为 RFD 预览且需外部适配器）。
  - 不调用 Claude 私有 `api.anthropic.com/api/oauth/usage`（易触发 429 限流），也不通过 PTY 模拟按键抓取 `/usage`。
  - 不做 OpenCode / Claude 本地历史 JSONL 日志统计（与「官方剩余额度」语义不同）。
- **界面呈现**：
  - 在 Agent 详情页头部下方（或行内紧凑位置）与左侧 Agent 列表项中，以**一行紧凑进度条 / 剩余百分比**（如 `5h 100% · 周 49%`）克制展示，附悬停 Tooltip 展示完整分组、窗口与重置时间及手动刷新按钮。
  - **加载策略**：应用启动后对已安装且受支持的 Agent **懒加载一次**（带 60 秒内存缓存、去重并发请求），**零后台定时轮询**；支持用户手动点击刷新。

---

## Tech Stack

- **Core**: Rust `cxc-core`（Edition 2024），`tokio`、`serde`、`serde_json`、`thiserror`
- **Desktop Backend**: Tauri v2 `cxc-desktop/src-tauri`（Edition 2021，注意不可使用 let-chains）
- **Desktop Frontend**: React 19 + TypeScript 5.8 + Tailwind CSS v4 + 自定义语义 Token（`cxc-desktop/src/styles/tokens.css`）

---

## Commands

```bash
# Rust 格式、静态检查与单测
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test -p cxc-core
cargo test -p cxc-desktop

# 前端类型检查与生产构建
cd cxc-desktop && npx tsc --noEmit && npm run build
```

---

## Project Structure

```text
cxc-core/src/usage/
├── mod.rs          # 统一数据结构 AgentUsageSnapshot、路由分发、60s 缓存与超时控制
├── agy.rs          # 调用 `agy usage --json` 并解析 command.data.groups[].buckets[]
├── codex.rs        # 短生命周期 `codex app-server --stdio` JSON-RPC 查 `account/rateLimits/read`
└── grok.rs         # 调用 `grok usage --json`，不支持时静默降级为 Unsupported

cxc-desktop/src-tauri/src/lib.rs
                    # 新增 Tauri 命令 `get_agent_usage(agent, env, force_refresh)`

cxc-desktop/src/
├── lib/types.ts    # 新增 AgentUsageSnapshot / UsageGroup / UsageWindow 类型
├── lib/api.ts      # 新增 api.getAgentUsage(...)
├── lib/mock.ts     # 浏览器预览用模拟额度数据
├── lib/i18n.ts     # 中英文案（5h / 周、重置时间、刷新额度、未登录等）
└── components/agents/
    ├── UsageBar.tsx # 紧凑单行额度条与悬停详情 Tooltip
    └── AgentPage.tsx# 懒加载一次 + 侧栏/头部紧凑展示 + 手动刷新
```

---

## Code Style & Data Contract

### 统一数据模型（`cxc-core/src/usage/mod.rs`）

```rust
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum UsageAvailability {
    /// 成功拉取到官方实时额度
    Available,
    /// CLI 存在但用户未官方登录
    NotLoggedIn,
    /// 该 Agent 或当前 CLI 版本不支持非交互额度查询（静默不报错）
    Unsupported,
    /// 临时失败（超时、网络错误、子进程异常）
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UsageWindow {
    /// 窗口标识：如 "5h"、"weekly"、"primary"、"secondary"
    pub window: String,
    /// 展示标签：如 "5h"、"周"
    pub label: String,
    /// 剩余百分比（0.0 ~ 100.0，统一口径为「剩余」而非「已用」）
    pub remaining_percent: f64,
    /// 可选重置时间（RFC3339）
    pub resets_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UsageGroup {
    /// 分组名（如 "Gemini Models"、"Claude and GPT models"、"Codex"）
    pub name: String,
    pub windows: Vec<UsageWindow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AgentUsageSnapshot {
    pub agent: AgentKind,
    pub env: Env,
    pub availability: UsageAvailability,
    /// 套餐等级（如 "plus"、"pro"），未知时为 None
    pub plan: Option<String>,
    pub groups: Vec<UsageGroup>,
    /// 仅在 availability == Error 时填充简短原因
    pub error: Option<String>,
    /// 拉取时间戳（RFC3339）
    pub fetched_at: String,
}
```

### 关键实现约束
- **跨环境执行**：Windows 宿主机查询 `Env::Wsl` 下的 `agy` / `codex` / `grok` 时，复用 `cxc-core` 既有 WSL 命令调用通道（`wsl.exe -d <distro> -- ...`），并隐藏 Windows 控制台黑框（`CREATE_NO_WINDOW`）。
- **子进程超时与清理**：每次单次查询硬超时 **8 秒**；超时或读取到目标 JSON-RPC 响应后立即终止子进程，防止孤儿进程驻留。
- **Antigravity 共享去重**：`AgentKind::Agy` 与 `AgentKind::Antigravity` 在同一 `Env` 下共享缓存键，避免重复调用两次 `agy usage --json`。
- **样式规范**：沿用精密仪器冷中性 Token，最小字号 `12px`，`tabular-nums`，零 `transition-all`、零彩色霓虹条（进度条仅用主色或语义状态色 `status-ok` / `status-warn` / `status-danger` 区分余量高低：>30% 正常、`10%~30%` 警告、`<10%` 危险）。

---

## Testing Strategy

- **Rust 单元测试（`cxc-core/src/usage/`）**：
  - 使用真实脱敏 JSON 样本覆盖 `agy` 解析（多 group、`5h`/`weekly` 浮点 `remaining_fraction` 换算、`reset_time` 缺失容错、`status != SUCCESS` 处理）。
  - 覆盖 `codex` JSON-RPC 响应解析（`usedPercent` → `100.0 - usedPercent`、`windowDurationMins` 映射为 `5h`/`weekly`、`planType`、未登录 / API Key 模式无订阅额度时的降级）。
  - 覆盖 `grok` 非 JSON 错误信息（`can't show your plan's usage here yet`）静默归类为 `Unsupported`，以及未来 JSON 输出的解析路径。
  - 覆盖 60s 内存缓存命中、`force_refresh = true` 绕过缓存、以及 `agy` 与 `antigravity` 共享缓存键。
  - 单元测试严禁触发真实网络或外部 CLI 子进程。
- **前端校验**：`npx tsc --noEmit && npm run build`，并结合 `mock.ts` 在浏览器检查浅/深色下侧栏与头部紧凑进度条的对齐与截断表现。

---

## Boundaries

- **Always do**:
  - 仅调用官方 CLI / 内置 JSON-RPC，零 Token 消耗。
  - 统一将所有窗口折算为「剩余百分比（0–100%）」展示，避免不同 Agent「已用 vs 剩余」口径混乱。
  - 子进程带硬超时（8s）且退出时回收，Windows 下设置 `CREATE_NO_WINDOW`。
  - 任何敏感字段（token、email、account id）不得写入日志或暴露给前端。
- **Ask first**:
  - 引入新的第三方 Rust crate 或前端依赖。
  - 未来若要扩展支持 Claude（待官方开放稳定 CLI/ACP `quota/status`）或 OpenCode。
- **Never do**:
  - 绝不后台定时轮询（如 `setInterval` 自动刷额度）。
  - 绝不读取 `~/.claude/.credentials.json` 调 Anthropic 私有 `/api/oauth/usage` 或通过 PTY 爬 TUI。
  - 绝不将额度快照写入 `config.json` 或上传至 GitHub Gist。

---

## Success Criteria

1. 在已官方登录的 Antigravity 环境下，打开 CXC 后 `Antigravity` / `Antigravity CLI` 自动懒加载一次并展示准确的分组剩余百分比（与 `agy usage --json` 输出一致）及重置时间，且 `agy` 与桌面端共享一次查询。
2. 在已官方登录 ChatGPT 的 Codex 环境下，通过 `codex app-server --stdio` 零 Token 获取 `account/rateLimits/read` 并准确展示 5h / 周剩余百分比与重置时间，进程在响应后立即退出无残留。
3. 在 Grok `1.0.122` 不支持非交互额度输出时，界面保持干净、不出现任何错误提示或红条；Claude Code / Claude Desktop / OpenCode 不发起无意义子进程调用。
4. 60 秒内重复切换同一 Agent 命中缓存不重复启动子进程；点击手动刷新可强制重新拉取。
5. `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test -p cxc-core`、`cargo test -p cxc-desktop`、`npx tsc --noEmit && npm run build` 全部通过。

---

## Out of Scope (Deferred — V2 Backlog)

- **Claude Code / Claude Desktop 实时剩余额度**：待 Anthropic 官方提供非交互 CLI 或稳定版 ACP `quota/status`（且无严格 429 限制）后再接入。
- **OpenCode Go 实时剩余额度**：待 OpenCode CLI 官方提供非交互额度查询命令后再接入。
- **历史 Token / 费用折线图与多账号对比看板**：与 CXC 极简定位冲突，不纳入规划。

---

## Decisions (Resolved)

1. **已开启 CXC 转发时仍展示官方额度**：无论该 Agent 当前是否开启 CXC 本地转发，均展示其官方账号剩余额度，方便用户随时判断是否切回官方。
2. **多模型组并行展示**：对于 Antigravity 这类含多模型组的 Agent，在侧栏与详情页头部一行并行展示各组核心余量（如 `Gemini 49% · Claude/GPT 88%`），悬停 Tooltip 展开每组的 `5h` / `周` 窗口明细与重置时间。
