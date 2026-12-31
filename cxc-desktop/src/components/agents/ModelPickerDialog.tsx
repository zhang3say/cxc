import { useEffect, useMemo, useRef, useState } from "react";
import { ChevronDown, ChevronRight, Search, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Switch } from "@/components/ui/switch";
import type { Messages } from "@/lib/i18n";
import type {
  AgentKind,
  Config,
  Env,
  Protocol,
  Supplier,
  SupplierModel,
} from "@/lib/types";
import {
  AGENT_LABELS,
  PROTOCOL_LABELS,
  defaultAlias,
  effectiveSlotProtocols,
  expandSlotRoutes,
  isModelCompatibleWithSlot,
  resolveAntigravityWireProtocol,
  supplierCompatibleProtocols,
} from "@/lib/types";

interface ModelPickerDialogProps {
  open: boolean;
  onClose: () => void;
  config: Config;
  agent: AgentKind;
  env: Env;
  t: Messages;
  busy: boolean;
  onToggleModel: (
    supplierId: string,
    model: string,
    enabled: boolean,
  ) => Promise<void>;
  onSetSupplierModels: (
    supplierId: string,
    enabled: boolean,
  ) => Promise<void>;
  onSetAllModels: (enabled: boolean) => Promise<void>;
  onSwitchWireProtocol?: (protocol: Protocol) => Promise<void>;
}

interface RelayGroup {
  supplier: Supplier;
  models: SupplierModel[];
  enabledCount: number;
}

