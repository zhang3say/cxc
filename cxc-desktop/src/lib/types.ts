export type Env = "wsl" | "windows";
export type Protocol = "chat_completions" | "responses" | "messages" | "genai";
export type AgentKind =
  | "codex"
  | "claude"
  | "grok"
  | "opencode"
  | "agy"
  | "antigravity";

export type ClaudeAuthMode = "auth_token" | "api_key";
export type AgentDetectStatus =
  | "ready"
  | "installed_unconfigured"
  | "config_only"
  | "not_found";
export type ConfigSource = "env_var" | "default";
export type ManagedState = "active" | "disconnected" | "drifted";

export const DEFAULT_PROXY_PORT = 52033;

/** 本机代理配置（严禁上传至 Gist）。 */
export interface ProxyConfig {
  port: number;
  token: string;
  auto_start_wsl_bridge: boolean;
}

export type WslBridgeStatus =
  | { kind: "not_applicable" }
  | { kind: "direct_mirrored" }
  | { kind: "bridged"; distro: string }
  | { kind: "unavailable"; reason: string };

export interface ProxyStatusSnapshot {
  running: boolean;
  port: number;
  instance_id: string;
  error?: string;
  wsl_bridge: WslBridgeStatus;
  auto_start_wsl_bridge: boolean;
}

export interface ConfigActionResponse {
  config: Config;
  warnings: string[];
}

export interface SupplierModel {
  model: string;
  protocols: Protocol[];
  last_test?: string;
  latency_ms?: number;
  last_ok?: boolean;
  last_error?: string;
  tested_key_id?: string;
  /** 探测到的该模型支持的推理档位（`undefined` 未探测，`[]` 不支持推理）。 */
  reasoning_efforts?: string[];
}

export interface SupplierKey {
  id: string;
  name: string;
  api_key: string;
  remark?: string;
}

export interface Supplier {
  id: string;
  name: string;
  base_url: string;
  keys: SupplierKey[];
  default_key_id?: string;
  protocols: Protocol[];
  remark?: string;
  last_probe?: string;
  models: SupplierModel[];
}

export interface ClaudeModels {
  opus?: string;
  sonnet?: string;
  haiku?: string;
  fable?: string;
  subagent?: string;
}

export type GrokWebSearch =
  | { mode: "keep" }
  | { mode: "follow" }
  | { mode: "model"; model: string }
  | { mode: "unset" };

/** 某个 Agent（工具 + 环境）下的一条模型路由绑定。 */
export interface AgentConfig {
  id: string;
  supplier_id: string;
  /** 不设置表示跟随中转站的默认账号。 */
  key_id?: string;
  protocol: Protocol;
  model: string;
  /** 暴露给 Agent `/model` 的唯一别名（如 `relay-a/gpt-5`）。 */
  alias: string;
  /** 是否启用该模型路由。 */
  enabled: boolean;
  reasoning_effort?: string;
  /** 该模型支持的推理档位集合（`undefined` 继承模型目录探测结果，`[]` 不支持推理）。 */
  supported_reasoning_efforts?: string[];
  plan_reasoning_effort?: string;
  context_length?: string;
  compact_ratio?: number;
  claude_models?: ClaudeModels;
  claude_lock_effort_env?: boolean;
  claude_auth_mode?: ClaudeAuthMode;
  claude_behaves_as?: string;
  grok_web_search?: GrokWebSearch;
}

/** 一个 (工具, 环境) 下保存的路由集合与本机接入状态。 */
export interface AgentSlot {
  /** 本机是否已接入 CXC 本地代理（不参与 Gist 同步）。 */
  connected: boolean;
  /** 默认选中的绑定 id。 */
  default_binding_id?: string | null;
  /** 仅 Antigravity / agy 槽位使用：限制为 `chat_completions` 或 `genai`。 */
  antigravity_wire_protocol?: Protocol | null;
  bindings: AgentConfig[];
}

export interface AgentEnvs {
  wsl?: AgentSlot | null;
  windows?: AgentSlot | null;
}

export interface Agents {
  codex: AgentEnvs;
  claude: AgentEnvs;
  grok: AgentEnvs;
  opencode: AgentEnvs;
  agy: AgentEnvs;
  antigravity: AgentEnvs;
}

