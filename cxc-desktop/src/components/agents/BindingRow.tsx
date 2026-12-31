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

function metaParts(
  binding: AgentConfig,
  supplier: Supplier | undefined,
  alias: string,
  t: Messages,
): string[] {
  const parts: string[] = [];
  const accountName = binding.key_id
    ? supplier?.keys.find((key) => key.id === binding.key_id)?.name
    : undefined;
  const supplierLabel = supplier?.name ?? t.unknownSupplier;
  parts.push(accountName ? `${supplierLabel} (${accountName})` : supplierLabel);
  parts.push(PROTOCOL_LABELS[binding.protocol]);

  const model = binding.model.trim();
  if (model && model !== alias) {
    parts.push(`→ ${model}`);
  }

  const efforts =
    binding.supported_reasoning_efforts ??
    supplier?.models.find((item) => item.model === binding.model)?.reasoning_efforts;
  if (binding.reasoning_effort) {
    const suffix = efforts && efforts.length > 0 ? ` (${efforts.join("/")})` : "";
    parts.push(`${t.reasoning} ${binding.reasoning_effort}${suffix}`);
  } else if (efforts) {
    parts.push(efforts.length > 0 ? `${t.reasoning} ${efforts.join("/")}` : t.noReasoningChip);
  }

  if (binding.plan_reasoning_effort) parts.push(`plan ${binding.plan_reasoning_effort}`);
  if (binding.context_length) parts.push(`${t.context} ${binding.context_length}`);
  if (binding.compact_ratio) parts.push(`${t.compact} ${binding.compact_ratio}%`);
  if (binding.claude_behaves_as) parts.push(`behavesAs ${binding.claude_behaves_as}`);
  if (binding.claude_models) parts.push(t.claudeModels);
  if (binding.claude_lock_effort_env) parts.push("env lock");
  if (binding.claude_auth_mode === "api_key") parts.push("x-api-key");
  if (binding.grok_web_search) parts.push(`web_search ${binding.grok_web_search.mode}`);
  return parts;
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
  const parts = metaParts(binding, supplier, alias, t);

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
      className={`group relative flex flex-wrap items-center justify-between gap-3 border-b border-border py-3 pl-3 pr-1 transition-colors duration-150 hover:bg-accent/60 ${
        !binding.enabled ? "opacity-55" : ""
      }`}
    >
      {isDefault && binding.enabled ? (
        <span
          aria-hidden="true"
          className="absolute top-2.5 bottom-2.5 left-0 w-[2.5px] rounded-full bg-primary"
        />
      ) : null}

      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5">
          <button
            type="button"
            onClick={() => void copyAlias()}
            title={t.copyAlias}
            className="inline-flex max-w-full cursor-pointer items-center gap-1.5 font-mono text-[13px] font-semibold text-foreground hover:underline"
          >
            <span className="truncate">{alias || t.notConfigured}</span>
            {copiedAlias ? (
              <Check className="size-3 shrink-0 text-status-ok" />
            ) : (
              <Copy className="size-3 shrink-0 text-subtle-foreground opacity-55 transition-opacity duration-150 group-hover:opacity-100" />
            )}
          </button>

          {isDefault && binding.enabled ? (
            <span className="shrink-0 text-xs font-medium text-primary">
              {t.defaultBadge}
            </span>
          ) : null}

          {!binding.enabled ? (
            <span className="shrink-0 text-xs text-subtle-foreground">
              {t.routeDisabledBadge}
            </span>
          ) : null}

          {test ? (
            <span
              className={`shrink-0 font-mono text-xs tabular-nums ${
                test.last_ok ? "text-status-ok" : "text-status-danger"
              }`}
              title={test.last_error}
            >
              {test.last_ok ? `${test.latency_ms} ms` : t.failed}
            </span>
          ) : null}
        </div>

        <p className="mt-1 flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-xs text-muted-foreground">
          {parts.map((part, index) => (
            <span key={`${index}-${part}`} className="inline-flex items-center gap-1.5">
              {index > 0 ? <span className="text-border-strong">·</span> : null}
              <span className={part.startsWith("→ ") ? "font-mono" : ""}>{part}</span>
            </span>
          ))}
        </p>
      </div>

      <div className="flex shrink-0 items-center gap-0.5">
        {!isDefault || !binding.enabled ? (
          <Button
            size="sm"
            variant="ghost"
            disabled={busy || !binding.enabled}
            onClick={onSetDefault}
            className="text-muted-foreground hover:text-primary"
            title={t.setAsDefault}
          >
            <Star className="size-3" />
            <span className="hidden sm:inline">{t.setAsDefault}</span>
          </Button>
        ) : null}

        <Button
          variant="ghost"
          size="icon-sm"
          disabled={busy}
          onClick={onToggleEnabled}
          className={
            binding.enabled
              ? "text-status-ok hover:bg-status-ok-bg hover:text-status-ok"
              : "text-muted-foreground hover:text-foreground"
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
          className="text-status-danger hover:bg-status-danger-bg hover:text-status-danger"
          title={t.delete}
          aria-label={t.delete}
        >
          <Trash2 className="size-3.5" />
        </Button>
      </div>
    </div>
  );
}
