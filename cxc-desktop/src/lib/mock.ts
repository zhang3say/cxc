import type {
  AgentConfig,
  AgentConfigInput,
  AgentKind,
  AgentSlotOptionsInput,
  AgentUsageSnapshot,
  ApplyPreview,
  ClaudeModels,
  Config,
  DetectedAgent,
  Env,
  GrokWebSearch,
  MergeReport,
  ModelTestOutcome,
  ProbeReport,
  Protocol,
  ProxyStatusSnapshot,
  RouteOverrideInput,
  Supplier,
  SupplierBinding,
  SupplierBindingInput,
  SupplierInput,
  SupplierKey,
  SupplierKeyInput,
  SupplierModelDefaultsInput,
  SyncConfig,
} from "./types";
import {
  AGENT_KINDS,
  CAPABILITIES,
  DEFAULT_PROXY_PORT,
  ENVS,
  agentProxyUrl,
  defaultAlias,
  effectiveKey,
  expandSlotRoutes,
  isModelCompatibleWithSlot,
  maskToken,
  resolveAntigravityWireProtocol,
  supplierCompatibleProtocols,
  validateAlias,
} from "./types";

function mockDefaultDir(kind: AgentKind, env: Env): string {
  if (env === "windows") {
    switch (kind) {
      case "opencode":
        return "C:\\Users\\leezi\\.config\\opencode";
      case "agy":
        return "C:\\Users\\leezi\\.gemini\\antigravity-cli";
      case "antigravity":
        return "C:\\Users\\leezi\\.gemini\\config";
      default:
        return `C:\\Users\\leezi\\.${kind}`;
    }
  }
  switch (kind) {
    case "opencode":
      return "/home/leezi/.config/opencode";
    case "agy":
      return "/home/leezi/.gemini/antigravity-cli";
    case "antigravity":
      return "/home/leezi/.gemini/config";
    default:
      return `/home/leezi/.${kind}`;
  }
}

const STORAGE_KEY = "cxc-mock-config-v6";
const AUTOSTART_KEY = "cxc-mock-autostart";

function generateMockToken(): string {
  return (
    "cxc_local_" +
    Array.from({ length: 32 }, () =>
      Math.floor(Math.random() * 256)
        .toString(16)
        .padStart(2, "0"),
    ).join("")
  );
}

function seed(): Config {
  return {
    version: 6,
    proxy: {
      port: DEFAULT_PROXY_PORT,
      token: generateMockToken(),
      auto_start_wsl_bridge: true,
    },
    suppliers: [
      {
        id: "a1b2c3d4e5f60718",
        name: "openrouter",
        base_url: "https://openrouter.ai/api/v1",
        keys: [
          {
            id: "key-or-1",
            name: "个人",
            api_key: "sk-or-v1-demo",
          },
          {
            id: "key-or-2",
            name: "团队",
            api_key: "sk-or-v1-team",
            remark: "团队额度",
          },
        ],
        default_key_id: "key-or-1",
        protocols: ["chat_completions", "responses", "messages", "genai"],
        remark: "主力中转，覆盖 Claude 与通用模型",
        last_probe: new Date().toISOString(),
        models: [
          {
            model: "anthropic/claude-sonnet-4.5",
            protocols: ["chat_completions", "messages"],
            last_test: new Date().toISOString(),
            latency_ms: 820,
            last_ok: true,
          },
          {
            model: "openai/gpt-5",
            protocols: ["chat_completions", "responses"],
            last_test: new Date().toISOString(),
            latency_ms: 640,
            last_ok: true,
          },
          {
            model: "x-ai/grok-4.5",
            protocols: ["chat_completions"],
            last_test: new Date().toISOString(),
            latency_ms: 520,
            last_ok: true,
          },
          {
            model: "gemini-4-neon",
            protocols: ["chat_completions", "genai"],
            last_test: new Date().toISOString(),
            latency_ms: 480,
            last_ok: true,
          },
          {
            model: "legacy/retired-model",
            protocols: ["chat_completions"],
            last_test: new Date().toISOString(),
            latency_ms: 999,
            last_ok: false,
            last_error: "HTTP 404: model not found",
          },
        ],
      },
      {
        id: "b2c3d4e5f6071829",
        name: "codex-relay",
        base_url: "https://codex.example.com/v1",
        keys: [{ id: "key-codex-1", name: "默认", api_key: "sk-codex-demo" }],
        default_key_id: "key-codex-1",
        protocols: ["responses"],
        remark: "Codex 专用 Responses 端点",
        last_probe: new Date().toISOString(),
        models: [
          {
            model: "gpt-5",
            protocols: ["responses", "chat_completions"],
            last_test: new Date().toISOString(),
            latency_ms: 410,
            last_ok: true,
          },
          {
            model: "gpt-5-mini",
            protocols: ["responses"],
            latency_ms: 380,
            last_ok: true,
          },
        ],
      },
      {
        id: "c3d4e5f60718293a",
        name: "anthropic-direct",
        base_url: "https://api.anthropic.com",
        keys: [{ id: "key-ant-1", name: "默认", api_key: "sk-ant-demo" }],
        default_key_id: "key-ant-1",
        protocols: ["messages"],
        remark: "官方 Anthropic 端点",
        last_probe: new Date().toISOString(),
        models: [
          {
            model: "claude-sonnet-4-5",
            protocols: ["messages"],
            last_test: new Date().toISOString(),
            latency_ms: 950,
            last_ok: true,
          },
          {
            model: "claude-haiku-4-5",
            protocols: ["messages"],
            latency_ms: 520,
            last_ok: true,
          },
        ],
      },
    ],
    agents: {
      codex: {
        wsl: {
          connected: true,
          default_binding_id: "bind-codex-1",
          bindings: [
            {
              id: "bind-codex-1",
              supplier_id: "b2c3d4e5f6071829",
              protocol: "responses",
              model: "gpt-5",
              alias: "codex-relay/gpt-5",
              enabled: true,
              reasoning_effort: "high",
              plan_reasoning_effort: "xhigh",
              context_length: "200k",
              compact_ratio: 80,
            },
            {
              id: "bind-codex-2",
              supplier_id: "a1b2c3d4e5f60718",
              protocol: "responses",
              model: "openai/gpt-5",
              alias: "openrouter/gpt-5",
              enabled: true,
              reasoning_effort: "medium",
            },
          ],
        },
        windows: {
          connected: false,
          default_binding_id: "bind-codex-3",
          bindings: [
            {
              id: "bind-codex-3",
              supplier_id: "b2c3d4e5f6071829",
              protocol: "responses",
              model: "gpt-5-mini",
              alias: "codex-relay/gpt-5-mini",
              enabled: true,
              reasoning_effort: "medium",
              context_length: "200k",
              compact_ratio: 80,
            },
          ],
        },
      },
      claude: {
        wsl: {
          connected: true,
          default_binding_id: "bind-claude-1",
          bindings: [
            {
              id: "bind-claude-1",
              supplier_id: "c3d4e5f60718293a",
              protocol: "messages",
              model: "claude-sonnet-4-5",
              alias: "anthropic/sonnet-4-5",
              enabled: true,
              reasoning_effort: "high",
              context_length: "1m",
              compact_ratio: 85,
              claude_behaves_as: "claude-sonnet-4-6",
            },
          ],
        },
      },
      claude_desktop: {
        windows: {
          connected: false,
          default_binding_id: "bind-cd-1",
          bindings: [
            {
              id: "bind-cd-1",
              supplier_id: "c3d4e5f60718293a",
              protocol: "messages",
              model: "claude-sonnet-4-5",
              alias: "anthropic/claude-sonnet-4-5",
              enabled: true,
              reasoning_effort: "high",
              context_length: "1m",
              claude_behaves_as: "claude-sonnet-4-6",
            },
          ],
        },
      },
      grok: {
        wsl: {
          connected: false,
          default_binding_id: "bind-grok-1",
          bindings: [
            {
              id: "bind-grok-1",
              supplier_id: "a1b2c3d4e5f60718",
              protocol: "chat_completions",
              model: "x-ai/grok-4.5",
              alias: "openrouter/grok-4.5",
              enabled: true,
              reasoning_effort: "high",
              context_length: "500k",
              compact_ratio: 75,
              grok_web_search: { mode: "follow" },
            },
          ],
        },
      },
      opencode: {
        wsl: {
          connected: false,
          default_binding_id: "bind-opencode-1",
          bindings: [
            {
              id: "bind-opencode-1",
              supplier_id: "a1b2c3d4e5f60718",
              key_id: "key-or-2",
              protocol: "chat_completions",
              model: "openai/gpt-5",
              alias: "openrouter/gpt-5",
              enabled: true,
              reasoning_effort: "medium",
              context_length: "200k",
              compact_ratio: 80,
            },
          ],
        },
      },
      agy: {
        wsl: {
          connected: false,
          default_binding_id: "bind-agy-1",
          antigravity_wire_protocol: "chat_completions",
          bindings: [
            {
              id: "bind-agy-1",
              supplier_id: "a1b2c3d4e5f60718",
              protocol: "chat_completions",
              model: "gemini-4-neon",
              alias: "openrouter/gemini-4-neon",
              enabled: true,
              context_length: "1m",
            },
          ],
        },
      },
      antigravity: {
        windows: {
          connected: false,
          default_binding_id: "bind-ag-app-1",
          antigravity_wire_protocol: "chat_completions",
          bindings: [
            {
              id: "bind-ag-app-1",
              supplier_id: "a1b2c3d4e5f60718",
              protocol: "chat_completions",
              model: "gemini-4-neon",
              alias: "openrouter/gemini-4-neon",
              enabled: true,
              context_length: "1m",
            },
          ],
        },
      },
    },
    migrated_from_v1: true,
  };
}

