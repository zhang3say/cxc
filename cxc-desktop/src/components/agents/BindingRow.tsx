import { useState } from "react";
import {
  Activity,
  Check,
  Copy,
  Edit2,
  Loader2,
  Power,
  Star,
  Trash2,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import type { Messages } from "@/lib/i18n";
import type { AgentConfig, Supplier } from "@/lib/types";
import { PROTOCOL_LABELS } from "@/lib/types";

interface BindingRowProps {
  binding: AgentConfig;
  supplier: Supplier | undefined;
  isDefault: boolean;
  busy: boolean;
  testing: boolean;
  t: Messages;
  onSetDefault: () => void;
  onToggleEnabled: () => void;
  onEdit: () => void;
  onDelete: () => void;
  onTest: () => void;
}

function chips(
  binding: AgentConfig,
  supplier: Supplier | undefined,
  t: Messages,
): string[] {
  const list: string[] = [];
  if (binding.reasoning_effort) list.push(`${t.reasoning}: ${binding.reasoning_effort}`);
  const efforts =
    binding.supported_reasoning_efforts ??
    supplier?.models.find((item) => item.model === binding.model)?.reasoning_efforts;
  if (efforts) {
    list.push(efforts.length > 0 ? efforts.join("/") : t.noReasoningChip);
  }
  if (binding.plan_reasoning_effort) list.push(`plan: ${binding.plan_reasoning_effort}`);
  if (binding.context_length) list.push(`${t.context}: ${binding.context_length}`);
  if (binding.compact_ratio) list.push(`${t.compact}: ${binding.compact_ratio}%`);
  if (binding.claude_behaves_as) list.push(`behavesAs: ${binding.claude_behaves_as}`);
  if (binding.claude_models) list.push(t.claudeModels);
  if (binding.claude_lock_effort_env) list.push("env lock");
  if (binding.claude_auth_mode === "api_key") list.push("x-api-key");
  if (binding.grok_web_search) list.push(`web_search: ${binding.grok_web_search.mode}`);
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
  isDefault,
  busy,
  testing,
  t,
  onSetDefault,
  onToggleEnabled,
  onEdit,
  onDelete,
  onTest,
}: BindingRowProps) {
  const [copiedAlias, setCopiedAlias] = useState(false);
  const model = binding.model.trim();
  const alias = (binding.alias || model).trim();
  const test = latencyOf(supplier, model);
  const accountName = binding.key_id
    ? supplier?.keys.find((key) => key.id === binding.key_id)?.name
    : undefined;

  const copyAlias = async () => {
    if (!alias || !navigator.clipboard) return;
    try {
      await navigator.clipboard.writeText(alias);
      setCopiedAlias(true);
      window.setTimeout(() => setCopiedAlias(false), 1500);
    } catch {
      // 剪贴板不可用时静默忽略
    }
  };

  return (
    <div
      className={`group relative flex flex-wrap items-start justify-between gap-3 rounded-xl border px-4 py-3.5 transition-colors ${
        !binding.enabled
          ? "border-border/70 bg-muted/25 opacity-65"
          : isDefault
            ? "border-primary/50 bg-primary/[0.06] dark:border-primary/45 dark:bg-primary/[0.1]"
            : "border-border bg-card hover:border-border/80 hover:bg-muted/30"
      }`}
    >
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void copyAlias()}
            title={t.copyAlias}
            className="inline-flex max-w-full items-center gap-1.5 rounded-md bg-muted/60 px-2 py-0.5 font-mono text-[13px] font-semibold text-foreground transition-colors hover:bg-muted"
          >
            <span className="truncate">{alias || t.notConfigured}</span>
            {copiedAlias ? (
              <Check className="size-3 shrink-0 text-emerald-600 dark:text-emerald-400" />
            ) : (
              <Copy className="size-3 shrink-0 opacity-50 transition-opacity group-hover:opacity-90" />
            )}
          </button>

          {!binding.enabled ? (
            <span className="rounded-md border border-border bg-muted px-1.5 py-0.5 text-[10px] font-semibold text-muted-foreground">
              {t.routeDisabledBadge}
            </span>
          ) : null}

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
          {supplier?.name ?? t.unknownSupplier}
          {accountName ? ` · ${accountName}` : ""}
          {" · "}
          {PROTOCOL_LABELS[binding.protocol]}
          {model && model !== alias ? (
            <span className="font-mono text-[11px] opacity-85"> → {model}</span>
          ) : null}
        </p>

        {chips(binding, supplier, t).length ? (
          <div className="mt-2 flex flex-wrap gap-1.5">
            {chips(binding, supplier, t).map((chip) => (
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
        {isDefault && binding.enabled ? (
          <span className="inline-flex h-7 items-center gap-1 rounded-md border border-primary/25 bg-primary/10 px-2.5 text-xs font-semibold text-primary">
            <Star className="size-3 fill-current" />
            {t.defaultBadge}
          </span>
        ) : (
          <Button
            size="sm"
            variant="outline"
            disabled={busy || !binding.enabled}
            onClick={onSetDefault}
            className="h-7 gap-1 px-2 text-xs font-medium text-muted-foreground hover:border-primary/40 hover:text-primary"
            title={t.setAsDefault}
          >
            <Star className="size-3" />
            <span className="hidden sm:inline">{t.setAsDefault}</span>
          </Button>
        )}

        <Button
          variant="ghost"
          size="icon-sm"
          disabled={busy}
          onClick={onToggleEnabled}
          className={
            binding.enabled
              ? "text-emerald-600 hover:bg-emerald-500/10 hover:text-emerald-700 dark:text-emerald-400"
              : "text-muted-foreground hover:bg-muted hover:text-foreground"
          }
          title={binding.enabled ? t.disableRoute : t.enableRoute}
          aria-label={binding.enabled ? t.disableRoute : t.enableRoute}
        >
          <Power className="size-3.5" />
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
          disabled={busy}
          onClick={onDelete}
          className="text-red-600 hover:bg-red-500/10 hover:text-red-700 disabled:text-muted-foreground/30 dark:text-red-400"
          title={t.delete}
          aria-label={t.delete}
        >
          <Trash2 className="size-3.5" />
        </Button>
      </div>
    </div>
  );
}
