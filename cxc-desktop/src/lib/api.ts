import { invoke } from "@tauri-apps/api/core";
import { mockInvoke } from "./mock";
import type {
  AgentConfigInput,
  AgentKind,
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
  SupplierInput,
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
    call<{ config: Config; models: string[] }>("fetch_supplier_models", { id }),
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
  setBindingEnabled: (
    agent: AgentKind,
    env: Env,
    id: string,
    enabled: boolean,
  ) => call<ConfigActionResponse>("set_binding_enabled", { agent, env, id, enabled }),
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