function load(): Config {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Config;
      if (parsed.version === 6 && parsed.proxy) return parsed;
    }
  } catch {
    // ignore
  }
  const config = seed();
  save(config);
  return config;
}

function save(config: Config) {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(config));
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function id(): string {
  return Array.from({ length: 16 }, () =>
    Math.floor(Math.random() * 256)
      .toString(16)
      .padStart(2, "0"),
  ).join("");
}

function delay(ms = 350) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function agentKey(agent: string): AgentKind {
  return agent as AgentKind;
}

function envKey(env: string): Env {
  return env === "windows" ? "windows" : "wsl";
}

function supplierOf(config: Config, supplierId: string): Supplier {
  const supplier = config.suppliers.find((item) => item.id === supplierId);
  if (!supplier) throw new Error("供应商不存在");
  return supplier;
}

function references(config: Config, supplierId: string): string[] {
  return AGENT_KINDS.filter((kind) =>
    ENVS.some((env) => {
      const slot = config.agents[kind]?.[env];
      return (
        (slot?.bindings ?? []).some((binding) => binding.supplier_id === supplierId) ||
        (slot?.supplier_bindings ?? []).some((binding) => binding.supplier_id === supplierId)
      );
    }),
  );
}

function probeReport(supplier: Supplier): ProbeReport {
  const all: Protocol[] = ["chat_completions", "responses", "messages", "genai"];
  const confirmed = supplier.protocols.length ? supplier.protocols : all;
  const results = all.map((protocol) => ({
    protocol,
    confirmed: confirmed.includes(protocol),
    status: confirmed.includes(protocol) ? 200 : 404,
    reason: confirmed.includes(protocol)
      ? "端点返回了 JSON 响应"
      : "端点返回 404，正文不是 JSON",
  }));
  return {
    added: confirmed.filter((protocol) => !supplier.protocols.includes(protocol)),
    protocols: confirmed,
    results,
  };
}

function normalizeClaudeModels(models?: ClaudeModels): ClaudeModels | undefined {
  if (!models) return undefined;
  const entries = Object.entries(models).filter(
    ([, value]) => typeof value === "string" && value.trim().length > 0,
  );
  return entries.length ? (Object.fromEntries(entries) as ClaudeModels) : undefined;
}

const mockDriftedKeys = new Set<string>(["codex:wsl"]);

function mockProxyStatus(config: Config): ProxyStatusSnapshot {
  return {
    running: true,
    port: config.proxy.port,
    instance_id: "mock-instance-id",
    wsl_bridge: config.proxy.auto_start_wsl_bridge
      ? { kind: "direct_mirrored" }
      : { kind: "unavailable", reason: "已关闭自动桥接" },
    auto_start_wsl_bridge: config.proxy.auto_start_wsl_bridge,
  };
}

function normalizeWebSearch(policy?: GrokWebSearch): GrokWebSearch | undefined {
  if (!policy) return undefined;
  if (policy.mode === "model" && !policy.model.trim()) return undefined;
  return policy;
}

function reconcileDefault(slot: {
  default_binding_id?: string | null;
  bindings: AgentConfig[];
}) {
  const valid =
    slot.default_binding_id &&
    slot.bindings.some((b) => b.id === slot.default_binding_id && b.enabled);
  if (!valid) {
    slot.default_binding_id = slot.bindings.find((b) => b.enabled)?.id ?? null;
  }
}

function buildConfig(
  config: Config,
  input: AgentConfigInput,
  bindingId: string,
  existingAliases: string[],
): AgentConfig {
  const supplier = supplierOf(config, input.supplier_id);
  if (!supplier.protocols.includes(input.protocol)) {
    throw new Error(`供应商尚未确认支持 ${input.protocol} 协议`);
  }
  const model = input.model.trim();
  if (!model) throw new Error("模型不能为空");

  let alias = input.alias?.trim() || defaultAlias(supplier, model);
  const aliasError = validateAlias(alias);
  if (aliasError) throw new Error(aliasError);
  if (input.alias?.trim()) {
    if (existingAliases.includes(alias)) {
      throw new Error(`模型别名已存在：${alias}`);
    }
  } else if (existingAliases.includes(alias)) {
    let n = 2;
    while (existingAliases.includes(`${alias}-${n}`)) n += 1;
    alias = `${alias}-${n}`;
  }

  return {
    id: bindingId,
    supplier_id: input.supplier_id,
    key_id: input.key_id,
    protocol: input.protocol,
    model,
    alias,
    enabled: input.enabled ?? true,
    reasoning_effort: input.reasoning_effort || undefined,
    supported_reasoning_efforts: input.supported_reasoning_efforts,
    plan_reasoning_effort: input.plan_reasoning_effort || undefined,
    context_length: input.context_length?.trim() || undefined,
    compact_ratio: input.compact_ratio,
    claude_models: normalizeClaudeModels(input.claude_models),
    claude_lock_effort_env: input.claude_lock_effort_env || undefined,
    claude_auth_mode: input.claude_auth_mode || undefined,
    claude_behaves_as: input.claude_behaves_as?.trim() || undefined,
    grok_web_search: normalizeWebSearch(input.grok_web_search),
  };
}

function resolveKeys(
  existing: SupplierKey[],
  inputs: SupplierKeyInput[],
): SupplierKey[] {
  const keys: SupplierKey[] = [];
  for (const input of inputs) {
    const name = input.name.trim();
    if (!name) throw new Error("账号名称不能为空");
    if (keys.some((key) => key.name === name)) {
      throw new Error(`账号名称已存在：${name}`);
    }
    const existingKey = input.id
      ? existing.find((key) => key.id === input.id)
      : undefined;
    const apiKey = input.api_key.trim() || existingKey?.api_key;
    if (!apiKey) throw new Error("API Key 不能为空");
    keys.push({
      id: existingKey?.id ?? `key-${id().slice(0, 8)}`,
      name,
      api_key: apiKey,
      remark: input.remark?.trim() || undefined,
    });
  }
  if (keys.length === 0) throw new Error("中转站至少要有一个账号");
  return keys;
}

