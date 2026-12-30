# CXC — Code Cross-Connect

简体中文 | [English](README_en.md)

> 为 Codex、Claude Code、Grok CLI、OpenCode、Antigravity CLI (`agy`) 与 Antigravity 桌面端提供本地纯模型转发代理。一次绑定多家中转站模型，直接在各 Agent 内敲 `/model` 免重启切换模型与推理档位。

[![Rust Version](https://img.shields.io/badge/rust-1.96%2B-orange)](https://www.rust-lang.org)
[![License: MIT](https://img.shields.io/badge/License-MIT-green)](LICENSE)

![CXC Desktop Preview](docs/images/cxc.webp)

CXC 是一个面向 AI 编程工具的本地纯模型转发代理桌面应用。所有真实上游 API Key 仅留存 CXC 本机配置中；各 Agent 统一指向本机回环地址 `http://127.0.0.1:52033`（端口可配置），使用 `cxc_local_...` 本机随机 Token 鉴权，零日志、零协议转换、无损 SSE 流式透传。

## 功能特性

- **纯模型转发代理** — 内嵌 `axum` 本地代理引擎，仅监听 `127.0.0.1:<port>`（默认 `52033`），严禁绑定 `0.0.0.0`；`/health` 免鉴权仅返回 `{ ok, instance_id, port }`，所有 `/a/<agent>/<env>/...` 路由强制校验 256-bit 本机随机 Token（常量时间比对）。
- **无损同协议流式透传** — 不做跨协议转换、不重试、不记请求日志、不做 Token 计费统计。显式关闭请求体 2MB 限制与自动解压，仅就地替换顶层 JSON `"model"` 字段，完整保留未知嵌套字段与 `anthropic-beta` 等开放头部，不中断在途 SSE 流。
- **Agent 内直接 `/model` 切换** — 支持将同一或不同中转站的多个模型绑定到同一 `(Agent, Env)` 槽位，暴露唯一别名（默认 `<supplier_slug>/<model>`），热更新内存路由表，已接入槽位自动透明重写配置文件。
- **Agent = 工具 + 环境** — Codex、Claude Code、Grok CLI、OpenCode、`agy` CLI 与 Antigravity 桌面端在 WSL 与 Windows 下独立管理：
  - **Codex**：写入 `model_provider = "cxc"`、`supports_websockets = false` 与 `model_catalog_url`，返回 Codex 原生模型目录。
  - **Claude Code**：写入 `modelPicker`（含 `behavesAs` 能力继承）与 `CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY = "1"`；Claude Desktop 忽略 CLI `modelPicker`，界面提供一键复制本地代理 URL 与 Token。
  - **OpenCode**：支持全部 4 种协议（含 Google GenAI），按实际启用路由动态生成 `cxc-*` provider（兼容 V2 / V1）。
  - **Grok CLI**：写入 `[model_providers.cxc-<proto>]` 与 `[model."<alias>"]`。
  - **Antigravity 桌面端 & `agy` CLI**：共享 `~/.gemini/config/config.json` 本地代理网关，统一单一线协议（`OpenAI Chat` 或 `Google GenAI`），自动合并两者启用模型（上限 32 个），支持独立断开不误删另一方。
- **Windows ↔ WSL 双模自适应** — 自动探测 WSL 内 `http://127.0.0.1:<port>/health` 的 `instance_id`；Mirrored 模式零开销直通，NAT 模式自动拉起轻量 `wsl.exe` stdin/stdout 多路复用回环转发桥（免防火墙、免管理员，宿主退出自动回收）。
- **全球中转站与多账号** — 一个端点只存一份（Base URL、协议集合、模型目录、备注），支持保存多个 API Key（个人 / 团队 / 备用），每条模型路由可独立指定账号或跟随默认账号。
- **四协议探测与连通性测试** — 分别探测 OpenAI Chat Completions、OpenAI Responses、Anthropic Messages 与 Google Gemini (GenAI)，并支持单模型与批量连通性测试。
- **安全写入与漂移恢复** — 首次接入前保存只读 `.cxc-origin.bak`，每次写入生成 `.bak` 并通过唯一临时文件（Unix `0600`）原子落盘；自动透明重写若写盘失败，保留已更新内存路由并弹出告警、标为漂移供一键重试。
- **后台驻托盘与开机自启** — 动态展示托盘代理运行状态与已接入槽位，支持开机静默驻留托盘自启。
- **隐私边界与 Gist 云同步 (v6)** — 可选 AES-256-GCM 加密的 GitHub Gist 同步；本机代理端口与 `cxc_local_...` Token **严禁上传 Gist**，各设备的 `connected` 本机接入状态互不覆盖。

## 界面预览

| 中转站管理 | 模型路由与测试 |
| --- | --- |
| ![中转站管理](docs/images/suppliers.webp) | ![模型路由与测试](docs/images/binding.webp) |

## 安装

从 [Releases](https://github.com/zhang3say/cxc/releases) 下载对应平台的安装包。

首次启动会自动备份并迁移旧版配置，详见下方「配置迁移」。

## 开发

```bash
git clone https://github.com/zhang3say/cxc
cd cxc

# 前端依赖
cd cxc-desktop
npm install

# 启动桌面端开发环境
npm run tauri dev
```

浏览器预览（内置 mock IPC，不依赖 Tauri）：

```bash
cd cxc-desktop
npm run dev
```

## 构建与测试

```bash
# 核心单元测试（含 wiremock 端到端代理与 WSL 多路复用测试）
cargo test -p cxc-core

# 桌面端单元测试与静态检查
cargo test -p cxc-desktop
cargo clippy --all-targets -- -D warnings
cargo fmt --all -- --check

# 前端类型检查与构建
cd cxc-desktop
npx tsc --noEmit
npm run build

# 本地打包
npm run tauri build
```

安装包输出在 `cxc-desktop/src-tauri/target/release/bundle/`。

## 自动打包

推送 `cxc-desktop-v*` 形式的标签会触发 [`.github/workflows/desktop-release.yml`](.github/workflows/desktop-release.yml)，在 macOS（arm64 / x64）与 Windows 上构建安装包，并创建一个**草稿** Release 供人工确认后发布。

```bash
git tag cxc-desktop-v1.0.1
git push origin cxc-desktop-v1.0.1
```

## 配置文件

CXC 自身的配置存放在系统配置目录：

- Linux / WSL：`~/.config/cxc/config.yaml`
- Windows：`%APPDATA%\cxc\config.yaml`

接入本地代理时，会更新以下官方配置文件（仅写入本机代理 URL 与本机随机 Token，绝不含真实上游 API Key）：

| 工具 | WSL / Linux | Windows |
|---|---|---|
| Codex | `~/.codex/config.toml` + `auth.json` | `%USERPROFILE%\.codex\config.toml` + `auth.json` |
| Claude Code | `~/.claude/settings.json` | `%USERPROFILE%\.claude\settings.json` |
| Grok CLI | `~/.grok/config.toml` | `%USERPROFILE%\.grok\config.toml` |
| OpenCode | `~/.config/opencode/opencode.json(c)` | `%USERPROFILE%\.config\opencode\opencode.json(c)` |
| Antigravity CLI (`agy`) | `~/.gemini/antigravity-cli/settings.json` + 共享 `~/.gemini/config/config.json` | `%USERPROFILE%\.gemini\antigravity-cli\settings.json` + 共享 `~/.gemini/config/config.json` |
| Antigravity 桌面端 | `~/.gemini/config/config.json` | `%USERPROFILE%\.gemini\config\config.json`（已连 WSL 时以 WSL 侧为准） |

### 配置迁移

当前配置格式为 **v6**（兼容从 v1–v5 自动升级）。升级或覆盖任何已有文件前都会先备份为 `config.yaml.backup.<时间戳>`（Unix `0600`）：

- 从 `v5` 升级时：自动生成 `proxy.port = 52033` 与随机 `cxc_local_...` Token，静默忽略已移除的旧字段，将 `active` 转为 `default_binding_id`、`connected = false`，并为每条绑定生成唯一合法的 `<supplier_slug>/<model>` 别名。
- 同步载荷（Gist v6）兼容读取旧 `v5` 载荷，且严格剔除 `proxy` 字段。

## 系统架构

- **核心层（`cxc-core`）** — Tokio + Axum 0.8 + Reqwest 0.12（stream），内置本地代理引擎、路由表原子热更新、Windows ↔ WSL 多路复用桥、6 Agent 适配器与 Gist 同步。
- **桌面壳（`cxc-desktop/src-tauri`）** — Tauri 2 + 动态托盘状态 + `tauri-plugin-autostart` 开机静默驻托盘。
- **前端（`cxc-desktop/src`）** — React 19 + TypeScript + Vite 7 + Tailwind CSS 4 + Radix UI。
- **保留格式的 AST 修改** — Codex / Grok 的 TOML 使用 `toml_edit` 修改，保留原有格式与注释。

## 许可证

MIT