export function ModelPickerDialog({
  open,
  onClose,
  config,
  agent,
  env,
  t,
  busy,
  onToggleModel,
  onSetSupplierModels,
  onSetAllModels,
  onSwitchWireProtocol,
}: ModelPickerDialogProps) {
  const [selectedRelay, setSelectedRelay] = useState<string>("all");
  const [query, setQuery] = useState("");
  const [onlyEnabled, setOnlyEnabled] = useState(false);
  const [collapsedRelays, setCollapsedRelays] = useState<Record<string, boolean>>({});
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    setSelectedRelay("all");
    setQuery("");
    setOnlyEnabled(false);
    setCollapsedRelays({});
    const frame = window.requestAnimationFrame(() => {
      searchRef.current?.focus();
    });
    return () => window.cancelAnimationFrame(frame);
  }, [open, agent, env]);

  const isAntigravityShared = agent === "antigravity" || agent === "agy";
  const activeWireProtocol = isAntigravityShared
    ? resolveAntigravityWireProtocol(config, env)
    : undefined;
  const activeWireLabel =
    activeWireProtocol === "genai"
      ? t.antigravityWireGenai
      : t.antigravityWireOpenai;
  const altWireProtocol: Protocol =
    activeWireProtocol === "genai" ? "chat_completions" : "genai";
  const altWireLabel =
    altWireProtocol === "genai"
      ? t.antigravityWireGenai
      : t.antigravityWireOpenai;
  const activeProtocolsLabel = useMemo(() => {
    if (isAntigravityShared) return activeWireLabel;
    return effectiveSlotProtocols(config, agent, env)
      .map((p) => PROTOCOL_LABELS[p])
      .join(" / ");
  }, [isAntigravityShared, activeWireLabel, config, agent, env]);

  const expandedRoutes = useMemo(
    () => expandSlotRoutes(config, agent, env),
    [config, agent, env],
  );

  // 记录每个 (supplier_id, model) 在当前 Agent 槽位中是否已启用。
  const enabledKeySet = useMemo(() => {
    const set = new Set<string>();
    for (const route of expandedRoutes) {
      set.add(`${route.supplier_id}\0${route.real_model}`);
    }
    return set;
  }, [expandedRoutes]);

  // 记录有哪些模型存在显式单模型参数覆写（仅作静默标注）。
  const overriddenKeySet = useMemo(() => {
    const set = new Set<string>();
    const slot = config.agents[agent]?.[env];
    if (!slot) return set;
    for (const b of slot.bindings) {
      if (!b.enabled) continue;
      const supplier = config.suppliers.find((s) => s.id === b.supplier_id);
      const def = defaultAlias(supplier, b.model);
      if (!b.alias.trim() || b.alias.trim() === def) {
        set.add(`${b.supplier_id}\0${b.model.trim()}`);
      }
    }
    return set;
  }, [config, agent, env]);

  const { relays, hiddenSuppliers, hiddenModels, altWireSupplierCount } =
    useMemo(() => {
      const groups: RelayGroup[] = [];
      let hiddenSup = 0;
      let hiddenMod = 0;
      let altSup = 0;

      for (const supplier of config.suppliers) {
        const enabledModels = supplier.models.filter(
          (m) => m.enabled !== false && m.model.trim().length > 0,
        );
        if (enabledModels.length === 0) continue;

        if (isAntigravityShared) {
          const supportsAlt =
            supplier.protocols.includes(altWireProtocol) &&
            enabledModels.some(
              (m) => !m.default_protocol || m.default_protocol === altWireProtocol,
            );
          if (supportsAlt) altSup += 1;
        }

        const compatProtos = supplierCompatibleProtocols(
          config,
          agent,
          env,
          supplier,
        );
        if (compatProtos.length === 0) {
          hiddenSup += 1;
          continue;
        }

        const models = enabledModels.filter((m) =>
          isModelCompatibleWithSlot(config, agent, env, supplier, m),
        );
        hiddenMod += enabledModels.length - models.length;
        if (models.length === 0) {
          hiddenSup += 1;
          continue;
        }

        let enabledCount = 0;
        for (const m of models) {
          if (enabledKeySet.has(`${supplier.id}\0${m.model.trim()}`)) {
            enabledCount += 1;
          }
        }
        groups.push({ supplier, models, enabledCount });
      }
      return {
        relays: groups,
        hiddenSuppliers: hiddenSup,
        hiddenModels: hiddenMod,
        altWireSupplierCount: altSup,
      };
    }, [config, agent, env, enabledKeySet, isAntigravityShared, altWireProtocol]);

  useEffect(() => {
    if (
      selectedRelay !== "all" &&
      !relays.some((g) => g.supplier.id === selectedRelay)
    ) {
      setSelectedRelay("all");
    }
  }, [relays, selectedRelay]);

  const disabledInSupplierCount = useMemo(() => {
    let count = 0;
    for (const supplier of config.suppliers) {
      if (selectedRelay !== "all" && supplier.id !== selectedRelay) continue;
      if (supplierCompatibleProtocols(config, agent, env, supplier).length === 0) {
        continue;
      }
      count += supplier.models.filter((m) => m.enabled === false).length;
    }
    return count;
  }, [config, agent, env, selectedRelay]);

  const totals = useMemo(() => {
    let enabled = 0;
    let total = 0;
    for (const group of relays) {
      enabled += group.enabledCount;
      total += group.models.length;
    }
    return { enabled, total };
  }, [relays]);

  const visibleGroups = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return relays
      .filter((g) => selectedRelay === "all" || g.supplier.id === selectedRelay)
      .map((g) => {
        const models = g.models.filter((m) => {
          const name = m.model.trim();
          const isOn = enabledKeySet.has(`${g.supplier.id}\0${name}`);
          if (onlyEnabled && !isOn) return false;
          if (!needle) return true;
          return (
            name.toLowerCase().includes(needle) ||
            g.supplier.name.toLowerCase().includes(needle)
          );
        });
        return { ...g, models };
      })
      .filter((g) => g.models.length > 0);
  }, [relays, selectedRelay, query, onlyEnabled, enabledKeySet]);

  const toggleCollapse = (supplierId: string) => {
    setCollapsedRelays((prev) => ({
      ...prev,
      [supplierId]: !prev[supplierId],
    }));
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) onClose();
      }}
    >
      <DialogContent className="flex h-[min(500px,78vh)] flex-col gap-0 overflow-hidden p-0 sm:max-w-[660px]">
        <DialogHeader className="shrink-0 flex-row items-center justify-between gap-4 border-b border-border px-5 py-3.5 pr-12 text-left">
          <div className="min-w-0">
            <DialogTitle className="truncate text-[15px] font-semibold tracking-tight">
              {t.selectModelsTitle(AGENT_LABELS[agent])}
            </DialogTitle>
            <DialogDescription className="mt-0.5 truncate text-xs text-muted-foreground">
              {t.selectModelsHint(AGENT_LABELS[agent])}
            </DialogDescription>
            {isAntigravityShared ? (
              <p className="mt-0.5 truncate text-[11px] text-subtle-foreground">
                {t.pickerWireHint(activeWireLabel)}
              </p>
            ) : null}
          </div>

          <div className="relative w-44 shrink-0 sm:w-52">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-subtle-foreground" />
            <input
              ref={searchRef}
              data-dialog-search
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t.searchModelsPlaceholder}
              className="h-8 w-full rounded-md border border-border bg-background pl-8 pr-7 text-xs text-foreground placeholder:text-subtle-foreground focus:border-primary focus:outline-none"
            />
            {query ? (
              <button
                type="button"
                onClick={() => setQuery("")}
                aria-label={t.clearSearch}
                className="absolute right-2 top-1/2 -translate-y-1/2 cursor-pointer text-subtle-foreground hover:text-foreground"
              >
                <X className="size-3.5" />
              </button>
            ) : null}
          </div>
        </DialogHeader>

        {relays.length === 0 ? (
          <div className="flex flex-1 flex-col items-center justify-center gap-3 px-6 text-center text-xs text-muted-foreground">
            <p className="max-w-sm">
              {isAntigravityShared && altWireSupplierCount > 0
                ? t.pickerWireEmptyDesc(
                    activeWireLabel,
                    altWireLabel,
                    altWireSupplierCount,
                  )
                : hiddenSuppliers > 0 || hiddenModels > 0
                  ? t.pickerNoCompatibleModels
                  : t.noCompatibleSuppliers}
            </p>
            {isAntigravityShared &&
            altWireSupplierCount > 0 &&
            onSwitchWireProtocol ? (
              <Button
                size="sm"
                variant="outline"
                disabled={busy}
                onClick={() => void onSwitchWireProtocol(altWireProtocol)}
              >
                {t.antigravitySwitchWire(altWireLabel)}
              </Button>
            ) : null}
          </div>
        ) : (
          <div className="flex min-h-0 flex-1 overflow-hidden">
            <aside className="w-[188px] shrink-0 overflow-y-auto overscroll-contain border-r border-border bg-background/60 p-2">
              <button
                type="button"
                onClick={() => setSelectedRelay("all")}
                className={`flex w-full cursor-pointer items-center justify-between gap-2 rounded-md px-2.5 py-2 text-left transition-colors duration-150 ${
                  selectedRelay === "all"
                    ? "bg-primary/[0.08] font-medium text-foreground"
                    : "text-muted-foreground hover:bg-accent hover:text-foreground"
                }`}
              >
                <span className="truncate text-[13px]">{t.allRelays}</span>
                <span className="shrink-0 text-xs tabular-nums text-subtle-foreground">
                  {totals.enabled}/{totals.total}
                </span>
              </button>

              <div className="my-1.5 border-t border-border" />

              <div className="space-y-0.5">
                {relays.map((group) => {
                  const active = selectedRelay === group.supplier.id;
                  const allOn = group.enabledCount === group.models.length;
                  const anyOn = group.enabledCount > 0;
                  return (
                    <div
                      key={group.supplier.id}
                      onClick={() => setSelectedRelay(group.supplier.id)}
                      className={`flex cursor-pointer items-center justify-between gap-2 rounded-md px-2.5 py-1.5 transition-colors duration-150 ${
                        active
                          ? "bg-primary/[0.08] text-foreground"
                          : "text-muted-foreground hover:bg-accent hover:text-foreground"
                      }`}
                    >
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-[13px] font-medium">
                          {group.supplier.name}
                        </div>
                        <div className="text-xs tabular-nums text-subtle-foreground">
                          {group.enabledCount}/{group.models.length}
                        </div>
                      </div>
                      <div
                        onClick={(e) => e.stopPropagation()}
                        className="shrink-0"
                      >
                        <Switch
                          size="sm"
                          checked={anyOn}
                          disabled={busy}
                          aria-label={group.supplier.name}
                          onCheckedChange={(checked) =>
                            void onSetSupplierModels(
                              group.supplier.id,
                              allOn ? false : checked,
                            )
                          }
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            </aside>

            <div className="min-w-0 flex-1 overflow-y-auto overscroll-contain bg-card px-4 py-2">
              {visibleGroups.length === 0 ? (
                <div className="flex h-full items-center justify-center text-xs text-muted-foreground">
                  {t.emptySearch}
                </div>
              ) : (
                <div className="space-y-3">
                  {visibleGroups.map((group) => {
                    const showHeader = selectedRelay === "all";
                    const isCollapsed = Boolean(
                      showHeader && collapsedRelays[group.supplier.id],
                    );
                    return (
                      <section key={group.supplier.id}>
                        {showHeader ? (
                          <button
                            type="button"
                            onClick={() => toggleCollapse(group.supplier.id)}
                            className="flex w-full cursor-pointer items-center gap-1.5 py-1.5 text-left text-xs font-medium text-muted-foreground transition-colors duration-150 hover:text-foreground"
                          >
                            {isCollapsed ? (
                              <ChevronRight className="size-3.5 text-subtle-foreground" />
                            ) : (
                              <ChevronDown className="size-3.5 text-subtle-foreground" />
                            )}
                            <span className="truncate">{group.supplier.name}</span>
                            <span className="tabular-nums text-subtle-foreground">
                              {group.enabledCount} / {group.models.length}
                            </span>
                          </button>
                        ) : null}

                        {!isCollapsed ? (
                          <div className="divide-y divide-border/60">
                            {group.models.map((modelMeta) => {
                              const modelName = modelMeta.model.trim();
                              const key = `${group.supplier.id}\0${modelName}`;
                              const isOn = enabledKeySet.has(key);
                              const isOverridden = overriddenKeySet.has(key);
                              return (
                                <div
                                  key={modelName}
                                  onClick={() => {
                                    if (!busy) {
                                      void onToggleModel(
                                        group.supplier.id,
                                        modelName,
                                        !isOn,
                                      );
                                    }
                                  }}
                                  className="flex cursor-pointer items-center justify-between gap-3 rounded-md px-2 py-2.5 transition-colors duration-150 hover:bg-accent/50"
                                >
                                  <div className="min-w-0 flex-1">
                                    <div
                                      className={`truncate font-mono text-[13px] ${
                                        isOn
                                          ? "font-medium text-foreground"
                                          : "text-muted-foreground"
                                      }`}
                                      title={modelName}
                                    >
                                      {modelName}
                                    </div>
                                    {modelMeta.context_length || isOverridden ? (
                                      <div className="mt-0.5 flex items-center gap-2 text-xs text-subtle-foreground">
                                        {modelMeta.context_length ? (
                                          <span className="tabular-nums">
                                            {modelMeta.context_length}
                                          </span>
                                        ) : null}
                                        {isOverridden ? (
                                          <span>{t.overriddenBadge}</span>
                                        ) : null}
                                      </div>
                                    ) : null}
                                  </div>

                                  <div
                                    onClick={(e) => e.stopPropagation()}
                                    className="shrink-0"
                                  >
                                    <Switch
                                      size="sm"
                                      checked={isOn}
                                      disabled={busy}
                                      aria-label={modelName}
                                      onCheckedChange={(checked) =>
                                        void onToggleModel(
                                          group.supplier.id,
                                          modelName,
                                          checked,
                                        )
                                      }
                                    />
                                  </div>
                                </div>
                              );
                            })}
                          </div>
                        ) : null}
                      </section>
                    );
                  })}
                  {hiddenSuppliers > 0 || hiddenModels > 0 ? (
                    <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border pt-2.5 text-xs text-subtle-foreground">
                      <span>
                        {t.pickerHiddenByProtocolHint(
                          hiddenSuppliers,
                          hiddenModels,
                          activeProtocolsLabel,
                        )}
                      </span>
                      {isAntigravityShared &&
                      altWireSupplierCount > 0 &&
                      onSwitchWireProtocol ? (
                        <button
                          type="button"
                          disabled={busy}
                          onClick={() =>
                            void onSwitchWireProtocol(altWireProtocol)
                          }
                          className="cursor-pointer font-medium text-primary transition-colors duration-150 hover:underline disabled:opacity-45"
                        >
                          {t.antigravitySwitchWire(altWireLabel)}
                        </button>
                      ) : null}
                    </div>
                  ) : null}
                  {disabledInSupplierCount > 0 ? (
                    <p className="border-t border-border pt-2.5 text-xs text-subtle-foreground">
                      {t.disabledInSupplierHint(disabledInSupplierCount)}
                    </p>
                  ) : null}
                </div>
              )}
            </div>
          </div>
        )}

        <footer className="flex shrink-0 items-center justify-between gap-3 border-t border-border bg-background/50 px-5 py-2.5">
          <label className="flex cursor-pointer select-none items-center gap-2 text-xs text-muted-foreground">
            <Switch
              size="sm"
              checked={onlyEnabled}
              onCheckedChange={setOnlyEnabled}
            />
            <span>{t.onlyEnabledModels}</span>
          </label>

          <div className="flex items-center gap-3">
            {relays.length > 0 ? (
              <div className="flex items-center gap-2 text-xs">
                <button
                  type="button"
                  disabled={busy || totals.enabled === 0}
                  onClick={() => void onSetAllModels(false)}
                  className="cursor-pointer text-muted-foreground transition-colors duration-150 hover:text-foreground disabled:pointer-events-none disabled:opacity-40"
                >
                  {t.hideAllModels}
                </button>
                <span className="text-border-strong">·</span>
                <button
                  type="button"
                  disabled={busy || totals.enabled === totals.total}
                  onClick={() => void onSetAllModels(true)}
                  className="cursor-pointer text-muted-foreground transition-colors duration-150 hover:text-foreground disabled:pointer-events-none disabled:opacity-40"
                >
                  {t.showAllModels}
                </button>
              </div>
            ) : null}
            <Button size="sm" variant="outline" onClick={onClose}>
              {t.done}
            </Button>
          </div>
        </footer>
      </DialogContent>
    </Dialog>
  );
}