function resolveDefaultKeyId(
  keys: SupplierKey[],
  requested?: string,
): string | undefined {
  return keys.find((key) => key.id === requested)?.id ?? keys[0]?.id;
}

const VENDORS = [
  "openai",
  "anthropic",
  "google",
  "meta-llama",
  "mistralai",
  "x-ai",
  "qwen",
  "deepseek",
];
const FAMILIES = [
  "gpt-5",
  "gpt-5-mini",
  "gpt-5-nano",
  "claude-sonnet-4-5",
  "claude-opus-4-5",
  "claude-haiku-4-5",
  "gemini-3.8-flash",
  "gemini-4-argon",
  "llama-4-70b",
  "mistral-large",
  "grok-4.5",
  "qwen-3-coder",
  "deepseek-v4",
];

function modelCatalog(supplier: Supplier): string[] {
  if (supplier.name === "openrouter") {
    const list: string[] = [];
    for (const vendor of VENDORS) {
      for (const family of FAMILIES) {
        list.push(`${vendor}/${family}`);
      }
    }
    list.push("anthropic/claude-sonnet-4.5", "openai/gpt-5", "x-ai/grok-4.5");
    return Array.from(new Set(list)).sort();
  }
  return Array.from(
    new Set(["gpt-5", "gpt-5-mini", "gpt-5-nano", "claude-sonnet-4-5", "grok-4.5"]),
  ).sort();
}

