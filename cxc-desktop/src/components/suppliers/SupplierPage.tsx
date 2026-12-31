import { useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  Check,
  Copy,
  Download,
  Edit2,
  Loader2,
  MoreHorizontal,
  Plus,
  RefreshCw,
  Search,
  Server,
  SlidersHorizontal,
  Sparkles,
  Square,
  Trash2,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { CxcSelect } from "@/components/ui/select";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { StatusDot, type StatusTone } from "@/components/ui/status-dot";
import type { Messages } from "@/lib/i18n";
import type {
  Config,
  Protocol,
  ReasoningProbeReport,
  Supplier,
  SupplierModel,
  SupplierModelDefaultsInput,
} from "@/lib/types";
import { PROTOCOL_FULL_LABELS, PROTOCOL_LABELS, effectiveKey } from "@/lib/types";
import { errorText } from "@/lib/utils";

function latencyClass(latency?: number) {
  if (latency == null) return "text-subtle-foreground";
  if (latency < 400) return "text-status-ok";
  if (latency < 900) return "text-status-warn";
  return "text-status-danger";
}

function statusOf(supplier: Supplier): StatusTone {
  const tested = supplier.models.filter((model) => model.last_ok != null);
  if (tested.length === 0) return "idle";
  return tested.some((model) => model.last_ok) ? "ok" : "danger";
}

function lastLatencyOf(supplier: Supplier): number | undefined {
  const okModels = supplier.models.filter(
    (model) => model.last_ok === true && model.latency_ms != null,
  );
  if (okModels.length === 0) return undefined;
  okModels.sort((a, b) => (b.last_test ?? "").localeCompare(a.last_test ?? ""));
  return okModels[0]?.latency_ms;
}

function latencyText(supplier: Supplier, t: Messages): string {
  const latency = lastLatencyOf(supplier);
  if (latency != null) return `${latency} ms`;
  return supplier.models.some((model) => model.last_ok != null)
    ? t.failed
    : t.never;
}

function latencyColorClass(supplier: Supplier): string {
  const latency = lastLatencyOf(supplier);
  if (latency != null) return latencyClass(latency);
  return supplier.models.some((model) => model.last_ok != null)
    ? "text-status-danger"
    : "text-subtle-foreground";
}

function formatTime(value?: string) {
  if (!value) return "";
  try {
    return new Date(value).toLocaleString();
  } catch {
    return value;
  }
}

interface TestProgressState {
  done: number;
  total: number;
  skipped: number;
}

interface SupplierPageProps {
  config: Config;
  search: string;
  t: Messages;
  busy: Record<string, string>;
  testProgress: Record<string, TestProgressState>;
  onAdd: () => void;
  onEdit: (supplier: Supplier) => void;
  onDelete: (supplier: Supplier) => void;
  onProbe: (supplier: Supplier) => void;
  onFetchModels: (supplier: Supplier) => void;
  onTestAll: (supplier: Supplier, keyId?: string) => void;
  onCancelTestAll: (supplierId: string) => void;
  onTestModelAll: (
    supplier: Supplier,
    model: string,
    protocols: Protocol[],
    keyId?: string,
  ) => Promise<void>;
  onToggleModelEnabled: (
    supplierId: string,
    model: string,
    enabled: boolean,
  ) => Promise<void>;
  onUpdateModelDefaults: (
    supplierId: string,
    model: string,
    input: SupplierModelDefaultsInput,
  ) => Promise<void>;
  onProbeReasoning: (
    supplierId: string,
    model: string,
    protocol: Protocol,
    keyId?: string,
  ) => Promise<ReasoningProbeReport>;
}

export function SupplierPage({
  config,
  search,
  t,
  busy,
  testProgress,
  onAdd,
  onEdit,
  onDelete,
  onProbe,
  onFetchModels,
  onTestAll,
  onCancelTestAll,
  onTestModelAll,
  onToggleModelEnabled,
  onUpdateModelDefaults,
  onProbeReasoning,
}: SupplierPageProps) {
  const [selectedId, setSelectedId] = useState<string | null>(
    () => config.suppliers[0]?.id ?? null,
  );
  const [testKeyId, setTestKeyId] = useState<string | undefined>(undefined);
  const [editingModel, setEditingModel] = useState<SupplierModel | null>(null);
  const [modelQuery, setModelQuery] = useState("");
  const [modelFilter, setModelFilter] = useState<"all" | "ok" | "fail">("all");
  const [moreOpen, setMoreOpen] = useState(false);
  const [copiedUrl, setCopiedUrl] = useState(false);
  const moreMenuRef = useRef<HTMLDivElement>(null);

  const suppliers = useMemo(() => {
    const query = search.trim().toLowerCase();
    if (!query) return config.suppliers;
    return config.suppliers.filter((supplier) => {
      const haystack = [
        supplier.name,
        supplier.base_url,
        supplier.remark ?? "",
        ...supplier.models.map((model) => model.model),
      ]
        .join(" ")
        .toLowerCase();
      return haystack.includes(query);
    });
  }, [config.suppliers, search]);

  const active =
    suppliers.find((supplier) => supplier.id === selectedId) ??
    suppliers[0] ??
    null;

  useEffect(() => {
    if (active && active.id !== selectedId) {
      setSelectedId(active.id);
    }
  }, [active, selectedId]);

  useEffect(() => {
    setModelQuery("");
    setModelFilter("all");
    setTestKeyId(undefined);
    setMoreOpen(false);
  }, [active?.id]);

  useEffect(() => {
    if (!moreOpen) return;
    const handlePointerDown = (event: PointerEvent) => {
      if (!moreMenuRef.current?.contains(event.target as Node)) {
        setMoreOpen(false);
      }
    };
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setMoreOpen(false);
    };
    document.addEventListener("pointerdown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("pointerdown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [moreOpen]);

  const copyBaseUrl = async (url: string) => {
    if (!url || !navigator.clipboard) return;
    try {
      await navigator.clipboard.writeText(url);
      setCopiedUrl(true);
      window.setTimeout(() => setCopiedUrl(false), 1600);
    } catch {
      // 剪贴板不可用时静默忽略
    }
  };

  const testAccount = effectiveKey(active ?? undefined, testKeyId);
  const enabledModelsCount = active
    ? active.models.filter((item) => item.enabled !== false).length
    : 0;

  const filteredModels = useMemo(() => {
    if (!active) return [];
    const q = modelQuery.trim().toLowerCase();
    return active.models.filter((item) => {
      if (modelFilter === "ok" && item.last_ok !== true) return false;
      if (modelFilter === "fail" && item.last_ok !== false) return false;
      if (q && !item.model.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [active, modelQuery, modelFilter]);

  const protocolsFor = (model: SupplierModel): Protocol[] => {
    if (model.protocols.length) return model.protocols;
    if (active?.protocols.length) return active.protocols;
    return ["chat_completions", "responses", "messages", "genai"];
  };

  if (config.suppliers.length === 0) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-3 bg-card py-20 text-center">
        <Server className="size-8 text-subtle-foreground/60" />
        <div>
          <p className="text-[13px] font-medium text-foreground">{t.noSuppliers}</p>
          <p className="mt-1 text-xs text-muted-foreground">{t.addFirstSupplier}</p>
        </div>
        <Button size="sm" onClick={onAdd} className="mt-1">
          <Plus className="size-3.5" />
          {t.addSupplier}
        </Button>
      </div>
    );
  }

  const activeAction = active ? busy[active.id] : undefined;
  const activeProgress = active ? testProgress[active.id] : undefined;
  const isTestingActive = activeAction === "test";

  return (
    <div className="flex h-full min-h-0 w-full flex-col md:flex-row">
      <nav
        aria-label={t.sectionSuppliers}
        className="flex shrink-0 flex-col border-b border-border bg-background md:h-full md:w-[248px] md:border-r md:border-b-0"
      >
        <div className="flex shrink-0 items-center justify-between gap-2 px-3 pt-3 pb-2">
          <span className="truncate text-xs font-medium text-muted-foreground">
            {t.sectionSuppliers} ({suppliers.length})
          </span>
          <Button size="xs" onClick={onAdd} title={t.addSupplier}>
            <Plus className="size-3" />
            {t.addShort}
          </Button>
        </div>

        <div className="max-h-56 min-h-0 flex-1 overflow-y-auto overscroll-contain px-2 pb-3 md:max-h-none">
          {suppliers.length === 0 ? (
            <p className="px-2 py-6 text-center text-xs text-muted-foreground">
              {t.emptySearch}
            </p>
          ) : (
            <div className="space-y-0.5">
              {suppliers.map((supplier) => {
                const selected = supplier.id === active?.id;
                const status = statusOf(supplier);
                const progress = testProgress[supplier.id];
                const isTesting = busy[supplier.id] === "test";
                const protoText =
                  supplier.protocols.length > 0
                    ? supplier.protocols.map((p) => PROTOCOL_LABELS[p]).join(" / ")
                    : "—";
                return (
                  <button
                    key={supplier.id}
                    type="button"
                    onClick={() => setSelectedId(supplier.id)}
                    aria-current={selected ? "true" : undefined}
                    className={`group flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-2.5 text-left transition-colors duration-150 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/30 ${
                      selected
                        ? "bg-primary/[0.08] text-foreground"
                        : "text-muted-foreground hover:bg-accent hover:text-foreground"
                    }`}
                  >
                    <span className="min-w-0 flex-1">
                      <span className="flex items-center gap-1.5">
                        <StatusDot tone={status} size="sm" />
                        <span className="truncate text-[13px] font-medium text-foreground">
                          {supplier.name}
                        </span>
                      </span>
                      <span className="mt-0.5 block truncate pl-3 text-xs text-subtle-foreground">
                        {supplier.models.length} {t.models} · {protoText}
                      </span>
                    </span>

                    <span
                      className={`shrink-0 font-mono text-xs tabular-nums ${
                        isTesting ? "text-primary" : latencyColorClass(supplier)
                      }`}
                    >
                      {isTesting && progress
                        ? `${progress.done}/${progress.total}`
                        : latencyText(supplier, t)}
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </div>
      </nav>

      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-card">
        {!active ? (
          <div className="flex flex-1 items-center justify-center text-xs text-muted-foreground">
            {t.emptySearch}
          </div>
        ) : (
          <>
            <header className="shrink-0 border-b border-border px-6 py-3.5">
              <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
                <div className="flex min-w-0 items-center gap-2.5">
                  <StatusDot tone={statusOf(active)} size="sm" />
                  <h2 className="truncate text-base font-semibold tracking-tight text-foreground">
                    {active.name}
                  </h2>
                  <span className="shrink-0 text-xs tabular-nums text-subtle-foreground">
                    · {t.modelsEnabledSummary(enabledModelsCount, active.models.length)}
                  </span>
                </div>

                <div className="flex shrink-0 items-center gap-1.5">
                  <Button
                    size="sm"
                    variant="outline"
                    disabled={Boolean(activeAction)}
                    onClick={() => onFetchModels(active)}
                  >
                    {activeAction === "models" ? (
                      <Loader2 className="size-3.5 animate-spin" />
                    ) : (
                      <Download className="size-3.5" />
                    )}
                    {t.fetchModels}
                  </Button>

                  {isTestingActive ? (
                    <>
                      {activeProgress ? (
                        <span className="px-1 font-mono text-xs font-medium tabular-nums text-primary">
                          {activeProgress.done}/{activeProgress.total}
                        </span>
                      ) : null}
                      <Button
                        size="sm"
                        variant="outline"
                        onClick={() => onCancelTestAll(active.id)}
                        className="border-border-strong text-status-warn hover:bg-status-warn-bg hover:text-status-warn"
                      >
                        <Square className="size-3 fill-current" />
                        {t.stopTest}
                      </Button>
                    </>
                  ) : (
                    <Button
                      size="sm"
                      disabled={Boolean(activeAction)}
                      onClick={() => onTestAll(active, testAccount?.id)}
                    >
                      <Activity className="size-3.5" />
                      {t.testAll}
                    </Button>
                  )}

                  <div ref={moreMenuRef} className="relative">
                    <Button
                      size="icon-sm"
                      variant="ghost"
                      onClick={() => setMoreOpen((open) => !open)}
                      aria-label={t.moreActions}
                      aria-expanded={moreOpen}
                      title={t.moreActions}
                    >
                      <MoreHorizontal className="size-4" />
                    </Button>

                    {moreOpen ? (
                      <div className="absolute right-0 top-full z-50 mt-1.5 w-80 overflow-hidden rounded-lg border border-border-strong bg-popover text-popover-foreground shadow-lg">
                        <div className="space-y-2.5 px-3.5 py-3 text-xs">
                          <div className="flex items-center justify-between gap-2">
                            <span className="font-medium text-muted-foreground">
                              {t.supplierDetailsTitle}
                            </span>
                            {active.last_probe ? (
                              <span className="truncate text-subtle-foreground">
                                {formatTime(active.last_probe)}
                              </span>
                            ) : null}
                          </div>

                          <div className="space-y-0.5">
                            <span className="block text-subtle-foreground">
                              {t.baseUrl}
                            </span>
                            <button
                              type="button"
                              onClick={() => void copyBaseUrl(active.base_url)}
                              className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-md px-1.5 py-1 text-left font-mono text-foreground transition-colors duration-150 hover:bg-accent"
                              title={`${t.copyUrl}: ${active.base_url}`}
                            >
                              <span className="truncate">{active.base_url}</span>
                              {copiedUrl ? (
                                <Check className="size-3.5 shrink-0 text-status-ok" />
                              ) : (
                                <Copy className="size-3 shrink-0 text-subtle-foreground" />
                              )}
                            </button>
                          </div>

                          <div className="flex items-center justify-between gap-2">
                            <span className="text-subtle-foreground">{t.protocols}</span>
                            <span className="truncate text-foreground">
                              {active.protocols.length > 0
                                ? active.protocols
                                    .map((p) => PROTOCOL_LABELS[p])
                                    .join(" · ")
                                : "—"}
                            </span>
                          </div>

                          {active.remark ? (
                            <div className="flex items-start justify-between gap-2">
                              <span className="shrink-0 text-subtle-foreground">
                                {t.remark}
                              </span>
                              <span className="text-right text-foreground">
                                {active.remark}
                              </span>
                            </div>
                          ) : null}

                          {active.keys.length > 1 ? (
                            <div className="flex items-center justify-between gap-2 pt-0.5">
                              <span className="text-subtle-foreground">
                                {t.testAccount}
                              </span>
                              <div className="w-32">
                                <CxcSelect
                                  value={testAccount?.id ?? ""}
                                  onValueChange={(value) => setTestKeyId(value)}
                                  options={active.keys.map((key) => ({
                                    value: key.id,
                                    label: key.name,
                                  }))}
                                  size="xs"
                                />
                              </div>
                            </div>
                          ) : null}
                        </div>

                        <div className="border-t border-border p-1">
                          <button
                            type="button"
                            disabled={Boolean(activeAction)}
                            onClick={() => {
                              setMoreOpen(false);
                              onProbe(active);
                            }}
                            className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-xs text-foreground transition-colors duration-150 hover:bg-accent disabled:pointer-events-none disabled:opacity-45"
                          >
                            {activeAction === "probe" ? (
                              <Loader2 className="size-3.5 animate-spin text-muted-foreground" />
                            ) : (
                              <RefreshCw className="size-3.5 text-muted-foreground" />
                            )}
                            <span>{t.probe}</span>
                          </button>

                          <button
                            type="button"
                            disabled={Boolean(activeAction)}
                            onClick={() => {
                              setMoreOpen(false);
                              onEdit(active);
                            }}
                            className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-xs text-foreground transition-colors duration-150 hover:bg-accent disabled:pointer-events-none disabled:opacity-45"
                          >
                            <Edit2 className="size-3.5 text-muted-foreground" />
                            <span>{t.editSupplier}</span>
                          </button>

                          <button
                            type="button"
                            disabled={Boolean(activeAction)}
                            onClick={() => {
                              setMoreOpen(false);
                              onDelete(active);
                            }}
                            className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-xs text-status-danger transition-colors duration-150 hover:bg-status-danger-bg disabled:pointer-events-none disabled:opacity-45"
                          >
                            <Trash2 className="size-3.5" />
                            <span>{t.delete}</span>
                          </button>
                        </div>
                      </div>
                    ) : null}
                  </div>
                </div>
              </div>

              {active.models.length > 0 ? (
                <div className="mt-3 flex flex-wrap items-center justify-between gap-3">
                  <div className="relative w-56">
                    <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-subtle-foreground" />
                    <Input
                      value={modelQuery}
                      onChange={(event) => setModelQuery(event.target.value)}
                      placeholder={t.filterModelsInSupplier}
                      className="h-7 pl-8 text-xs"
                    />
                  </div>
                  <SegmentedControl<"all" | "ok" | "fail">
                    value={modelFilter}
                    onChange={setModelFilter}
                    size="sm"
                    options={[
                      { value: "all", label: t.filterAll },
                      { value: "ok", label: t.filterSuccess },
                      { value: "fail", label: t.filterFailed },
                    ]}
                  />
                </div>
              ) : null}
            </header>

            <div className="flex-1 overflow-y-auto overscroll-contain px-6 py-2">
              {active.models.length === 0 ? (
                <div className="my-4 rounded-lg border border-dashed border-border py-14 text-center text-xs text-muted-foreground">
                  {t.noModels}
                </div>
              ) : (
                <table className="w-full table-fixed border-collapse text-left">
                  <thead>
                    <tr className="border-b border-border text-xs font-medium text-subtle-foreground">
                      <th className="w-11 py-2 pr-2 font-medium">{t.enableModel.slice(0, 2)}</th>
                      <th className="px-2 py-2 font-medium">{t.supplierModelsColumn}</th>
                      <th className="w-32 px-2 py-2 font-medium">{t.status}</th>
                      <th className="w-20 py-2 pl-2 text-right font-medium">{t.actions}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {filteredModels.length === 0 ? (
                      <tr>
                        <td
                          colSpan={4}
                          className="py-10 text-center text-xs text-muted-foreground"
                        >
                          {t.emptySearch}
                        </td>
                      </tr>
                    ) : (
                      filteredModels.map((model) => (
                        <ModelRow
                          key={model.model}
                          model={model}
                          protocols={protocolsFor(model)}
                          busy={Boolean(activeAction)}
                          keyName={
                            active.keys.find((key) => key.id === model.tested_key_id)?.name
                          }
                          t={t}
                          onToggleEnabled={() =>
                            void onToggleModelEnabled(
                              active.id,
                              model.model,
                              model.enabled === false,
                            )
                          }
                          onConfigure={() => setEditingModel(model)}
                          onTestAll={() =>
                            onTestModelAll(
                              active,
                              model.model,
                              protocolsFor(model),
                              testAccount?.id,
                            )
                          }
                        />
                      ))
                    )}
                  </tbody>
                </table>
              )}
            </div>
          </>
        )}
      </div>

      {active && editingModel ? (
        <ModelDefaultsDialog
          supplier={active}
          model={editingModel}
          keyId={testAccount?.id}
          t={t}
          onClose={() => setEditingModel(null)}
          onSave={async (input) => {
            await onUpdateModelDefaults(active.id, editingModel.model, input);
            setEditingModel(null);
          }}
          onProbeReasoning={(protocol) =>
            onProbeReasoning(active.id, editingModel.model, protocol, testAccount?.id)
          }
        />
      ) : null}
    </div>
  );
}

const DEFAULT_EFFORT_OPTIONS = [
  "minimal",
  "low",
  "medium",
  "high",
  "xhigh",
  "max",
];

function ModelDefaultsDialog({
  supplier,
  model,
  keyId,
  t,
  onClose,
  onSave,
  onProbeReasoning,
}: {
  supplier: Supplier;
  model: SupplierModel;
  keyId?: string;
  t: Messages;
  onClose: () => void;
  onSave: (input: SupplierModelDefaultsInput) => Promise<void>;
  onProbeReasoning: (protocol: Protocol) => Promise<ReasoningProbeReport>;
}) {
  const [enabled, setEnabled] = useState(model.enabled !== false);
  const [defaultProtocol, setDefaultProtocol] = useState<string>(
    model.default_protocol ?? "",
  );
  const [reasoningEffort, setReasoningEffort] = useState(
    model.reasoning_effort ?? "",
  );
  const [reasoningEfforts, setReasoningEfforts] = useState<string[] | undefined>(
    model.reasoning_efforts,
  );
  const [contextLength, setContextLength] = useState(model.context_length ?? "");
  const [compactRatio, setCompactRatio] = useState(
    model.compact_ratio != null ? String(model.compact_ratio) : "",
  );
  const [probing, setProbing] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const protocolChoices: Protocol[] =
    supplier.protocols.length > 0
      ? supplier.protocols
      : ["chat_completions", "responses", "messages", "genai"];

  const toggleEffort = (lvl: string) => {
    setReasoningEfforts((current) => {
      const base = current ? [...current] : [];
      if (base.includes(lvl)) {
        return base.filter((item) => item !== lvl);
      }
      return [...base, lvl].sort(
        (a, b) =>
          DEFAULT_EFFORT_OPTIONS.indexOf(a) - DEFAULT_EFFORT_OPTIONS.indexOf(b),
      );
    });
  };

  const runProbe = async () => {
    setProbing(true);
    setNotice(null);
    setError(null);
    try {
      const proto =
        (defaultProtocol as Protocol) ||
        model.protocols[0] ||
        protocolChoices[0];
      const report = await onProbeReasoning(proto);
      setReasoningEfforts(report.supported);
      setNotice(
        report.supported.length > 0
          ? t.reasoningProbeDone(report.supported.join(" / "))
          : t.reasoningUnsupported,
      );
    } catch (err) {
      setError(errorText(err));
    } finally {
      setProbing(false);
    }
  };

  const save = async () => {
    const compactNum = compactRatio.trim() ? Number(compactRatio) : undefined;
    if (
      compactNum != null &&
      (!Number.isInteger(compactNum) || compactNum < 70 || compactNum > 100)
    ) {
      setError(t.compactRange);
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await onSave({
        enabled,
        default_protocol: defaultProtocol
          ? (defaultProtocol as Protocol)
          : undefined,
        reasoning_effort: reasoningEffort || undefined,
        reasoning_efforts: reasoningEfforts,
        context_length: contextLength.trim() || undefined,
        compact_ratio: compactNum,
      });
    } catch (err) {
      setError(errorText(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="max-h-[85vh] sm:max-w-md" data-key-id={keyId ?? ""}>
        <DialogHeader>
          <DialogTitle>{t.modelDefaultsTitle}</DialogTitle>
          <DialogDescription className="truncate font-mono">
            {model.model}
          </DialogDescription>
        </DialogHeader>

        <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
          <p className="text-xs leading-relaxed text-muted-foreground">
            {t.modelDefaultsDesc}
          </p>

          <label className="flex cursor-pointer items-center gap-2.5">
            <input
              type="checkbox"
              checked={enabled}
              onChange={(event) => setEnabled(event.target.checked)}
              className="size-3.5 rounded accent-primary"
            />
            <span className="text-[13px] font-medium text-foreground">
              {t.modelEnabledLabel}
            </span>
          </label>

          <div className="space-y-1.5 border-t border-border pt-3.5">
            <Label>{t.modelDefaultProtocol}</Label>
            <CxcSelect
              value={defaultProtocol}
              onValueChange={setDefaultProtocol}
              options={[
                { value: "", label: t.followBindingProtocol },
                ...protocolChoices.map((proto) => ({
                  value: proto,
                  label: PROTOCOL_FULL_LABELS[proto],
                })),
              ]}
            />
          </div>

          <div className="space-y-3 border-t border-border pt-3.5">
            <div className="space-y-1.5">
              <Label>{t.reasoningEffort}</Label>
              <CxcSelect
                value={reasoningEffort}
                onValueChange={setReasoningEffort}
                options={[
                  { value: "", label: t.none },
                  ...(reasoningEfforts && reasoningEfforts.length > 0
                    ? reasoningEfforts
                    : DEFAULT_EFFORT_OPTIONS
                  ).map((item) => ({ value: item, label: item })),
                ]}
              />
            </div>

            <div className="space-y-2">
              <div className="flex items-center justify-between gap-2">
                <Label>{t.supportedReasoningLabel}</Label>
                <Button
                  type="button"
                  size="xs"
                  variant="outline"
                  disabled={probing || saving}
                  onClick={() => void runProbe()}
                >
                  {probing ? (
                    <Loader2 className="size-3 animate-spin" />
                  ) : (
                    <Sparkles className="size-3" />
                  )}
                  {probing ? t.probingReasoning : t.probeReasoning}
                </Button>
              </div>
              <div className="flex flex-wrap gap-1.5">
                {DEFAULT_EFFORT_OPTIONS.map((lvl) => {
                  const active = reasoningEfforts?.includes(lvl) ?? false;
                  return (
                    <button
                      key={lvl}
                      type="button"
                      onClick={() => toggleEffort(lvl)}
                      className={`cursor-pointer rounded-md border px-2 py-0.5 font-mono text-xs font-medium transition-colors duration-150 ${
                        active
                          ? "border-primary/50 bg-primary/10 text-primary"
                          : "border-border bg-background text-muted-foreground hover:text-foreground"
                      }`}
                    >
                      {lvl}
                    </button>
                  );
                })}
              </div>
              {notice ? (
                <p className="text-xs text-status-ok">{notice}</p>
              ) : null}
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3 border-t border-border pt-3.5">
            <div className="space-y-1.5">
              <Label>{t.contextLength}</Label>
              <Input
                value={contextLength}
                onChange={(event) => setContextLength(event.target.value)}
                placeholder="200k / 500k / 1m"
                className="font-mono text-xs"
              />
            </div>
            <div className="space-y-1.5">
              <Label>{t.compactRatio}</Label>
              <Input
                type="number"
                min={70}
                max={100}
                step={1}
                value={compactRatio}
                onChange={(event) => setCompactRatio(event.target.value)}
                placeholder="70–100"
                className="font-mono text-xs"
              />
            </div>
          </div>

          {error ? (
            <p className="rounded-md bg-status-danger-bg px-3 py-2 text-xs text-status-danger">
              {error}
            </p>
          ) : null}
        </div>

        <DialogFooter>
          <Button size="sm" variant="ghost" onClick={onClose} disabled={saving}>
            {t.cancel}
          </Button>
          <Button size="sm" onClick={() => void save()} disabled={saving}>
            {saving ? <Loader2 className="size-3.5 animate-spin" /> : null}
            {saving ? t.saving : t.save}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function ModelRow({
  model,
  protocols,
  busy,
  keyName,
  t,
  onToggleEnabled,
  onConfigure,
  onTestAll,
}: {
  model: SupplierModel;
  protocols: Protocol[];
  busy: boolean;
  keyName?: string;
  t: Messages;
  onToggleEnabled: () => void;
  onConfigure: () => void;
  onTestAll: () => Promise<void>;
}) {
  const [testing, setTesting] = useState(false);
  const locked = busy || testing;
  const isEnabled = model.enabled !== false;

  const runTest = async () => {
    if (locked) return;
    setTesting(true);
    try {
      await onTestAll();
    } finally {
      setTesting(false);
    }
  };

  const metaParts: string[] = [];
  if (protocols.length > 0) {
    metaParts.push(protocols.map((p) => PROTOCOL_LABELS[p]).join(" / "));
  }
  if (model.default_protocol) {
    metaParts.push(`${t.defaultBadge}: ${PROTOCOL_LABELS[model.default_protocol]}`);
  }
  if (model.reasoning_effort) {
    metaParts.push(`${t.reasoning} ${model.reasoning_effort}`);
  }
  if (model.context_length) {
    metaParts.push(model.context_length);
  }
  if (model.compact_ratio) {
    metaParts.push(`${model.compact_ratio}%`);
  }
  if (!isEnabled) {
    metaParts.push(t.modelDisabledTag);
  }

  return (
    <tr
      className={`border-b border-border align-middle transition-colors duration-150 hover:bg-accent/60 ${
        isEnabled ? "" : "opacity-55"
      }`}
    >
      <td className="py-2.5 pr-2">
        <input
          type="checkbox"
          checked={isEnabled}
          onChange={onToggleEnabled}
          title={isEnabled ? t.disableModel : t.enableModel}
          aria-label={isEnabled ? t.disableModel : t.enableModel}
          className="size-3.5 cursor-pointer rounded accent-primary"
        />
      </td>
      <td className="px-2 py-2.5">
        <div
          className="truncate font-mono text-[13px] font-medium text-foreground"
          title={model.model}
        >
          {model.model}
        </div>
        <div className="mt-0.5 truncate text-xs text-subtle-foreground">
          {metaParts.length > 0 ? metaParts.join(" · ") : t.modelDefaultFollow}
        </div>
      </td>
      <td
        className="px-2 py-2.5 text-xs"
        title={model.last_ok === false ? model.last_error : undefined}
      >
        <div className="whitespace-nowrap font-mono tabular-nums">
          {model.last_ok == null ? (
            <span className="text-subtle-foreground">{t.never}</span>
          ) : model.last_ok ? (
            <span className="text-status-ok">
              {model.latency_ms != null ? `${model.latency_ms} ms` : t.success}
            </span>
          ) : (
            <span className="text-status-danger">{t.failed}</span>
          )}
        </div>
        {keyName ? (
          <span className="mt-0.5 block truncate text-xs text-subtle-foreground">
            {keyName}
          </span>
        ) : null}
      </td>
      <td className="py-2.5 pl-2 text-right">
        <div className="inline-flex items-center gap-0.5">
          <Button
            variant="ghost"
            size="icon-sm"
            onClick={onConfigure}
            title={t.configureModelDefaults}
            aria-label={t.configureModelDefaults}
          >
            <SlidersHorizontal className="size-3.5" />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={locked}
            onClick={() => void runTest()}
            title={t.testThisModel}
            aria-label={t.testThisModel}
          >
            {testing ? (
              <Loader2 className="size-3.5 animate-spin" />
            ) : (
              <Activity className="size-3.5" />
            )}
          </Button>
        </div>
      </td>
    </tr>
  );
}
