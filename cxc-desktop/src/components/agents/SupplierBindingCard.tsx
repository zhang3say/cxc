import { useMemo, useState } from "react";
import {
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  Edit2,
  Power,
  Server,
  SlidersHorizontal,
  Star,
  Trash2,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import type { Messages } from "@/lib/i18n";
import type {
  AgentConfig,
  ExpandedRoute,
  Supplier,
  SupplierBinding,
} from "@/lib/types";
import { PROTOCOL_LABELS, defaultAlias } from "@/lib/types";

interface SupplierBindingCardProps {
  binding: SupplierBinding;
  supplier: Supplier | undefined;
  expandedRoutes: ExpandedRoute[];
  singleBindings: AgentConfig[];
  defaultAliasValue?: string;
  busy: boolean;
  t: Messages;
  onToggleEnabled: () => void;
  onEdit: () => void;
  onDelete: () => void;
  onSetDefaultAlias: (alias: string) => void;
  onOverrideModel: (supplierId: string, model: string, protocol: SupplierBinding["protocol"], keyId?: string) => void;
}

function fallbackChips(binding: SupplierBinding, t: Messages): string[] {
  const list: string[] = [];
  if (binding.reasoning_effort) list.push(`${t.reasoning}: ${binding.reasoning_effort}`);
  if (binding.plan_reasoning_effort) list.push(`plan: ${binding.plan_reasoning_effort}`);
  if (binding.context_length) list.push(`${t.context}: ${binding.context_length}`);
  if (binding.compact_ratio) list.push(`${t.compact}: ${binding.compact_ratio}%`);
  if (binding.claude_behaves_as) list.push(`behavesAs: ${binding.claude_behaves_as}`);
  if (binding.claude_lock_effort_env) list.push("env lock");
  if (binding.claude_auth_mode === "api_key") list.push("x-api-key");
  if (binding.grok_web_search) list.push(`web_search: ${binding.grok_web_search.mode}`);
  return list;
}

export function SupplierBindingCard({
  binding,
  supplier,
  expandedRoutes,
  singleBindings,
  defaultAliasValue,
  busy,
  t,
  onToggleEnabled,
  onEdit,
  onDelete,
  onSetDefaultAlias,
  onOverrideModel,
}: SupplierBindingCardProps) {
  const [expanded, setExpanded] = useState(false);
  const [filter, setFilter] = useState("");
  const [copiedAlias, setCopiedAlias] = useState<string | null>(null);

  const accountName = binding.key_id
    ? supplier?.keys.find((key) => key.id === binding.key_id)?.name
    : undefined;

  const singleOverrideByAlias = useMemo(() => {
    const map = new Map<string, AgentConfig>();
    for (const single of singleBindings) {
      if (!single.enabled) continue;
      map.set(single.alias.trim() || defaultAlias(supplier, single.model), single);
    }
    return map;
  }, [singleBindings, supplier]);

  const ownRoutes = useMemo(
    () =>
      expandedRoutes.filter(
        (route) =>
          route.from_supplier_binding &&
          route.supplier_binding_id === binding.id,
      ),
    [expandedRoutes, binding.id],
  );

  const overriddenCount = useMemo(() => {
    if (!supplier) return 0;
    const excluded = new Set(binding.excluded_models ?? []);
    let count = 0;
    for (const m of supplier.models) {
      if (m.enabled === false || excluded.has(m.model)) continue;
      if (singleOverrideByAlias.has(defaultAlias(supplier, m.model))) {
        count += 1;
      }
    }
    return count;
  }, [supplier, binding.excluded_models, singleOverrideByAlias]);

  const previewRows = useMemo(() => {
    const q = filter.trim().toLowerCase();
    return ownRoutes.filter((route) =>
      q
        ? route.alias.toLowerCase().includes(q) ||
          route.real_model.toLowerCase().includes(q)
        : true,
    );
  }, [ownRoutes, filter]);

  const copyAlias = async (alias: string) => {
    if (!alias || !navigator.clipboard) return;
    try {
      await navigator.clipboard.writeText(alias);
      setCopiedAlias(alias);
      window.setTimeout(() => setCopiedAlias((cur) => (cur === alias ? null : cur)), 1500);
    } catch {
      // ignore clipboard errors
    }
  };

  const chips = fallbackChips(binding, t);
  const containsDefault = ownRoutes.some((r) => r.alias === defaultAliasValue);

  return (
    <div
      className={`rounded-xl border transition-colors ${
        !binding.enabled
          ? "border-border/70 bg-muted/25 opacity-65"
          : containsDefault
            ? "border-primary/45 bg-primary/[0.04]"
            : "border-border bg-card"
      }`}
    >
      <div className="flex flex-wrap items-start justify-between gap-3 px-4 py-3.5">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="inline-flex items-center gap-1.5 text-[13px] font-bold text-foreground">
              <Server className="size-3.5 text-primary" />
              {supplier?.name ?? t.unknownSupplier}
            </span>

            <span className="rounded border border-border bg-muted/70 px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-muted-foreground">
              {PROTOCOL_LABELS[binding.protocol]}
            </span>

            <span className="text-[11px] font-medium tabular-nums text-muted-foreground">
              {t.supplierExposedCount(ownRoutes.length)}
            </span>

            {overriddenCount > 0 ? (
              <span className="text-[11px] font-medium tabular-nums text-primary/85">
                · {t.supplierOverriddenCount(overriddenCount)}
              </span>
            ) : null}

            {!binding.enabled ? (
              <span className="rounded-md border border-border bg-muted px-1.5 py-0.5 text-[10px] font-semibold text-muted-foreground">
                {t.routeDisabledBadge}
              </span>
            ) : null}
          </div>

          <p className="mt-1 truncate text-xs text-muted-foreground">
            {accountName ? `${t.selectAccount}: ${accountName}` : t.followDefault}
            {supplier?.base_url ? ` · ${supplier.base_url}` : ""}
          </p>

          {chips.length ? (
            <div className="mt-2 flex flex-wrap gap-1.5">
              {chips.map((chip) => (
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
          <Button
            variant="ghost"
            size="sm"
            disabled={ownRoutes.length === 0}
            onClick={() => setExpanded((v) => !v)}
            className="h-7 gap-1 px-2 text-xs text-muted-foreground hover:text-foreground"
          >
            {expanded ? (
              <ChevronDown className="size-3.5" />
            ) : (
              <ChevronRight className="size-3.5" />
            )}
            <span className="hidden sm:inline">
              {expanded ? t.supplierBindingCollapse : t.supplierBindingExpand}
            </span>
          </Button>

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
            disabled={busy}
            onClick={onEdit}
            title={t.editSupplierBinding}
            aria-label={t.editSupplierBinding}
          >
            <Edit2 className="size-3.5" />
          </Button>

          <Button
            variant="ghost"
            size="icon-sm"
            disabled={busy}
            onClick={onDelete}
            className="text-red-600 hover:bg-red-500/10 hover:text-red-700 dark:text-red-400"
            title={t.delete}
            aria-label={t.delete}
          >
            <Trash2 className="size-3.5" />
          </Button>
        </div>
      </div>

      {expanded && ownRoutes.length > 0 ? (
        <div className="border-t border-border/70 px-4 py-2.5">
          {ownRoutes.length > 10 ? (
            <div className="mb-2">
              <input
                value={filter}
                onChange={(event) => setFilter(event.target.value)}
                placeholder={t.searchExpandedPlaceholder}
                className="h-7 w-full max-w-xs rounded-md border border-border bg-input px-2.5 text-xs outline-none placeholder:text-muted-foreground/65 focus:border-primary"
              />
            </div>
          ) : null}

          <div className="max-h-64 divide-y divide-border/50 overflow-y-auto pr-1">
            {previewRows.length === 0 ? (
              <p className="py-4 text-center text-xs text-muted-foreground">
                {t.emptySearch}
              </p>
            ) : (
              previewRows.map((route) => {
                const isDef = route.alias === defaultAliasValue;
                const isCopied = copiedAlias === route.alias;
                return (
                  <div
                    key={route.alias}
                    className="flex flex-wrap items-center justify-between gap-2 py-1.5"
                  >
                    <div className="flex min-w-0 flex-1 items-center gap-2">
                      <button
                        type="button"
                        onClick={() => void copyAlias(route.alias)}
                        title={t.copyAlias}
                        className="inline-flex min-w-0 max-w-full items-center gap-1 rounded px-1 py-0.5 font-mono text-[11.5px] text-foreground transition-colors hover:bg-muted"
                      >
                        <span className="truncate">{route.alias}</span>
                        {isCopied ? (
                          <Check className="size-3 shrink-0 text-emerald-600 dark:text-emerald-400" />
                        ) : (
                          <Copy className="size-2.5 shrink-0 opacity-45" />
                        )}
                      </button>
                      {route.reasoning_effort ? (
                        <span className="shrink-0 text-[10.5px] text-muted-foreground">
                          {route.reasoning_effort}
                        </span>
                      ) : null}
                      {route.context_length ? (
                        <span className="shrink-0 font-mono text-[10.5px] text-muted-foreground">
                          {route.context_length}
                        </span>
                      ) : null}
                    </div>

                    <div className="flex shrink-0 items-center gap-1">
                      {isDef ? (
                        <span className="inline-flex h-6 items-center gap-1 rounded border border-primary/25 bg-primary/10 px-2 text-[10.5px] font-semibold text-primary">
                          <Star className="size-2.5 fill-current" />
                          {t.defaultBadge}
                        </span>
                      ) : (
                        <Button
                          size="xs"
                          variant="ghost"
                          disabled={busy}
                          onClick={() => onSetDefaultAlias(route.alias)}
                          className="text-muted-foreground hover:text-primary"
                        >
                          <Star className="size-3" />
                          {t.setAsDefault}
                        </Button>
                      )}
                      <Button
                        size="xs"
                        variant="ghost"
                        disabled={busy}
                        onClick={() =>
                          onOverrideModel(
                            binding.supplier_id,
                            route.real_model,
                            route.protocol,
                            binding.key_id,
                          )
                        }
                        className="text-muted-foreground hover:text-foreground"
                        title={t.overrideSingleModel}
                      >
                        <SlidersHorizontal className="size-3" />
                        <span className="hidden sm:inline">
                          {t.overrideSingleModel}
                        </span>
                      </Button>
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </div>
      ) : null}
    </div>
  );
}