export async function mockInvoke<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  const config = load();
  const payload = args ?? {};

  switch (command) {
    case "get_config":
      return clone(config) as T;

    case "get_envs":
      return ["wsl", "windows"] as T;

    case "get_env_infos":
      return [
        { env: "windows", label: "Windows", host: true },
        { env: "wsl", label: "WSL (Ubuntu)", host: false },
      ] as T;

    case "get_path_env":
      return "/home/leezi/.local/bin:/home/leezi/.grok/bin:/usr/local/bin:/usr/bin:/bin" as T;

    case "get_proxy_status":
      return mockProxyStatus(config) as T;

    case "save_proxy_port": {
      const port = Number(payload.port);
      if (!Number.isInteger(port) || port < 1024 || port > 65535) {
        throw new Error("代理端口必须为 1024–65535 之间的整数");
      }
      config.proxy.port = port;
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "reset_proxy_token": {
      config.proxy.token = generateMockToken();
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "set_wsl_bridge_enabled": {
      config.proxy.auto_start_wsl_bridge = Boolean(payload.enabled);
      save(config);
      return mockProxyStatus(config) as T;
    }

    case "reprobe_wsl_bridge":
      await delay(300);
      return mockProxyStatus(config) as T;

    case "get_autostart_enabled":
      return (localStorage.getItem(AUTOSTART_KEY) === "1") as T;

    case "set_autostart_enabled": {
      const enabled = Boolean(payload.enabled);
      localStorage.setItem(AUTOSTART_KEY, enabled ? "1" : "0");
      return enabled as T;
    }

    case "detect_agents": {
      const detected: DetectedAgent[] = [];
      for (const env of ENVS) {
        for (const kind of AGENT_KINDS) {
          if (kind === "claude_desktop" && env !== "windows") continue;
          const isUninstalled =
            (kind === "claude" && env === "windows") ||
            (kind === "opencode" && env === "windows");
          const dir =
            kind === "claude_desktop"
              ? "C:\\Users\\leezi\\AppData\\Local\\Claude-3p"
              : mockDefaultDir(kind, env);
          const fileName =
            kind === "codex" || kind === "grok"
              ? "config.toml"
              : kind === "opencode"
                ? "opencode.jsonc"
                : kind === "antigravity"
                  ? "config.json"
                  : "settings.json";
          const slot = config.agents[kind]?.[env];
          const isConnected = Boolean(slot?.connected);
          const isDrifted = mockDriftedKeys.has(`${kind}:${env}`) && isConnected;
          const warnings: string[] = [];
          if (kind === "agy" || kind === "antigravity") {
            warnings.push(
              "共享 ~/.gemini/config/config.json 会同时影响 Antigravity 桌面端与 agy CLI",
            );
          }
          detected.push({
            kind,
            env,
            installed: !isUninstalled,
            status: isUninstalled ? "not_found" : "ready",
            binary: isUninstalled
              ? undefined
              : env === "wsl"
                ? `/home/leezi/.local/bin/${kind}`
                : kind === "antigravity"
                  ? "C:\\Users\\leezi\\AppData\\Local\\Programs\\Antigravity\\Antigravity.exe"
                  : kind === "claude_desktop"
                    ? "C:\\Users\\leezi\\AppData\\Local\\Packages\\AnthropicPBC.Claude_fnn82j28hfe8t"
                    : `C:\\Users\\leezi\\AppData\\Local\\bin\\${kind}.exe`,
            version: isUninstalled
              ? undefined
              : kind === "codex"
                ? "codex-cli 0.180.0"
                : kind === "agy"
                  ? "1.6.5"
                  : kind === "grok"
                    ? "grok 1.0.122"
                    : "1.0.0",
            install_source: isUninstalled
              ? undefined
              : kind === "antigravity" || kind === "claude_desktop"
                ? "app_bundle"
                : "native",
            config_dir: dir,
            config_path:
              kind === "claude_desktop"
                ? "HKCU\\SOFTWARE\\Policies\\Claude"
                : `${dir}${env === "windows" ? "\\" : "/"}${fileName}`,
            config_source: "default",
            configured: !isUninstalled,
            managed_state: isDrifted
              ? "drifted"
              : isConnected
                ? "active"
                : "disconnected",
            drift_reason: isDrifted
              ? "model_provider 已变更为 \"other\"（预期 \"cxc\"）"
              : undefined,
            warnings,
          });
        }
      }
      return detected as T;
    }

    case "connect_agent": {
      await delay(200);
      const kind = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const slot = config.agents[kind]?.[env];
      const isShared = kind === "antigravity" || kind === "agy";
      const wire = isShared
        ? resolveAntigravityWireProtocol(config, env)
        : undefined;
      const expanded = expandSlotRoutes(config, kind, env, wire);
      if (!slot || expanded.length === 0) {
        if (isShared && wire) {
          const allRoutes = expandSlotRoutes(config, kind, env);
          if (allRoutes.length > 0) {
            const label = wire === "genai" ? "Google GenAI" : "OpenAI Chat";
            throw new Error(
              `当前共享线协议（${label}）下没有匹配的模型路由（已有 ${allRoutes.length} 条其他协议路由），请切换共享线协议或添加支持 ${label} 的模型`,
            );
          }
        }
        throw new Error("没有已启用的模型绑定，请先添加并启用至少一条模型");
      }
      slot.connected = true;
      reconcileDefault(slot);
      mockDriftedKeys.delete(`${kind}:${env}`);
      save(config);
      return clone(config) as T;
    }

    case "disconnect_agent": {
      await delay(200);
      const kind = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const slot = config.agents[kind]?.[env];
      if (slot) slot.connected = false;
      mockDriftedKeys.delete(`${kind}:${env}`);
      save(config);
      return clone(config) as T;
    }

    case "preview_agent_apply": {
      const kind = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const slot = config.agents[kind]?.[env];
      const isShared = kind === "antigravity" || kind === "agy";
      const wire = isShared
        ? resolveAntigravityWireProtocol(config, env)
        : undefined;
      const enabled = expandSlotRoutes(config, kind, env, wire);
      if (!slot || enabled.length === 0) {
        if (isShared && wire) {
          const allRoutes = expandSlotRoutes(config, kind, env);
          if (allRoutes.length > 0) {
            const label = wire === "genai" ? "Google GenAI" : "OpenAI Chat";
            throw new Error(
              `当前共享线协议（${label}）下没有匹配的模型路由（已有 ${allRoutes.length} 条其他协议路由），请切换共享线协议或添加支持 ${label} 的模型`,
            );
          }
        }
        throw new Error("没有已启用的模型绑定，请先添加并启用至少一条模型");
      }
      const def =
        enabled.find((b) => b.binding_id === slot.default_binding_id) ??
        enabled.find((b) => b.alias === slot.default_alias) ??
        enabled[0];
      const sep = env === "windows" ? "\\" : "/";
      const proxyUrl = agentProxyUrl(
        kind,
        env,
        config.proxy.port,
        slot.antigravity_wire_protocol,
      );
      const preview: ApplyPreview = {
        files: [
          {
            path: `${mockDefaultDir(kind, env)}${sep}${kind === "codex" || kind === "grok" ? "config.toml" : kind === "opencode" ? "opencode.jsonc" : kind === "antigravity" ? "config.json" : "settings.json"}`,
            exists: true,
            changes: [
              { key: "proxy_url", value: proxyUrl },
              { key: "default_model", value: def.alias },
              { key: "models", value: enabled.map((b) => b.alias).join(", ") },
              { key: "local_token", value: maskToken(config.proxy.token) },
            ],
          },
        ],
        notes:
          kind === "agy" || kind === "antigravity"
            ? ["此配置为 Antigravity 桌面端与 agy CLI 共享 ~/.gemini/config/config.json"]
            : ["仅写入 CXC 本机代理地址与脱敏本地 Token，绝不含真实上游 API Key。"],
      };
      return preview as T;
    }

    case "add_supplier": {
      const input = payload.input as SupplierInput;
      if (config.suppliers.some((supplier) => supplier.name === input.name.trim())) {
        throw new Error(`供应商名称已存在：${input.name}`);
      }
      const keys = resolveKeys([], input.keys);
      const supplier: Supplier = {
        id: id(),
        name: input.name.trim(),
        base_url: input.base_url.trim(),
        keys,
        default_key_id: resolveDefaultKeyId(keys, input.default_key_id),
        protocols: input.protocols ?? [],
        remark: input.remark?.trim() || undefined,
        models: [],
      };
      config.suppliers.push(supplier);
      save(config);
      return clone(config) as T;
    }

    case "edit_supplier": {
      const supplier = supplierOf(config, payload.id as string);
      const input = payload.input as SupplierInput;
      const keys = resolveKeys(supplier.keys, input.keys);
      supplier.name = input.name.trim();
      supplier.base_url = input.base_url.trim();
      supplier.keys = keys;
      supplier.default_key_id = resolveDefaultKeyId(keys, input.default_key_id);
      supplier.remark = input.remark?.trim() || undefined;
      if (input.protocols) supplier.protocols = input.protocols;
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "delete_supplier": {
      const supplierId = payload.id as string;
      const refs = references(config, supplierId);
      if (refs.length) {
        throw new Error(`供应商仍被以下 Agent 引用：${refs.join("、")}`);
      }
      config.suppliers = config.suppliers.filter(
        (supplier) => supplier.id !== supplierId,
      );
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "probe_supplier": {
      await delay(700);
      const supplier = supplierOf(config, payload.id as string);
      const report = probeReport(supplier);
      supplier.protocols = report.protocols;
      supplier.last_probe = new Date().toISOString();
      save(config);
      return { config: clone(config), report } as T;
    }

    case "fetch_supplier_models": {
      await delay(500);
      const supplier = supplierOf(config, payload.id as string);
      const models = modelCatalog(supplier);
      const previous = supplier.models;
      supplier.models = models.map(
        (model) =>
          previous.find((entry) => entry.model === model) ?? {
            model,
            protocols: [],
            enabled: !/image|speech|tts|seedance|embedding|rerank|moderation/i.test(model),
          },
      );
      save(config);
      return { config: clone(config), models, warnings: [] } as T;
    }

    case "set_supplier_model_enabled": {
      const supplier = supplierOf(config, payload.id as string);
      const modelName = (payload.model as string).trim();
      const entry = supplier.models.find((item) => item.model === modelName);
      if (!entry) throw new Error(`模型不存在：${modelName}`);
      entry.enabled = Boolean(payload.enabled);
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "update_supplier_model_defaults": {
      const supplier = supplierOf(config, payload.id as string);
      const modelName = (payload.model as string).trim();
      const input = payload.input as SupplierModelDefaultsInput;
      const entry = supplier.models.find((item) => item.model === modelName);
      if (!entry) throw new Error(`模型不存在：${modelName}`);
      entry.enabled = input.enabled;
      entry.default_protocol = input.default_protocol || undefined;
      entry.reasoning_effort = input.reasoning_effort?.trim() || undefined;
      entry.reasoning_efforts = input.reasoning_efforts;
      entry.context_length = input.context_length?.trim() || undefined;
      entry.compact_ratio = input.compact_ratio;
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "test_supplier_model": {
      await delay(600);
      const supplier = supplierOf(config, payload.id as string);
      const model = payload.model as string;
      const protocol = payload.protocol as Protocol;
      const account = effectiveKey(supplier, payload.keyId as string | undefined);
      if (!account) throw new Error("中转站没有可用账号");
      const ok = !model.toLowerCase().includes("bad");
      const result = {
        ok,
        latency_ms: Math.floor(Math.random() * 260) + 40,
        status: ok ? 200 : 429,
        error: ok ? undefined : "HTTP 429: rate limited",
      };
      let entry = supplier.models.find((item) => item.model === model);
      if (!entry) {
        entry = { model, protocols: [] };
        supplier.models.push(entry);
      }
      entry.last_test = new Date().toISOString();
      entry.latency_ms = result.latency_ms;
      entry.last_ok = ok;
      entry.last_error = result.error;
      entry.tested_key_id = account.id;
      if (ok && !entry.protocols.includes(protocol)) entry.protocols.push(protocol);
      save(config);
      return { config: clone(config), result } as T;
    }

    case "test_supplier_model_all": {
      await delay(500);
      const supplier = supplierOf(config, payload.id as string);
      const model = payload.model as string;
      const protocols = (payload.protocols as Protocol[]) ?? [];
      const account = effectiveKey(supplier, payload.keyId as string | undefined);
      if (!account) throw new Error("中转站没有可用账号");
      const outcomes: ModelTestOutcome[] = protocols.map((protocol) => {
        const ok = !model.toLowerCase().includes("bad");
        return {
          model,
          protocol,
          result: {
            ok,
            latency_ms: Math.floor(Math.random() * 260) + 40,
            status: ok ? 200 : 429,
            error: ok ? undefined : "HTTP 429: rate limited",
          },
        };
      });
      let entry = supplier.models.find((item) => item.model === model);
      if (!entry) {
        entry = { model, protocols: [] };
        supplier.models.push(entry);
      }
      const bestOk = outcomes.find((item) => item.result.ok);
      const chosen = bestOk ?? outcomes[outcomes.length - 1];
      if (chosen) {
        entry.last_test = new Date().toISOString();
        entry.latency_ms = chosen.result.latency_ms;
        entry.last_ok = chosen.result.ok;
        entry.last_error = chosen.result.ok ? undefined : chosen.result.error;
        entry.tested_key_id = account.id;
      }
      for (const item of outcomes) {
        if (item.result.ok && !entry.protocols.includes(item.protocol)) {
          entry.protocols.push(item.protocol);
        }
      }
      save(config);
      return {
        config: clone(config),
        outcomes,
        total: outcomes.length,
        skipped: 0,
        cancelled: false,
      } as T;
    }

    case "test_supplier_models": {
      await delay(800);
      const supplier = supplierOf(config, payload.id as string);
      const account = effectiveKey(supplier, payload.keyId as string | undefined);
      if (!account) throw new Error("中转站没有可用账号");
      const outcomes: ModelTestOutcome[] = [];
      let skipped = 0;
      for (const entry of supplier.models) {
        if (/image|speech|tts|seedance|embedding/i.test(entry.model)) {
          skipped += 1;
          continue;
        }
        const protocol =
          entry.protocols[0] ?? supplier.protocols[0] ?? "chat_completions";
        const ok = !entry.model.toLowerCase().includes("bad");
        const result = {
          ok,
          latency_ms: Math.floor(Math.random() * 260) + 40,
          status: ok ? 200 : 429,
          error: ok ? undefined : "HTTP 429: rate limited",
        };
        entry.last_test = new Date().toISOString();
        entry.latency_ms = result.latency_ms;
        entry.last_ok = ok;
        entry.last_error = result.error;
        entry.tested_key_id = account.id;
        if (ok && !entry.protocols.includes(protocol)) entry.protocols.push(protocol);
        outcomes.push({ model: entry.model, protocol, result });
      }
      save(config);
      return {
        config: clone(config),
        outcomes,
        total: outcomes.length,
        skipped,
        cancelled: false,
      } as T;
    }

    case "cancel_supplier_test":
      return false as T;

    case "probe_model_reasoning": {
      await delay(500);
      const supplier = supplierOf(config, payload.id as string);
      const model = payload.model as string;
      const protocol = payload.protocol as Protocol;
      const supported = ["low", "medium", "high"];
      let entry = supplier.models.find((item) => item.model === model);
      if (!entry) {
        entry = { model, protocols: [] };
        supplier.models.push(entry);
      }
      entry.reasoning_efforts = supported;
      save(config);
      return {
        config: clone(config),
        report: {
          model,
          protocol,
          supported,
          has_reasoning_signal: true,
          strict: true,
          items: supported.map((effort) => ({
            effort,
            ok: true,
            status: 200,
            latency_ms: 180,
            has_reasoning_output: true,
          })),
        },
        warnings: [],
      } as T;
    }

    case "add_binding": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const input = payload.input as AgentConfigInput;
      const setDefault = Boolean(payload.setDefault);
      const supplier = supplierOf(config, input.supplier_id);
      if (agent === "antigravity" || agent === "agy") {
        const wire = resolveAntigravityWireProtocol(config, env);
        const existingSlot = config.agents[agent]?.[env];
        const partnerSlot =
          config.agents[agent === "antigravity" ? "agy" : "antigravity"]?.[env];
        const hasActiveWire = Boolean(
          existingSlot?.antigravity_wire_protocol ||
            partnerSlot?.antigravity_wire_protocol ||
            existingSlot?.bindings.some((b) => b.enabled) ||
            existingSlot?.supplier_bindings?.some((sb) => sb.enabled),
        );
        if (hasActiveWire && input.protocol !== wire) {
          const label = wire === "genai" ? "Google GenAI" : "OpenAI Chat";
          throw new Error(
            `当前共享线协议为 ${label}，不支持绑定 ${input.protocol} 协议；请先切换共享线协议`,
          );
        }
      }
      const modelMeta = supplier.models.find(
        (m) => m.model.trim() === input.model.trim(),
      );
      if (
        modelMeta?.default_protocol &&
        !supplierCompatibleProtocols(config, agent, env, supplier).includes(
          modelMeta.default_protocol,
        )
      ) {
        throw new Error(
          `模型「${input.model.trim()}」已指定默认协议 ${modelMeta.default_protocol}，与当前槽位有效协议不兼容`,
        );
      }
      const slot = config.agents[agent]?.[env] ?? {
        connected: false,
        bindings: [],
      };
      const existingAliases = slot.bindings.map((b) => b.alias);
      const built = buildConfig(
        config,
        input,
        `bind-${id().slice(0, 8)}`,
        existingAliases,
      );
      slot.bindings = [...slot.bindings, built];
      if (built.enabled && (setDefault || !slot.default_binding_id)) {
        slot.default_binding_id = built.id;
      }
      config.agents[agent] = { ...config.agents[agent], [env]: slot };
      if (built.enabled) slot.connected = true;
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "edit_binding": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const bindingId = payload.id as string;
      const input = payload.input as AgentConfigInput;
      const slot = config.agents[agent]?.[env];
      if (!slot) throw new Error("绑定不存在");
      const index = slot.bindings.findIndex((item) => item.id === bindingId);
      if (index < 0) throw new Error("绑定不存在");
      const existingAliases = slot.bindings
        .filter((b) => b.id !== bindingId)
        .map((b) => b.alias);
      slot.bindings[index] = buildConfig(config, input, bindingId, existingAliases);
      reconcileDefault(slot);
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "delete_binding": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const bindingId = payload.id as string;
      const slot = config.agents[agent]?.[env];
      if (!slot) throw new Error("绑定不存在");
      slot.bindings = slot.bindings.filter((item) => item.id !== bindingId);
      reconcileDefault(slot);
      if (expandSlotRoutes(config, agent, env).length === 0) {
        slot.connected = false;
      }
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "set_default_binding": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const bindingId = payload.id as string;
      const slot = config.agents[agent]?.[env];
      const target = slot?.bindings.find((item) => item.id === bindingId);
      if (!slot || !target) throw new Error("绑定不存在");
      if (!target.enabled) throw new Error("该绑定已禁用，无法设为默认模型");
      slot.default_binding_id = bindingId;
      slot.default_alias = null;
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "set_default_route_alias": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const alias = (payload.alias as string).trim();
      const slot = config.agents[agent]?.[env];
      if (!slot) throw new Error("该 Agent 还没有配置");
      const matched = expandSlotRoutes(config, agent, env).find(
        (route) => route.alias === alias,
      );
      if (!matched) throw new Error(`未找到对应的模型路由别名：${alias}`);
      if (matched.from_supplier_binding) {
        slot.default_binding_id = null;
        slot.default_alias = matched.alias;
      } else {
        slot.default_binding_id = matched.binding_id;
        slot.default_alias = null;
      }
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "add_supplier_binding": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const input = payload.input as SupplierBindingInput;
      const supplier = supplierOf(config, input.supplier_id);
      const slot = config.agents[agent]?.[env] ?? {
        connected: false,
        bindings: [],
        supplier_bindings: [],
      };
      const list = slot.supplier_bindings ?? [];
      if (list.some((item) => item.supplier_id === input.supplier_id)) {
        throw new Error(`该 Agent 已绑定中转站：${supplier.name}`);
      }
      const created: SupplierBinding = {
        id: `sb-${id().slice(0, 8)}`,
        supplier_id: input.supplier_id,
        key_id: input.key_id,
        protocol: input.protocol,
        enabled: input.enabled ?? true,
        reasoning_effort: input.reasoning_effort || undefined,
        plan_reasoning_effort: input.plan_reasoning_effort || undefined,
        context_length: input.context_length?.trim() || undefined,
        compact_ratio: input.compact_ratio,
        claude_models: normalizeClaudeModels(input.claude_models),
        claude_lock_effort_env: input.claude_lock_effort_env || undefined,
        claude_auth_mode: input.claude_auth_mode || undefined,
        claude_behaves_as: input.claude_behaves_as?.trim() || undefined,
        grok_web_search: normalizeWebSearch(input.grok_web_search),
        excluded_models: input.excluded_models ?? [],
      };
      slot.supplier_bindings = [...list, created];
      config.agents[agent] = { ...config.agents[agent], [env]: slot };
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "edit_supplier_binding": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const sbId = payload.id as string;
      const input = payload.input as SupplierBindingInput;
      const slot = config.agents[agent]?.[env];
      const list = slot?.supplier_bindings ?? [];
      const index = list.findIndex((item) => item.id === sbId);
      if (!slot || index < 0) throw new Error("绑定不存在");
      list[index] = {
        id: sbId,
        supplier_id: input.supplier_id,
        key_id: input.key_id,
        protocol: input.protocol,
        enabled: input.enabled ?? true,
        reasoning_effort: input.reasoning_effort || undefined,
        plan_reasoning_effort: input.plan_reasoning_effort || undefined,
        context_length: input.context_length?.trim() || undefined,
        compact_ratio: input.compact_ratio,
        claude_models: normalizeClaudeModels(input.claude_models),
        claude_lock_effort_env: input.claude_lock_effort_env || undefined,
        claude_auth_mode: input.claude_auth_mode || undefined,
        claude_behaves_as: input.claude_behaves_as?.trim() || undefined,
        grok_web_search: normalizeWebSearch(input.grok_web_search),
        excluded_models: input.excluded_models ?? [],
      };
      slot.supplier_bindings = list;
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "delete_supplier_binding": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const sbId = payload.id as string;
      const slot = config.agents[agent]?.[env];
      if (!slot) throw new Error("绑定不存在");
      slot.supplier_bindings = (slot.supplier_bindings ?? []).filter(
        (item) => item.id !== sbId,
      );
      reconcileDefault(slot);
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "set_supplier_binding_enabled": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const sbId = payload.id as string;
      const enabled = Boolean(payload.enabled);
      const slot = config.agents[agent]?.[env];
      const target = (slot?.supplier_bindings ?? []).find((item) => item.id === sbId);
      if (!slot || !target) throw new Error("绑定不存在");
      target.enabled = enabled;
      reconcileDefault(slot);
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "toggle_agent_model": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const supplierId = String(payload.supplierId ?? "");
      const model = String(payload.model ?? "").trim();
      const enabled = Boolean(payload.enabled);
      const supplier = supplierOf(config, supplierId);
      const modelMeta = supplier.models.find((m) => m.model.trim() === model);
      let proto: Protocol | undefined;
      if (enabled) {
        const compat = supplierCompatibleProtocols(config, agent, env, supplier);
        if (compat.length === 0) {
          if (agent === "antigravity" || agent === "agy") {
            const wire = resolveAntigravityWireProtocol(config, env);
            const label = wire === "genai" ? "Google GenAI" : "OpenAI Chat";
            throw new Error(
              `当前共享线协议为 ${label}，该中转站协议不兼容；请先切换共享线协议`,
            );
          }
          throw new Error("中转站协议不兼容");
        }
        if (
          modelMeta?.default_protocol &&
          !compat.includes(modelMeta.default_protocol)
        ) {
          throw new Error(
            `模型「${model}」已指定默认协议 ${modelMeta.default_protocol}，与当前槽位有效协议不兼容`,
          );
        }
        proto = modelMeta?.default_protocol ?? compat[0];
      }
      const isSharedWire = agent === "antigravity" || agent === "agy";
      const slot = config.agents[agent]?.[env] ?? {
        connected: false,
        bindings: [],
        supplier_bindings: [],
      };
      const defAlias = defaultAlias(supplier, model);
      const eligible = supplier.models
        .filter((m) => m.enabled !== false && m.model.trim())
        .map((m) => m.model.trim());

      let matchedSingle = false;
      for (const b of slot.bindings) {
        if (
          b.supplier_id === supplierId &&
          b.model.trim() === model &&
          (!b.alias.trim() || b.alias.trim() === defAlias)
        ) {
          b.enabled = enabled;
          if (proto && isSharedWire && b.protocol !== proto) b.protocol = proto;
          matchedSingle = true;
        }
      }

      const sbList = slot.supplier_bindings ?? [];
      const sb = sbList.find((item) => item.supplier_id === supplierId);
      if (enabled && proto) {
        if (sb) {
          if (isSharedWire && sb.protocol !== proto) sb.protocol = proto;
          if (!sb.enabled) {
            sb.enabled = true;
            sb.excluded_models = eligible.filter((m) => m !== model);
          } else {
            sb.excluded_models = (sb.excluded_models ?? []).filter((m) => m !== model);
          }
        } else if (!matchedSingle) {
          sbList.push({
            id: `sb-${id().slice(0, 8)}`,
            supplier_id: supplierId,
            protocol: proto,
            enabled: true,
            excluded_models: eligible.filter((m) => m !== model),
          });
        }
      } else if (sb && sb.enabled) {
        const nextEx = new Set(sb.excluded_models ?? []);
        nextEx.add(model);
        const anyLeft = eligible.some((m) => !nextEx.has(m));
        if (!anyLeft) {
          sb.enabled = false;
          sb.excluded_models = [];
        } else {
          sb.excluded_models = [...nextEx];
        }
      }
      slot.supplier_bindings = sbList;
      config.agents[agent] = { ...config.agents[agent], [env]: slot };
      const routes = expandSlotRoutes(config, agent, env);
      if (
        slot.default_alias &&
        !routes.some((r) => r.alias === slot.default_alias)
      ) {
        slot.default_alias = routes[0]?.from_supplier_binding
          ? routes[0].alias
          : null;
      }
      reconcileDefault(slot);
      if (routes.length > 0 && enabled) {
        slot.connected = true;
      } else if (routes.length === 0) {
        slot.connected = false;
      }
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "set_agent_supplier_models": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const supplierId = String(payload.supplierId ?? "");
      const enabled = Boolean(payload.enabled);
      const supplier = supplierOf(config, supplierId);
      const isSharedWire = agent === "antigravity" || agent === "agy";
      const slot = config.agents[agent]?.[env] ?? {
        connected: false,
        bindings: [],
        supplier_bindings: [],
      };
      const sbList = slot.supplier_bindings ?? [];
      if (!enabled) {
        for (const b of slot.bindings) {
          if (b.supplier_id === supplierId) {
            const defAlias = defaultAlias(supplier, b.model.trim());
            if (!b.alias.trim() || b.alias.trim() === defAlias) {
              b.enabled = false;
            }
          }
        }
        const sb = sbList.find((item) => item.supplier_id === supplierId);
        if (sb) {
          sb.enabled = false;
          sb.excluded_models = [];
        }
      } else {
        const compat = supplierCompatibleProtocols(config, agent, env, supplier);
        if (compat.length === 0) {
          if (isSharedWire) {
            const wire = resolveAntigravityWireProtocol(config, env);
            const label = wire === "genai" ? "Google GenAI" : "OpenAI Chat";
            throw new Error(
              `当前共享线协议为 ${label}，该中转站协议不兼容；请先切换共享线协议`,
            );
          }
          throw new Error("中转站协议不兼容");
        }
        const proto = compat[0];
        const enabledModels = supplier.models.filter(
          (m) => m.enabled !== false && m.model.trim(),
        );
        const incompatible = enabledModels
          .filter(
            (m) => !isModelCompatibleWithSlot(config, agent, env, supplier, m),
          )
          .map((m) => m.model.trim());
        if (
          enabledModels.length > 0 &&
          incompatible.length === enabledModels.length
        ) {
          throw new Error("该中转站下没有与当前协议兼容的已启用模型");
        }
        for (const b of slot.bindings) {
          if (b.supplier_id === supplierId) {
            const name = b.model.trim();
            const defAlias = defaultAlias(supplier, name);
            if (
              (!b.alias.trim() || b.alias.trim() === defAlias) &&
              !incompatible.includes(name)
            ) {
              b.enabled = true;
              if (isSharedWire && b.protocol !== proto) b.protocol = proto;
            }
          }
        }
        const sb = sbList.find((item) => item.supplier_id === supplierId);
        if (sb) {
          if (isSharedWire && sb.protocol !== proto) sb.protocol = proto;
          sb.enabled = true;
          sb.excluded_models = incompatible;
        } else {
          sbList.push({
            id: `sb-${id().slice(0, 8)}`,
            supplier_id: supplierId,
            protocol: proto,
            enabled: true,
            excluded_models: incompatible,
          });
        }
      }
      slot.supplier_bindings = sbList;
      config.agents[agent] = { ...config.agents[agent], [env]: slot };
      reconcileDefault(slot);
      const nextRoutes = expandSlotRoutes(config, agent, env);
      if (nextRoutes.length > 0 && enabled) {
        slot.connected = true;
      } else if (nextRoutes.length === 0) {
        slot.connected = false;
      }
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "set_agent_all_models": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const enabled = Boolean(payload.enabled);
      const isSharedWire = agent === "antigravity" || agent === "agy";
      const slot = config.agents[agent]?.[env] ?? {
        connected: false,
        bindings: [],
        supplier_bindings: [],
      };
      const sbList = slot.supplier_bindings ?? [];
      if (!enabled) {
        for (const sb of sbList) {
          sb.enabled = false;
          sb.excluded_models = [];
        }
        for (const b of slot.bindings) {
          b.enabled = false;
        }
      } else {
        for (const supplier of config.suppliers) {
          const compat = supplierCompatibleProtocols(config, agent, env, supplier);
          if (compat.length === 0) continue;
          const enabledModels = supplier.models.filter(
            (m) => m.enabled !== false && m.model.trim(),
          );
          const incompatible = enabledModels
            .filter(
              (m) => !isModelCompatibleWithSlot(config, agent, env, supplier, m),
            )
            .map((m) => m.model.trim());
          if (
            enabledModels.length === 0 ||
            incompatible.length === enabledModels.length
          ) {
            continue;
          }
          const proto = compat[0];
          for (const b of slot.bindings) {
            if (b.supplier_id === supplier.id) {
              const name = b.model.trim();
              const defAlias = defaultAlias(supplier, name);
              if (
                (!b.alias.trim() || b.alias.trim() === defAlias) &&
                !incompatible.includes(name)
              ) {
                b.enabled = true;
                if (isSharedWire && b.protocol !== proto) b.protocol = proto;
              }
            }
          }
          const sb = sbList.find((item) => item.supplier_id === supplier.id);
          if (sb) {
            if (isSharedWire && sb.protocol !== proto) sb.protocol = proto;
            sb.enabled = true;
            sb.excluded_models = incompatible;
          } else {
            sbList.push({
              id: `sb-${id().slice(0, 8)}`,
              supplier_id: supplier.id,
              protocol: proto,
              enabled: true,
              excluded_models: incompatible,
            });
          }
        }
      }
      slot.supplier_bindings = sbList;
      config.agents[agent] = { ...config.agents[agent], [env]: slot };
      reconcileDefault(slot);
      const nextRoutes = expandSlotRoutes(config, agent, env);
      if (nextRoutes.length > 0 && enabled) {
        slot.connected = true;
      } else if (nextRoutes.length === 0) {
        slot.connected = false;
      }
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "upsert_route_override": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const input = payload.input as RouteOverrideInput;
      const supplier = supplierOf(config, input.supplier_id);
      const caps = CAPABILITIES[agent];
      const slot = config.agents[agent]?.[env] ?? {
        connected: false,
        bindings: [],
        supplier_bindings: [],
      };
      const model = input.model.trim();
      const defAlias = defaultAlias(supplier, model);
      const currentRoutes = expandSlotRoutes(config, agent, env);
      const currentExpanded = currentRoutes.find(
        (r) => r.supplier_id === input.supplier_id && r.real_model === model,
      );
      const effectiveProto =
        input.protocol ??
        currentExpanded?.protocol ??
        supplierCompatibleProtocols(config, agent, env, supplier)[0] ??
        caps.protocols[0];
      if (
        !supplierCompatibleProtocols(config, agent, env, supplier).includes(
          effectiveProto,
        )
      ) {
        throw new Error(`协议 ${effectiveProto} 与当前槽位或中转站不兼容`);
      }
      const finalAlias = input.alias?.trim()
        ? input.alias.trim()
        : defAlias;
      const aliasErr = validateAlias(finalAlias);
      if (aliasErr) throw new Error(aliasErr);

      const idx = slot.bindings.findIndex((b) => {
        if (
          input.binding_id &&
          !input.binding_id.startsWith("supplier:") &&
          b.id === input.binding_id
        ) {
          return true;
        }
        return (
          b.supplier_id === input.supplier_id &&
          b.model.trim() === model &&
          (!b.alias.trim() || b.alias.trim() === defAlias)
        );
      });

      if (idx >= 0) {
        const cur = slot.bindings[idx];
        slot.bindings[idx] = {
          ...cur,
          protocol: effectiveProto,
          alias: finalAlias,
          key_id: input.key_id || undefined,
          enabled: true,
          reasoning_effort: caps.reasoning_effort
            ? input.reasoning_effort || undefined
            : undefined,
          supported_reasoning_efforts: caps.reasoning_effort
            ? (input.supported_reasoning_efforts ?? cur.supported_reasoning_efforts)
            : undefined,
          context_length: caps.context_length
            ? input.context_length?.trim() || undefined
            : undefined,
          compact_ratio: caps.compact_ratio ? input.compact_ratio : undefined,
          claude_behaves_as:
            agent === "claude" || agent === "claude_desktop"
              ? input.claude_behaves_as?.trim() || undefined
              : undefined,
        };
      } else {
        const wasDefault =
          slot.default_alias === (currentExpanded?.alias ?? defAlias) ||
          (!slot.default_binding_id &&
            !slot.default_alias &&
            currentRoutes[0]?.supplier_id === input.supplier_id &&
            currentRoutes[0]?.real_model === model);
        const created: AgentConfig = {
          id: `bind-${id().slice(0, 8)}`,
          supplier_id: input.supplier_id,
          key_id: input.key_id || undefined,
          protocol: effectiveProto,
          model,
          alias: finalAlias,
          enabled: true,
          reasoning_effort: caps.reasoning_effort
            ? input.reasoning_effort || undefined
            : undefined,
          supported_reasoning_efforts: caps.reasoning_effort
            ? input.supported_reasoning_efforts
            : undefined,
          context_length: caps.context_length
            ? input.context_length?.trim() || undefined
            : undefined,
          compact_ratio: caps.compact_ratio ? input.compact_ratio : undefined,
          claude_behaves_as:
            agent === "claude" || agent === "claude_desktop"
              ? input.claude_behaves_as?.trim() || undefined
              : undefined,
        };
        slot.bindings = [...slot.bindings, created];
        if (wasDefault) {
          slot.default_binding_id = created.id;
          slot.default_alias = null;
        }
      }
      config.agents[agent] = { ...config.agents[agent], [env]: slot };
      reconcileDefault(slot);
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "reset_route_override": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const bindingId = String(payload.bindingId ?? "");
      const slot = config.agents[agent]?.[env];
      const binding = slot?.bindings.find((b) => b.id === bindingId);
      if (!slot || !binding) throw new Error("绑定不存在");
      const supplier = supplierOf(config, binding.supplier_id);
      const defAlias = defaultAlias(supplier, binding.model);
      const isCustom = binding.alias.trim() && binding.alias.trim() !== defAlias;
      if (isCustom) {
        binding.key_id = undefined;
        binding.reasoning_effort = undefined;
        binding.context_length = undefined;
        binding.compact_ratio = undefined;
        binding.claude_behaves_as = undefined;
      } else {
        const wasDefault = slot.default_binding_id === bindingId;
        slot.bindings = slot.bindings.filter((b) => b.id !== bindingId);
        const eligible = supplier.models
          .filter((m) => m.enabled !== false && m.model.trim())
          .map((m) => m.model.trim());
        const sbList = slot.supplier_bindings ?? [];
        const sb = sbList.find((item) => item.supplier_id === supplier.id);
        if (sb) {
          if (!sb.enabled) {
            sb.enabled = true;
            sb.excluded_models = eligible.filter((m) => m !== binding.model.trim());
          } else {
            sb.excluded_models = (sb.excluded_models ?? []).filter(
              (m) => m !== binding.model.trim(),
            );
          }
        } else {
          sbList.push({
            id: `sb-${id().slice(0, 8)}`,
            supplier_id: supplier.id,
            protocol: binding.protocol,
            enabled: true,
            excluded_models: eligible.filter((m) => m !== binding.model.trim()),
          });
        }
        slot.supplier_bindings = sbList;
        if (wasDefault) {
          slot.default_binding_id = null;
          slot.default_alias = defAlias;
        }
      }
      reconcileDefault(slot);
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "update_agent_slot_options": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const input = payload.input as AgentSlotOptionsInput;
      const caps = CAPABILITIES[agent];
      const slot = config.agents[agent]?.[env] ?? {
        connected: false,
        bindings: [],
      };
      if (caps.plan_reasoning_effort) {
        slot.plan_reasoning_effort = input.plan_reasoning_effort || undefined;
      }
      if (caps.claude_models) {
        slot.claude_models = normalizeClaudeModels(input.claude_models);
      }
      if (caps.claude_effort_lock) {
        slot.claude_lock_effort_env = input.claude_lock_effort_env || undefined;
      }
      if (caps.claude_auth_mode) {
        slot.claude_auth_mode = input.claude_auth_mode || undefined;
      }
      if (caps.grok_web_search) {
        slot.grok_web_search = normalizeWebSearch(input.grok_web_search);
      }
      config.agents[agent] = { ...config.agents[agent], [env]: slot };
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "set_binding_enabled": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const bindingId = payload.id as string;
      const enabled = Boolean(payload.enabled);
      const slot = config.agents[agent]?.[env];
      const target = slot?.bindings.find((item) => item.id === bindingId);
      if (!slot || !target) throw new Error("绑定不存在");
      target.enabled = enabled;
      reconcileDefault(slot);
      save(config);
      return { config: clone(config), warnings: [] } as T;
    }

    case "set_antigravity_wire_protocol": {
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      const protocol = payload.protocol as Protocol;
      const compatible = new Set(
        config.suppliers
          .filter((s) => s.protocols.includes(protocol))
          .map((s) => s.id),
      );
      const slot = config.agents[agent]?.[env] ?? {
        connected: false,
        bindings: [],
      };
      slot.antigravity_wire_protocol = protocol;
      config.agents[agent] = { ...config.agents[agent], [env]: slot };
      const partner: AgentKind = agent === "antigravity" ? "agy" : "antigravity";
      const partnerSlot = config.agents[partner]?.[env];
      if (partnerSlot) partnerSlot.antigravity_wire_protocol = protocol;

      const warnings: string[] = [];
      for (const target of [agent, partner]) {
        const s = config.agents[target]?.[env];
        if (!s) continue;
        for (const sb of s.supplier_bindings ?? []) {
          if (compatible.has(sb.supplier_id)) sb.protocol = protocol;
        }
        for (const b of s.bindings) {
          if (compatible.has(b.supplier_id)) b.protocol = protocol;
        }
        const matched = expandSlotRoutes(config, target, env, protocol);
        if (matched.length > 0) {
          if (target === agent) s.connected = true;
          mockDriftedKeys.delete(`${target}:${env}`);
        } else {
          const allRoutes = expandSlotRoutes(config, target, env);
          if (s.connected) {
            s.connected = false;
            mockDriftedKeys.delete(`${target}:${env}`);
          }
          if (target === agent && allRoutes.length > 0) {
            const label = protocol === "genai" ? "Google GenAI" : "OpenAI Chat";
            warnings.push(
              `${target === "antigravity" ? "Antigravity" : "Antigravity CLI"}（${env}）当前共享线协议为 ${label}，已有 ${allRoutes.length} 条其他协议路由未生效，暂未接入；请切换共享线协议或选择支持 ${label} 的模型`,
            );
          }
        }
      }
      save(config);
      return { config: clone(config), warnings } as T;
    }

    case "rewrite_agent": {
      await delay(250);
      const agent = agentKey(payload.agent as string);
      const env = envKey(payload.env as string);
      mockDriftedKeys.delete(`${agent}:${env}`);
      return clone(config) as T;
    }

    case "get_sync_config":
      return (config.sync ?? {
        gist_token: "",
        gist_id: "",
        secret_key: undefined,
        last_synced_at: undefined,
      }) as T;

    case "save_sync_config": {
      config.sync = payload.sync as SyncConfig;
      save(config);
      return clone(config) as T;
    }

    case "test_gist_connection":
      await delay(500);
      return "demo-user" as T;

    case "sync_push":
    case "sync_pull":
    case "sync_merge": {
      await delay(600);
      const report: MergeReport = {
        suppliers_added: 0,
        suppliers_updated: config.suppliers.length,
        bindings_added: 0,
        bindings_updated: 4,
      };
      if (config.sync) config.sync.last_synced_at = new Date().toISOString();
      save(config);
      return { config: clone(config), report, warnings: [] } as T;
    }

    case "get_agent_usage": {
      await delay(180);
      const agent = args?.agent as AgentKind;
      const env = args?.env as Env;
      const now = new Date().toISOString();
      if (agent === "agy" || agent === "antigravity") {
        const snap: AgentUsageSnapshot = {
          agent,
          env,
          availability: "available",
          account: "leezi@gmail.com",
          groups: [
            {
              name: "Gemini Models",
              windows: [
                {
                  window: "5h",
                  label: "5h",
                  remaining_percent: 100,
                  resets_at: new Date(Date.now() + 4 * 3600_000).toISOString(),
                },
                {
                  window: "weekly",
                  label: "weekly",
                  remaining_percent: 48.5,
                  resets_at: new Date(Date.now() + 5 * 86400_000).toISOString(),
                },
              ],
            },
            {
              name: "Claude and GPT models",
              windows: [
                {
                  window: "5h",
                  label: "5h",
                  remaining_percent: 100,
                },
                {
                  window: "weekly",
                  label: "weekly",
                  remaining_percent: 88,
                  resets_at: new Date(Date.now() + 3 * 86400_000).toISOString(),
                },
              ],
            },
          ],
          fetched_at: now,
        };
        return snap as T;
      }
      if (agent === "codex") {
        const snap: AgentUsageSnapshot = {
          agent,
          env,
          availability: "available",
          plan: "plus",
          account: "leezi@example.com",
          groups: [
            {
              name: "Codex",
              windows: [
                {
                  window: "5h",
                  label: "5h",
                  remaining_percent: 76,
                  resets_at: new Date(Date.now() + 3 * 3600_000).toISOString(),
                },
                {
                  window: "weekly",
                  label: "weekly",
                  remaining_percent: 38,
                  resets_at: new Date(Date.now() + 4 * 86400_000).toISOString(),
                },
              ],
            },
          ],
          fetched_at: now,
        };
        return snap as T;
      }
      const fallback: AgentUsageSnapshot = {
        agent,
        env,
        availability: "unsupported",
        groups: [],
        fetched_at: now,
      };
      return fallback as T;
    }

    case "get_app_version":
      return "1.0.0" as T;

    case "check_update": {
      await delay(500);
      return {
        current_version: "1.0.0",
        latest_version: "1.0.0",
        has_update: false,
        release_name: "CXC 1.0.0",
        release_url: "https://github.com/zhang3say/cxc/releases/latest",
        release_notes: "",
        published_at: "2026-12-30T00:00:00Z",
        assets: [],
      } as T;
    }

    default:
      throw new Error(`未实现的演示命令：${command}`);
  }
}

export function resetMockConfig() {
  localStorage.removeItem(STORAGE_KEY);
}
