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
import { SettingsDialog } from "@/components/settings/SettingsDialog";
import { UpdateDialog } from "@/components/settings/UpdateDialog";
import { api, isTauri } from "@/lib/api";
import { messages, type Lang } from "@/lib/i18n";
import type {
  AgentConfig,
  AgentConfigInput,
  AgentKind,
  Config,
  DetectedAgent,
  Env,
  EnvInfo,
  ModelTestResult,
  Protocol,
  Supplier,
  SupplierInput,
  SyncConfig,
  UpdateInfo,
  UpdateStatus,
} from "@/lib/types";
import { AGENT_LABELS, PROTOCOL_LABELS, emptyAgents } from "@/lib/types";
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

export default function App() {
  const [config, setConfig] = useState<Config | null>(null);
  const [detected, setDetected] = useState<DetectedAgent[]>([]);
  const [envInfos, setEnvInfos] = useState<EnvInfo[]>([]);
  const envInitialized = useRef(false);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [section, setSection] = useState<Section>("suppliers");
  const [agent, setAgent] = useState<AgentKind>("codex");
  const [env, setEnv] = useState<Env>("wsl");
  const [search, setSearch] = useState("");
  const [supplierDialog, setSupplierDialog] = useState<{
    open: boolean;
    supplier: Supplier | null;
  }>({ open: false, supplier: null });
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [busy, setBusy] = useState<Record<string, string>>({});
  const [saving, setSaving] = useState(false);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmState | null>(null);
  const [version, setVersion] = useState("0.1.0");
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
    }, 4000);
  }, []);

  const selectAgent = useCallback((nextAgent: AgentKind, nextEnv: Env) => {
    setAgent(nextAgent);
    setEnv(nextEnv);
  }, []);

  const reload = useCallback(async () => {
    setLoading(true);
    setLoadError(null);
    try {
      const [nextConfig, nextEnvInfos, nextDetected, nextVersion, nextPath] =
        await Promise.all([
          api.getConfig(),
          api.getEnvInfos(),
          api.detectAgents(),
          api.getAppVersion(),
          api.getPathEnv(),
        ]);
      setConfig(nextConfig);
      setEnvInfos(nextEnvInfos);
      setDetected(nextDetected);
      setVersion(nextVersion);
      setPathEnv(nextPath);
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
    let unlisten: (() => void) | undefined;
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
      if (active) {
        unlisten = fn;
      } else {
        fn();
      }
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  // 首次加载默认选中宿主机环境；之后保留用户的选择。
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
      const updated = supplierDialog.supplier
        ? await api.editSupplier(supplierDialog.supplier.id, input)
        : await api.addSupplier(input);
      setConfig(updated);
      setSupplierDialog({ open: false, supplier: null });
      showToast(supplierDialog.supplier ? t.editSupplier : t.addSupplier, "success");

      // 新建的中转站协议完全由探测决定，保存后在后台探测并拉取模型。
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
          [envs?.wsl, envs?.windows].some((slot) =>
            slot?.bindings.some(
              (binding: AgentConfig) => binding.supplier_id === supplier.id,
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
        const updated = await api.deleteSupplier(supplier.id);
        setConfig(updated);
        showToast(t.delete, "success");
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
      setConfig(result.config);
      showToast(`${t.modelsFetched}: ${result.models.length}`, "success");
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

  const testAll = async (supplier: Supplier, keyId?: string) => {
    setBusy((current) => ({ ...current, [supplier.id]: "test" }));
    try {
      const result = await api.testSupplierModels(supplier.id, keyId);
      setConfig(result.config);
      const ok = result.outcomes.filter((outcome) => outcome.result.ok).length;
      showToast(`${t.testDone}: ${ok}/${result.outcomes.length}`, "success");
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

  /**
   * 逐协议测试同一个模型。忙碌状态由调用它的那一行自己维护，
   * 这里不写全局 busy，否则所有行会一起转圈、看起来像全测了。
   */
  const testModelAllProtocols = async (
    supplier: Supplier,
    model: string,
    protocols: Protocol[],
    keyId?: string,
  ) => {
    if (protocols.length === 0) return;
    try {
      const results: { protocol: Protocol; ok: boolean; latency: number }[] = [];
      let last: Config | null = null;
      for (const protocol of protocols) {
        const result = await api.testSupplierModel(supplier.id, model, protocol, keyId);
        last = result.config;
        results.push({
          protocol,
          ok: result.result.ok,
          latency: result.result.latency_ms,
        });
      }
      if (last) setConfig(last);
      const detail = results
        .map(
          (item) =>
            `${PROTOCOL_LABELS[item.protocol]} ${item.ok ? "✓" : "✗"} ${item.latency} ms`,
        )
        .join(" · ");
      showToast(
        `${model} · ${detail}`,
        results.some((item) => item.ok) ? "success" : "error",
      );
    } catch (error) {
      showToast(errorText(error), "error");
    }
  };

  const addBinding = async (input: AgentConfigInput, activate: boolean) => {
    setSaving(true);
    try {
      const updated = await api.addBinding(agent, env, input, activate);
      setConfig(updated);
      if (activate) {
        const nextDetected = await api.detectAgents().catch(() => null);
        if (nextDetected) setDetected(nextDetected);
      }
      showToast(activate ? t.bindingActivated : t.bindingSaved, "success");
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
      const wasActive = config?.agents[agent]?.[env]?.active === id;
      const updated = await api.editBinding(agent, env, id, input);
      setConfig(updated);
      if (wasActive) {
        const nextDetected = await api.detectAgents().catch(() => null);
        if (nextDetected) setDetected(nextDetected);
      }
      showToast(t.bindingSaved, "success");
    } catch (error) {
      showToast(errorText(error), "error");
      throw error;
    } finally {
      setSaving(false);
    }
  };

  const activateBinding = async (binding: { id: string }) => {
    setSaving(true);
    try {
      const updated = await api.activateBinding(agent, env, binding.id);
      setConfig(updated);
      const nextDetected = await api.detectAgents();
      setDetected(nextDetected);
      showToast(t.bindingActivated, "success");
    } catch (error) {
      showToast(errorText(error), "error");
    } finally {
      setSaving(false);
    }
  };

  const rewriteCurrentAgent = async () => {
    setSaving(true);
    try {
      await api.rewriteAgent(agent, env);
      const nextDetected = await api.detectAgents();
      setDetected(nextDetected);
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
            <span className="mt-2 block rounded-md border border-amber-200 bg-amber-50 px-2.5 py-2 text-xs text-amber-800 dark:border-amber-500/30 dark:bg-amber-500/15 dark:text-amber-200">
              {t.disconnectSharedWarn}
            </span>
          ) : null}
        </>
      ),
      confirmLabel: t.disconnect,
      onConfirm: async () => {
        const updated = await api.disconnectAgent(agent, env);
        setConfig(updated);
        const nextDetected = await api.detectAgents();
        setDetected(nextDetected);
        showToast(t.disconnected, "success");
      },
    });
  };

  const previewBinding = async (binding: AgentConfig) => {
    return api.previewBindingApply(agent, env, binding.id);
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
          <span className="mt-2 block rounded-md border border-border/40 bg-muted/20 px-2.5 py-2">
            <span className="block font-semibold text-foreground">
              {binding.model || "—"}
            </span>
            <span className="mt-0.5 block">
              {agentLabel} · {supplier?.name ?? binding.supplier_id}
            </span>
            <span className="mt-0.5 block">
              {PROTOCOL_LABELS[binding.protocol]} · {t.accounts}: {account}
            </span>
          </span>
          <span className="mt-2 block text-[10px] text-muted-foreground/80">
            {t.deleteBindingHint}
          </span>
        </>
      ),
      confirmLabel: t.delete,
      onConfirm: async () => {
        const updated = await api.deleteBinding(agent, env, binding.id);
        setConfig(updated);
        showToast(t.bindingDeleted, "success");
      },
    });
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
    setConfig(result.config);
    showToast(
      `${t.syncDone} · +${result.report.suppliers_added} / ~${result.report.bindings_updated}`,
      "success",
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
          onActivate={activateBinding}
          onRewrite={rewriteCurrentAgent}
          onDisconnect={disconnectCurrentAgent}
          onPreview={previewBinding}
          onTest={testModel}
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
        onAdd={() => setSupplierDialog({ open: true, supplier: null })}
        onEdit={(supplier) => setSupplierDialog({ open: true, supplier })}
        onDelete={deleteSupplier}
        onProbe={probeSupplier}
        onFetchModels={fetchModels}
        onTestAll={testAll}
        onTestModelAll={testModelAllProtocols}
      />
    );
  };
  const content = renderContent();

  return (
    <div className="relative flex h-screen flex-col overflow-hidden bg-background text-foreground">
      <Header
        section={section}
        onSection={setSection}
        search={search}
        onSearch={setSearch}
        onAdd={() => setSupplierDialog({ open: true, supplier: null })}
        addLabel={t.addSupplier}
        onRedetect={() => void reload()}
        onSettings={() => setSettingsOpen(true)}
        theme={theme}
        onToggleTheme={() => setTheme((current) => (current === "dark" ? "light" : "dark"))}
        t={t}
      />

      <main className="mx-auto w-full max-w-[1200px] flex-1 overflow-y-auto px-5 py-5">
        {content}
      </main>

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
        config={
          config ?? {
            version: 5,
            suppliers: [],
            agents: emptyAgents(),
            migrated_from_v1: false,
          }
        }
        t={t}
        lang={lang}
        onLang={setLang}
        theme={theme}
        onTheme={setTheme}
        onClose={closeSettings}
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
        <DialogContent className="gap-0 overflow-hidden rounded-2xl border-border bg-card p-6 shadow-2xl sm:max-w-md">
          <div className="flex items-start gap-3.5">
            <div className="flex size-9 shrink-0 items-center justify-center rounded-full border border-red-200 bg-red-50 text-red-600 dark:border-red-500/30 dark:bg-red-500/15 dark:text-red-400">
              <AlertTriangle className="size-4" />
            </div>
            <div className="min-w-0 flex-1">
              <DialogHeader className="gap-1 pb-0">
                <DialogTitle className="text-base font-bold tracking-tight text-foreground">
                  {confirm?.title}
                </DialogTitle>
                <DialogDescription className="pt-1 text-xs leading-relaxed text-muted-foreground">
                  {confirm?.description}
                </DialogDescription>
              </DialogHeader>
            </div>
          </div>

          <DialogFooter className="mt-5 border-t border-border pt-4">
            <div className="flex w-full justify-end gap-2">
              {confirm?.blocked ? (
                <Button
                  type="button"
                  variant="outline"
                  onClick={() => setConfirm(null)}
                  className="h-8 px-4 text-xs font-semibold"
                >
                  {t.close}
                </Button>
              ) : (
                <>
                  <Button
                    type="button"
                    variant="outline"
                    onClick={() => setConfirm(null)}
                    className="h-8 px-4 text-xs font-semibold"
                  >
                    {t.cancel}
                  </Button>
                  <Button
                    type="button"
                    variant="destructive"
                    onClick={() => {
                      const action = confirm?.onConfirm;
                      setConfirm(null);
                      if (action) {
                        void action().catch((error) =>
                          showToast(errorText(error), "error"),
                        );
                      }
                    }}
                    className="h-8 bg-red-600 px-4 text-xs font-semibold text-white hover:bg-red-700"
                  >
                    {confirm?.confirmLabel}
                  </Button>
                </>
              )}
            </div>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <div className="pointer-events-none fixed bottom-4 right-4 z-[100] flex w-80 flex-col gap-2">
        {toasts.map((toast) => (
          <div
            key={toast.id}
            className={`pointer-events-auto flex items-start gap-2 rounded-lg border bg-card px-3 py-2.5 text-xs shadow-lg ${
              toast.kind === "error"
                ? "border-red-200 bg-red-50 text-red-700 dark:border-red-500/30 dark:bg-red-950/90 dark:text-red-200"
                : toast.kind === "success"
                  ? "border-emerald-200 bg-emerald-50 text-emerald-700 dark:border-emerald-500/30 dark:bg-emerald-950/90 dark:text-emerald-200"
                  : "border-border text-foreground"
            }`}
          >
            {toast.kind === "error" ? (
              <AlertCircle className="mt-0.5 size-3.5 shrink-0" />
            ) : (
              <CheckCircle2 className="mt-0.5 size-3.5 shrink-0" />
            )}
            <span className="flex-1 leading-snug">{toast.message}</span>
            <button
              onClick={() =>
                setToasts((current) => current.filter((item) => item.id !== toast.id))
              }
              className="text-muted-foreground/50 hover:text-foreground"
            >
              <X className="size-3" />
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}
