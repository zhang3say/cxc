import { useEffect, useMemo, useState } from "react";
import {
  Activity,
  AlertCircle,
  CheckCircle2,
  Download,
  Edit2,
  LayoutGrid,
  List,
  Loader2,
  Plus,
  RefreshCw,
  Server,
  SlidersHorizontal,
  Sparkles,
  Square,
  Trash2,
  XCircle,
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
import { CxcSelect } from "@/components/ui/select";
import { errorText } from "@/lib/utils";

export const PROTOCOL_BADGE_CLASSES: Record<Protocol, string> = {
  chat_completions:
    "border-sky-200 bg-sky-50 text-sky-700 dark:border-sky-500/30 dark:bg-sky-500/15 dark:text-sky-300",
  responses:
    "border-purple-200 bg-purple-50 text-purple-700 dark:border-purple-500/30 dark:bg-purple-500/15 dark:text-purple-300",
  messages:
    "border-orange-200 bg-orange-50 text-orange-700 dark:border-orange-500/30 dark:bg-orange-500/15 dark:text-orange-300",
  genai:
    "border-emerald-200 bg-emerald-50 text-emerald-700 dark:border-emerald-500/30 dark:bg-emerald-500/15 dark:text-emerald-300",
};

export function ProtocolBadges({
  protocols,
  compact = false,
}: {
  protocols: Protocol[];
  compact?: boolean;
}) {
  if (protocols.length === 0) {
    return (
      <span className="rounded border border-border bg-muted px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-muted-foreground">
        unknown
      </span>
    );
  }
  return (
    <div className="flex flex-wrap items-center gap-1">
      {protocols.map((protocol) => (
        <span
          key={protocol}
          className={`rounded border px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide ${PROTOCOL_BADGE_CLASSES[protocol]} ${compact ? "" : "px-2"}`}
        >
          {PROTOCOL_LABELS[protocol]}
        </span>
      ))}
    </div>
  );
}

function latencyClass(latency?: number) {
  if (latency == null) return "text-muted-foreground/60";
  if (latency < 200) return "text-sticker-green";
  if (latency < 600) return "text-sticker-orange";
  return "text-red-500";
}

function statusOf(supplier: Supplier): "ok" | "fail" | "unknown" {
  const tested = supplier.models.filter((model) => model.last_ok != null);
  if (tested.length === 0) return "unknown";
  return tested.some((model) => model.last_ok) ? "ok" : "fail";
}

function statusDotClass(status: "ok" | "fail" | "unknown") {
  if (status === "ok") return "bg-sticker-green shadow-[0_0_6px_rgba(26,174,57,0.35)]";
  if (status === "fail") return "bg-red-500";
  return "bg-muted-foreground/30";
}

function lastLatencyOf(supplier: Supplier): number | undefined {
  // 按 last_test 时间戳取最近一次成功模型的延迟；若无时间戳则退回首个成功记录。
  const okModels = supplier.models.filter(
    (model) => model.last_ok === true && model.latency_ms != null,
  );
  if (okModels.length === 0) return undefined;
  okModels.sort((a, b) => (b.last_test ?? "").localeCompare(a.last_test ?? ""));
  return okModels[0]?.latency_ms;
}

/** 中转站延迟列文案：有成功结果显示毫秒，测试过但全失败显示「失败」。 */
function latencyText(supplier: Supplier, t: Messages): string {
  const latency = lastLatencyOf(supplier);
  if (latency != null) return `${latency} ms`;
  return supplier.models.some((model) => model.last_ok != null)
    ? t.failed
    : t.never;
}

/** 中转站延迟列配色：成功按延迟分档，全部失败标红，未测试置灰。 */
function latencyColorClass(supplier: Supplier): string {
  const latency = lastLatencyOf(supplier);
  if (latency != null) return latencyClass(latency);
  return supplier.models.some((model) => model.last_ok != null)
    ? "text-red-500"
    : "text-muted-foreground/60";
}

function formatTime(value?: string) {
  if (!value) return "—";
  try {
    return new Date(value).toLocaleString();
  } catch {
    return value;
  }
}

type ViewMode = "list" | "cards";
const VIEW_STORAGE_KEY = "cxc-supplier-view";

function initialView(): ViewMode {
  const stored = localStorage.getItem(VIEW_STORAGE_KEY);
  return stored === "cards" || stored === "list" ? stored : "list";
}

interface TestProgressState {
  done: number;
  total: number;
  skipped: number;
}

interface SupplierActionsProps {
  action?: string;
  progress?: TestProgressState;
  t: Messages;
  onProbe: () => void;
  onFetchModels: () => void;
  onTestAll: () => void;
  onCancelTestAll: () => void;
  onEdit: () => void;
  onDelete: () => void;
}

function SupplierActions({
  action,
  progress,
  t,
  onProbe,
  onFetchModels,
  onTestAll,
  onCancelTestAll,
  onEdit,
  onDelete,
}: SupplierActionsProps) {
  const isTesting = action === "test";
  return (
    <div className="flex items-center gap-1">
      {isTesting && progress ? (
        <span className="mr-0.5 font-mono text-[10px] font-semibold tabular-nums text-primary">
          {progress.done}/{progress.total}
        </span>
      ) : null}
      <Button
        variant="ghost"
        size="icon-sm"
        disabled={Boolean(action)}
        onClick={onProbe}
        title={t.probe}
      >
        {action === "probe" ? (
          <Loader2 className="size-3 animate-spin" />
        ) : (
          <RefreshCw className="size-3" />
        )}
      </Button>
      <Button
        variant="ghost"
        size="icon-sm"
        disabled={Boolean(action)}
        onClick={onFetchModels}
        title={t.fetchModels}
      >
        {action === "models" ? (
          <Loader2 className="size-3 animate-spin" />
        ) : (
          <Download className="size-3" />
        )}
      </Button>
      {isTesting ? (
        <Button
          variant="ghost"
          size="icon-sm"
          onClick={onCancelTestAll}
          className="text-amber-600 hover:bg-amber-500/10 hover:text-amber-700 dark:text-amber-400"
          title={t.stopTest}
          aria-label={t.stopTest}
        >
          <Square className="size-3 fill-current" />
        </Button>
      ) : (
        <Button
          variant="ghost"
          size="icon-sm"
          disabled={Boolean(action)}
          onClick={onTestAll}
          title={t.testAll}
        >
          <Activity className="size-3" />
        </Button>
      )}
      <span className="mx-0.5 h-4 w-px bg-border/60" />
      <Button
        variant="ghost"
        size="icon-sm"
        disabled={Boolean(action)}
        onClick={onEdit}
        title={t.editSupplier}
      >
        <Edit2 className="size-3" />
      </Button>
      <Button
        variant="ghost"
        size="icon-sm"
        disabled={Boolean(action)}
        onClick={onDelete}
        className="text-red-500 hover:bg-red-500/10 hover:text-red-600"
        title={t.delete}
      >
        <Trash2 className="size-3" />
      </Button>
    </div>
  );
}

function SupplierCard({
  supplier,
  action,
  progress,
  t,
  onOpen,
  onProbe,
  onFetchModels,
  onTestAll,
  onCancelTestAll,
  onEdit,
  onDelete,
}: {
  supplier: Supplier;
  action?: string;
  progress?: TestProgressState;
  t: Messages;
  onOpen: () => void;
  onProbe: () => void;
  onFetchModels: () => void;
  onTestAll: () => void;
  onCancelTestAll: () => void;
  onEdit: () => void;
  onDelete: () => void;
}) {
  const status = statusOf(supplier);

  return (
    <div
      className="group flex cursor-pointer flex-col overflow-hidden rounded-xl border border-border bg-card shadow-xs transition-colors hover:border-primary/40"
      onClick={onOpen}
    >
      <div className="flex items-start justify-between gap-3 p-4 pb-3">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <span className={`size-2 shrink-0 rounded-full ${statusDotClass(status)}`} />
            <h3 className="truncate text-sm font-bold text-foreground">{supplier.name}</h3>
          </div>
          {supplier.remark ? (
            <p className="mt-1 line-clamp-1 text-[11px] text-muted-foreground">
              {supplier.remark}
            </p>
          ) : null}
          <p className="mt-0.5 text-[10px] text-muted-foreground/70">
            {supplier.keys.length} {t.accountsCount}
          </p>
        </div>
        <ProtocolBadges protocols={supplier.protocols} />
      </div>

      <div className="space-y-2 px-4 pb-3">
        <p className="truncate font-mono text-[11px] text-muted-foreground/80">
          {supplier.base_url}
        </p>
        <div className="flex items-center justify-between text-[10.5px]">
          <span className="font-medium text-muted-foreground/80">
            {supplier.models.length} {t.modelsCount}
          </span>
          <span className={`font-bold ${latencyColorClass(supplier)}`}>
            {latencyText(supplier, t)}
          </span>
        </div>
        <div className="flex items-center justify-between text-[10px] text-muted-foreground/60">
          <span>{t.lastProbe}</span>
          <span>{formatTime(supplier.last_probe)}</span>
        </div>
      </div>

      <div
        className="mt-auto flex items-center justify-end border-t border-white/40 bg-white/10 px-3 py-2 dark:border-white/[0.05] dark:bg-white/[0.02]"
        onClick={(event) => event.stopPropagation()}
      >
        <SupplierActions
          action={action}
          progress={progress}
          t={t}
          onProbe={onProbe}
          onFetchModels={onFetchModels}
          onTestAll={onTestAll}
          onCancelTestAll={onCancelTestAll}
          onEdit={onEdit}
          onDelete={onDelete}
        />
      </div>
    </div>
  );
}

function SupplierListRow({
  supplier,
  action,
  progress,
  t,
  onOpen,
  onProbe,
  onFetchModels,
  onTestAll,
  onCancelTestAll,
  onEdit,
  onDelete,
}: {
  supplier: Supplier;
  action?: string;
  progress?: TestProgressState;
  t: Messages;
  onOpen: () => void;
  onProbe: () => void;
  onFetchModels: () => void;
  onTestAll: () => void;
  onCancelTestAll: () => void;
  onEdit: () => void;
  onDelete: () => void;
}) {
  const status = statusOf(supplier);

  return (
    <tr
      className="group cursor-pointer border-t border-border transition-colors first:border-t-0 hover:bg-muted/40"
      onClick={onOpen}
    >
      <td className="border-l-2 border-transparent px-4 py-2.5 transition-colors group-hover:border-primary/60">
        <div className="flex items-center gap-2">
          <span className={`size-2 shrink-0 rounded-full ${statusDotClass(status)}`} />
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <span className="truncate text-xs font-bold text-foreground">
                {supplier.name}
              </span>
              {supplier.remark ? (
                <span className="hidden truncate text-[10px] text-muted-foreground/70 lg:inline">
                  {supplier.remark}
                </span>
              ) : null}
            </div>
            <p className="truncate font-mono text-[10px] text-muted-foreground/70">
              {supplier.base_url}
            </p>
          </div>
        </div>
      </td>
      <td className="px-3 py-2.5">
        <ProtocolBadges protocols={supplier.protocols} compact />
      </td>
      <td className="px-3 py-2.5 text-center font-mono text-[10.5px] text-muted-foreground">
        {supplier.keys.length}
      </td>
      <td className="px-3 py-2.5 text-center font-mono text-[10.5px] text-muted-foreground">
        {supplier.models.length}
      </td>
      <td className={`px-3 py-2.5 text-right font-mono text-[10.5px] font-bold ${latencyColorClass(supplier)}`}>
        {latencyText(supplier, t)}
      </td>
      <td className="px-3 py-2.5" onClick={(event) => event.stopPropagation()}>
        <div className="flex justify-end">
          <SupplierActions
            action={action}
            progress={progress}
            t={t}
            onProbe={onProbe}
            onFetchModels={onFetchModels}
            onTestAll={onTestAll}
            onCancelTestAll={onCancelTestAll}
            onEdit={onEdit}
            onDelete={onDelete}
          />
        </div>
      </td>
    </tr>
  );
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
  const [detailId, setDetailId] = useState<string | null>(null);
  const [testKeyId, setTestKeyId] = useState<string | undefined>(undefined);
  const [editingModel, setEditingModel] = useState<SupplierModel | null>(null);
  const [view, setView] = useState<ViewMode>(initialView);
  const [modelQuery, setModelQuery] = useState("");
  const [modelFilter, setModelFilter] = useState<"all" | "ok" | "fail">("all");
  const detail = config.suppliers.find((supplier) => supplier.id === detailId) ?? null;
  const testAccount = effectiveKey(detail ?? undefined, testKeyId);
  const enabledModelsCount = detail
    ? detail.models.filter((item) => item.enabled !== false).length
    : 0;

  useEffect(() => {
    setModelQuery("");
    setModelFilter("all");
    setTestKeyId(undefined);
  }, [detailId]);

  const filteredModels = useMemo(() => {
    if (!detail) return [];
    const q = modelQuery.trim().toLowerCase();
    return detail.models.filter((item) => {
      if (modelFilter === "ok" && item.last_ok !== true) return false;
      if (modelFilter === "fail" && item.last_ok !== false) return false;
      if (q && !item.model.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [detail, modelQuery, modelFilter]);

  const protocolsFor = (model: SupplierModel): Protocol[] => {
    if (model.protocols.length) return model.protocols;
    if (detail?.protocols.length) return detail.protocols;
    return ["chat_completions", "responses", "messages", "genai"];
  };

  const changeView = (next: ViewMode) => {
    setView(next);
    localStorage.setItem(VIEW_STORAGE_KEY, next);
  };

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

  if (config.suppliers.length === 0) {
    return (
      <div className="flex flex-col items-center justify-center gap-3 rounded-xl border border-dashed border-border/40 bg-card/10 py-20">
        <Server className="size-9 text-muted-foreground/40" />
        <div className="text-center">
          <p className="text-sm font-bold text-foreground/85">{t.noSuppliers}</p>
          <p className="mt-1.5 text-xs text-muted-foreground">{t.addFirstSupplier}</p>
        </div>
        <Button onClick={onAdd} className="mt-3 h-8 rounded-full px-4 text-xs font-semibold">
          <Plus className="size-3.5" />
          {t.addSupplier}
        </Button>
      </div>
    );
  }

  const rowProps = (supplier: Supplier) => ({
    supplier,
    action: busy[supplier.id],
    progress: testProgress[supplier.id],
    t,
    onOpen: () => setDetailId(supplier.id),
    onProbe: () => onProbe(supplier),
    onFetchModels: () => onFetchModels(supplier),
    onTestAll: () => onTestAll(supplier),
    onCancelTestAll: () => onCancelTestAll(supplier.id),
    onEdit: () => onEdit(supplier),
    onDelete: () => onDelete(supplier),
  });

  return (
    <>
      <div className="mb-2.5 flex items-center justify-between">
        <span className="text-[10px] font-extrabold uppercase tracking-wider text-muted-foreground/70">
          {suppliers.length} {t.suppliersCount}
        </span>
        <div className="flex h-7 items-center rounded-lg border border-border/60 bg-muted/30 p-0.5">
          {(
            [
              { key: "list" as ViewMode, icon: List, label: t.viewList },
              { key: "cards" as ViewMode, icon: LayoutGrid, label: t.viewCards },
            ]
          ).map(({ key, icon: Icon, label }) => (
            <button
              key={key}
              onClick={() => changeView(key)}
              title={label}
              aria-label={label}
              aria-pressed={view === key}
              className={`flex h-full items-center gap-1 rounded-md px-2 text-[10px] font-bold transition-all ${
                view === key
                  ? "border border-border/10 bg-card/70 text-foreground shadow-sm"
                  : "text-muted-foreground hover:text-foreground"
              }`}
            >
              <Icon className="size-3" />
              <span className="hidden sm:inline">{label}</span>
            </button>
          ))}
        </div>
      </div>

      {suppliers.length === 0 ? (
        <div className="rounded-xl border border-dashed border-border/40 bg-card/10 py-12 text-center text-xs text-muted-foreground">
          {t.emptySearch}
        </div>
      ) : view === "cards" ? (
        <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
          {suppliers.map((supplier) => (
            <SupplierCard key={supplier.id} {...rowProps(supplier)} />
          ))}
        </div>
      ) : (
        <div className="overflow-hidden rounded-xl border border-border bg-card shadow-xs">
          <table className="w-full text-left">
            <thead className="border-b border-border bg-muted/40 text-[11px] uppercase tracking-wider text-muted-foreground">
              <tr>
                <th className="px-4 py-2 font-bold">{t.supplierName}</th>
                <th className="px-3 py-2 font-bold">{t.protocols}</th>
                <th className="px-3 py-2 text-center font-bold">{t.accounts}</th>
                <th className="px-3 py-2 text-center font-bold">{t.models}</th>
                <th className="px-3 py-2 text-right font-bold">{t.latency}</th>
                <th className="px-3 py-2 text-right font-bold">{t.actions}</th>
              </tr>
            </thead>
            <tbody>
              {suppliers.map((supplier) => (
                <SupplierListRow key={supplier.id} {...rowProps(supplier)} />
              ))}
            </tbody>
          </table>
        </div>
      )}

      <Dialog open={detail != null} onOpenChange={(open) => !open && setDetailId(null)}>
        <DialogContent className="flex max-h-[85vh] flex-col gap-0 overflow-hidden rounded-2xl border-border/50 bg-card/95 p-6 shadow-2xl backdrop-blur-xl sm:max-w-3xl">
          <DialogHeader className="mb-4 shrink-0 gap-1.5 border-b border-border/30 pb-4">
            <DialogTitle className="flex items-center gap-2 text-base font-bold tracking-tight">
              <Server className="size-4 text-primary" />
              {detail?.name}
            </DialogTitle>
            <DialogDescription className="truncate font-mono text-[11px]">
              {detail?.base_url}
            </DialogDescription>
          </DialogHeader>

          {detail ? (
            <div className="min-h-0 overflow-y-auto pr-1">
              <div className="mb-3 space-y-2">
                <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                  <ProtocolBadges protocols={detail.protocols} />
                  <span className="whitespace-nowrap text-[10px] text-muted-foreground">
                    {t.modelsEnabledSummary(enabledModelsCount, detail.models.length)}
                  </span>
                  <span className="text-[10px] text-muted-foreground/40">·</span>
                  <span className="whitespace-nowrap text-[10px] text-muted-foreground">
                    {detail.keys.length} {t.accountsCount}
                  </span>
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-1">
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={Boolean(busy[detail.id])}
                      onClick={() => onProbe(detail)}
                    >
                      {busy[detail.id] === "probe" ? (
                        <Loader2 className="size-3 animate-spin" />
                      ) : (
                        <RefreshCw className="size-3" />
                      )}
                      {t.probe}
                    </Button>
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={Boolean(busy[detail.id])}
                      onClick={() => onFetchModels(detail)}
                    >
                      {busy[detail.id] === "models" ? (
                        <Loader2 className="size-3 animate-spin" />
                      ) : (
                        <Download className="size-3" />
                      )}
                      {t.fetchModels}
                    </Button>
                  </div>

                  <div className="flex items-center gap-1.5">
                    <span className="whitespace-nowrap text-[9px] font-bold uppercase tracking-wider text-muted-foreground/70">
                      {t.testAccount}
                    </span>
                    <div className="w-24">
                      <CxcSelect
                        value={testAccount?.id ?? ""}
                        onValueChange={(value) => setTestKeyId(value)}
                        options={detail.keys.map((key) => ({
                          value: key.id,
                          label: key.name,
                        }))}
                        size="xs"
                      />
                    </div>
                    {busy[detail.id] === "test" ? (
                      <>
                        {testProgress[detail.id] ? (
                          <span className="font-mono text-[11px] font-semibold tabular-nums text-primary">
                            {testProgress[detail.id].done}/{testProgress[detail.id].total}
                          </span>
                        ) : null}
                        <Button
                          size="sm"
                          variant="outline"
                          onClick={() => onCancelTestAll(detail.id)}
                          className="border-amber-300/80 text-amber-700 hover:bg-amber-50 dark:border-amber-500/40 dark:text-amber-300 dark:hover:bg-amber-500/15"
                        >
                          <Square className="size-3 fill-current" />
                          {t.stopTest}
                        </Button>
                      </>
                    ) : (
                      <Button
                        size="sm"
                        disabled={Boolean(busy[detail.id])}
                        onClick={() => onTestAll(detail, testAccount?.id)}
                      >
                        <Activity className="size-3" />
                        {t.testAll}
                      </Button>
                    )}
                  </div>
                </div>
              </div>

              {detail.models.length === 0 ? (
                <div className="rounded-xl border border-dashed border-border py-10 text-center text-xs text-muted-foreground">
                  {t.noModels}
                </div>
              ) : (
                <>
                  <div className="mb-2.5 flex flex-wrap items-center justify-between gap-2">
                    <input
                      value={modelQuery}
                      onChange={(event) => setModelQuery(event.target.value)}
                      placeholder={t.searchModelsPlaceholder}
                      className="h-8 w-52 rounded-md border border-border bg-input px-2.5 text-xs outline-none placeholder:text-muted-foreground/65 focus:border-primary"
                    />
                    <div className="flex items-center gap-1 rounded-lg border border-border bg-muted/60 p-0.5">
                      {(
                        [
                          { id: "all" as const, label: t.filterAll },
                          { id: "ok" as const, label: t.filterSuccess },
                          { id: "fail" as const, label: t.filterFailed },
                        ]
                      ).map((opt) => (
                        <button
                          key={opt.id}
                          type="button"
                          onClick={() => setModelFilter(opt.id)}
                          className={`rounded-md px-2.5 py-1 text-xs font-medium transition-colors ${
                            modelFilter === opt.id
                              ? "bg-card text-foreground shadow-xs"
                              : "text-muted-foreground hover:text-foreground"
                          }`}
                        >
                          {opt.label}
                        </button>
                      ))}
                    </div>
                  </div>
                  <div className="overflow-hidden rounded-xl border border-border">
                    <table className="w-full table-fixed text-left text-xs">
                      <thead className="bg-muted/50 text-[11px] uppercase tracking-wider text-muted-foreground">
                        <tr>
                          <th className="w-11 px-2 py-2 text-center font-semibold">
                            <span className="sr-only">{t.enableModel}</span>
                          </th>
                          <th className="px-3 py-2 font-semibold">{t.model}</th>
                          <th className="w-[152px] px-3 py-2 font-semibold">{t.status}</th>
                          <th className="w-[72px] px-2 py-2 text-right font-semibold">
                            <span className="sr-only">{t.actions}</span>
                          </th>
                        </tr>
                      </thead>
                      <tbody>
                        {filteredModels.length === 0 ? (
                          <tr>
                            <td
                              colSpan={4}
                              className="px-3 py-6 text-center text-xs text-muted-foreground"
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
                              busy={Boolean(busy[detail.id])}
                              keyName={
                                detail.keys.find((key) => key.id === model.tested_key_id)?.name
                              }
                              t={t}
                              onToggleEnabled={() =>
                                void onToggleModelEnabled(
                                  detail.id,
                                  model.model,
                                  model.enabled === false,
                                )
                              }
                              onConfigure={() => setEditingModel(model)}
                              onTestAll={() =>
                                onTestModelAll(
                                  detail,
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
                  </div>
                </>
              )}
            </div>
          ) : null}
        </DialogContent>
      </Dialog>

      {detail && editingModel ? (
        <ModelDefaultsDialog
          supplier={detail}
          model={editingModel}
          keyId={testAccount?.id}
          t={t}
          onClose={() => setEditingModel(null)}
          onSave={async (input) => {
            await onUpdateModelDefaults(detail.id, editingModel.model, input);
            setEditingModel(null);
          }}
          onProbeReasoning={(protocol) =>
            onProbeReasoning(detail.id, editingModel.model, protocol, testAccount?.id)
          }
        />
      ) : null}
    </>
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
      <DialogContent
        className="flex max-h-[85vh] flex-col gap-0 overflow-hidden rounded-2xl border-border bg-card p-6 shadow-2xl sm:max-w-md"
        data-key-id={keyId ?? ""}
      >
        <DialogHeader className="mb-4 shrink-0 border-b border-border pb-3">
          <DialogTitle className="text-base font-bold">{t.modelDefaultsTitle}</DialogTitle>
          <DialogDescription className="truncate font-mono text-xs text-muted-foreground">
            {model.model}
          </DialogDescription>
        </DialogHeader>

        <div className="min-h-0 space-y-3.5 overflow-y-auto pr-1">
          <p className="text-[11px] leading-relaxed text-muted-foreground">
            {t.modelDefaultsDesc}
          </p>

          <label className="flex cursor-pointer items-center gap-2.5 rounded-lg border border-border bg-muted/35 px-3 py-2.5">
            <input
              type="checkbox"
              checked={enabled}
              onChange={(event) => setEnabled(event.target.checked)}
              className="size-4 rounded border-border accent-primary"
            />
            <span className="text-xs font-semibold text-foreground">
              {t.modelEnabledLabel}
            </span>
          </label>

          <div className="space-y-1.5">
            <Label className="text-xs font-semibold text-muted-foreground">
              {t.modelDefaultProtocol}
            </Label>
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

          <div className="space-y-2 rounded-lg border border-border bg-muted/30 p-3">
            <div className="space-y-1.5">
              <Label className="text-xs font-semibold text-muted-foreground">
                {t.reasoningEffort}
              </Label>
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

            <div className="space-y-1.5 border-t border-border/60 pt-2">
              <div className="flex items-center justify-between gap-2">
                <Label className="text-[11px] font-semibold text-muted-foreground">
                  {t.supportedReasoningLabel}
                </Label>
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
                      className={`rounded-md border px-2 py-0.5 font-mono text-[11px] font-medium transition-colors ${
                        active
                          ? "border-primary/50 bg-primary/10 text-primary"
                          : "border-border bg-card text-muted-foreground hover:text-foreground"
                      }`}
                    >
                      {lvl}
                    </button>
                  );
                })}
              </div>
              {notice ? (
                <p className="text-[11px] text-emerald-700 dark:text-emerald-300">
                  {notice}
                </p>
              ) : null}
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div className="space-y-1.5">
              <Label className="text-xs font-semibold text-muted-foreground">
                {t.contextLength}
              </Label>
              <Input
                value={contextLength}
                onChange={(event) => setContextLength(event.target.value)}
                placeholder="200k / 500k / 1m"
                className="h-9 rounded-md border-border bg-input font-mono text-xs"
              />
            </div>
            <div className="space-y-1.5">
              <Label className="text-xs font-semibold text-muted-foreground">
                {t.compactRatio}
              </Label>
              <Input
                type="number"
                min={70}
                max={100}
                step={1}
                value={compactRatio}
                onChange={(event) => setCompactRatio(event.target.value)}
                placeholder="70–100"
                className="h-9 rounded-md border-border bg-input font-mono text-xs"
              />
            </div>
          </div>

          {error ? (
            <p className="rounded-md border border-red-200 bg-red-50 px-3 py-2 text-xs text-red-700 dark:border-red-500/30 dark:bg-red-500/15 dark:text-red-300">
              {error}
            </p>
          ) : null}
        </div>

        <DialogFooter className="mt-4 shrink-0 border-t border-border pt-3">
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
  /** 中转站级操作（探测 / 拉取 / 全部测试）进行中时禁用本行。 */
  busy: boolean;
  keyName?: string;
  t: Messages;
  onToggleEnabled: () => void;
  onConfigure: () => void;
  onTestAll: () => Promise<void>;
}) {
  // 测试状态按行独立：只让被点的那一行转圈。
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

  return (
    <tr className={`border-t border-border/40 align-middle transition-colors ${isEnabled ? "" : "opacity-55"}`}>
      <td className="px-2 py-2 text-center">
        <input
          type="checkbox"
          checked={isEnabled}
          onChange={onToggleEnabled}
          title={isEnabled ? t.disableModel : t.enableModel}
          aria-label={isEnabled ? t.disableModel : t.enableModel}
          className="size-3.5 cursor-pointer rounded border-border accent-primary"
        />
      </td>
      <td className="px-3 py-2">
        <span
          className="block truncate font-mono text-[10.5px] text-foreground/85"
          title={model.model}
        >
          {model.model}
        </span>
        <div className="mt-1 flex flex-wrap items-center gap-1">
          <ProtocolBadges protocols={protocols} compact />
          {!isEnabled ? (
            <span className="rounded border border-border bg-muted px-1 py-0 text-[9.5px] font-medium text-muted-foreground">
              {t.modelDisabledTag}
            </span>
          ) : null}
          {model.default_protocol ? (
            <span className="rounded border border-border bg-muted/60 px-1 py-0 text-[9.5px] text-muted-foreground">
              默认:{PROTOCOL_LABELS[model.default_protocol]}
            </span>
          ) : null}
          {model.reasoning_effort ? (
            <span className="rounded border border-border bg-muted/60 px-1 py-0 text-[9.5px] text-muted-foreground">
              {model.reasoning_effort}
            </span>
          ) : null}
          {model.context_length ? (
            <span className="rounded border border-border bg-muted/60 px-1 py-0 font-mono text-[9.5px] text-muted-foreground">
              {model.context_length}
            </span>
          ) : null}
          {model.compact_ratio ? (
            <span className="rounded border border-border bg-muted/60 px-1 py-0 font-mono text-[9.5px] text-muted-foreground">
              {model.compact_ratio}%
            </span>
          ) : null}
        </div>
      </td>
      <td className="px-3 py-2">
        <div
          className="flex items-center gap-1 whitespace-nowrap"
          title={model.last_ok === false ? model.last_error : undefined}
        >
          {model.last_ok == null ? (
            <AlertCircle className="size-3 shrink-0 text-muted-foreground/40" />
          ) : model.last_ok ? (
            <CheckCircle2 className="size-3 shrink-0 text-sticker-green" />
          ) : (
            <XCircle className="size-3 shrink-0 text-red-500" />
          )}
          <span className="text-[10.5px] text-muted-foreground">
            {model.last_ok == null ? t.never : model.last_ok ? t.success : t.failed}
          </span>
          {model.last_ok === true && model.latency_ms != null ? (
            <span
              className={`font-mono text-[10px] font-bold tabular-nums ${latencyClass(model.latency_ms)}`}
            >
              {model.latency_ms} ms
            </span>
          ) : null}
        </div>
        {keyName ? (
          <span className="mt-0.5 block truncate text-[9px] text-muted-foreground/60">
            {keyName}
          </span>
        ) : null}
      </td>
      <td className="px-2 py-2 text-right">
        <div className="flex items-center justify-end gap-0.5">
          <Button
            variant="ghost"
            size="icon-sm"
            onClick={onConfigure}
            title={t.configureModelDefaults}
            aria-label={t.configureModelDefaults}
          >
            <SlidersHorizontal className="size-3" />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={locked}
            onClick={() => void runTest()}
            title={t.testThisModel}
          >
            {testing ? (
              <Loader2 className="size-3 animate-spin" />
            ) : (
              <Activity className="size-3" />
            )}
          </Button>
        </div>
      </td>
    </tr>
  );
}