export interface SyncConfig {
  gist_token: string;
  gist_id: string;
  secret_key?: string;
  last_synced_at?: string;
}

export interface Config {
  version: number;
  suppliers: Supplier[];
  agents: Agents;
  proxy: ProxyConfig;
  sync?: SyncConfig;
  migrated_from_v1: boolean;
}

export interface DetectedAgent {
  kind: AgentKind;
  env: Env;
  installed: boolean;
  status: AgentDetectStatus;
  binary?: string;
  version?: string;
  install_source?: string;
  config_dir?: string;
  config_path?: string;
  config_source: ConfigSource;
  config_source_detail?: string;
  configured: boolean;
  managed_state: ManagedState;
  drift_reason?: string;
  warnings: string[];
}

export interface PreviewChange {
  key: string;
  value: string;
}

export interface PreviewFile {
  path: string;
  exists: boolean;
  changes: PreviewChange[];
}

export interface ApplyPreview {
  files: PreviewFile[];
  notes: string[];
}

export interface EnvInfo {
  env: Env;
  label: string;
  /** 当前进程直接运行在这个环境里。 */
  host: boolean;
}

export interface AgentCapabilities {
  protocols: Protocol[];
  reasoning_effort: boolean;
  plan_reasoning_effort: boolean;
  context_length: boolean;
  compact_ratio: boolean;
  claude_models: boolean;
  claude_effort_lock: boolean;
  claude_auth_mode: boolean;
  grok_web_search: boolean;
}

export interface ProtocolProbeResult {
  protocol: Protocol;
  confirmed: boolean;
  status?: number;
  reason: string;
}

export interface ProbeReport {
  added: Protocol[];
  protocols: Protocol[];
  results: ProtocolProbeResult[];
}

export interface ModelTestResult {
  ok: boolean;
  latency_ms: number;
  status?: number;
  error?: string;
}

export interface ModelTestOutcome {
  model: string;
  protocol: Protocol;
  result: ModelTestResult;
}

export interface BulkTestResponse {
  config: Config;
  outcomes: ModelTestOutcome[];
  total: number;
  skipped: number;
  cancelled: boolean;
}

export interface BulkTestProgress {
  supplier_id: string;
  done: number;
  total: number;
  skipped: number;
  outcome: ModelTestOutcome;
}

export interface ReasoningEffortProbeItem {
  effort: string;
  ok: boolean;
  status?: number;
  latency_ms: number;
  has_reasoning_output: boolean;
  error?: string;
}

export interface ReasoningProbeReport {
  model: string;
  protocol: Protocol;
  supported: string[];
  has_reasoning_signal: boolean;
  strict: boolean;
  items: ReasoningEffortProbeItem[];
}

export interface ReasoningProbeResponse {
  config: Config;
  report: ReasoningProbeReport;
  warnings: string[];
}

export interface MergeReport {
  suppliers_added: number;
  suppliers_updated: number;
  bindings_added: number;
  bindings_updated: number;
}

export interface SyncResponse {
  config: Config;
  report: MergeReport;
  warnings: string[];
}

export interface UpdateAsset {
  name: string;
  url: string;
  size: number;
}

export interface UpdateInfo {
  current_version: string;
  latest_version: string;
  has_update: boolean;
  release_name: string;
  release_url: string;
  release_notes: string;
  published_at: string;
  /** 当前平台最合适的安装包；没有匹配时为空，改用 `release_url`。 */
  download_url?: string;
  assets: UpdateAsset[];
}

/** 设置页「检查更新」的状态。 */
export type UpdateStatus = "idle" | "checking" | "latest" | "available" | "error";

export interface SupplierKeyInput {
  id?: string;
  name: string;
  api_key: string;
  remark?: string;
}

export interface SupplierInput {
  name: string;
  base_url: string;
  remark?: string;
  /** `undefined` 表示保留原有协议集合；协议现在只由探测写入。 */
  protocols?: Protocol[];
  keys: SupplierKeyInput[];
  default_key_id?: string;
}

