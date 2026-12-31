export type Env = "wsl" | "windows";
export type Protocol = "chat_completions" | "responses" | "messages" | "genai";
export type AgentKind =
  | "codex"
  | "claude"
  | "claude_desktop"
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
  /** 是否在 Agent 整站绑定时对外暴露该模型。缺省视为 `true`。 */
  enabled?: boolean;
  /** 模型级默认协议（为空时跟随整站绑定协议）。 */
  default_protocol?: Protocol;
  /** 模型级默认推理强度。 */
  reasoning_effort?: string;
  /** 模型级默认上下文长度（如 `200k` / `1m`）。 */
  context_length?: string;
  /** 模型级默认压缩比例（70–100）。 */
  compact_ratio?: number;
  last_test?: string;
  latency_ms?: number;
  last_ok?: boolean;
  last_error?: string;
  tested_key_id?: string;
  /** 探测到的该模型支持的推理档位（`undefined` 未探测，`[]` 不支持推理）。 */
  reasoning_efforts?: string[];
}

export interface SupplierModelDefaultsInput {
  enabled: boolean;
  default_protocol?: Protocol;
  reasoning_effort?: string;
  reasoning_efforts?: string[];
  context_length?: string;
  compact_ratio?: number;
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

/** 某个 Agent（工具 + 环境）下的一条整站绑定：展开该中转站所有已启用模型。 */
export interface SupplierBinding {
  id: string;
  supplier_id: string;
  key_id?: string;
  protocol: Protocol;
  enabled: boolean;
  reasoning_effort?: string;
  plan_reasoning_effort?: string;
  context_length?: string;
  compact_ratio?: number;
  claude_models?: ClaudeModels;
  claude_lock_effort_env?: boolean;
  claude_auth_mode?: ClaudeAuthMode;
  claude_behaves_as?: string;
  grok_web_search?: GrokWebSearch;
  excluded_models?: string[];
}

export interface SupplierBindingInput {
  supplier_id: string;
  key_id?: string;
  protocol: Protocol;
  enabled?: boolean;
  reasoning_effort?: string;
  plan_reasoning_effort?: string;
  context_length?: string;
  compact_ratio?: number;
  claude_models?: ClaudeModels;
  claude_lock_effort_env?: boolean;
  claude_auth_mode?: ClaudeAuthMode;
  claude_behaves_as?: string;
  grok_web_search?: GrokWebSearch;
  excluded_models?: string[];
}

/** 统一展开后的单条生效路由（单模型绑定或整站绑定展开）。 */
export interface ExpandedRoute {
  binding_id: string;
  from_supplier_binding: boolean;
  supplier_binding_id?: string;
  supplier_id: string;
  supplier_name: string;
  key_id?: string;
  alias: string;
  real_model: string;
  protocol: Protocol;
  reasoning_effort?: string;
  supported_reasoning_efforts?: string[];
  context_length?: string;
  compact_ratio?: number;
  claude_behaves_as?: string;
}

/** 槽位级 Agent 专属参数输入。 */
export interface AgentSlotOptionsInput {
  plan_reasoning_effort?: string;
  claude_models?: ClaudeModels;
  claude_lock_effort_env?: boolean;
  claude_auth_mode?: ClaudeAuthMode;
  grok_web_search?: GrokWebSearch;
}

/** 行内单路由原子覆写输入。 */
export interface RouteOverrideInput {
  binding_id?: string;
  supplier_id: string;
  model: string;
  protocol?: Protocol;
  alias?: string;
  key_id?: string;
  reasoning_effort?: string;
  supported_reasoning_efforts?: string[];
  context_length?: string;
  compact_ratio?: number;
  claude_behaves_as?: string;
}

/** 一个 (工具, 环境) 下保存的路由集合与本机接入状态。 */
export interface AgentSlot {
  /** 本机是否已接入 CXC 本地代理（不参与 Gist 同步）。 */
  connected: boolean;
  /** 默认选中的单模型绑定 id。 */
  default_binding_id?: string | null;
  /** 默认选中的路由别名（用于整站展开模型）。 */
  default_alias?: string | null;
  /** 仅 Antigravity / agy 槽位使用：限制为 `chat_completions` 或 `genai`。 */
  antigravity_wire_protocol?: Protocol | null;
  /** 槽位级 Agent 专属配置。 */
  plan_reasoning_effort?: string;
  claude_models?: ClaudeModels;
  claude_lock_effort_env?: boolean;
  claude_auth_mode?: ClaudeAuthMode;
  grok_web_search?: GrokWebSearch;
  bindings: AgentConfig[];
  supplier_bindings?: SupplierBinding[];
}

export interface AgentEnvs {
  wsl?: AgentSlot | null;
  windows?: AgentSlot | null;
}

export interface Agents {
  codex: AgentEnvs;
  claude: AgentEnvs;
  claude_desktop: AgentEnvs;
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

export type UsageAvailability =
  | "available"
  | "not_logged_in"
  | "unsupported"
  | "error";

export interface UsageWindow {
  window: string;
  label: string;
  remaining_percent: number;
  resets_at?: string;
}

export interface UsageGroup {
  name: string;
  windows: UsageWindow[];
}

export interface AgentUsageSnapshot {
  agent: AgentKind;
  env: Env;
  availability: UsageAvailability;
  plan?: string;
  account?: string;
  groups: UsageGroup[];
  error?: string;
  fetched_at: string;
}

/** 是否支持通过官方 CLI / 内置 JSON-RPC 零消耗查询实时剩余额度。 */
export function supportsOfficialUsage(kind: AgentKind): boolean {
  return (
    kind === "codex" ||
    kind === "agy" ||
    kind === "antigravity" ||
    kind === "grok"
  );
}

/** 前端共享缓存键：`agy` 与 `antigravity` 同环境共享同一 Google 账号额度池。 */
export function usageCacheKey(kind: AgentKind, env: Env): string {
  const canonical = kind === "antigravity" ? "agy" : kind;
  return `${canonical}:${env}`;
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
  "claude_desktop",
  "grok",
  "opencode",
  "agy",
  "antigravity",
];
export const ENVS: Env[] = ["wsl", "windows"];

export const AGENT_LABELS: Record<AgentKind, string> = {
  codex: "Codex",
  claude: "Claude Code",
  claude_desktop: "Claude Desktop",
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
  claude_desktop: {
    protocols: ["messages"],
    reasoning_effort: true,
    plan_reasoning_effort: false,
    context_length: true,
    compact_ratio: false,
    claude_models: false,
    claude_effort_lock: false,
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
  claude_desktop: ["low", "medium", "high", "xhigh", "max"],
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

/** 槽位当前默认的启用单模型绑定。 */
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

/** 与后端 `agent::expand_slot_routes` 规则对齐的前端路由展开函数。 */
export function expandSlotRoutes(
  config: Config,
  kind: AgentKind,
  env: Env,
  filterProtocol?: Protocol,
): ExpandedRoute[] {
  const slot = slotOf(config, kind, env);
  if (!slot) return [];
  const capabilities = CAPABILITIES[kind];
  const out: ExpandedRoute[] = [];
  const singleAliases = new Set<string>();
  const seenAliases = new Set<string>();

  for (const binding of slot.bindings) {
    if (!binding.enabled) continue;
    if (filterProtocol && binding.protocol !== filterProtocol) continue;
    const supplier = config.suppliers.find((s) => s.id === binding.supplier_id);
    if (!supplier || !effectiveKey(supplier, binding.key_id)) continue;
    const modelName = binding.model.trim();
    if (!modelName) continue;
    const modelMeta = supplier.models.find((m) => m.model === modelName);
    const alias = binding.alias.trim() || defaultAlias(supplier, modelName);

    singleAliases.add(alias);
    seenAliases.add(alias);
    out.push({
      binding_id: binding.id,
      from_supplier_binding: false,
      supplier_id: supplier.id,
      supplier_name: supplier.name,
      key_id: binding.key_id,
      alias,
      real_model: modelName,
      protocol: binding.protocol,
      reasoning_effort: capabilities.reasoning_effort
        ? binding.reasoning_effort || modelMeta?.reasoning_effort
        : undefined,
      supported_reasoning_efforts: capabilities.reasoning_effort
        ? (binding.supported_reasoning_efforts ?? modelMeta?.reasoning_efforts)
        : undefined,
      context_length: capabilities.context_length
        ? binding.context_length || modelMeta?.context_length
        : undefined,
      compact_ratio: capabilities.compact_ratio
        ? (binding.compact_ratio ?? modelMeta?.compact_ratio)
        : undefined,
      claude_behaves_as: binding.claude_behaves_as,
    });
  }

  for (const sb of slot.supplier_bindings ?? []) {
    if (!sb.enabled) continue;
    const supplier = config.suppliers.find((s) => s.id === sb.supplier_id);
    if (!supplier || !effectiveKey(supplier, sb.key_id)) continue;
    const excluded = new Set(sb.excluded_models ?? []);

    for (const modelMeta of supplier.models) {
      if (modelMeta.enabled === false) continue;
      const modelName = modelMeta.model.trim();
      if (!modelName || excluded.has(modelName)) continue;
      const effectiveProto = modelMeta.default_protocol ?? sb.protocol;
      if (
        !capabilities.protocols.includes(effectiveProto) ||
        !supplier.protocols.includes(effectiveProto)
      ) {
        continue;
      }
      if (filterProtocol && effectiveProto !== filterProtocol) continue;

      const rawAlias = defaultAlias(supplier, modelName);
      if (singleAliases.has(rawAlias)) continue;
      let alias = rawAlias;
      if (seenAliases.has(alias)) {
        let n = 2;
        const slash = rawAlias.indexOf("/");
        while (seenAliases.has(alias)) {
          alias =
            slash > 0
              ? `${rawAlias.slice(0, slash)}-${n}${rawAlias.slice(slash)}`
              : `${rawAlias}-${n}`;
          n += 1;
        }
      }
      seenAliases.add(alias);
      out.push({
        binding_id: `supplier:${sb.id}:${modelName}`,
        from_supplier_binding: true,
        supplier_binding_id: sb.id,
        supplier_id: supplier.id,
        supplier_name: supplier.name,
        key_id: sb.key_id,
        alias,
        real_model: modelName,
        protocol: effectiveProto,
        reasoning_effort: capabilities.reasoning_effort
          ? modelMeta.reasoning_effort || sb.reasoning_effort
          : undefined,
        supported_reasoning_efforts: capabilities.reasoning_effort
          ? modelMeta.reasoning_efforts
          : undefined,
        context_length: capabilities.context_length
          ? modelMeta.context_length || sb.context_length
          : undefined,
        compact_ratio: capabilities.compact_ratio
          ? (modelMeta.compact_ratio ?? sb.compact_ratio)
          : undefined,
        claude_behaves_as: sb.claude_behaves_as,
      });
    }
  }

  return out;
}

/** 解析 Antigravity / `agy` 共享槽位的当前线协议（与 Rust `resolve_antigravity_wire_protocol` 规则一致）。 */
export function resolveAntigravityWireProtocol(
  config: Config,
  env: Env,
): Protocol {
  const agSlot = slotOf(config, "antigravity", env);
  const agySlot = slotOf(config, "agy", env);
  const explicit =
    agSlot?.antigravity_wire_protocol ?? agySlot?.antigravity_wire_protocol;
  if (explicit === "chat_completions" || explicit === "genai") {
    return explicit;
  }
  const slotDefaultProtocol = (slot?: AgentSlot): Protocol | undefined => {
    if (!slot) return undefined;
    const def = slot.default_binding_id
      ? slot.bindings.find((b) => b.id === slot.default_binding_id && b.enabled)
      : undefined;
    if (def) return def.protocol;
    const firstEnabled = slot.bindings.find((b) => b.enabled);
    if (firstEnabled) return firstEnabled.protocol;
    const firstSupplier = slot.supplier_bindings?.find((b) => b.enabled);
    return firstSupplier?.protocol;
  };
  const fallback = slotDefaultProtocol(agSlot) ?? slotDefaultProtocol(agySlot);
  return fallback === "genai" ? "genai" : "chat_completions";
}

/** 槽位当前有效协议列表：Antigravity / `agy` 仅认当前共享线协议，其余 Agent 认自身能力集。 */
export function effectiveSlotProtocols(
  config: Config,
  kind: AgentKind,
  env: Env,
): Protocol[] {
  if (kind === "antigravity" || kind === "agy") {
    return [resolveAntigravityWireProtocol(config, env)];
  }
  return [...CAPABILITIES[kind].protocols];
}

/** 中转站与槽位有效协议的交集（与 Rust `supplier_compatible_protocols` 规则一致）。 */
export function supplierCompatibleProtocols(
  config: Config,
  kind: AgentKind,
  env: Env,
  supplier: Supplier,
): Protocol[] {
  return effectiveSlotProtocols(config, kind, env).filter((p) =>
    supplier.protocols.includes(p),
  );
}

/** 判断某个模型在指定 Agent 槽位下是否符合有效协议及模型显式 `default_protocol`。 */
export function isModelCompatibleWithSlot(
  config: Config,
  kind: AgentKind,
  env: Env,
  supplier: Supplier,
  model: SupplierModel,
): boolean {
  const compat = supplierCompatibleProtocols(config, kind, env, supplier);
  if (compat.length === 0) return false;
  if (model.default_protocol) {
    return compat.includes(model.default_protocol);
  }
  return true;
}

/** 槽位当前默认模型的别名（兼容单模型与整站展开路由）。 */
export function defaultRouteAlias(
  config: Config,
  kind: AgentKind,
  env: Env,
  filterProtocol?: Protocol,
): string | undefined {
  const slot = slotOf(config, kind, env);
  if (!slot) return undefined;
  const routes = expandSlotRoutes(config, kind, env, filterProtocol);
  if (routes.length === 0) return undefined;
  if (slot.default_binding_id) {
    const matched = routes.find((r) => r.binding_id === slot.default_binding_id);
    if (matched) return matched.alias;
  }
  if (slot.default_alias) {
    const matched = routes.find((r) => r.alias === slot.default_alias);
    if (matched) return matched.alias;
  }
  return routes[0]?.alias;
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
    case "claude_desktop":
      return `${base}/a/claude_desktop/${env}`;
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
    claude_desktop: {},
    grok: {},
    opencode: {},
    agy: {},
    antigravity: {},
  };
}
