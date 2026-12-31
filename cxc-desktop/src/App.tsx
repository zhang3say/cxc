import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { AlertCircle, AlertTriangle, CheckCircle2, Loader2, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Header, type Section } from "@/components/layout/Header";
import { SupplierPage } from "@/components/suppliers/SupplierPage";
import { SupplierDialog } from "@/components/suppliers/SupplierDialog";
import { AgentPage } from "@/components/agents/AgentPage";
import { SettingsDialog, type SettingsTab } from "@/components/settings/SettingsDialog";
import { UpdateDialog } from "@/components/settings/UpdateDialog";
import { api, isTauri } from "@/lib/api";
import { messages, type Lang } from "@/lib/i18n";
import type {
  AgentConfig,
  AgentConfigInput,
  AgentKind,
  BulkTestProgress,
  Config,
  ConfigActionResponse,
  DetectedAgent,
  Env,
  EnvInfo,
  ModelTestResult,
  Protocol,
  ProxyStatusSnapshot,
  ReasoningProbeReport,
  Supplier,
  SupplierBinding,
  SupplierBindingInput,
  SupplierInput,
  SupplierModelDefaultsInput,
  SyncConfig,
  UpdateInfo,
  UpdateStatus,
} from "@/lib/types";
import {
  AGENT_LABELS,
  CAPABILITIES,
  DEFAULT_PROXY_PORT,
  PROTOCOL_LABELS,
  emptyAgents,
} from "@/lib/types";
import { errorText } from "@/lib/utils";

type ToastKind = "success" | "error" | "info";
interface Toast {
  id: number;
  message: string;
  kind: ToastKind;
}

interface ConfirmState {
  title: string;
  description: ReactNode;
  confirmLabel: string;
  blocked?: boolean;
  onConfirm: () => Promise<void>;
}

const FALLBACK_CONFIG: Config = {
  version: 6,
  suppliers: [],
  agents: emptyAgents(),
  proxy: {
    port: DEFAULT_PROXY_PORT,
    token: "",
    auto_start_wsl_bridge: true,
  },
  migrated_from_v1: false,
};

