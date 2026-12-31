import { useEffect, useState } from "react";
import {
  Activity,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  Loader2,
  RotateCcw,
  SlidersHorizontal,
  Sparkles,
  Star,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { CxcSelect } from "@/components/ui/select";
import type { Messages } from "@/lib/i18n";
import type {
  AgentConfig,
  AgentKind,
  ExpandedRoute,
  Protocol,
  ReasoningProbeReport,
  RouteOverrideInput,
  Supplier,
} from "@/lib/types";
import {
  CAPABILITIES,
  PROTOCOL_LABELS,
  REASONING_OPTIONS,
  defaultAlias,
  validateAlias,
} from "@/lib/types";
import { errorText } from "@/lib/utils";

const CLAUDE_BEHAVES_AS_PRESETS = [
  "claude-sonnet-4-6",
  "claude-opus-4-6",
  "claude-haiku-4-5",
];

interface ActiveRouteRowProps {
  agent: AgentKind;
  route: ExpandedRoute;
  supplier?: Supplier;
  singleBinding?: AgentConfig;
  isDefault: boolean;
  expanded: boolean;
  busy: boolean;
  testing: boolean;
  t: Messages;
  onSetDefault: () => void;
  onTest: () => void;
  onToggleExpand: () => void;
  onRemove: () => void;
  onSaveOverride: (input: RouteOverrideInput) => Promise<void>;
  onResetOverride: (bindingId: string) => Promise<void>;
  onProbeReasoning: (
    supplierId: string,
    model: string,
    protocol: Protocol,
    keyId?: string,
  ) => Promise<ReasoningProbeReport>;
}

export function ActiveRouteRow({
  agent,
  route,
  supplier,
  singleBinding,
  isDefault,
  expanded,
  busy,
  testing,
  t,
  onSetDefault,
  onTest,
  onToggleExpand,
  onRemove,
  onSaveOverride,
  onResetOverride,
  onProbeReasoning,
}: ActiveRouteRowProps) {
  const caps = CAPABILITIES[agent];
  const [copied, setCopied] = useState(false);
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [probing, setProbing] = useState(false);
  const [probeMsg, setProbeMsg] = useState<{
    tone: "ok" | "error";
    text: string;
  } | null>(null);
  const [localCtx, setLocalCtx] = useState(route.context_length ?? "");
  const [localCompact, setLocalCompact] = useState(
    route.compact_ratio != null ? String(route.compact_ratio) : "",
  );
  const [localAlias, setLocalAlias] = useState(route.alias);
  const [aliasError, setAliasError] = useState<string | null>(null);
  const [compactError, setCompactError] = useState<string | null>(null);

  useEffect(() => {
    setLocalCtx(route.context_length ?? "");
    setLocalCompact(
      route.compact_ratio != null ? String(route.compact_ratio) : "",
    );
    setLocalAlias(route.alias);
    setAliasError(null);
    setCompactError(null);
  }, [route.alias, route.context_length, route.compact_ratio]);

  useEffect(() => {
    if (!expanded) {
      setAdvancedOpen(false);
      setProbeMsg(null);
    }
  }, [expanded]);

  const modelMeta = supplier?.models.find((m) => m.model === route.real_model);
  const hasTest = modelMeta?.last_ok !== undefined;
  const isCustomAlias = Boolean(
    singleBinding &&
      singleBinding.alias.trim() &&
      singleBinding.alias.trim() !== defaultAlias(supplier, route.real_model),
  );
  const isOverridden = Boolean(singleBinding && !isCustomAlias);

  const effortOptions =
    route.supported_reasoning_efforts &&
    route.supported_reasoning_efforts.length > 0
      ? route.supported_reasoning_efforts
      : REASONING_OPTIONS[agent];

  const compatibleProtocols = caps.protocols.filter(
    (p) => !supplier || supplier.protocols.includes(p),
  );

  const buildPatch = (
    patch: Partial<RouteOverrideInput> = {},
  ): RouteOverrideInput => ({
    binding_id: singleBinding?.id,
    supplier_id: route.supplier_id,
    model: route.real_model,
    protocol: patch.protocol ?? route.protocol,
    alias: patch.alias ?? (isCustomAlias ? route.alias : undefined),
    key_id: patch.key_id !== undefined ? patch.key_id : route.key_id,
    reasoning_effort:
      patch.reasoning_effort !== undefined
        ? patch.reasoning_effort
        : route.reasoning_effort,
    supported_reasoning_efforts:
      patch.supported_reasoning_efforts !== undefined
        ? patch.supported_reasoning_efforts
        : route.supported_reasoning_efforts,
    context_length:
      patch.context_length !== undefined
        ? patch.context_length
        : route.context_length,
    compact_ratio:
      patch.compact_ratio !== undefined
        ? patch.compact_ratio
        : route.compact_ratio,
    claude_behaves_as:
      patch.claude_behaves_as !== undefined
        ? patch.claude_behaves_as
        : route.claude_behaves_as,
  });

  const commitContext = () => {
    const trimmed = localCtx.trim();
    if (trimmed === (route.context_length ?? "")) return;
    void onSaveOverride(buildPatch({ context_length: trimmed || undefined }));
  };

  const commitCompact = () => {
    const trimmed = localCompact.trim();
    if (!trimmed) {
      setCompactError(null);
      if (route.compact_ratio != null) {
        void onSaveOverride(buildPatch({ compact_ratio: undefined }));
      }
      return;
    }
    const num = Number(trimmed);
    if (!Number.isInteger(num) || num < 70 || num > 100) {
      setCompactError(t.compactRange);
      return;
    }
    setCompactError(null);
    if (num !== route.compact_ratio) {
      void onSaveOverride(buildPatch({ compact_ratio: num }));
    }
  };

  const commitAlias = () => {
    const trimmed = localAlias.trim();
    if (!trimmed || trimmed === route.alias) {
      setAliasError(null);
      setLocalAlias(route.alias);
      return;
    }
    const err = validateAlias(trimmed);
    if (err) {
      setAliasError(err);
      return;
    }
    setAliasError(null);
    void onSaveOverride(buildPatch({ alias: trimmed }));
  };

  const runProbe = async () => {
    setProbing(true);
    setProbeMsg(null);
    try {
      const report = await onProbeReasoning(
        route.supplier_id,
        route.real_model,
        route.protocol,
        route.key_id,
      );
      setProbeMsg({
        tone: "ok",
        text:
          report.supported.length > 0
            ? t.reasoningProbeDone(report.supported.join(" / "))
            : t.reasoningUnsupported,
      });
    } catch (err) {
      setProbeMsg({ tone: "error", text: errorText(err) });
    } finally {
      setProbing(false);
    }
  };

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

  const hasAdvancedExtras =
    Boolean(supplier && supplier.keys.length > 1) ||
    compatibleProtocols.length > 1 ||
    agent === "claude" ||
    agent === "claude_desktop";

  return (
    <div
      className={
        expanded
          ? "my-1.5 -mx-3 rounded-lg border border-border-strong/80 bg-background/70"
          : "border-b border-border last:border-b-0"
      }
    >
      <div
        className={
          expanded
            ? "group flex items-center gap-2 px-3 py-2.5"
            : "group -mx-2 flex items-center gap-2 rounded-md px-2 py-2.5 transition-colors duration-150 hover:bg-accent/45"
        }
      >
        <button
          type="button"
          disabled={busy || isDefault}
          onClick={onSetDefault}
          title={isDefault ? t.defaultBadge : t.setAsDefault}
          aria-label={isDefault ? t.defaultBadge : t.setAsDefault}
          className={`inline-flex size-6 shrink-0 cursor-pointer items-center justify-center rounded transition-colors duration-150 disabled:cursor-default ${
            isDefault
              ? "text-primary"
              : "text-subtle-foreground/55 hover:text-primary"
          }`}
        >
          <Star className={`size-3.5 ${isDefault ? "fill-current" : ""}`} />
        </button>

        <div className="min-w-0 flex-1">
          <div className="flex min-w-0 items-center gap-1.5">
            <button
              type="button"
              onClick={() => void copyAlias()}
              title={`${t.copyAlias}: ${route.alias}`}
              className="inline-flex max-w-full cursor-pointer items-center gap-1.5 text-left transition-colors duration-150 hover:text-primary"
            >
              {isCustomAlias ? (
                <>
                  <span className="truncate font-mono text-[13px] font-medium text-foreground">
                    {route.alias}
                  </span>
                  <span className="shrink-0 text-xs text-subtle-foreground">
                    →
                  </span>
                  <span className="truncate font-mono text-xs text-muted-foreground">
                    {route.real_model}
                  </span>
                </>
              ) : (
                <span className="truncate font-mono text-[13px] font-medium text-foreground">
                  {route.real_model}
                </span>
              )}
              {copied ? (
                <Check className="size-3 shrink-0 text-status-ok" />
              ) : (
                <Copy className="size-3 shrink-0 text-subtle-foreground opacity-0 transition-opacity duration-150 group-hover:opacity-100" />
              )}
            </button>
          </div>

          <div className="mt-0.5 flex flex-wrap items-center gap-x-1.5 text-xs text-subtle-foreground">
            <span>{metaParts[0]}</span>
            <span>·</span>
            <span>{metaParts[1]}</span>
            {hasTest ? (
              <>
                <span>·</span>
                <span
                  className={`tabular-nums ${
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
              </>
            ) : null}
            {route.context_length ? (
              <>
                <span>·</span>
                <span className="tabular-nums">{route.context_length}</span>
              </>
            ) : null}
            {route.compact_ratio != null ? (
              <>
                <span>·</span>
                <span className="tabular-nums">{route.compact_ratio}%</span>
              </>
            ) : null}
          </div>
        </div>

        {caps.reasoning_effort ? (
          <div className="shrink-0">
            <CxcSelect
              value={route.reasoning_effort ?? ""}
              disabled={busy}
              size="sm"
              onValueChange={(next) =>
                void onSaveOverride(
                  buildPatch({ reasoning_effort: next || undefined }),
                )
              }
              options={[
                { value: "", label: t.reasoningInlineDefault },
                ...effortOptions.map((lvl) => ({
                  value: lvl,
                  label: t.reasoningInlinePrefix(lvl),
                })),
              ]}
              triggerClassName="w-auto h-7 border-transparent bg-transparent px-2 gap-1 text-xs font-medium text-muted-foreground hover:border-border hover:bg-card hover:text-foreground focus-visible:bg-card data-[state=open]:bg-card"
              contentClassName="min-w-[116px]"
            />
          </div>
        ) : null}

        <div className="flex shrink-0 items-center gap-0.5">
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
            onClick={onToggleExpand}
            title={t.configureModel}
            aria-label={t.configureModel}
            aria-expanded={expanded}
            className={
              expanded
                ? "bg-primary/[0.1] text-primary hover:bg-primary/[0.15] hover:text-primary"
                : "text-subtle-foreground hover:text-foreground"
            }
          >
            <SlidersHorizontal className="size-3.5" />
          </Button>

          <Button
            size="icon-sm"
            variant="ghost"
            disabled={busy}
            onClick={onRemove}
            title={isCustomAlias ? t.delete : t.hideFromAgent}
            aria-label={
              isCustomAlias ? t.delete : `${t.hideFromAgent}: ${route.alias}`
            }
            className="text-subtle-foreground hover:bg-status-danger-bg hover:text-status-danger"
          >
            <X className="size-3.5" />
          </Button>
        </div>
      </div>

      {expanded ? (
        <div className="border-t border-border/70 px-3 pt-3 pb-3 pl-11 text-xs">
          <div className="flex flex-wrap items-end gap-x-4 gap-y-2.5">
            {caps.reasoning_effort ? (
              <div className="space-y-1">
                <span className="block text-xs text-muted-foreground">
                  {t.reasoningEffort}
                </span>
                <div className="flex items-center gap-1.5">
                  <div className="w-[128px]">
                    <CxcSelect
                      value={route.reasoning_effort ?? ""}
                      disabled={busy}
                      onValueChange={(next) =>
                        void onSaveOverride(
                          buildPatch({ reasoning_effort: next || undefined }),
                        )
                      }
                      options={[
                        { value: "", label: t.none },
                        ...effortOptions.map((lvl) => ({
                          value: lvl,
                          label: lvl,
                        })),
                      ]}
                      size="sm"
                      triggerClassName="bg-card"
                    />
                  </div>
                  <Button
                    type="button"
                    size="xs"
                    variant="outline"
                    disabled={probing || busy}
                    onClick={() => void runProbe()}
                    title={t.probeReasoning}
                    className="h-7 bg-card px-2 text-muted-foreground hover:text-foreground"
                  >
                    {probing ? (
                      <Loader2 className="size-3 animate-spin" />
                    ) : (
                      <Sparkles className="size-3" />
                    )}
                    <span>{probing ? t.probing : t.probeShort}</span>
                  </Button>
                </div>
              </div>
            ) : null}

            {caps.context_length ? (
              <div className="w-[116px] space-y-1">
                <span className="block text-xs text-muted-foreground">
                  {t.contextLength}
                </span>
                {agent === "claude" || agent === "claude_desktop" ? (
                  <CxcSelect
                    value={route.context_length ?? ""}
                    disabled={busy}
                    onValueChange={(next) =>
                      void onSaveOverride(
                        buildPatch({ context_length: next || undefined }),
                      )
                    }
                    options={[
                      { value: "", label: t.none },
                      { value: "1m", label: "1m" },
                    ]}
                    size="sm"
                    triggerClassName="bg-card"
                  />
                ) : (
                  <Input
                    value={localCtx}
                    onChange={(event) => setLocalCtx(event.target.value)}
                    onBlur={commitContext}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") {
                        event.currentTarget.blur();
                      }
                    }}
                    placeholder="200k / 1m"
                    className="h-7 bg-card font-mono text-xs"
                  />
                )}
              </div>
            ) : null}

            {caps.compact_ratio ? (
              <div className="w-[96px] space-y-1">
                <span className="block text-xs text-muted-foreground">
                  {t.compactRatio}
                </span>
                <div className="relative">
                  <Input
                    type="number"
                    min={70}
                    max={100}
                    step={1}
                    value={localCompact}
                    onChange={(event) => setLocalCompact(event.target.value)}
                    onBlur={commitCompact}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") {
                        event.currentTarget.blur();
                      }
                    }}
                    placeholder="70–100"
                    className="h-7 bg-card pr-6 font-mono text-xs"
                  />
                  <span className="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-xs text-subtle-foreground">
                    %
                  </span>
                </div>
              </div>
            ) : null}
          </div>

          {compactError ? (
            <p className="mt-2 text-xs text-status-danger">{compactError}</p>
          ) : null}

          {probeMsg ? (
            <p
              className={`mt-2 inline-flex rounded-md px-2 py-1 text-xs ${
                probeMsg.tone === "ok"
                  ? "bg-status-ok-bg text-status-ok"
                  : "bg-status-danger-bg text-status-danger"
              }`}
            >
              {probeMsg.text}
            </p>
          ) : null}

          <div className="mt-3 flex flex-wrap items-center justify-between gap-3 border-t border-border/60 pt-2.5">
            <button
              type="button"
              onClick={() => setAdvancedOpen((v) => !v)}
              className="flex cursor-pointer items-center gap-1 text-xs font-medium text-muted-foreground transition-colors duration-150 hover:text-foreground"
            >
              {advancedOpen ? (
                <ChevronDown className="size-3.5" />
              ) : (
                <ChevronRight className="size-3.5" />
              )}
              <span>{t.advancedRouteSettings}</span>
            </button>

            {isOverridden && singleBinding ? (
              <button
                type="button"
                disabled={busy}
                onClick={() => void onResetOverride(singleBinding.id)}
                className="inline-flex cursor-pointer items-center gap-1 text-xs text-muted-foreground transition-colors duration-150 hover:text-foreground disabled:opacity-50"
              >
                <RotateCcw className="size-3" />
                <span>{t.resetToSupplierDefaults}</span>
              </button>
            ) : null}
          </div>

          {advancedOpen ? (
            <div className="mt-2.5 flex flex-wrap items-end gap-x-4 gap-y-2.5">
              <div className="w-[230px] space-y-1">
                <span className="block text-xs text-subtle-foreground">
                  {t.aliasLabel}
                </span>
                <Input
                  value={localAlias}
                  onChange={(event) => {
                    setLocalAlias(event.target.value);
                    setAliasError(null);
                  }}
                  onBlur={commitAlias}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      event.currentTarget.blur();
                    }
                  }}
                  className="h-7 bg-card font-mono text-xs"
                />
                {aliasError ? (
                  <p className="text-xs text-status-danger">{aliasError}</p>
                ) : null}
              </div>

              {supplier && supplier.keys.length > 1 ? (
                <div className="w-[144px] space-y-1">
                  <span className="block text-xs text-subtle-foreground">
                    {t.selectAccount}
                  </span>
                  <CxcSelect
                    value={route.key_id ?? ""}
                    disabled={busy}
                    onValueChange={(next) =>
                      void onSaveOverride(
                        buildPatch({ key_id: next || undefined }),
                      )
                    }
                    options={[
                      { value: "", label: t.followDefault },
                      ...supplier.keys.map((key) => ({
                        value: key.id,
                        label: key.name,
                      })),
                    ]}
                    size="sm"
                    triggerClassName="bg-card"
                  />
                </div>
              ) : null}

              {compatibleProtocols.length > 1 ? (
                <div className="w-[128px] space-y-1">
                  <span className="block text-xs text-subtle-foreground">
                    {t.protocols}
                  </span>
                  <CxcSelect
                    value={route.protocol}
                    disabled={busy}
                    onValueChange={(next) =>
                      void onSaveOverride(
                        buildPatch({ protocol: next as Protocol }),
                      )
                    }
                    options={compatibleProtocols.map((p) => ({
                      value: p,
                      label: PROTOCOL_LABELS[p],
                    }))}
                    size="sm"
                    triggerClassName="bg-card"
                  />
                </div>
              ) : null}

              {hasAdvancedExtras &&
              (agent === "claude" || agent === "claude_desktop") ? (
                <div className="w-[172px] space-y-1">
                  <span className="block text-xs text-subtle-foreground">
                    {t.claudeBehavesAsLabel}
                  </span>
                  <CxcSelect
                    value={route.claude_behaves_as ?? ""}
                    disabled={busy}
                    onValueChange={(next) =>
                      void onSaveOverride(
                        buildPatch({ claude_behaves_as: next || undefined }),
                      )
                    }
                    options={[
                      { value: "", label: t.claudeBehavesAsAuto },
                      ...CLAUDE_BEHAVES_AS_PRESETS.map((preset) => ({
                        value: preset,
                        label: preset,
                      })),
                    ]}
                    size="sm"
                    triggerClassName="bg-card font-mono"
                  />
                </div>
              ) : null}
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