export interface AgentConfigInput {
  supplier_id: string;
  key_id?: string;
  protocol: Protocol;
  model: string;
  alias?: string;
  enabled?: boolean;
  reasoning_effort?: string;
  supported_reasoning_efforts?: string[];
  plan_reasoning_effort?: string;
  context_length?: string;
  compact_ratio?: number;
  claude_models?: ClaudeModels;
  claude_lock_effort_env?: boolean;
  claude_auth_mode?: ClaudeAuthMode;
  claude_behaves_as?: string;
  grok_web_search?: GrokWebSearch;
}

export const AGENT_KINDS: AgentKind[] = [
  "codex",
  "claude",
  "grok",
  "opencode",
  "agy",
  "antigravity",
];
export const ENVS: Env[] = ["wsl", "windows"];

export const AGENT_LABELS: Record<AgentKind, string> = {
  codex: "Codex",
  claude: "Claude Code",
  grok: "Grok CLI",
  opencode: "OpenCode",
  agy: "Antigravity CLI",
  antigravity: "Antigravity",
};

export const ENV_LABELS: Record<Env, string> = {
  wsl: "WSL",
  windows: "Windows",
};

export const PROTOCOL_LABELS: Record<Protocol, string> = {
  chat_completions: "Chat",
  responses: "Responses",
  messages: "Messages",
  genai: "Gemini",
};

export const PROTOCOL_FULL_LABELS: Record<Protocol, string> = {
  chat_completions: "OpenAI Chat Completions",
  responses: "OpenAI Responses",
  messages: "Anthropic Messages",
  genai: "Google Gemini (GenAI)",
};

export const CAPABILITIES: Record<AgentKind, AgentCapabilities> = {
  codex: {
    protocols: ["responses"],
    reasoning_effort: true,
    plan_reasoning_effort: true,
    context_length: true,
    compact_ratio: true,
    claude_models: false,
    claude_effort_lock: false,
    claude_auth_mode: false,
    grok_web_search: false,
  },
  claude: {
    protocols: ["messages"],
    reasoning_effort: true,
    plan_reasoning_effort: false,
    context_length: true,
    compact_ratio: true,
    claude_models: true,
    claude_effort_lock: true,
    claude_auth_mode: true,
    grok_web_search: false,
  },
  grok: {
    protocols: ["chat_completions", "responses", "messages"],
    reasoning_effort: true,
    plan_reasoning_effort: false,
    context_length: true,
    compact_ratio: true,
    claude_models: false,
    claude_effort_lock: false,
    claude_auth_mode: false,
    grok_web_search: true,
  },
  opencode: {
    protocols: ["chat_completions", "messages", "responses", "genai"],
    reasoning_effort: true,
    plan_reasoning_effort: false,
    context_length: true,
    compact_ratio: true,
    claude_models: false,
    claude_effort_lock: false,
    claude_auth_mode: false,
    grok_web_search: false,
  },
  agy: {
    protocols: ["chat_completions", "genai"],
    reasoning_effort: false,
    plan_reasoning_effort: false,
    context_length: true,
    compact_ratio: false,
    claude_models: false,
    claude_effort_lock: false,
    claude_auth_mode: false,
    grok_web_search: false,
  },
  antigravity: {
    protocols: ["chat_completions", "genai"],
    reasoning_effort: false,
    plan_reasoning_effort: false,
    context_length: true,
    compact_ratio: false,
    claude_models: false,
    claude_effort_lock: false,
    claude_auth_mode: false,
    grok_web_search: false,
  },
};

export const REASONING_OPTIONS: Record<AgentKind, string[]> = {
  codex: ["low", "medium", "high", "xhigh", "max", "ultra"],
  claude: ["low", "medium", "high", "xhigh", "max"],
  grok: ["minimal", "low", "medium", "high", "xhigh", "max"],
  opencode: ["minimal", "low", "medium", "high", "xhigh"],
  agy: [],
  antigravity: [],
};

