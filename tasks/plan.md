# Implementation Plan: 官方登录 Agent 额度（Usage）轻展示 — V1

Source spec: [`SPEC-agent-usage.md`](../SPEC-agent-usage.md)  
Task list: [`tasks/todo.md`](./todo.md)

## Overview

在 `cxc-core` 中新增纯只读、零 Token 消耗的官方额度查询模块（支持 Antigravity `agy usage --json`、Codex `codex app-server --stdio` JSON-RPC 与 Grok `grok usage --json` 优雅降级），通过单一 Tauri 异步命令暴露给前端，并在 Agent 侧栏与详情页头部以一行紧凑进度条并行展示剩余百分比（打开时懒加载一次、60 秒缓存、手动刷新、零后台轮询）。

## Architecture Decisions

- **直调官方 CLI / 内置 JSON-RPC，不引入 ACP**：避免第三方适配器依赖与消耗 Token 的会话开销。
- **统一剩余百分比模型**：后端统一把 Codex `usedPercent` 转换为 `remaining_percent = 100 - usedPercent`，与 Antigravity `remaining_fraction * 100` 对齐，前端无须关心各家正反向口径差异。
- **进程级缓存与共享去重**：`cxc-core::usage` 维护进程内 60 秒 TTL 内存缓存，`AgentKind::Agy` 与 `AgentKind::Antigravity` 在同一 `Env` 共享缓存键，防止重复启动 `agy`。
- **8 秒硬超时与无黑框执行**：所有子进程通过 `tokio::process::Command` 启动，Windows 下统一设置 `CREATE_NO_WINDOW`，读取目标响应或超时后立即 `kill` 回收。
- **优雅静默降级**：Grok 暂不支持非交互计划额度时归类为 `Unsupported`，Claude / OpenCode 直接返回 `Unsupported`，前端不渲染多余红条或占位噪声。
- **始终展示 + 多组并行**：已开启 CXC 转发时依然展示官方额度；Antigravity 多模型组在一行并行展示（如 `Gemini 49% · Claude/GPT 88%`），悬停看 `5h` 与重置时间。

## Task List

### Phase 1: Rust Core 额度查询引擎
- [x] Task 1: 建立 `cxc-core/src/usage/` 基础模型、缓存、跨环境执行器与 `agy` 适配器
- [x] Task 2: 实现 `codex`（`app-server` JSON-RPC）与 `grok`（优雅降级）适配器及单测

### Checkpoint 1: Rust Core 验证
- [x] `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test -p cxc-core` 全部通过

### Phase 2: Tauri 桥接与前端展示
- [x] Task 3: 注册 Tauri 命令 `get_agent_usage` 并补全前端类型、API、Mock 与 i18n
- [x] Task 4: 实现 `UsageBar` 紧凑进度条并在 `AgentPage` 接入懒加载、侧栏与头部并行展示

### Checkpoint 2: 端到端构建与视觉验收
- [x] Rust 全量检查与单测 + 前端 `tsc --noEmit && npm run build` 全部通过
- [x] 浏览器浅/深色视觉检查（侧栏、头部多组并行展示、悬停 Tooltip 与手动刷新）
- [x] 更新 `SPEC-agent-usage.md` 为 `Status: implemented` 并完成中文 Git 提交

## Risks and Mitigations

| Risk | Impact | Mitigation |
|------|--------|------------|
| `codex app-server --stdio` 输出额外通知行导致解析阻塞 | Med | 按行读取 stdout，匹配目标 JSON-RPC `id` 后立即退出并 `kill` 子进程，外层包 8 秒硬超时 |
| Windows 下启动 `wsl.exe` / `agy.exe` 闪黑框 | Med | 统一封装 `tokio::process::Command` 的 `CREATE_NO_WINDOW`（`0x0800_0000`）辅助函数 |
| `cxc-desktop/src-tauri` 为 Rust Edition 2021 | Low | 桥接代码不使用 Edition 2024 let-chains |
| 侧栏宽度有限导致多组额度挤占 Agent 名称 | Med | 侧栏仅在第二行紧随状态/默认模型或紧凑单行展示极简余量（如 `G 49% · C 88%` 或仅展示头部），确保 Agent 名称零截断 |
