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
import { Input } from "@/components/ui/input";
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
  onOverrideModel: (
    supplierId: string,
    model: string,
    protocol: SupplierBinding["protocol"],
    keyId?: string,
  ) => void;
}

function fallbackParts(binding: SupplierBinding, t: Messages): string[] {
  const parts: string[] = [];
  if (binding.reasoning_effort) parts.push(`${t.reasoning} ${binding.reasoning_effort}`);
  if (binding.plan_reasoning_effort) parts.push(`plan ${binding.plan_reasoning_effort}`);
  if (binding.context_length) parts.push(`${t.context} ${binding.context_length}`);
  if (binding.compact_ratio) parts.push(`${t.compact} ${binding.compact_ratio}%`);
  if (binding.claude_behaves_as) parts.push(`behavesAs ${binding.claude_behaves_as}`);
  if (binding.claude_lock_effort_env) parts.push("env lock");
  if (binding.claude_auth_mode === "api_key") parts.push("x-api-key");
  if (binding.grok_web_search) parts.push(`web_search ${binding.grok_web_search.mode}`);
  return parts;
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
      window.setTimeout(
        () => setCopiedAlias((cur) => (cur === alias ? null : cur)),
        1500,
      );
    } catch {
      // ignore clipboard errors
    }
  };

  const defaults = fallbackParts(binding, t);
  const containsDefault = ownRoutes.some((r) => r.alias === defaultAliasValue);

  const summaryParts = [
    PROTOCOL_LABELS[binding.protocol],
    t.supplierExposedCount(ownRoutes.length),
    ...(overriddenCount > 0 ? [t.supplierOverriddenCount(overriddenCount)] : []),
    ...(!binding.enabled ? [t.routeDisabledBadge] : []),
  ];

  const subParts = [
    ...(supplier?.base_url ? [supplier.base_url] : []),
    accountName ? `${t.selectAccount}: ${accountName}` : t.followDefault,
    ...defaults,
  ];

  return (
    <div
      className={`relative border-b border-border px-1 py-3 transition-colors duration-150 ${
        !binding.enabled ? "opacity-55" : ""
      }`}
    >
      {containsDefault && binding.enabled ? (
        <span
          aria-hidden="true"
          className="absolute top-2.5 bottom-2.5 left-0 w-[2.5px] rounded-full bg-primary"
        />
      ) : null}

      <div className={`flex flex-wrap items-center justify-between gap-3 ${containsDefault && binding.enabled ? "pl-2" : ""}`}>
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
            <Server className="size-3.5 shrink-0 text-primary" />
            <span className="text-[13px] font-semibold text-foreground">
              {supplier?.name ?? t.unknownSupplier}
            </span>
            <span className="text-xs text-muted-foreground">
              {summaryParts.map((part, index) => (
                <span key={`${index}-${part}`}>
                  {" · "}
                  <span
                    className={
                      part === t.supplierOverriddenCount(overriddenCount)
                        ? "text-primary"
                        : ""
                    }
                  >
                    {part}
                  </span>
                </span>
              ))}
            </span>
          </div>

          <p className="mt-1 truncate font-mono text-xs text-subtle-foreground">
            {subParts.join(" · ")}
          </p>
        </div>

        <div className="flex shrink-0 items-center gap-0.5">
          <Button
            variant="ghost"
            size="sm"
            disabled={ownRoutes.length === 0}
            onClick={() => setExpanded((v) => !v)}
            className="text-muted-foreground hover:text-foreground"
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
            className="text-status-danger hover:bg-status-danger-bg hover:text-status-danger"
            title={t.delete}
            aria-label={t.delete}
          >
            <Trash2 className="size-3.5" />
          </Button>
        </div>
      </div>

      {expanded && ownRoutes.length > 0 ? (
        <div className="mt-2.5 ml-4 border-l border-border pl-3.5">
          {ownRoutes.length > 10 ? (
            <div className="mb-2">
              <Input
                value={filter}
                onChange={(event) => setFilter(event.target.value)}
                placeholder={t.searchExpandedPlaceholder}
                className="h-7 w-full max-w-xs text-xs"
              />
            </div>
          ) : null}

          <div className="max-h-64 space-y-0.5 overflow-y-auto pr-1">
            {previewRows.length === 0 ? (
              <p className="py-4 text-center text-xs text-muted-foreground">
                {t.emptySearch}
              </p>
            ) : (
              previewRows.map((route) => {
                const isDef = route.alias === defaultAliasValue;
                const isCopied = copiedAlias === route.alias;
                const routeMeta = [route.reasoning_effort, route.context_length]
                  .filter(Boolean)
                  .join(" · ");
                return (
                  <div
                    key={route.alias}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-md px-2 py-1.5 transition-colors duration-100 hover:bg-accent/70"
                  >
                    <div className="flex min-w-0 flex-1 items-center gap-2">
                      <button
                        type="button"
                        onClick={() => void copyAlias(route.alias)}
                        title={t.copyAlias}
                        className="inline-flex min-w-0 max-w-full cursor-pointer items-center gap-1 font-mono text-xs text-foreground hover:underline"
                      >
                        <span className="truncate">{route.alias}</span>
                        {isCopied ? (
                          <Check className="size-3 shrink-0 text-status-ok" />
                        ) : (
                          <Copy className="size-3 shrink-0 text-subtle-foreground opacity-55" />
                        )}
                      </button>
                      {routeMeta ? (
                        <span className="shrink-0 text-xs text-subtle-foreground">
                          {routeMeta}
                        </span>
                      ) : null}
                    </div>

                    <div className="flex shrink-0 items-center gap-0.5">
                      {isDef ? (
                        <span className="inline-flex h-6 items-center gap-1 px-2 text-xs font-medium text-primary">
                          <Star className="size-3 fill-current" />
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
