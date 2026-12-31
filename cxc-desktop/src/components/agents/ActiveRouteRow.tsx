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

const CONTEXT_PRESETS = ["200k", "400k", "1m"];

interface ActiveRouteRowProps {
  agent: AgentKind;
  route: ExpandedRoute;
  supplier?: Supplier;
  singleBinding?: AgentConfig;
  isDefault: boolean;
  wireMismatch?: boolean;
  activeWireProtocol?: Protocol;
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

function SegOption({
  active,
  disabled,
  mono,
  onClick,
  children,
}: {
  active: boolean;
  disabled?: boolean;
  mono?: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onClick}
      className={`h-[22px] cursor-pointer whitespace-nowrap rounded px-2 text-xs transition-colors duration-150 disabled:cursor-not-allowed disabled:opacity-50 ${
        mono ? "font-mono" : ""
      } ${
        active
          ? "bg-primary/10 font-medium text-primary"
          : "text-muted-foreground hover:bg-accent hover:text-foreground"
      }`}
    >
      {children}
    </button>
  );
}

export function ActiveRouteRow({
  agent,
  route,
  supplier,
  singleBinding,
  isDefault,
  wireMismatch = false,
  activeWireProtocol,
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
  const [compactDraft, setCompactDraft] = useState<number | null>(
    route.compact_ratio ?? null,
  );
  const [localAlias, setLocalAlias] = useState(route.alias);
  const [aliasError, setAliasError] = useState<string | null>(null);

  useEffect(() => {
    setLocalCtx(route.context_length ?? "");
    setCompactDraft(route.compact_ratio ?? null);
    setLocalAlias(route.alias);
    setAliasError(null);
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

  const isAntigravityShared = agent === "antigravity" || agent === "agy";
  const hasMultipleKeys = Boolean(supplier && supplier.keys.length > 1);
  const hasMultipleProtos =
    !isAntigravityShared && compatibleProtocols.length > 1;
  const isClaudeFamily = agent === "claude" || agent === "claude_desktop";

  const advancedParts: string[] = [t.aliasLabel.replace(/[（(].*?[）)]/g, "").trim()];
  if (hasMultipleKeys) advancedParts.push(t.selectAccount);
  if (hasMultipleProtos) advancedParts.push(t.protocols);
  if (isClaudeFamily) advancedParts.push("behavesAs");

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

  const commitContext = (value?: string) => {
    const trimmed = (value ?? localCtx).trim();
    if (trimmed === (route.context_length ?? "")) return;
    void onSaveOverride(buildPatch({ context_length: trimmed || undefined }));
  };

  const commitCompact = (value: number | null) => {
    if (value === (route.compact_ratio ?? null)) return;
    if (value !== null && (!Number.isInteger(value) || value < 70 || value > 100)) {
      return;
    }
    void onSaveOverride(buildPatch({ compact_ratio: value ?? undefined }));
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

  const sliderValue = compactDraft ?? 80;
  const fillPercent = Math.round(((sliderValue - 70) / 30) * 100);
  const sliderBg =
    compactDraft != null
      ? `linear-gradient(to right, var(--primary) ${fillPercent}%, var(--border-strong) ${fillPercent}%)`
      : "var(--border-strong)";

  const wireLabel =
    activeWireProtocol === "genai"
      ? t.antigravityWireGenai
      : t.antigravityWireOpenai;
  const mismatchTitle = wireMismatch
    ? t.wireMismatchTooltip(PROTOCOL_LABELS[route.protocol], wireLabel)
    : undefined;

  return (
    <div
      className={
        expanded
          ? "-mx-6 border-b border-border bg-background/75 px-6 last:border-b-0"
          : "border-b border-border last:border-b-0"
      }
    >
      <div
        className={
          expanded
            ? "group flex items-center gap-2 py-2.5"
            : "group -mx-2 flex items-center gap-2 rounded-md px-2 py-2.5 transition-colors duration-150 hover:bg-accent/45"
        }
      >
        <button
          type="button"
          disabled={busy || isDefault || wireMismatch}
          onClick={onSetDefault}
          title={
            wireMismatch
              ? mismatchTitle
              : isDefault
                ? t.defaultBadge
                : t.setAsDefault
          }
          aria-label={
            wireMismatch
              ? mismatchTitle
              : isDefault
                ? t.defaultBadge
                : t.setAsDefault
          }
          className={`inline-flex size-6 shrink-0 cursor-pointer items-center justify-center rounded transition-colors duration-150 disabled:cursor-default ${
            isDefault && !wireMismatch
              ? "text-primary"
              : wireMismatch
                ? "text-subtle-foreground/30"
                : "text-subtle-foreground/55 hover:text-primary"
          }`}
        >
          <Star
            className={`size-3.5 ${isDefault && !wireMismatch ? "fill-current" : ""}`}
          />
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
            <span>{route.supplier_name}</span>
            <span>·</span>
            <span>{PROTOCOL_LABELS[route.protocol]}</span>
            {wireMismatch ? (
              <span
                title={mismatchTitle}
                className="rounded bg-status-warn-bg px-1.5 py-px text-[11px] font-medium text-status-warn"
              >
                {t.wireMismatchBadge}
              </span>
            ) : null}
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

        {caps.reasoning_effort && !expanded ? (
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
        <div className="space-y-2.5 border-t border-border/60 py-3 pl-8 text-xs">
          {caps.reasoning_effort ? (
            <div className="flex min-h-[28px] flex-wrap items-center gap-3">
              <span className="w-[84px] shrink-0 text-muted-foreground">
                {t.reasoningEffort}
              </span>
              <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
                <div className="inline-flex flex-wrap items-center gap-0.5 rounded-md border border-border bg-card p-0.5">
                  <SegOption
                    active={!route.reasoning_effort}
                    disabled={busy}
                    onClick={() =>
                      void onSaveOverride(
                        buildPatch({ reasoning_effort: undefined }),
                      )
                    }
                  >
                    {t.none}
                  </SegOption>
                  {effortOptions.map((lvl) => (
                    <SegOption
                      key={lvl}
                      active={route.reasoning_effort === lvl}
                      disabled={busy}
                      onClick={() =>
                        void onSaveOverride(
                          buildPatch({ reasoning_effort: lvl }),
                        )
                      }
                    >
                      {lvl}
                    </SegOption>
                  ))}
                </div>

                <button
                  type="button"
                  disabled={probing || busy}
                  onClick={() => void runProbe()}
                  title={t.probeReasoning}
                  className="inline-flex h-7 cursor-pointer items-center gap-1 rounded-md px-2 text-xs text-muted-foreground transition-colors duration-150 hover:bg-accent hover:text-foreground disabled:opacity-50"
                >
                  {probing ? (
                    <Loader2 className="size-3 animate-spin" />
                  ) : (
                    <Sparkles className="size-3 text-primary" />
                  )}
                  <span>{probing ? t.probing : t.probeShort}</span>
                </button>

                {probeMsg ? (
                  <span
                    className={`text-xs ${
                      probeMsg.tone === "ok"
                        ? "text-status-ok"
                        : "text-status-danger"
                    }`}
                  >
                    {probeMsg.text}
                  </span>
                ) : null}
              </div>
            </div>
          ) : null}

          {caps.context_length ? (
            <div className="flex min-h-[28px] flex-wrap items-center gap-3">
              <span className="w-[84px] shrink-0 text-muted-foreground">
                {t.contextLength}
              </span>
              {isClaudeFamily ? (
                <div className="inline-flex items-center gap-0.5 rounded-md border border-border bg-card p-0.5">
                  <SegOption
                    active={!route.context_length}
                    disabled={busy}
                    onClick={() =>
                      void onSaveOverride(
                        buildPatch({ context_length: undefined }),
                      )
                    }
                  >
                    {t.none}
                  </SegOption>
                  <SegOption
                    active={route.context_length === "1m"}
                    disabled={busy}
                    mono
                    onClick={() =>
                      void onSaveOverride(buildPatch({ context_length: "1m" }))
                    }
                  >
                    1m
                  </SegOption>
                </div>
              ) : (
                <div className="flex flex-wrap items-center gap-1.5">
                  {CONTEXT_PRESETS.map((preset) => {
                    const active = route.context_length === preset;
                    return (
                      <button
                        key={preset}
                        type="button"
                        disabled={busy}
                        onClick={() => {
                          setLocalCtx(preset);
                          commitContext(preset);
                        }}
                        className={`h-6 cursor-pointer rounded-md border px-2 font-mono text-xs transition-colors duration-150 disabled:opacity-50 ${
                          active
                            ? "border-primary bg-primary/10 font-medium text-primary"
                            : "border-border bg-card text-muted-foreground hover:border-border-strong hover:text-foreground"
                        }`}
                      >
                        {preset}
                      </button>
                    );
                  })}
                  <Input
                    value={localCtx}
                    disabled={busy}
                    onChange={(event) => setLocalCtx(event.target.value)}
                    onBlur={() => commitContext()}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") event.currentTarget.blur();
                    }}
                    placeholder={t.none}
                    className="ml-0.5 h-6 w-[84px] bg-card px-2 font-mono text-xs"
                  />
                </div>
              )}
            </div>
          ) : null}

          {caps.compact_ratio ? (
            <div className="flex min-h-[28px] flex-wrap items-center gap-3">
              <span className="w-[84px] shrink-0 text-muted-foreground">
                {t.compactRatio}
              </span>
              <div className="flex items-center gap-3">
                <input
                  type="range"
                  min={70}
                  max={100}
                  step={1}
                  disabled={busy}
                  value={sliderValue}
                  aria-label={t.compactRatio}
                  onChange={(event) =>
                    setCompactDraft(Number(event.target.value))
                  }
                  onPointerUp={() => commitCompact(compactDraft)}
                  onKeyUp={() => commitCompact(compactDraft)}
                  onBlur={() => commitCompact(compactDraft)}
                  className="cxc-range w-44 disabled:opacity-50"
                  style={{ background: sliderBg }}
                />
                <span
                  className={`w-10 font-mono text-xs tabular-nums ${
                    compactDraft != null
                      ? "font-medium text-foreground"
                      : "text-subtle-foreground"
                  }`}
                >
                  {compactDraft != null ? `${compactDraft}%` : t.none}
                </span>
                {compactDraft != null ? (
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => {
                      setCompactDraft(null);
                      commitCompact(null);
                    }}
                    className="cursor-pointer text-xs text-subtle-foreground transition-colors duration-150 hover:text-foreground hover:underline disabled:opacity-50"
                  >
                    {t.cancel}
                  </button>
                ) : null}
              </div>
            </div>
          ) : null}

          {advancedOpen ? (
            <div className="mt-1 space-y-2.5 border-t border-border/60 pt-2.5">
              <div className="flex min-h-[28px] flex-wrap items-center gap-3">
                <span className="w-[84px] shrink-0 text-subtle-foreground">
                  {t.aliasLabel.replace(/[（(].*?[）)]/g, "").trim()}
                </span>
                <div className="flex flex-wrap items-center gap-2">
                  <Input
                    value={localAlias}
                    disabled={busy}
                    onChange={(event) => {
                      setLocalAlias(event.target.value);
                      setAliasError(null);
                    }}
                    onBlur={commitAlias}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") event.currentTarget.blur();
                    }}
                    className="h-7 w-60 bg-card font-mono text-xs"
                  />
                  {aliasError ? (
                    <span className="text-xs text-status-danger">
                      {aliasError}
                    </span>
                  ) : null}
                </div>
              </div>

              {hasMultipleKeys && supplier ? (
                <div className="flex min-h-[28px] flex-wrap items-center gap-3">
                  <span className="w-[84px] shrink-0 text-subtle-foreground">
                    {t.selectAccount}
                  </span>
                  {supplier.keys.length <= 4 ? (
                    <div className="inline-flex flex-wrap items-center gap-0.5 rounded-md border border-border bg-card p-0.5">
                      <SegOption
                        active={!route.key_id}
                        disabled={busy}
                        onClick={() =>
                          void onSaveOverride(buildPatch({ key_id: undefined }))
                        }
                      >
                        {t.followDefault}
                      </SegOption>
                      {supplier.keys.map((key) => (
                        <SegOption
                          key={key.id}
                          active={route.key_id === key.id}
                          disabled={busy}
                          onClick={() =>
                            void onSaveOverride(buildPatch({ key_id: key.id }))
                          }
                        >
                          {key.name}
                        </SegOption>
                      ))}
                    </div>
                  ) : (
                    <div className="w-40">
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
                  )}
                </div>
              ) : null}

              {hasMultipleProtos ? (
                <div className="flex min-h-[28px] flex-wrap items-center gap-3">
                  <span className="w-[84px] shrink-0 text-subtle-foreground">
                    {t.protocols}
                  </span>
                  <div className="inline-flex flex-wrap items-center gap-0.5 rounded-md border border-border bg-card p-0.5">
                    {compatibleProtocols.map((p) => (
                      <SegOption
                        key={p}
                        active={route.protocol === p}
                        disabled={busy}
                        onClick={() =>
                          void onSaveOverride(buildPatch({ protocol: p }))
                        }
                      >
                        {PROTOCOL_LABELS[p]}
                      </SegOption>
                    ))}
                  </div>
                </div>
              ) : null}

              {isClaudeFamily ? (
                <div className="flex min-h-[28px] flex-wrap items-center gap-3">
                  <span className="w-[84px] shrink-0 text-subtle-foreground">
                    behavesAs
                  </span>
                  <div className="inline-flex flex-wrap items-center gap-0.5 rounded-md border border-border bg-card p-0.5">
                    <SegOption
                      active={!route.claude_behaves_as}
                      disabled={busy}
                      onClick={() =>
                        void onSaveOverride(
                          buildPatch({ claude_behaves_as: undefined }),
                        )
                      }
                    >
                      {t.claudeBehavesAsAuto}
                    </SegOption>
                    {CLAUDE_BEHAVES_AS_PRESETS.map((preset) => (
                      <SegOption
                        key={preset}
                        active={route.claude_behaves_as === preset}
                        disabled={busy}
                        mono
                        onClick={() =>
                          void onSaveOverride(
                            buildPatch({ claude_behaves_as: preset }),
                          )
                        }
                      >
                        {preset}
                      </SegOption>
                    ))}
                  </div>
                </div>
              ) : null}
            </div>
          ) : null}

          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-2">
            <button
              type="button"
              onClick={() => setAdvancedOpen((v) => !v)}
              className="-ml-1 inline-flex cursor-pointer items-center gap-1 rounded px-1 py-0.5 text-xs text-muted-foreground transition-colors duration-150 hover:bg-accent hover:text-foreground"
            >
              {advancedOpen ? (
                <ChevronDown className="size-3.5" />
              ) : (
                <ChevronRight className="size-3.5" />
              )}
              <span>{t.advancedRouteSettings}</span>
              <span className="text-subtle-foreground">
                · {advancedParts.join(" / ")}
              </span>
            </button>

            {isOverridden && singleBinding ? (
              <button
                type="button"
                disabled={busy}
                onClick={() => void onResetOverride(singleBinding.id)}
                className="inline-flex cursor-pointer items-center gap-1 text-xs text-subtle-foreground transition-colors duration-150 hover:text-foreground hover:underline disabled:opacity-50"
              >
                <RotateCcw className="size-3" />
                <span>{t.resetToSupplierDefaults}</span>
              </button>
            ) : null}
          </div>
        </div>
      ) : null}
    </div>
  );
}
