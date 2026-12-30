# Implementation Plan: CXC 本地纯模型转发代理 — V1

Source spec: [`spec/SPEC-local-model-proxy.md`](../spec/SPEC-local-model-proxy.md)  
Source intent: [`docs/intent/local-model-proxy.md`](../docs/intent/local-model-proxy.md)  
Task list: [`tasks/todo.md`](./todo.md)

## Overview

将 CXC 的 Agent 接入机制从“单绑定直写官方配置文件”全面重构为极致干净的本地纯模型转发代理（默认仅监听 `127.0.0.1:52033`）。在 `cxc-core` 内新增轻量同协议 HTTP/SSE 透传代理引擎与 Windows ↔ WSL 互通回环转发桥，升级配置与同步格式至 `v6`，将 6 大 Agent 适配器统一改指本地代理并落实“已接入槽位自动透明重写”，最后重构 Tauri 后台生命周期、动态托盘状态与桌面前端 UI。

## Architecture Decisions

1. **纯代理单模式（零双模式包袱）**：彻底移除旧“直写单一绑定切换”及 `AgyMode::StandaloneGemini`；所有 Agent 统一经由按 `(agent, env)` 隔离的本地路由 `/a/<agent>/<env>/...` 访问上游，真实上游 API Key 仅留存 CXC 配置中。
2. **默认端口 `52033` + 本机 256-bit Token 鉴权**：仅监听 `127.0.0.1:<port>`，端口冲突明确报错；`/health` 免鉴权仅返回 `{ ok, instance_id, port }`，所有 `/a/...` 路由使用常量时间字节比对校验 `cxc_local_<64位hex>`。`proxy` 字段（含 `token`、端口）严禁上传 Gist 同步。
3. **无损同协议透传**：使用 `axum 0.8` + `reqwest 0.12`（启用 `stream`），关闭 `axum` 默认 2MB 请求体限制，显式调用 `.no_gzip().no_brotli().no_deflate().no_zstd()`，禁设总 `timeout`（改为 `connect_timeout(15s)` + `read_timeout(600s)` + `tcp_keepalive(30s)` + `tcp_nodelay(true)`），黑名单剔除 RFC 9110 hop-by-hop 头，仅对顶层 JSON `"model"` 就地替换（保留未知嵌套字段及 `anthropic-beta` 等开放头）。
4. **原子热更新 + 已接入槽位自动透明重写**：内存路由表 `Arc<RwLock<RouteTable>>` 原子切换，不中断在途 SSE 流；当 `AgentSlot.connected == true` 且发生绑定/默认模型/线协议/供应商/Key/同步/端口/Token 变更时，先更新内存路由表，再自动透明重写对应已接入 Agent 的官方配置文件；若写盘失败不静默吞错、不回滚内存路由，并返回告警将状态标为 `Drifted` 供一键重试。
5. **Windows ↔ WSL 双模自适应**：先在 WSL 探测 `http://127.0.0.1:<port>/health` 的 `instance_id`；Mirrored 模式零开销直通；NAT 模式通过 `wsl.exe -d <distro> -- python3 -c ...` stdin/stdout 多路复用帧管道在 WSL 内监听 `127.0.0.1:<port>`（免防火墙、免管理员、兼容 Antigravity 回环约束，宿主退出 EOF 自动清理）。
6. **Gist 同步版本升级 `v5 → v6`**：保留 `LegacyConfigV5` 与 `LegacySyncPayloadV5` 兼容迁移；`AgentSlot.connected` 属本机状态，同步推/拉时不覆写另一台设备的本机接入状态。

## Dependency Graph

```text
Task 1 (config/agent/sync v6)
  ├── Task 2 (proxy core + auth + RouteTable)
  │     ├── Task 3 (streaming forward + catalogs + wiremock E2E)
  │     │     └── Task 4 (ProxySlotView + Codex/Claude adapters)
  │     │           └── Task 5 (OpenCode/Grok adapters)
  │     │                 └── Task 6 (Antigravity/agy + agent.rs + detect.rs)
  │     └── Task 7 (WSL loopback probe & stdio bridge)
  └──────────────────────────┬────────────────────────────┘
                             └── Task 8 (Tauri lifecycle + tray + autostart + commands)
                                   └── Task 9 (frontend types/api/mock/i18n)
                                         ├── Task 10 (AgentPage/BindingRow/BindingDialog)
                                         └── Task 11 (Header/SettingsDialog/App)
                                               └── Task 12 (README sync + final regression)
```

## Task List

