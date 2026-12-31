import { useState } from "react";
import {
  Activity,
  Check,
  Copy,
  Loader2,
  Settings2,
  Star,
  Trash2,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import type { Messages } from "@/lib/i18n";
import type {
  AgentConfig,
  ExpandedRoute,
  Supplier,
} from "@/lib/types";
import { PROTOCOL_LABELS, defaultAlias } from "@/lib/types";

interface ActiveRouteRowProps {
  route: ExpandedRoute;
  supplier?: Supplier;
  singleBinding?: AgentConfig;
  isDefault: boolean;
  busy: boolean;
  testing: boolean;
  t: Messages;
  onSetDefault: () => void;
  onTest: () => void;
  onConfigure: () => void;
  onDisable: () => void;
  onDeleteCustom?: () => void;
}

export function ActiveRouteRow({
  route,
  supplier,
  singleBinding,
  isDefault,
  busy,
  testing,
  t,
  onSetDefault,
  onTest,
  onConfigure,
  onDisable,
  onDeleteCustom,
}: ActiveRouteRowProps) {
  const [copied, setCopied] = useState(false);

  const modelMeta = supplier?.models.find((m) => m.model === route.real_model);
  const hasTest = modelMeta?.last_ok !== undefined;
  const isCustomAlias = Boolean(
    singleBinding &&
      singleBinding.alias.trim() &&
      singleBinding.alias.trim() !== defaultAlias(supplier, route.real_model),
  );
  const isOverridden = Boolean(singleBinding && !isCustomAlias);

  const copyAlias = async () => {
    if (!navigator.clipboard) return;
    try {
      await navigator.clipboard.writeText(route.alias);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      // 忽略剪贴板权限错误
    }
  };

  const metaParts: string[] = [
    route.supplier_name,
    PROTOCOL_LABELS[route.protocol],
  ];
  if (route.reasoning_effort) {
    metaParts.push(`${t.reasoning}: ${route.reasoning_effort}`);
  }
  if (route.context_length) {
    metaParts.push(`${t.contextLength}: ${route.context_length}`);
  }
  if (route.compact_ratio != null) {
    metaParts.push(`${t.compactRatio}: ${route.compact_ratio}%`);
  }
  if (singleBinding?.grok_web_search && singleBinding.grok_web_search.mode !== "follow") {
    metaParts.push(
      `web_search: ${
        singleBinding.grok_web_search.mode === "model"
          ? singleBinding.grok_web_search.model
          : singleBinding.grok_web_search.mode
      }`,
    );
  }

  return (
    <div className="group flex items-center justify-between gap-4 border-b border-border py-3 transition-colors duration-150 last:border-b-0 hover:bg-accent/35 -mx-3 px-3 rounded-md">
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
          <button
            type="button"
            onClick={() => void copyAlias()}
            title={`${t.copyAlias}: ${route.alias}`}
            className="inline-flex max-w-full cursor-pointer items-center gap-1.5 font-mono text-[13px] font-medium text-foreground transition-colors duration-150 hover:text-primary"
          >
            <span className="truncate">{route.alias}</span>
            {copied ? (
              <Check className="size-3 shrink-0 text-status-ok" />
            ) : (
              <Copy className="size-3 shrink-0 text-subtle-foreground opacity-0 transition-opacity duration-150 group-hover:opacity-100" />
            )}
          </button>

          {isDefault ? (
            <span className="inline-flex shrink-0 items-center gap-1 text-xs font-medium text-primary">
              <Star className="size-3 fill-current" />
              {t.defaultBadge}
            </span>
          ) : null}

          {isCustomAlias ? (
            <span className="shrink-0 text-xs text-subtle-foreground">
              {t.customAliasTag}
            </span>
          ) : isOverridden ? (
            <span className="shrink-0 text-xs text-subtle-foreground">
              {t.overriddenBadge}
            </span>
          ) : null}

          {hasTest ? (
            <span
              className={`shrink-0 text-xs tabular-nums ${
                modelMeta?.last_ok ? "text-status-ok" : "text-status-danger"
              }`}
              title={modelMeta?.last_error ?? undefined}
            >
              {modelMeta?.last_ok
                ? modelMeta.latency_ms != null
                  ? `${modelMeta.latency_ms} ms`
                  : t.success
                : t.failed}
            </span>
          ) : null}
        </div>

        <div className="mt-1 flex flex-wrap items-center gap-x-1.5 text-xs text-muted-foreground">
          <span>{metaParts[0]}</span>
          <span>·</span>
          <span>{metaParts[1]}</span>
          <span className="text-subtle-foreground">→</span>
          <span className="truncate font-mono text-subtle-foreground">
            {route.real_model}
          </span>
          {metaParts.slice(2).map((item) => (
            <span key={item} className="inline-flex items-center gap-1.5 text-subtle-foreground">
              <span>·</span>
              <span className="tabular-nums">{item}</span>
            </span>
          ))}
        </div>
      </div>

      <div className="flex shrink-0 items-center gap-1">
        {!isDefault ? (
          <Button
            size="icon-sm"
            variant="ghost"
            disabled={busy}
            onClick={onSetDefault}
            title={t.setAsDefault}
            aria-label={t.setAsDefault}
            className="text-subtle-foreground opacity-0 transition-opacity duration-150 hover:text-primary group-hover:opacity-100 focus-visible:opacity-100"
          >
            <Star className="size-3.5" />
          </Button>
        ) : null}

        <Button
          size="icon-sm"
          variant="ghost"
          disabled={busy || testing}
          onClick={onTest}
          title={t.test}
          aria-label={t.test}
          className="text-subtle-foreground hover:text-foreground"
        >
          {testing ? (
            <Loader2 className="size-3.5 animate-spin" />
          ) : (
            <Activity className="size-3.5" />
          )}
        </Button>

        <Button
          size="icon-sm"
          variant="ghost"
          disabled={busy}
          onClick={onConfigure}
          title={t.configureModel}
          aria-label={t.configureModel}
          className="text-subtle-foreground hover:text-foreground"
        >
          <Settings2 className="size-3.5" />
        </Button>

        {isCustomAlias && onDeleteCustom ? (
          <Button
            size="icon-sm"
            variant="ghost"
            disabled={busy}
            onClick={onDeleteCustom}
            title={t.delete}
            aria-label={t.delete}
            className="text-subtle-foreground hover:bg-status-danger-bg hover:text-status-danger"
          >
            <Trash2 className="size-3.5" />
          </Button>
        ) : null}

        <div className="ml-1.5 flex items-center">
          <Switch
            size="sm"
            checked
            disabled={busy}
            aria-label={`${t.hideFromAgent}: ${route.alias}`}
            title={t.hideFromAgent}
            onCheckedChange={(checked) => {
              if (!checked) onDisable();
            }}
          />
        </div>
      </div>
    </div>
  );
}