export default function App() {
  const [config, setConfig] = useState<Config | null>(null);
  const [proxyStatus, setProxyStatus] = useState<ProxyStatusSnapshot | null>(null);
  const [autostartEnabled, setAutostartEnabled] = useState(false);
  const [detected, setDetected] = useState<DetectedAgent[]>([]);
  const [envInfos, setEnvInfos] = useState<EnvInfo[]>([]);
  const envInitialized = useRef(false);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [section, setSection] = useState<Section>("agents");
  const [agent, setAgent] = useState<AgentKind>("codex");
  const [env, setEnv] = useState<Env>("wsl");
  const [search, setSearch] = useState("");
  const [supplierDialog, setSupplierDialog] = useState<{
    open: boolean;
    supplier: Supplier | null;
  }>({ open: false, supplier: null });
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("general");
  const [busy, setBusy] = useState<Record<string, string>>({});
  const [testProgress, setTestProgress] = useState<
    Record<string, { done: number; total: number; skipped: number }>
  >({});
  const [saving, setSaving] = useState(false);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmState | null>(null);
  const [version, setVersion] = useState("1.0.0");
  const [updateStatus, setUpdateStatus] = useState<UpdateStatus>("idle");
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [updateOpen, setUpdateOpen] = useState(false);
  const [pathEnv, setPathEnv] = useState("");
  const [lang, setLang] = useState<Lang>(() => {
    const stored = localStorage.getItem("cxc-lang");
    return stored === "zh" || stored === "en" ? stored : "zh";
  });
  const [theme, setTheme] = useState<"light" | "dark">(() => {
    const stored = localStorage.getItem("cxc-theme");
    if (stored === "light" || stored === "dark") return stored;
    return window.matchMedia?.("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  });

  const t = messages[lang];

  const showToast = useCallback((message: string, kind: ToastKind = "info") => {
    const id = Date.now() + Math.random();
    setToasts((current) => [...current, { id, message, kind }]);
    window.setTimeout(() => {
      setToasts((current) => current.filter((toast) => toast.id !== id));
    }, 4500);
  }, []);

  const refreshDetected = useCallback(async () => {
    try {
      const next = await api.detectAgents();
      setDetected(next);
    } catch {
      // 探测刷新失败时不阻断主流程
    }
  }, []);

  const applyActionResponse = useCallback(
    async (res: ConfigActionResponse, toastMessage?: string) => {
      setConfig(res.config);
      await refreshDetected();
      if (res.warnings.length > 0) {
        for (const warning of res.warnings) {
          showToast(warning, "error");
        }
      } else if (toastMessage) {
        showToast(toastMessage, "success");
      }
    },
    [refreshDetected, showToast],
  );

  const selectAgent = useCallback((nextAgent: AgentKind, nextEnv: Env) => {
    setAgent(nextAgent);
    setEnv(nextEnv);
  }, []);

  const openSettings = useCallback((tab: SettingsTab = "general") => {
    setSettingsTab(tab);
    setSettingsOpen(true);
  }, []);

  const reload = useCallback(async () => {
    setLoading(true);
    setLoadError(null);
    try {
      const [
        nextConfig,
        nextEnvInfos,
        nextDetected,
        nextVersion,
        nextPath,
        nextProxyStatus,
        nextAutostart,
      ] = await Promise.all([
        api.getConfig(),
        api.getEnvInfos(),
        api.detectAgents(),
        api.getAppVersion(),
        api.getPathEnv(),
        api.getProxyStatus().catch(() => null),
        api.getAutostartEnabled().catch(() => false),
      ]);
      setConfig(nextConfig);
      setEnvInfos(nextEnvInfos);
      setDetected(nextDetected);
      setVersion(nextVersion);
      setPathEnv(nextPath);
      setProxyStatus(nextProxyStatus);
      setAutostartEnabled(nextAutostart);
      setEnv((current) =>
        nextEnvInfos.some((info) => info.env === current)
          ? current
          : (nextEnvInfos[0]?.env ?? "wsl"),
      );
    } catch (error) {
      setLoadError(errorText(error));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  useEffect(() => {
    if (!isTauri) return;
    let active = true;
    let unlistenConfig: (() => void) | undefined;
    let unlistenProxy: (() => void) | undefined;
    let unlistenProgress: (() => void) | undefined;

    void listen<Config>("config-updated", (event) => {
      if (!active) return;
      setConfig(event.payload);
      void api
        .detectAgents()
        .then((next) => {
          if (active) setDetected(next);
        })
        .catch(() => {});
    }).then((fn) => {
      if (active) unlistenConfig = fn;
      else fn();
    });

    void listen<ProxyStatusSnapshot>("proxy-status-updated", (event) => {
      if (!active) return;
      setProxyStatus(event.payload);
    }).then((fn) => {
      if (active) unlistenProxy = fn;
      else fn();
    });

    void listen<BulkTestProgress>("supplier-test-progress", (event) => {
      if (!active) return;
      const payload = event.payload;
      setTestProgress((current) => ({
        ...current,
        [payload.supplier_id]: {
          done: payload.done,
          total: payload.total,
          skipped: payload.skipped,
        },
      }));
      setConfig((current) => {
        if (!current) return current;
        const supplierIndex = current.suppliers.findIndex(
          (item) => item.id === payload.supplier_id,
        );
        if (supplierIndex < 0) return current;
        const supplier = current.suppliers[supplierIndex];
        const modelIndex = supplier.models.findIndex(
          (item) => item.model === payload.outcome.model,
        );
        if (modelIndex < 0) return current;
        const existing = supplier.models[modelIndex];
        const outcome = payload.outcome;
        const nextProtocols = outcome.result.ok
          ? Array.from(new Set([...existing.protocols, outcome.protocol]))
          : existing.protocols;
        const nextModel = {
          ...existing,
          protocols: nextProtocols,
          last_ok: outcome.result.ok,
          latency_ms: outcome.result.latency_ms,
          last_error: outcome.result.ok ? undefined : outcome.result.error,
          last_test: new Date().toISOString(),
        };
        const nextModels = [...supplier.models];
        nextModels[modelIndex] = nextModel;
        const nextSuppliers = [...current.suppliers];
        nextSuppliers[supplierIndex] = { ...supplier, models: nextModels };
        return { ...current, suppliers: nextSuppliers };
      });
    }).then((fn) => {
      if (active) unlistenProgress = fn;
      else fn();
    });

    return () => {
      active = false;
      unlistenConfig?.();
      unlistenProxy?.();
      unlistenProgress?.();
    };
  }, []);

  useEffect(() => {
    if (envInitialized.current || envInfos.length === 0) return;
    envInitialized.current = true;
    const host = envInfos.find((info) => info.host)?.env ?? envInfos[0]?.env;
    if (host) setEnv(host);
  }, [envInfos]);

  useEffect(() => {
    localStorage.setItem("cxc-lang", lang);
  }, [lang]);

  useEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
    localStorage.setItem("cxc-theme", theme);
  }, [theme]);

  const submitSupplier = async (input: SupplierInput) => {
    setSaving(true);
    try {
      const isNew = !supplierDialog.supplier;
      if (supplierDialog.supplier) {
        const res = await api.editSupplier(supplierDialog.supplier.id, input);
        setSupplierDialog({ open: false, supplier: null });
        await applyActionResponse(res, t.editSupplier);
        return;
      }

      const updated = await api.addSupplier(input);
      setConfig(updated);
      setSupplierDialog({ open: false, supplier: null });
      showToast(t.addSupplier, "success");

      if (isNew) {
        const saved = updated.suppliers.find(
          (supplier) => supplier.name === input.name.trim(),
        );
        if (saved) {
          const id = saved.id;
          setBusy((current) => ({ ...current, [id]: "probe" }));
          void (async () => {
            try {
              const probed = await api.probeSupplier(id);
              setConfig(probed.config);
              const protocols = probed.report.protocols
                .map((protocol) => PROTOCOL_LABELS[protocol])
                .join(" / ");
              showToast(
                protocols
                  ? `${t.probeDone}: ${protocols}`
                  : `${t.probeDone}: ${t.probeNone}`,
                probed.report.protocols.length ? "success" : "error",
              );

              const fetched = await api.fetchSupplierModels(id);
              setConfig(fetched.config);
              if (fetched.models.length) {
                showToast(`${t.modelsFetched}: ${fetched.models.length}`, "success");
              }
            } catch (error) {
              showToast(errorText(error), "error");
            } finally {
              setBusy((current) => {
                const { [id]: _removed, ...rest } = current;
                return rest;
              });
            }
          })();
        }
      }
    } finally {
      setSaving(false);
    }
  };

  const deleteSupplier = (supplier: Supplier) => {
    const referenced = config
      ? Object.values(config.agents).some((envs) =>
          [envs?.wsl, envs?.windows].some(
            (slot) =>
              slot?.bindings.some(
                (binding: AgentConfig) => binding.supplier_id === supplier.id,
              ) ||
              slot?.supplier_bindings?.some(
                (binding: SupplierBinding) => binding.supplier_id === supplier.id,
              ),
          ),
        )
      : false;
    setConfirm({
      title: `${t.delete} ${supplier.name}`,
      description: referenced
        ? t.supplierReferenced
        : t.deleteSupplierConfirm(supplier.name),
      confirmLabel: t.delete,
      blocked: referenced,
      onConfirm: async () => {
        const res = await api.deleteSupplier(supplier.id);
        await applyActionResponse(res, t.delete);
      },
    });
  };

  const probeSupplier = async (supplier: Supplier) => {
    setBusy((current) => ({ ...current, [supplier.id]: "probe" }));
    try {
      const result = await api.probeSupplier(supplier.id);
      setConfig(result.config);
      const summary = result.report.results
        .map((item) => `${item.protocol}: ${item.confirmed ? "✓" : "×"}`)
        .join(" · ");
      showToast(`${t.probeDone} · ${summary}`, "success");
    } catch (error) {
      showToast(errorText(error), "error");
    } finally {
      setBusy((current) => {
        const next = { ...current };
        delete next[supplier.id];
        return next;
      });
    }
  };

  const fetchModels = async (supplier: Supplier) => {
    setBusy((current) => ({ ...current, [supplier.id]: "models" }));
    try {
      const result = await api.fetchSupplierModels(supplier.id);
      await applyActionResponse(
        { config: result.config, warnings: result.warnings ?? [] },
        `${t.modelsFetched}: ${result.models.length}`,
      );
    } catch (error) {
      showToast(errorText(error), "error");
    } finally {
      setBusy((current) => {
        const next = { ...current };
        delete next[supplier.id];
        return next;
      });
    }
  };

  const toggleSupplierModelEnabled = async (
    supplierId: string,
    model: string,
    enabled: boolean,
  ) => {
    try {
      const res = await api.setSupplierModelEnabled(supplierId, model, enabled);
      await applyActionResponse(res, undefined);
    } catch (error) {
      showToast(errorText(error), "error");
    }
  };

  const updateSupplierModelDefaults = async (
    supplierId: string,
    model: string,
    input: SupplierModelDefaultsInput,
  ) => {
    const res = await api.updateSupplierModelDefaults(supplierId, model, input);
    await applyActionResponse(res, t.modelDefaultsSaved);
  };

  const testAll = async (supplier: Supplier, keyId?: string) => {
    setBusy((current) => ({ ...current, [supplier.id]: "test" }));
    setTestProgress((current) => ({
      ...current,
      [supplier.id]: { done: 0, total: supplier.models.length, skipped: 0 },
    }));
    try {
      const result = await api.testSupplierModels(supplier.id, keyId);
      setConfig(result.config);
      const ok = result.outcomes.filter((outcome) => outcome.result.ok).length;
      const skippedText =
        result.skipped > 0 ? `（${t.testSkippedNote(result.skipped)}）` : "";
      if (result.cancelled) {
        showToast(
          `${t.testCancelled}: ${ok}/${result.outcomes.length}${skippedText}`,
          "info",
        );
      } else {
        showToast(
          `${t.testDone}: ${ok}/${result.outcomes.length}${skippedText}`,
          ok > 0 || result.outcomes.length === 0 ? "success" : "error",
        );
      }
    } catch (error) {
      showToast(errorText(error), "error");
    } finally {
      setBusy((current) => {
        const next = { ...current };
        delete next[supplier.id];
        return next;
      });
      setTestProgress((current) => {
        const next = { ...current };
        delete next[supplier.id];
        return next;
      });
    }
  };

  const cancelTestAll = (supplierId: string) => {
    void api.cancelSupplierTest(supplierId).catch(() => {});
  };

  const refreshModels = async (supplierId: string) => {
    const result = await api.fetchSupplierModels(supplierId);
    setConfig(result.config);
    showToast(`${t.modelsFetched}: ${result.models.length}`, "success");
  };

  const testModel = async (
    supplierId: string,
    model: string,
    protocol: Protocol,
    keyId?: string,
  ): Promise<ModelTestResult> => {
    const result = await api.testSupplierModel(supplierId, model, protocol, keyId);
    setConfig(result.config);
    const { ok, latency_ms, error } = result.result;
    const protocolLabel = PROTOCOL_LABELS[protocol];
    const account = keyId
      ? result.config.suppliers
          .find((item) => item.id === supplierId)
          ?.keys.find((item) => item.id === keyId)?.name
      : undefined;
    const accountSuffix = account ? ` · ${account}` : "";
    showToast(
      ok
        ? `${model}${accountSuffix} · ${protocolLabel} · ${t.success} · ${latency_ms} ms`
        : `${model}${accountSuffix} · ${protocolLabel} · ${t.failed}${
            error ? ` · ${error}` : ""
          }`,
      ok ? "success" : "error",
    );
    return result.result;
  };

  const testModelAllProtocols = async (
    supplier: Supplier,
    model: string,
    protocols: Protocol[],
    keyId?: string,
  ) => {
    if (protocols.length === 0) return;
    try {
      const res = await api.testSupplierModelAll(
        supplier.id,
        model,
        protocols,
        keyId,
      );
      setConfig(res.config);
      const detail = res.outcomes
        .map(
          (item) =>
            `${PROTOCOL_LABELS[item.protocol]} ${item.result.ok ? "✓" : "✗"} ${item.result.latency_ms} ms`,
        )
        .join(" · ");
      showToast(
        `${model} · ${detail}`,
        res.outcomes.some((item) => item.result.ok) ? "success" : "error",
      );
    } catch (error) {
      showToast(errorText(error), "error");
    }
  };

  const probeModelReasoning = async (
    supplierId: string,
    model: string,
    protocol: Protocol,
    keyId?: string,
  ): Promise<ReasoningProbeReport> => {
    const res = await api.probeModelReasoning(supplierId, model, protocol, keyId);
    await applyActionResponse(
      { config: res.config, warnings: res.warnings },
      undefined,
    );
    return res.report;
  };

  const addBinding = async (input: AgentConfigInput, setDefault: boolean) => {
    setSaving(true);
    try {
      const res = await api.addBinding(agent, env, input, setDefault);
      await applyActionResponse(res, t.bindingSaved);

      // 若该 Agent 支持推理档位且此模型尚未探测过，后台静默探测并自动写回已接入配置。
      const modelEntry = res.config.suppliers
        .find((item) => item.id === input.supplier_id)
        ?.models.find((item) => item.model === input.model.trim());
      if (
        CAPABILITIES[agent].reasoning_effort &&
        input.supported_reasoning_efforts === undefined &&
        modelEntry?.reasoning_efforts === undefined
      ) {
        const targetSupplierId = input.supplier_id;
        const targetModel = input.model.trim();
        const targetProtocol = input.protocol;
        const targetKeyId = input.key_id;
        void api
          .probeModelReasoning(
            targetSupplierId,
            targetModel,
            targetProtocol,
            targetKeyId,
          )
          .then(async (probeRes) => {
            await applyActionResponse(
              { config: probeRes.config, warnings: probeRes.warnings },
              probeRes.report.supported.length > 0
                ? `${targetModel} · ${t.reasoningProbeDone(probeRes.report.supported.join(" / "))}`
                : `${targetModel} · ${t.reasoningUnsupported}`,
            );
          })
          .catch(() => {});
      }
    } catch (error) {
      showToast(errorText(error), "error");
      throw error;
    } finally {
      setSaving(false);
    }
  };

  const editBinding = async (id: string, input: AgentConfigInput) => {
    setSaving(true);
    try {
      const res = await api.editBinding(agent, env, id, input);
      await applyActionResponse(res, t.bindingSaved);
    } catch (error) {
      showToast(errorText(error), "error");
      throw error;
    } finally {
      setSaving(false);
    }
  };

  const setDefaultBinding = async (binding: AgentConfig) => {
    setSaving(true);
    try {
      const res = await api.setDefaultBinding(agent, env, binding.id);
      await applyActionResponse(res, t.bindingDefaultUpdated);
    } catch (error) {
      showToast(errorText(error), "error");
    } finally {
      setSaving(false);
    }
  };

  const setDefaultRouteAlias = async (alias: string) => {
    setSaving(true);
    try {
      const res = await api.setDefaultRouteAlias(agent, env, alias);
      await applyActionResponse(res, t.bindingDefaultUpdated);
    } catch (error) {
      showToast(errorText(error), "error");
    } finally {
      setSaving(false);
    }
  };

  const addSupplierBinding = async (input: SupplierBindingInput) => {
    setSaving(true);
    try {
      const res = await api.addSupplierBinding(agent, env, input);
      await applyActionResponse(res, t.supplierBindingSaved);
    } catch (error) {
      showToast(errorText(error), "error");
      throw error;
    } finally {
      setSaving(false);
    }
  };

  const editSupplierBinding = async (
    id: string,
    input: SupplierBindingInput,
  ) => {
    setSaving(true);
    try {
      const res = await api.editSupplierBinding(agent, env, id, input);
      await applyActionResponse(res, t.supplierBindingSaved);
    } catch (error) {
      showToast(errorText(error), "error");
      throw error;
    } finally {
      setSaving(false);
    }
  };

  const toggleSupplierBindingEnabled = async (binding: SupplierBinding) => {
    setSaving(true);
    try {
      const res = await api.setSupplierBindingEnabled(
        agent,
        env,
        binding.id,
        !binding.enabled,
      );
      await applyActionResponse(res, t.bindingEnabledUpdated);
    } catch (error) {
      showToast(errorText(error), "error");
    } finally {
      setSaving(false);
    }
  };

  const deleteSupplierBinding = (binding: SupplierBinding) => {
    const supplier = config?.suppliers.find(
      (item) => item.id === binding.supplier_id,
    );
    const name = supplier?.name ?? binding.supplier_id;
    setConfirm({
      title: t.supplierBindingDeleteTitle,
      description: t.supplierBindingDeleteConfirm(name),
      confirmLabel: t.delete,
      onConfirm: async () => {
        const res = await api.deleteSupplierBinding(agent, env, binding.id);
        await applyActionResponse(res, t.supplierBindingDeleted);
      },
    });
  };

  const toggleBindingEnabled = async (binding: AgentConfig) => {
    setSaving(true);
    try {
      const res = await api.setBindingEnabled(
        agent,
        env,
        binding.id,
        !binding.enabled,
      );
      await applyActionResponse(res, t.bindingEnabledUpdated);
    } catch (error) {
      showToast(errorText(error), "error");
    } finally {
      setSaving(false);
    }
  };

  const toggleAgentModel = async (
    supplierId: string,
    model: string,
    enabled: boolean,
  ) => {
    setSaving(true);
    try {
      const res = await api.toggleAgentModel(
        agent,
        env,
        supplierId,
        model,
        enabled,
      );
      await applyActionResponse(res, undefined);
    } catch (error) {
      showToast(errorText(error), "error");
    } finally {
      setSaving(false);
    }
  };

  const setAgentSupplierModels = async (
    supplierId: string,
    enabled: boolean,
  ) => {
    setSaving(true);
    try {
      const res = await api.setAgentSupplierModels(
        agent,
        env,
        supplierId,
        enabled,
      );
      await applyActionResponse(res, undefined);
    } catch (error) {
      showToast(errorText(error), "error");
    } finally {
      setSaving(false);
    }
  };

  const setAgentAllModels = async (enabled: boolean) => {
    setSaving(true);
    try {
      const res = await api.setAgentAllModels(agent, env, enabled);
      await applyActionResponse(res, undefined);
    } catch (error) {
      showToast(errorText(error), "error");
    } finally {
      setSaving(false);
    }
  };

  const setAntigravityWireProtocol = async (protocol: Protocol) => {
    setSaving(true);
    try {
      const res = await api.setAntigravityWireProtocol(agent, env, protocol);
      await applyActionResponse(res, t.settingsSaved);
    } catch (error) {
      showToast(errorText(error), "error");
    } finally {
      setSaving(false);
    }
  };

  const connectCurrentAgent = async () => {
    setSaving(true);
    try {
      const updated = await api.connectAgent(agent, env);
      setConfig(updated);
      await refreshDetected();
      showToast(t.connectedToast, "success");
    } catch (error) {
      showToast(errorText(error), "error");
    } finally {
      setSaving(false);
    }
  };

  const rewriteCurrentAgent = async () => {
    setSaving(true);
    try {
      const updated = await api.rewriteAgent(agent, env);
      setConfig(updated);
      await refreshDetected();
      showToast(t.rewritten, "success");
    } catch (error) {
      showToast(errorText(error), "error");
    } finally {
      setSaving(false);
    }
  };

  const disconnectCurrentAgent = async () => {
    const info = envInfos.find((item) => item.env === env);
    const label = `${AGENT_LABELS[agent]}${info && !info.host ? ` ${info.label}` : ""}`;
    const isShared = agent === "agy" || agent === "antigravity";
    setConfirm({
      title: `${t.disconnectConfirmTitle} · ${label}`,
      description: (
        <>
          <span className="block">{t.disconnectConfirmDesc(label)}</span>
          {isShared ? (
            <span className="mt-2 block rounded-md bg-status-warn-bg px-3 py-2 text-xs text-status-warn">
              {t.disconnectSharedWarn}
            </span>
          ) : null}
        </>
      ),
      confirmLabel: t.disconnect,
      onConfirm: async () => {
        const updated = await api.disconnectAgent(agent, env);
        setConfig(updated);
        await refreshDetected();
        showToast(t.disconnected, "success");
      },
    });
  };

  const previewCurrentAgent = async () => {
    return api.previewAgentApply(agent, env);
  };

  const deleteBinding = async (binding: AgentConfig) => {
    const supplier = config?.suppliers.find(
      (item) => item.id === binding.supplier_id,
    );
    const account = binding.key_id
      ? (supplier?.keys.find((key) => key.id === binding.key_id)?.name ?? "—")
      : t.followDefault;
    const info = envInfos.find((item) => item.env === env);
    const agentLabel = `${AGENT_LABELS[agent]}${info && !info.host ? ` ${info.label}` : ""}`;
    setConfirm({
      title: t.deleteBindingTitle,
      description: (
        <>
          <span className="block">{t.deleteBindingConfirm}</span>
          <span className="mt-2 block rounded-md border border-border bg-background px-3 py-2">
            <span className="block font-mono font-semibold text-foreground">
              {binding.alias || binding.model || "—"}
            </span>
            <span className="mt-0.5 block">
              {agentLabel} · {supplier?.name ?? binding.supplier_id}
            </span>
            <span className="mt-0.5 block">
              {PROTOCOL_LABELS[binding.protocol]} · {t.accounts}: {account}
            </span>
          </span>
          <span className="mt-2 block text-xs text-subtle-foreground">
            {t.deleteBindingHint}
          </span>
        </>
      ),
      confirmLabel: t.delete,
      onConfirm: async () => {
        const res = await api.deleteBinding(agent, env, binding.id);
        await applyActionResponse(res, t.bindingDeleted);
      },
    });
  };

  const saveProxyPort = async (port: number) => {
    const res = await api.saveProxyPort(port);
    await applyActionResponse(res, t.proxyPortSaved);
    const nextStatus = await api.getProxyStatus().catch(() => null);
    if (nextStatus) setProxyStatus(nextStatus);
  };

  const resetProxyToken = async () => {
    const res = await api.resetProxyToken();
    await applyActionResponse(res, t.tokenResetDone);
  };

  const toggleWslBridge = async (enabled: boolean) => {
    try {
      const nextStatus = await api.setWslBridgeEnabled(enabled);
      setProxyStatus(nextStatus);
      setConfig((current) =>
        current
          ? {
              ...current,
              proxy: { ...current.proxy, auto_start_wsl_bridge: enabled },
            }
          : current,
      );
    } catch (error) {
      showToast(errorText(error), "error");
    }
  };

  const reprobeWslBridge = async () => {
    const nextStatus = await api.reprobeWslBridge();
    setProxyStatus(nextStatus);
  };

  const toggleAutostart = async (enabled: boolean) => {
    try {
      const actual = await api.setAutostartEnabled(enabled);
      setAutostartEnabled(actual);
      showToast(actual ? t.autostartEnabled : t.autostartDisabled, "success");
    } catch (error) {
      showToast(errorText(error), "error");
    }
  };

  const saveSync = async (sync: SyncConfig) => {
    const updated = await api.saveSyncConfig(sync);
    setConfig(updated);
  };

  const syncAction = async (action: "push" | "pull" | "merge") => {
    const result =
      action === "push"
        ? await api.syncPush()
        : action === "pull"
          ? await api.syncPull()
          : await api.syncMerge();
    await applyActionResponse(
      { config: result.config, warnings: result.warnings },
      `${t.syncDone} · +${result.report.suppliers_added} / ~${result.report.bindings_updated}`,
    );
    return result.config.sync;
  };

  const checkUpdate = async () => {
    setUpdateStatus("checking");
    setUpdateError(null);
    try {
      const info = await api.checkUpdate();
      setUpdateInfo(info);
      setUpdateStatus(info.has_update ? "available" : "latest");
    } catch (error) {
      setUpdateInfo(null);
      setUpdateError(errorText(error));
      setUpdateStatus("error");
    }
  };

  const closeSettings = () => {
    setSettingsOpen(false);
    setUpdateOpen(false);
    setUpdateStatus("idle");
    setUpdateInfo(null);
    setUpdateError(null);
  };

  const openExternal = async (url: string) => {
    if (isTauri) {
      await openUrl(url);
    } else {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  };

  const renderContent = () => {
    if (loading) {
      return (
        <div className="flex h-64 items-center justify-center gap-2 text-xs text-muted-foreground">
          <Loader2 className="size-4 animate-spin" />
          {t.loading}
        </div>
      );
    }
    if (loadError) {
      return (
        <div className="flex h-64 flex-col items-center justify-center gap-3 rounded-xl border border-red-200 bg-red-50 text-red-700 dark:border-red-500/30 dark:bg-red-500/15 dark:text-red-300">
          <AlertCircle className="size-6" />
          <p className="text-xs font-semibold">
            {t.errorPrefix}
            {loadError}
          </p>
          <Button size="sm" variant="outline" onClick={() => void reload()}>
            {t.redetect}
          </Button>
        </div>
      );
    }
    if (!config) return null;
    if (section === "agents") {
      return (
        <AgentPage
          config={config}
          detected={detected}
          envInfos={envInfos}
          agent={agent}
          env={env}
          search={search}
          onSelect={selectAgent}
          t={t}
          busy={saving}
          onAdd={addBinding}
          onEdit={editBinding}
          onDelete={deleteBinding}
          onSetDefault={setDefaultBinding}
          onSetDefaultAlias={setDefaultRouteAlias}
          onToggleEnabled={toggleBindingEnabled}
          onAddSupplierBinding={addSupplierBinding}
          onEditSupplierBinding={editSupplierBinding}
          onDeleteSupplierBinding={deleteSupplierBinding}
          onToggleSupplierBindingEnabled={toggleSupplierBindingEnabled}
          onToggleAgentModel={toggleAgentModel}
          onSetAgentSupplierModels={setAgentSupplierModels}
          onSetAgentAllModels={setAgentAllModels}
          onSetWireProtocol={setAntigravityWireProtocol}
          onConnect={connectCurrentAgent}
          onRewrite={rewriteCurrentAgent}
          onDisconnect={disconnectCurrentAgent}
          onPreview={previewCurrentAgent}
          onTest={testModel}
          onProbeReasoning={probeModelReasoning}
          onRefreshModels={refreshModels}
        />
      );
    }
    return (
      <SupplierPage
        config={config}
        search={search}
        t={t}
        busy={busy}
        testProgress={testProgress}
        onAdd={() => setSupplierDialog({ open: true, supplier: null })}
        onEdit={(supplier) => setSupplierDialog({ open: true, supplier })}
        onDelete={deleteSupplier}
        onProbe={probeSupplier}
        onFetchModels={fetchModels}
        onTestAll={testAll}
        onCancelTestAll={cancelTestAll}
        onTestModelAll={testModelAllProtocols}
        onToggleModelEnabled={toggleSupplierModelEnabled}
        onUpdateModelDefaults={updateSupplierModelDefaults}
        onProbeReasoning={probeModelReasoning}
      />
    );
  };
  const content = renderContent();
  const isFullBleed = !loading && !loadError && config != null;

  return (
    <div className="relative flex h-screen flex-col overflow-hidden bg-background text-foreground">
      <Header
        section={section}
        onSection={setSection}
        search={search}
        onSearch={setSearch}
        onRedetect={() => void reload()}
        onSettings={() => openSettings("general")}
        onOpenProxySettings={() => openSettings("proxy")}
        proxyStatus={proxyStatus}
        theme={theme}
        onToggleTheme={() => setTheme((current) => (current === "dark" ? "light" : "dark"))}
        t={t}
      />

      {isFullBleed ? (
        <main className="flex min-h-0 flex-1 overflow-hidden">{content}</main>
      ) : (
        <main className="flex-1 overflow-y-auto">
          <div className="mx-auto w-full max-w-[1200px] px-5 py-6">{content}</div>
        </main>
      )}

      <SupplierDialog
        open={supplierDialog.open}
        supplier={supplierDialog.supplier}
        t={t}
        saving={saving}
        onClose={() => setSupplierDialog({ open: false, supplier: null })}
        onSubmit={submitSupplier}
      />

      <SettingsDialog
        open={settingsOpen}
        initialTab={settingsTab}
        config={config ?? FALLBACK_CONFIG}
        proxyStatus={proxyStatus}
        autostartEnabled={autostartEnabled}
        t={t}
        lang={lang}
        onLang={setLang}
        theme={theme}
        onTheme={setTheme}
        onClose={closeSettings}
        onSaveProxyPort={saveProxyPort}
        onResetProxyToken={resetProxyToken}
        onToggleWslBridge={toggleWslBridge}
        onReprobeWslBridge={reprobeWslBridge}
        onToggleAutostart={toggleAutostart}
        onSyncSave={saveSync}
        onTestGist={(token, gistId) => api.testGistConnection(token, gistId || undefined)}
        onSyncAction={syncAction}
        version={version}
        updateStatus={updateStatus}
        updateInfo={updateInfo}
        updateError={updateError}
        onCheckUpdate={checkUpdate}
        onViewUpdate={() => setUpdateOpen(true)}
        pathEnv={pathEnv}
        onRedetect={reload}
      />

      <UpdateDialog
        open={updateOpen}
        info={updateInfo}
        t={t}
        onClose={() => setUpdateOpen(false)}
        onOpenUrl={(url) => void openExternal(url)}
      />

      <Dialog open={confirm != null} onOpenChange={(open) => !open && setConfirm(null)}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle className="flex items-center gap-2">
              <AlertTriangle className="size-4 shrink-0 text-status-danger" />
              <span>{confirm?.title}</span>
            </DialogTitle>
            <DialogDescription className="pt-1 text-xs leading-relaxed text-muted-foreground">
              {confirm?.description}
            </DialogDescription>
          </DialogHeader>

          <DialogFooter>
            {confirm?.blocked ? (
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => setConfirm(null)}
              >
                {t.close}
              </Button>
            ) : (
              <>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() => setConfirm(null)}
                >
                  {t.cancel}
                </Button>
                <Button
                  type="button"
                  variant="destructive"
                  size="sm"
                  onClick={() => {
                    const action = confirm?.onConfirm;
                    setConfirm(null);
                    if (action) {
                      void action().catch((error) =>
                        showToast(errorText(error), "error"),
                      );
                    }
                  }}
                >
                  {confirm?.confirmLabel}
                </Button>
              </>
            )}
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <div className="pointer-events-none fixed bottom-4 right-4 z-[100] flex w-80 flex-col gap-2">
        {toasts.map((toast) => (
          <div
            key={toast.id}
            className={`pointer-events-auto flex items-start gap-2 rounded-lg border px-3 py-2.5 text-xs shadow-lg ${
              toast.kind === "error"
                ? "border-status-danger/30 bg-card text-status-danger"
                : toast.kind === "success"
                  ? "border-status-ok/30 bg-card text-status-ok"
                  : "border-border-strong bg-card text-foreground"
            }`}
          >
            {toast.kind === "error" ? (
              <AlertCircle className="mt-0.5 size-3.5 shrink-0" />
            ) : (
              <CheckCircle2 className="mt-0.5 size-3.5 shrink-0" />
            )}
            <span className="flex-1 leading-snug text-foreground">{toast.message}</span>
            <button
              type="button"
              onClick={() =>
                setToasts((current) => current.filter((item) => item.id !== toast.id))
              }
              aria-label={t.close}
              className="text-subtle-foreground transition-colors hover:text-foreground"
            >
              <X className="size-3.5" />
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}