/** 解析绑定实际使用的账号：显式指定 → 中转站默认 → 第一个账号。 */
export function effectiveKey(
  supplier: Supplier | undefined,
  keyId?: string,
): SupplierKey | undefined {
  if (!supplier) return undefined;
  const explicit = keyId ? supplier.keys.find((key) => key.id === keyId) : undefined;
  if (explicit) return explicit;
  const fallback = supplier.default_key_id
    ? supplier.keys.find((key) => key.id === supplier.default_key_id)
    : undefined;
  return fallback ?? supplier.keys[0];
}

export function slotOf(
  config: Config,
  kind: AgentKind,
  env: Env,
): AgentSlot | undefined {
  return config.agents[kind]?.[env] ?? undefined;
}

/** 槽位当前默认的启用绑定。 */
export function defaultBinding(
  config: Config,
  kind: AgentKind,
  env: Env,
): AgentConfig | undefined {
  const slot = slotOf(config, kind, env);
  if (!slot) return undefined;
  if (slot.default_binding_id) {
    const matched = slot.bindings.find(
      (binding) => binding.id === slot.default_binding_id && binding.enabled,
    );
    if (matched) return matched;
  }
  return slot.bindings.find((binding) => binding.enabled);
}

/** 生成供应商短标识（与 Rust `supplier_slug` 规则一致）。 */
export function supplierSlug(name: string, supplierId: string): string {
  let slug = "";
  let prevDash = false;
  for (const ch of name.trim()) {
    if (/[a-zA-Z0-9]/.test(ch)) {
      slug += ch.toLowerCase();
      prevDash = false;
    } else if ((ch === "-" || ch === "_" || /\s/.test(ch)) && slug && !prevDash) {
      slug += "-";
      prevDash = true;
    }
  }
  slug = slug.replace(/^-+|-+$/g, "");
  if (!slug) {
    return `s-${supplierId.slice(0, 6)}`;
  }
  return slug;
}

/** 默认模型别名：`<supplier_slug>/<model>`。 */
export function defaultAlias(supplier: Supplier | undefined, model: string): string {
  const trimmed = model.trim();
  if (!supplier || !trimmed) return trimmed;
  return `${supplierSlug(supplier.name, supplier.id)}/${trimmed}`;
}

/** 前端实时校验模型别名（返回错误文案；合法时返回 `null`）。 */
export function validateAlias(raw: string): string | null {
  const alias = raw.trim();
  if (!alias) return "别名不能为空";
  if ([...alias].length > 128) return "别名长度不能超过 128 个字符";
  if (/\s/.test(alias)) return "别名不能包含空白字符";
  if (
    alias.includes("#") ||
    alias.includes(":") ||
    alias.includes("\\") ||
    alias.includes("?")
  ) {
    return "别名不能包含 #、:、\\ 或 ?";
  }
  if (alias.startsWith("/") || alias.endsWith("/")) return "别名不能以 / 开头或结尾";
  if (alias.includes("//")) return "别名不能包含连续的 //";
  if (alias.split("/").some((seg) => seg === "." || seg === "..")) {
    return "别名路径段不能为 . 或 ..";
  }
  return null;
}

/** 掩码展示本地 Token，避免界面直出完整敏感凭据。 */
export function maskToken(token: string): string {
  const trimmed = token.trim();
  if (!trimmed) return "—";
  if (trimmed.length <= 16) return "••••••••";
  return `${trimmed.slice(0, 12)}••••${trimmed.slice(-4)}`;
}

/** 生成对应 Agent 槽位接入的本地代理 URL。 */
export function agentProxyUrl(
  kind: AgentKind,
  env: Env,
  port: number,
  wireProtocol?: Protocol | null,
): string {
  const base = `http://127.0.0.1:${port}`;
  switch (kind) {
    case "codex":
      return `${base}/a/codex/${env}/v1`;
    case "claude":
      return `${base}/a/claude/${env}`;
    case "antigravity":
    case "agy":
      return wireProtocol === "genai"
        ? `${base}/a/antigravity/${env}/genai`
        : `${base}/a/antigravity/${env}/openai/v1`;
    case "opencode":
    case "grok":
      return `${base}/a/${kind}/${env}/chat/v1`;
  }
}

export function emptyAgents(): Agents {
  return {
    codex: {},
    claude: {},
    grok: {},
    opencode: {},
    agy: {},
    antigravity: {},
  };
}