### Phase 1: 配置 v6 与本地代理引擎（Foundation）
- [x] Task 1: 配置结构 `v5 → v6` 升级、别名生成与校验、`sync` v6 适配（依赖：无）
- [x] Task 2: 代理核心骨架、路由表热更新与本地 Token 鉴权中间件（依赖：Task 1）
- [x] Task 3: 无损同协议流式转发与 6 Agent 协议模型发现端点（依赖：Task 2）
- [x] Checkpoint 1: `cargo fmt --all -- --check && cargo clippy -p cxc-core --all-targets -- -D warnings && cargo test -p cxc-core`

### Phase 2: 六大 Agent 代理适配器切换
- [x] Task 4: 新增 `ProxySlotView` 契约并实现 Codex & Claude Code 代理适配器（依赖：Task 1, Task 3）
- [ ] Task 5: 实现 OpenCode & Grok CLI 代理适配器（依赖：Task 4）
- [ ] Task 6: 实现 Antigravity & `agy` 共享代理适配器并全面切换 `agent.rs` / `detect.rs` 移除旧直写模式（依赖：Task 4, Task 5）
- [ ] Checkpoint 2: `cargo fmt --all -- --check && cargo clippy -p cxc-core --all-targets -- -D warnings && cargo test -p cxc-core`

### Phase 3: Windows ↔ WSL 互通与 Tauri 桌面后台生命周期
- [ ] Task 7: 实现 Windows ↔ WSL 回环探测与 NAT 模式 stdio 多路复用转发桥（依赖：Task 2）
- [ ] Task 8: 集成 Tauri 后台代理随启停、动态托盘状态、开机自启与新版 Tauri 命令（依赖：Task 6, Task 7）
- [ ] Checkpoint 3: `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test -p cxc-core && cargo build -p cxc-desktop`

### Phase 4: 桌面前端 UI 重构与整体验收
- [ ] Task 9: 更新前端类型契约、API 封装、Mock 与 i18n 文案（依赖：Task 8）
- [ ] Task 10: 重构 Agent 页、路由行与绑定弹窗（依赖：Task 9）
- [ ] Task 11: 新增顶部代理状态栏与设置页本地代理/自启配置（依赖：Task 9）
- [ ] Task 12: 同步 README 文档与全链路最终回归验收（依赖：Task 10, Task 11）
- [ ] Checkpoint 4: 全量格式化、clippy、单测、桌面端 Rust 编译与前端 `tsc` + `npm run build` 全部通过

## Parallelization Opportunities

- **可并行**：Task 7（WSL 桥接）在 Task 2 完成后可与 Task 4/5/6（Agent 适配器）并行推进；Task 10 与 Task 11 在 Task 9 完成后可并行推进。
- **必须串行**：Task 1 → Task 2 → Task 3；Task 4 → Task 5 → Task 6（共享 `AgentAdapter` 契约与 `agent.rs` 切换）。

## Risks and Mitigations

| Risk | Impact | Mitigation |
| :--- | :--- | :--- |
| `axum` 默认 2MB 请求体限制导致多模态请求 `413` | High | 在代理转发路由显式挂载 `DefaultBodyLimit::disable()`，并在 Task 3 用 >2MB 测试用例覆盖 |
| `reqwest` 自动解压或总超时破坏 SSE 流式与思考模型长静默 | High | 显式调用 `.no_gzip().no_brotli().no_deflate().no_zstd()`，禁设总 `timeout`，使用 `connect_timeout(15s)` + `read_timeout(600s)` + `tcp_keepalive(30s)` |
| Codex 对 `http://` 本地代理拒拉 `/models` 且不认 OpenAI 格式 | High | 显式写入 `model_catalog_url` 返回 Codex 原生 `ModelsResponse`（含必填 `base_instructions` 与 reasoning levels）并设 `supports_websockets = false` |
| Claude Code 网关发现丢弃非 Claude 名称或未知别名误判能力 | Medium | 写入 `modelPicker`（含 `behavesAs`），同时支持 `[1m]` 后缀剥离匹配 |
| Antigravity 与 `agy` 共享 `config.json` 互相覆盖或超 32 模型 | Medium | 在 `RouteTable` 与适配器层合并同环境两者启用模型、强制单线协议与 ≤32 条上限提示 |
| 自动透明重写写盘失败导致内存与磁盘状态不一致 | Medium | 保留已更新的内存路由表，返回显式告警并将槽位标为 `Drifted`，UI 提供一键重试 |
| Gist 同步意外上传本机 `proxy.token` 或覆写其他设备 `connected` | High | `SyncPayload` 严格不含 `proxy`，同步合并时保留本机 `AgentSlot.connected` 并编写单测断言 |
| WSL NAT 模式下 `python3` 缺失导致桥接失败 | Low | 状态机返回 `Unavailable` 与可操作中文指引（安装 `python3` 或开启 `networkingMode=mirrored`） |

## Open Questions

无阻塞项——规格第 12 节全部 3 项决策已由用户拍板（默认端口 `52033`、已接入槽位变更自动透明重写、先单独提交文档 Commit）。
