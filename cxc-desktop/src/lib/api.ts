import { invoke } from "@tauri-apps/api/core";
import { mockInvoke } from "./mock";
import type {
  AgentConfigInput,
  AgentKind,
  AgentSlotOptionsInput,
  AgentUsageSnapshot,
  ApplyPreview,
  BulkTestResponse,
  Config,
  ConfigActionResponse,
  DetectedAgent,
  Env,
  EnvInfo,
  ModelTestResult,
  ProbeReport,
  Protocol,
  ProxyStatusSnapshot,
  ReasoningProbeResponse,
  RouteOverrideInput,
  SupplierBindingInput,
  SupplierInput,
  SupplierModelDefaultsInput,
  SyncConfig,
  SyncResponse,
  UpdateInfo,
} from "./types";

export const isTauri =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauri) return invoke<T>(command, args);
  return mockInvoke<T>(command, args);
}

export const api = {
  getConfig: () => call<Config>("get_config"),
  getEnvs: () => call<Env[]>("get_envs"),
  getEnvInfos: () => call<EnvInfo[]>("get_env_infos"),
  detectAgents: () => call<DetectedAgent[]>("detect_agents"),
  getPathEnv: () => call<string>("get_path_env"),

  getProxyStatus: () => call<ProxyStatusSnapshot>("get_proxy_status"),
  saveProxyPort: (port: number) =>
    call<ConfigActionResponse>("save_proxy_port", { port }),
  resetProxyToken: () => call<ConfigActionResponse>("reset_proxy_token"),
  setWslBridgeEnabled: (enabled: boolean) =>
    call<ProxyStatusSnapshot>("set_wsl_bridge_enabled", { enabled }),
  reprobeWslBridge: () => call<ProxyStatusSnapshot>("reprobe_wsl_bridge"),
  getAutostartEnabled: () => call<boolean>("get_autostart_enabled"),
  setAutostartEnabled: (enabled: boolean) =>
    call<boolean>("set_autostart_enabled", { enabled }),

  addSupplier: (input: SupplierInput) => call<Config>("add_supplier", { input }),
  editSupplier: (id: string, input: SupplierInput) =>
    call<ConfigActionResponse>("edit_supplier", { id, input }),
  deleteSupplier: (id: string) =>
    call<ConfigActionResponse>("delete_supplier", { id }),
  probeSupplier: (id: string) =>
    call<{ config: Config; report: ProbeReport }>("probe_supplier", { id }),
  fetchSupplierModels: (id: string) =>
    call<{ config: Config; models: string[]; warnings?: string[] }>(
      "fetch_supplier_models",
      { id },
    ),
  setSupplierModelEnabled: (id: string, model: string, enabled: boolean) =>
    call<ConfigActionResponse>("set_supplier_model_enabled", {
      id,
      model,
      enabled,
    }),
  updateSupplierModelDefaults: (
    id: string,
    model: string,
    input: SupplierModelDefaultsInput,
  ) =>
    call<ConfigActionResponse>("update_supplier_model_defaults", {
      id,
      model,
      input,
    }),
  testSupplierModel: (
    id: string,
    model: string,
    protocol: Protocol,
    keyId?: string,
  ) =>
    call<{ config: Config; result: ModelTestResult }>("test_supplier_model", {
      id,
      model,
      protocol,
      keyId,
    }),
  testSupplierModelAll: (
    id: string,
    model: string,
    protocols: Protocol[],
    keyId?: string,
  ) =>
    call<BulkTestResponse>("test_supplier_model_all", {
      id,
      model,
      protocols,
      keyId,
    }),
  testSupplierModels: (id: string, keyId?: string) =>
    call<BulkTestResponse>("test_supplier_models", {
      id,
      keyId,
    }),
  cancelSupplierTest: (id: string) =>
    call<boolean>("cancel_supplier_test", { id }),
  probeModelReasoning: (
    id: string,
    model: string,
    protocol: Protocol,
    keyId?: string,
  ) =>
    call<ReasoningProbeResponse>("probe_model_reasoning", {
      id,
      model,
      protocol,
      keyId,
    }),

  addBinding: (
    agent: AgentKind,
    env: Env,
    input: AgentConfigInput,
    setDefault: boolean,
  ) => call<ConfigActionResponse>("add_binding", { agent, env, input, setDefault }),
  editBinding: (agent: AgentKind, env: Env, id: string, input: AgentConfigInput) =>
    call<ConfigActionResponse>("edit_binding", { agent, env, id, input }),
  deleteBinding: (agent: AgentKind, env: Env, id: string) =>
    call<ConfigActionResponse>("delete_binding", { agent, env, id }),
  setDefaultBinding: (agent: AgentKind, env: Env, id: string) =>
    call<ConfigActionResponse>("set_default_binding", { agent, env, id }),
  setDefaultRouteAlias: (agent: AgentKind, env: Env, alias: string) =>
    call<ConfigActionResponse>("set_default_route_alias", { agent, env, alias }),
  setBindingEnabled: (
    agent: AgentKind,
    env: Env,
    id: string,
    enabled: boolean,
  ) => call<ConfigActionResponse>("set_binding_enabled", { agent, env, id, enabled }),
  addSupplierBinding: (
    agent: AgentKind,
    env: Env,
    input: SupplierBindingInput,
  ) => call<ConfigActionResponse>("add_supplier_binding", { agent, env, input }),
  editSupplierBinding: (
    agent: AgentKind,
    env: Env,
    id: string,
    input: SupplierBindingInput,
  ) =>
    call<ConfigActionResponse>("edit_supplier_binding", {
      agent,
      env,
      id,
      input,
    }),
  deleteSupplierBinding: (agent: AgentKind, env: Env, id: string) =>
    call<ConfigActionResponse>("delete_supplier_binding", { agent, env, id }),
  setSupplierBindingEnabled: (
    agent: AgentKind,
    env: Env,
    id: string,
    enabled: boolean,
  ) =>
    call<ConfigActionResponse>("set_supplier_binding_enabled", {
      agent,
      env,
      id,
      enabled,
    }),
  toggleAgentModel: (
    agent: AgentKind,
    env: Env,
    supplierId: string,
    model: string,
    enabled: boolean,
  ) =>
    call<ConfigActionResponse>("toggle_agent_model", {
      agent,
      env,
      supplierId,
      model,
      enabled,
    }),
  setAgentSupplierModels: (
    agent: AgentKind,
    env: Env,
    supplierId: string,
    enabled: boolean,
  ) =>
    call<ConfigActionResponse>("set_agent_supplier_models", {
      agent,
      env,
      supplierId,
      enabled,
    }),
  setAgentAllModels: (agent: AgentKind, env: Env, enabled: boolean) =>
    call<ConfigActionResponse>("set_agent_all_models", {
      agent,
      env,
      enabled,
    }),
  upsertRouteOverride: (
    agent: AgentKind,
    env: Env,
    input: RouteOverrideInput,
  ) => call<ConfigActionResponse>("upsert_route_override", { agent, env, input }),
  resetRouteOverride: (agent: AgentKind, env: Env, bindingId: string) =>
    call<ConfigActionResponse>("reset_route_override", {
      agent,
      env,
      bindingId,
    }),
  updateAgentSlotOptions: (
    agent: AgentKind,
    env: Env,
    input: AgentSlotOptionsInput,
  ) =>
    call<ConfigActionResponse>("update_agent_slot_options", {
      agent,
      env,
      input,
    }),
  setAntigravityWireProtocol: (
    agent: AgentKind,
    env: Env,
    protocol: Protocol,
  ) =>
    call<ConfigActionResponse>("set_antigravity_wire_protocol", {
      agent,
      env,
      protocol,
    }),
  connectAgent: (agent: AgentKind, env: Env) =>
    call<Config>("connect_agent", { agent, env }),
  rewriteAgent: (agent: AgentKind, env: Env) =>
    call<Config>("rewrite_agent", { agent, env }),
  disconnectAgent: (agent: AgentKind, env: Env) =>
    call<Config>("disconnect_agent", { agent, env }),
  previewAgentApply: (agent: AgentKind, env: Env) =>
    call<ApplyPreview>("preview_agent_apply", { agent, env }),
  getAgentUsage: (agent: AgentKind, env: Env, forceRefresh = false) =>
    call<AgentUsageSnapshot>("get_agent_usage", { agent, env, forceRefresh }),

  getSyncConfig: () => call<SyncConfig>("get_sync_config"),
  saveSyncConfig: (sync: SyncConfig) => call<Config>("save_sync_config", { sync }),
  testGistConnection: (token: string, gistId?: string) =>
    call<string>("test_gist_connection", { token, gistId }),
  syncPush: () => call<SyncResponse>("sync_push"),
  syncPull: () => call<SyncResponse>("sync_pull"),
  syncMerge: () => call<SyncResponse>("sync_merge"),

  getAppVersion: () => call<string>("get_app_version"),
  checkUpdate: () => call<UpdateInfo>("check_update"),
};
