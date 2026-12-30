import { Activity, Check, Edit2, Eye, Loader2, Trash2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import type { Messages } from "@/lib/i18n";
import type { AgentConfig, AgentKind, Supplier } from "@/lib/types";
import { PROTOCOL_LABELS } from "@/lib/types";

interface BindingRowProps {
  binding: AgentConfig;
  supplier: Supplier | undefined;
  agent: AgentKind;
  isActive: boolean;
  busy: boolean;
  testing: boolean;
  t: Messages;
  onActivate: () => void;
  onPreview: () => void;
  onEdit: () => void;
  onDelete: () => void;
  onTest: () => void;
}

function chips(binding: AgentConfig, t: Messages): string[] {
  const list: string[] = [];
  if (binding.reasoning_effort) list.push(`${t.reasoning}: ${binding.reasoning_effort}`);
  if (binding.plan_reasoning_effort) list.push(`plan: ${binding.plan_reasoning_effort}`);
  if (binding.context_length) list.push(`${t.context}: ${binding.context_length}`);
  if (binding.compact_ratio) list.push(`${t.compact}: ${binding.compact_ratio}%`);
  if (binding.claude_models) list.push(t.claudeModels);
  if (binding.claude_lock_effort_env) list.push("env lock");
  if (binding.claude_auth_mode === "api_key") list.push("x-api-key");
  if (binding.grok_web_search) list.push(`web_search: ${binding.grok_web_search.mode}`);
  if (binding.agy_mode === "standalone_gemini") list.push("standalone");
  return list;
}

function latencyOf(supplier: Supplier | undefined, model: string) {
  const entry = supplier?.models.find((item) => item.model === model);
  if (!entry || entry.last_ok == null) return null;
  return entry;
}

export function BindingRow({
  binding,
  supplier,
  isActive,
  busy,
  testing,
  t,
  onActivate,
  onPreview,
  onEdit,
  onDelete,
  onTest,
}: BindingRowProps) {
  const model = binding.model.trim();
  const test = latencyOf(supplier, model);
  const accountName = binding.key_id
    ? supplier?.keys.find((key) => key.id === binding.key_id)?.name
    : undefined;

  return (
    <div
      className={`group relative flex flex-wrap items-start justify-between gap-3 rounded-xl border px-4 py-3.5 transition-colors ${
        isActive
          ? "border-primary/50 bg-primary/[0.06] dark:border-primary/45 dark:bg-primary/[0.1]"
          : "border-border bg-card hover:border-border/80 hover:bg-muted/30"
      }`}
    >
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2">
          <span className="truncate font-mono text-[13px] font-semibold text-foreground">
            {model || t.notConfigured}
          </span>
          {test ? (
            <span
              className={`font-mono text-xs font-medium tabular-nums ${
                test.last_ok
                  ? "text-emerald-600 dark:text-emerald-400"
                  : "text-red-600 dark:text-red-400"
              }`}
              title={test.last_error}
            >
              {test.last_ok
                ? `${t.success} · ${test.latency_ms} ms`
                : t.failed}
            </span>
          ) : null}
        </div>

        <p className="mt-1 truncate text-xs text-muted-foreground">
          {supplier?.name ?? t.unknownSupplier} · {PROTOCOL_LABELS[binding.protocol]}
          {accountName ? ` · ${accountName}` : ""}
        </p>

        {chips(binding, t).length ? (
          <div className="mt-2 flex flex-wrap gap-1.5">
            {chips(binding, t).map((chip) => (
              <span
                key={chip}
                className="rounded-md border border-border bg-muted/60 px-2 py-0.5 text-[11px] font-medium text-muted-foreground"
              >
                {chip}
              </span>
            ))}
          </div>
        ) : null}
      </div>

      <div className="flex shrink-0 items-center gap-1">
        {isActive ? (
          <span className="inline-flex h-7 items-center gap-1 rounded-md border border-primary/25 bg-primary/10 px-2.5 text-xs font-semibold text-primary">
            <Check className="size-3.5" />
            {t.inUse}
          </span>
        ) : (
          <Button
            size="sm"
            variant="outline"
            disabled={busy}
            onClick={onActivate}
            className="h-7 border-primary/35 bg-primary/5 px-2.5 text-xs font-semibold text-primary hover:bg-primary hover:text-primary-foreground"
          >
            {t.activate}
          </Button>
        )}
        <Button
          variant="ghost"
          size="icon-sm"
          disabled={busy}
          onClick={onPreview}
          title={t.previewWrite}
          aria-label={t.previewWrite}
        >
          <Eye className="size-3.5" />
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          disabled={busy || testing}
          onClick={onTest}
          title={t.test}
          aria-label={t.test}
        >
          {testing ? (
            <Loader2 className="size-3.5 animate-spin" />
          ) : (
            <Activity className="size-3.5" />
          )}
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          disabled={busy}
          onClick={onEdit}
          title={t.editBinding}
          aria-label={t.editBinding}
        >
          <Edit2 className="size-3.5" />
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          disabled={busy || isActive}
          onClick={onDelete}
          className="text-red-600 hover:bg-red-500/10 hover:text-red-700 disabled:text-muted-foreground/30 dark:text-red-400"
          title={isActive ? t.activeCannotDelete : t.delete}
          aria-label={t.delete}
        >
          <Trash2 className="size-3.5" />
        </Button>
      </div>
    </div>
  );
}
