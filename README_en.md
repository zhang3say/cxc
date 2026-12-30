# CXC — Code Cross-Connect

[简体中文](README.md) | English

> A pure local model-forwarding proxy for Codex, Claude Code, Grok CLI, OpenCode, Antigravity CLI (`agy`), and Antigravity Desktop. Bind multiple models from one or many relays and switch models and reasoning effort directly inside each agent with `/model` — zero restarts.

[![Rust Version](https://img.shields.io/badge/rust-1.96%2B-orange)](https://www.rust-lang.org)
[![License: MIT](https://img.shields.io/badge/License-MIT-green)](LICENSE)

![CXC Desktop Preview](docs/images/cxc.webp)

CXC is a desktop app that runs an ultra-clean local model-forwarding proxy for AI coding tools. Real upstream API keys stay strictly inside CXC's local config. All agents connect to `http://127.0.0.1:52033` (configurable) using a local `cxc_local_...` token with zero request logging, zero protocol translation, and lossless SSE streaming pass-through.

## Features

- **Pure local model proxy** — Embedded `axum` engine bound strictly to `127.0.0.1:<port>` (default `52033`, never `0.0.0.0`). `/health` is unauthenticated and returns only `{ ok, instance_id, port }`. Every `/a/<agent>/<env>/...` route enforces constant-time verification of a 256-bit local random token.
- **Lossless same-protocol pass-through** — No protocol translation, no retries, no request logs, and no token/cost analytics. Disables the default 2 MB body limit and automatic decompression, rewrites only the top-level JSON `"model"` field, preserves unknown nested fields and open headers (e.g., `anthropic-beta`), and keeps in-flight SSE streams intact across hot reloads.
- **In-agent `/model` switching** — Bind multiple models from the same or different relays into each `(Agent, Env)` slot under unique aliases (default `<supplier_slug>/<model>`). Changes hot-reload the in-memory route table and transparently rewrite connected agent config files.
- **Agent = tool + environment** — Independent WSL and Windows slots for all six agents:
  - **Codex**: Configures `model_provider = "cxc"`, `supports_websockets = false`, and `model_catalog_url` serving Codex-native model metadata.
  - **Claude Code**: Writes `modelPicker` (with `behavesAs` capability presets) and `CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY = "1"`. Claude Desktop ignores CLI `modelPicker`, so the UI provides one-click copy buttons for the local proxy URL and token.
  - **OpenCode**: Supports all 4 protocols including Google GenAI, dynamically generating `cxc-*` providers (V2 & V1 compatible).
  - **Grok CLI**: Writes `[model_providers.cxc-<proto>]` and `[model."<alias>"]`.
  - **Antigravity Desktop & `agy` CLI**: Share `~/.gemini/config/config.json` with a single wire protocol (`OpenAI Chat` or `Google GenAI`), merging enabled models from both (up to 32 models) with independent disconnect handling.
- **Adaptive Windows ↔ WSL networking** — Probes `http://127.0.0.1:<port>/health` `instance_id` inside WSL. Mirrored mode passes through with zero overhead; NAT mode automatically spawns a lightweight `wsl.exe` stdin/stdout multiplexed loopback forwarder (no firewall or admin privileges required; exits cleanly on EOF).
- **Global relays & multi-account keys** — Store each relay once (base URL, probed protocols, model catalog, remark) with multiple API keys (personal / team / spare). Each route picks a specific account or follows the relay default.
- **Four-protocol probing & connectivity tests** — Probes OpenAI Chat Completions, OpenAI Responses, Anthropic Messages, and Google Gemini (GenAI), with per-model and bulk latency tests.
- **Safe writes & drift recovery** — Preserves a read-only `.cxc-origin.bak` before first takeover, writes `.bak` backups, and commits atomically via unique temp files (`0600` on Unix). If auto-rewrite fails on disk, the in-memory route table stays updated and CXC surfaces explicit warnings and marks the slot drifted for one-click retry.
- **Dynamic tray & autostart** — System tray displays live proxy status and connected slots, with optional login autostart silently in the tray.
- **Gist sync privacy (v6)** — Optional AES-256-GCM encrypted GitHub Gist sync. The local proxy port and `cxc_local_...` token are **never uploaded to Gist**, and per-device `connected` status is never overwritten across machines.

## Screenshots

| Relays | Model routes and tests |
| --- | --- |
| ![Relays](docs/images/suppliers.webp) | ![Model routes and tests](docs/images/binding.webp) |

## Install

Download the installer for your platform from [Releases](https://github.com/zhang3say/cxc/releases).

Existing configs are backed up and migrated automatically on first launch — see [Configuration migration](#configuration-migration).

## Development

```bash
git clone https://github.com/zhang3say/cxc
cd cxc

cd cxc-desktop
npm install

npm run tauri dev
```

Browser preview (built-in mock IPC, no Tauri required):

```bash
cd cxc-desktop
npm run dev
```

## Build and test

```bash
# Core unit tests (including wiremock E2E proxy & WSL multiplexer tests)
cargo test -p cxc-core

# Desktop unit tests and static checks
cargo test -p cxc-desktop
cargo clippy --all-targets -- -D warnings
cargo fmt --all -- --check

# Frontend type check and build
cd cxc-desktop
npx tsc --noEmit
npm run build

# Package locally
npm run tauri build
```

Installers are written to `cxc-desktop/src-tauri/target/release/bundle/`.

## Automated packaging

Pushing a `cxc-desktop-v*` tag triggers [`.github/workflows/desktop-release.yml`](.github/workflows/desktop-release.yml), which builds installers on macOS (arm64 / x64) and Windows and opens a **draft** release for review.

```bash
git tag cxc-desktop-v1.0.1
git push origin cxc-desktop-v1.0.1
```

## Configuration

CXC keeps its own config in the system config directory:

- Linux / WSL: `~/.config/cxc/config.yaml`
- Windows: `%APPDATA%\cxc\config.yaml`

When connected, CXC updates the following official config files (only the local proxy URL and masked/local token are written — never real upstream API keys):

| Tool | WSL / Linux | Windows |
|---|---|---|
| Codex | `~/.codex/config.toml` + `auth.json` | `%USERPROFILE%\.codex\config.toml` + `auth.json` |
| Claude Code | `~/.claude/settings.json` | `%USERPROFILE%\.claude\settings.json` |
| Grok CLI | `~/.grok/config.toml` | `%USERPROFILE%\.grok\config.toml` |
| OpenCode | `~/.config/opencode/opencode.json(c)` | `%USERPROFILE%\.config\opencode\opencode.json(c)` |
| Antigravity CLI (`agy`) | `~/.gemini/antigravity-cli/settings.json` + shared `~/.gemini/config/config.json` | `%USERPROFILE%\.gemini\antigravity-cli\settings.json` + shared `~/.gemini/config/config.json` |
| Antigravity Desktop | `~/.gemini/config/config.json` | `%USERPROFILE%\.gemini\config\config.json` (WSL side takes effect when linked to WSL) |

### Configuration migration

The current configuration schema is **v6** (automatically migrates from v1–v5). Before upgrading or overwriting any file, CXC creates a `config.yaml.backup.<timestamp>` backup (`0600` on Unix):

- Upgrading from `v5`: initializes `proxy.port = 52033` and a random `cxc_local_...` token, ignores removed legacy fields, maps `active` → `default_binding_id`, sets `connected = false`, and assigns unique `<supplier_slug>/<model>` aliases.
- Gist sync v6 reads legacy `v5` payloads cleanly and strictly omits the `proxy` object.

## Architecture

- **Core (`cxc-core`)** — Tokio + Axum 0.8 + Reqwest 0.12 (stream): embedded local proxy, atomic hot-reloadable route table, Windows ↔ WSL multiplexed bridge, 6 agent adapters, and Gist sync.
- **Desktop shell (`cxc-desktop/src-tauri`)** — Tauri 2, dynamic tray status, and `tauri-plugin-autostart` for silent login startup.
- **Frontend (`cxc-desktop/src`)** — React 19 + TypeScript + Vite 7 + Tailwind CSS 4 + Radix UI.
- **Format-preserving AST edits** — Codex / Grok TOML files are edited with `toml_edit` to preserve formatting and comments.

## License

MIT
