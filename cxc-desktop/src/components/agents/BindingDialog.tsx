import { useEffect, useMemo, useRef, useState } from "react";
import { Activity, Loader2, Sparkles } from "lucide-react";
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
import { CxcSelect } from "@/components/ui/select";
import { ModelPicker } from "@/components/ui/model-picker";
import { errorText } from "@/lib/utils";
import type { Messages } from "@/lib/i18n";
import type {
  AgentConfig,
  AgentConfigInput,
  AgentKind,
  ClaudeAuthMode,
  Config,
  Env,
  GrokWebSearch,
  ModelTestResult,
  Protocol,
  ReasoningProbeReport,
  SupplierBinding,
  SupplierBindingInput,
} from "@/lib/types";
import {
  AGENT_LABELS,
  CAPABILITIES,
  ENV_LABELS,
  PROTOCOL_FULL_LABELS,
  REASONING_OPTIONS,
  defaultAlias,
  effectiveKey,
  validateAlias,
} from "@/lib/types";

export interface BindingPrefill {
  supplier_id: string;
  model: string;
  protocol: Protocol;
  key_id?: string;
}

interface BindingDialogProps {
  open: boolean;
  agent: AgentKind;
  env: Env;
  envLabel?: string;
  binding: AgentConfig | null;
  supplierBinding: SupplierBinding | null;
  existingSupplierBindings: SupplierBinding[];
  prefill?: BindingPrefill | null;
  existingAliases: string[];
  suppliers: Config["suppliers"];
  isDefault: boolean;
  t: Messages;
  saving: boolean;
  onClose: () => void;
  onSubmit: (input: AgentConfigInput, setDefault: boolean) => Promise<void>;
  onSubmitSupplier: (input: SupplierBindingInput) => Promise<void>;
  onTest: (
    supplierId: string,
    model: string,
    protocol: Protocol,
    keyId?: string,
  ) => Promise<ModelTestResult>;
  onProbeReasoning: (
    supplierId: string,
    model: string,
    protocol: Protocol,
    keyId?: string,
  ) => Promise<ReasoningProbeReport>;
  onRefreshModels: (supplierId: string) => Promise<void>;
}

const CLAUDE_BEHAVES_AS_PRESETS = [
  "claude-sonnet-4-6",
  "claude-opus-4-6",
  "claude-haiku-4-5",
];

export function BindingDialog({
  open,
  agent,
  env,
  envLabel,
  binding,
  supplierBinding,
  existingSupplierBindings,
  prefill,
  existingAliases,
  suppliers,
  isDefault,
  t,
  saving,
  onClose,
  onSubmit,
  onSubmitSupplier,
  onTest,
  onProbeReasoning,
  onRefreshModels,
}: BindingDialogProps) {
  const capabilities = CAPABILITIES[agent];
  const [mode, setMode] = useState<"relay" | "single">("single");
  const [protocol, setProtocol] = useState<Protocol>(capabilities.protocols[0]);
  const [supplierId, setSupplierId] = useState("");
  const [keyId, setKeyId] = useState<string>("");
  const [model, setModel] = useState("");
  const [alias, setAlias] = useState("");
  const [aliasTouched, setAliasTouched] = useState(false);
  const [enabled, setEnabled] = useState(true);
  const [reasoning, setReasoning] = useState("");
  const [supportedEfforts, setSupportedEfforts] = useState<string[] | undefined>(
    undefined,
  );
  const [probingReasoning, setProbingReasoning] = useState(false);
  const [reasoningNotice, setReasoningNotice] = useState<{
    kind: "ok" | "warn" | "error";
    text: string;
  } | null>(null);
  const [planReasoning, setPlanReasoning] = useState("");
  const [context, setContext] = useState("");
  const [compact, setCompact] = useState("");
  const [opus, setOpus] = useState("");
  const [sonnet, setSonnet] = useState("");
  const [haiku, setHaiku] = useState("");
  const [fable, setFable] = useState("");
  const [subagent, setSubagent] = useState("");
  const [claudeLockEffortEnv, setClaudeLockEffortEnv] = useState(false);
  const [claudeAuthMode, setClaudeAuthMode] = useState<ClaudeAuthMode>("auth_token");
  const [claudeBehavesAs, setClaudeBehavesAs] = useState("");
  const testReqIdRef = useRef(0);
  const [webSearchMode, setWebSearchMode] = useState<GrokWebSearch["mode"]>("follow");
  const [webSearchModel, setWebSearchModel] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<ModelTestResult | null>(null);
  const [initializedKey, setInitializedKey] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [refreshError, setRefreshError] = useState<string | null>(null);
  const [pickerOpen, setPickerOpen] = useState(false);

  const allowedProtocols = capabilities.protocols;

  const compatibleSuppliers = useMemo(
    () => suppliers.filter((supplier) => supplier.protocols.includes(protocol)),
    [suppliers, protocol],
  );
  const supplier = suppliers.find((item) => item.id === supplierId);

  useEffect(() => {
    testReqIdRef.current += 1;
    setTesting(false);
  }, [open, supplierId, model, protocol, keyId]);

  useEffect(() => {
    if (!open) {
      setInitializedKey(null);
      return;
    }
    const key = `${agent}:${env}:${binding?.id ?? ""}:${supplierBinding?.id ?? ""}:${prefill ? `${prefill.supplier_id}:${prefill.model}` : "new"}`;
    if (initializedKey === key) return;

    const editingSupplier = Boolean(supplierBinding);
    const editingSingle = Boolean(binding);
    const initialMode: "relay" | "single" = editingSupplier
      ? "relay"
      : editingSingle || prefill
        ? "single"
        : "single";

    const rawProto =
      supplierBinding?.protocol ??
      binding?.protocol ??
      prefill?.protocol ??
      capabilities.protocols[0];
    const initialProtocol = capabilities.protocols.includes(rawProto)
      ? rawProto
      : capabilities.protocols[0];
    const initialSupplier =
      suppliers.find(
        (item) =>
          item.id ===
          (supplierBinding?.supplier_id ??
            binding?.supplier_id ??
            prefill?.supplier_id),
      ) ?? suppliers.find((item) => item.protocols.includes(initialProtocol));
    const initialModel =
      binding?.model ??
      prefill?.model ??
      initialSupplier?.models.find((m) => m.enabled !== false)?.model ??
      initialSupplier?.models[0]?.model ??
      "";
    const initialModelEntry = initialSupplier?.models.find(
      (item) => item.model === initialModel,
    );
    const initialAlias =
      binding?.alias ||
      (initialSupplier && initialModel
        ? defaultAlias(initialSupplier, initialModel)
        : "");

    setMode(initialMode);
    setProtocol(initialProtocol);
    setSupplierId(initialSupplier?.id ?? "");
    setKeyId(supplierBinding?.key_id ?? binding?.key_id ?? prefill?.key_id ?? "");
    setModel(initialModel);
    setAlias(initialAlias);
    setAliasTouched(Boolean(binding?.alias));
    setEnabled(supplierBinding?.enabled ?? binding?.enabled ?? true);
    setReasoning(
      supplierBinding?.reasoning_effort ??
        binding?.reasoning_effort ??
        initialModelEntry?.reasoning_effort ??
        "",
    );
    setSupportedEfforts(
      binding?.supported_reasoning_efforts ??
        initialModelEntry?.reasoning_efforts,
    );
    setReasoningNotice(null);
    setPlanReasoning(
      supplierBinding?.plan_reasoning_effort ??
        binding?.plan_reasoning_effort ??
        "",
    );
    setContext(
      supplierBinding?.context_length ??
        binding?.context_length ??
        initialModelEntry?.context_length ??
        "",
    );
    const initialCompact =
      supplierBinding?.compact_ratio ??
      binding?.compact_ratio ??
      initialModelEntry?.compact_ratio;
    setCompact(initialCompact != null ? String(initialCompact) : "");
    const activeClaudeModels =
      supplierBinding?.claude_models ?? binding?.claude_models;
    setOpus(activeClaudeModels?.opus ?? "");
    setSonnet(activeClaudeModels?.sonnet ?? "");
    setHaiku(activeClaudeModels?.haiku ?? "");
    setFable(activeClaudeModels?.fable ?? "");
    setSubagent(activeClaudeModels?.subagent ?? "");
    setClaudeLockEffortEnv(
      Boolean(
        supplierBinding?.claude_lock_effort_env ??
          binding?.claude_lock_effort_env,
      ),
    );
    setClaudeAuthMode(
      supplierBinding?.claude_auth_mode ??
        binding?.claude_auth_mode ??
        "auth_token",
    );
    setClaudeBehavesAs(
      supplierBinding?.claude_behaves_as ?? binding?.claude_behaves_as ?? "",
    );
    const activeWebSearch =
      supplierBinding?.grok_web_search ?? binding?.grok_web_search;
    setWebSearchMode(activeWebSearch?.mode ?? "follow");
    setWebSearchModel(
      activeWebSearch?.mode === "model" ? activeWebSearch.model : "",
    );
    setError(null);
    setTestResult(null);
    setRefreshError(null);
    setInitializedKey(key);
  }, [
    open,
    agent,
    env,
    binding,
    supplierBinding,
    prefill,
    suppliers,
    capabilities.protocols,
    initializedKey,
  ]);

  const applyModelDefaults = (nextSupplier: typeof supplier, nextModel: string) => {
    if (binding) return;
    const entry = nextSupplier?.models.find((item) => item.model === nextModel);
    if (!entry) return;
    if (
      entry.default_protocol &&
      capabilities.protocols.includes(entry.default_protocol) &&
      nextSupplier?.protocols.includes(entry.default_protocol)
    ) {
      setProtocol(entry.default_protocol);
    }
    if (entry.reasoning_effort !== undefined) {
      setReasoning(entry.reasoning_effort ?? "");
    }
    setSupportedEfforts(entry.reasoning_efforts);
    if (entry.context_length !== undefined) {
      setContext(entry.context_length ?? "");
    }
    if (entry.compact_ratio !== undefined) {
      setCompact(entry.compact_ratio != null ? String(entry.compact_ratio) : "");
    }
  };

  const syncAutoAlias = (nextSupplier: typeof supplier, nextModel: string) => {
    if (aliasTouched) return;
    setAlias(defaultAlias(nextSupplier, nextModel));
  };

  const chooseProtocol = (next: Protocol) => {
    setProtocol(next);
    setTestResult(null);
    if (!supplier?.protocols.includes(next)) {
      const fallback = suppliers.find((item) => item.protocols.includes(next));
      setSupplierId(fallback?.id ?? "");
      const nextModel =
        fallback && !fallback.models.some((item) => item.model === model)
          ? (fallback.models[0]?.model ?? "")
          : model;
      setModel(nextModel);
      syncAutoAlias(fallback, nextModel);
    }
  };

  const chooseSupplier = (nextId: string) => {
    setSupplierId(nextId);
    setTestResult(null);
    setKeyId("");
    const next = suppliers.find((item) => item.id === nextId);
    const nextModel =
      next && !next.models.some((item) => item.model === model)
        ? (next.models[0]?.model ?? "")
        : model;
    setModel(nextModel);
    syncAutoAlias(next, nextModel);
  };

  const otherAliases = useMemo(
    () =>
      existingAliases.filter((item) => !binding || item !== binding.alias),
    [existingAliases, binding],
  );

  const aliasError = useMemo(() => {
    const trimmed = alias.trim();
    if (!trimmed) return "别名不能为空";
    const fmtErr = validateAlias(trimmed);
    if (fmtErr) return fmtErr;
    if (otherAliases.includes(trimmed)) return `模型别名已存在：${trimmed}`;
    return null;
  }, [alias, otherAliases]);

  const defaultAccount = effectiveKey(supplier, undefined);

  const buildInput = (): AgentConfigInput | null => {
    if (!supplierId) {
      setError(t.selectSupplier);
      return null;
    }
    if (!supplier?.protocols.includes(protocol)) {
      setError(t.protocolMissing);
      return null;
    }
    if (!model.trim()) {
      setError(t.selectModel);
      return null;
    }
    if (aliasError) {
      setError(aliasError);
      return null;
    }
    const compactValue =
      capabilities.compact_ratio && compact.trim() ? Number(compact) : undefined;
    if (
      compactValue != null &&
      (!Number.isInteger(compactValue) || compactValue < 70 || compactValue > 100)
    ) {
      setError(t.compactRange);
      return null;
    }
    setError(null);
    return {
      supplier_id: supplierId,
      key_id: keyId || undefined,
      protocol,
      model: model.trim(),
      alias: alias.trim(),
      enabled,
      reasoning_effort: capabilities.reasoning_effort ? reasoning || undefined : undefined,
      supported_reasoning_efforts: capabilities.reasoning_effort
        ? supportedEfforts
        : undefined,
      plan_reasoning_effort: capabilities.plan_reasoning_effort
        ? planReasoning || undefined
        : undefined,
      context_length: capabilities.context_length ? context.trim() || undefined : undefined,
      compact_ratio: compactValue,
      claude_models: capabilities.claude_models
        ? {
            opus: opus.trim() || undefined,
            sonnet: sonnet.trim() || undefined,
            haiku: haiku.trim() || undefined,
            fable: fable.trim() || undefined,
            subagent: subagent.trim() || undefined,
          }
        : undefined,
      claude_lock_effort_env: capabilities.claude_effort_lock
        ? claudeLockEffortEnv
        : undefined,
      claude_auth_mode: capabilities.claude_auth_mode ? claudeAuthMode : undefined,
      claude_behaves_as:
        agent === "claude" || agent === "claude_desktop"
          ? claudeBehavesAs.trim() || undefined
          : undefined,
      grok_web_search: capabilities.grok_web_search
        ? webSearchMode === "model"
          ? { mode: "model", model: webSearchModel.trim() }
          : { mode: webSearchMode }
        : undefined,
    };
  };

  const isEditing = Boolean(binding || supplierBinding);
  const boundSupplierIds = useMemo(
    () =>
      new Set(
        existingSupplierBindings
          .filter((item) => !supplierBinding || item.id !== supplierBinding.id)
          .map((item) => item.supplier_id),
      ),
    [existingSupplierBindings, supplierBinding],
  );
  const relayEnabledModelCount = useMemo(() => {
    if (!supplier) return 0;
    const excluded = new Set(supplierBinding?.excluded_models ?? []);
    return supplier.models.filter(
      (m) => m.enabled !== false && !excluded.has(m.model),
    ).length;
  }, [supplier, supplierBinding]);
  const overridesRelayModel = useMemo(() => {
    if (mode !== "single" || !supplier || !model.trim()) return false;
    const expectedAlias = defaultAlias(supplier, model.trim());
    if (alias.trim() !== expectedAlias) return false;
    return existingSupplierBindings.some(
      (sb) => sb.enabled && sb.supplier_id === supplier.id,
    );
  }, [mode, supplier, model, alias, existingSupplierBindings]);

  const submit = async (setDefault: boolean) => {
    if (mode === "relay") {
      if (!supplierId) {
        setError(t.selectSupplier);
        return;
      }
      if (!supplier?.protocols.includes(protocol)) {
        setError(t.protocolMissing);
        return;
      }
      const compactValue =
        capabilities.compact_ratio && compact.trim() ? Number(compact) : undefined;
      if (
        compactValue != null &&
        (!Number.isInteger(compactValue) || compactValue < 70 || compactValue > 100)
      ) {
        setError(t.compactRange);
        return;
      }
      setError(null);
      try {
        await onSubmitSupplier({
          supplier_id: supplierId,
          key_id: keyId || undefined,
          protocol,
          enabled,
          reasoning_effort: capabilities.reasoning_effort
            ? reasoning || undefined
            : undefined,
          plan_reasoning_effort: capabilities.plan_reasoning_effort
            ? planReasoning || undefined
            : undefined,
          context_length: capabilities.context_length
            ? context.trim() || undefined
            : undefined,
          compact_ratio: compactValue,
          claude_models: capabilities.claude_models
            ? {
                opus: opus.trim() || undefined,
                sonnet: sonnet.trim() || undefined,
                haiku: haiku.trim() || undefined,
                fable: fable.trim() || undefined,
                subagent: subagent.trim() || undefined,
              }
            : undefined,
          claude_lock_effort_env: capabilities.claude_effort_lock
            ? claudeLockEffortEnv
            : undefined,
          claude_auth_mode: capabilities.claude_auth_mode
            ? claudeAuthMode
            : undefined,
          claude_behaves_as:
            agent === "claude" || agent === "claude_desktop"
              ? claudeBehavesAs.trim() || undefined
              : undefined,
          grok_web_search: capabilities.grok_web_search
            ? webSearchMode === "model"
              ? { mode: "model", model: webSearchModel.trim() }
              : { mode: webSearchMode }
            : undefined,
          excluded_models: supplierBinding?.excluded_models,
        });
      } catch (submitError) {
        setError(errorText(submitError));
      }
      return;
    }

    const input = buildInput();
    if (!input) return;
    try {
      await onSubmit(input, setDefault);
    } catch (submitError) {
      setError(errorText(submitError));
    }
  };

  const runProbeReasoning = async () => {
    if (!supplierId || !model.trim()) return;
    setProbingReasoning(true);
    setReasoningNotice(null);
    try {
      const report = await onProbeReasoning(
        supplierId,
        model.trim(),
        protocol,
        keyId || undefined,
      );
      const allowed = REASONING_OPTIONS[agent];
      const next = report.supported.filter((lvl) => allowed.includes(lvl));
      setSupportedEfforts(next);
      if (next.length > 0 && reasoning && !next.includes(reasoning)) {
        setReasoning(next.includes("medium") ? "medium" : next[0]);
      }
      if (next.length === 0) {
        setReasoningNotice({ kind: "warn", text: t.reasoningUnsupported });
      } else if (!report.strict && next.length === allowed.length) {
        setReasoningNotice({
          kind: "warn",
          text: `${t.reasoningProbeDone(next.join(" / "))} · ${t.reasoningLooseNote}`,
        });
      } else {
        setReasoningNotice({
          kind: "ok",
          text: t.reasoningProbeDone(next.join(" / ")),
        });
      }
    } catch (err) {
      setReasoningNotice({ kind: "error", text: errorText(err) });
    } finally {
      setProbingReasoning(false);
    }
  };

  const toggleSupportedEffort = (lvl: string) => {
    setSupportedEfforts((current) => {
      const base = current ? [...current] : [];
      if (base.includes(lvl)) {
        return base.filter((item) => item !== lvl);
      }
      const order = REASONING_OPTIONS[agent];
      return [...base, lvl].sort((a, b) => order.indexOf(a) - order.indexOf(b));
    });
  };

  const runTest = async () => {
    if (!supplierId || !model.trim()) return;
    const reqId = ++testReqIdRef.current;
    setTesting(true);
    setTestResult(null);
    try {
      const result = await onTest(supplierId, model.trim(), protocol, keyId || undefined);
      if (reqId === testReqIdRef.current) {
        setTestResult(result);
      }
    } catch (testError) {
      if (reqId === testReqIdRef.current) {
        setTestResult({ ok: false, latency_ms: 0, error: errorText(testError) });
      }
    } finally {
      if (reqId === testReqIdRef.current) {
        setTesting(false);
      }
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent
        onEscapeKeyDown={(event) => {
          if (pickerOpen) event.preventDefault();
        }}
        className="flex max-h-[88vh] flex-col gap-0 overflow-hidden rounded-2xl border-border bg-card p-6 shadow-2xl sm:max-w-lg"
      >
        <DialogHeader className="mb-4 shrink-0 gap-1.5 border-b border-border pb-4">
          <DialogTitle className="text-base font-bold tracking-tight">
            {supplierBinding
              ? t.editSupplierBinding
              : binding
                ? t.editBinding
                : mode === "relay"
                  ? t.newSupplierBinding
                  : t.newBinding}
          </DialogTitle>
          <DialogDescription className="text-xs text-muted-foreground">
            {AGENT_LABELS[agent]} · {envLabel ?? ENV_LABELS[env]}
            {isDefault ? ` · ${t.defaultBadge}` : ""}
          </DialogDescription>
        </DialogHeader>

        <div className="min-h-0 space-y-4 overflow-y-auto pr-1">
          {!isEditing ? (
            <div className="flex rounded-lg border border-border bg-muted/60 p-0.5">
              {(
                [
                  { id: "relay" as const, label: t.bindingModeRelay },
                  { id: "single" as const, label: t.bindingModeSingle },
                ]
              ).map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  onClick={() => {
                    setMode(opt.id);
                    setError(null);
                  }}
                  className={`flex-1 rounded-md py-1.5 text-xs font-semibold transition-colors ${
                    mode === opt.id
                      ? "bg-card text-foreground shadow-xs"
                      : "text-muted-foreground hover:text-foreground"
                  }`}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          ) : null}

          <div className="grid grid-cols-2 gap-3">
            <div className="space-y-1.5">
              <Label className="text-xs font-semibold text-muted-foreground">
                {t.protocols}
              </Label>
              <CxcSelect
                value={protocol}
                onValueChange={(value) => chooseProtocol(value as Protocol)}
                options={allowedProtocols.map((item) => ({
                  value: item,
                  label: PROTOCOL_FULL_LABELS[item],
                }))}
              />
            </div>
            <div className="space-y-1.5">
              <Label className="text-xs font-semibold text-muted-foreground">
                {t.selectSupplier}
              </Label>
              <CxcSelect
                value={supplierId}
                onValueChange={chooseSupplier}
                placeholder={t.selectSupplier}
                options={compatibleSuppliers.map((item) => ({
                  value: item.id,
                  label:
                    mode === "relay" && boundSupplierIds.has(item.id)
                      ? `${item.name} ${t.supplierAlreadyBound}`
                      : item.name,
                }))}
              />
            </div>
          </div>

          {supplier && supplier.keys.length > 0 ? (
            <div className="space-y-1.5">
              <Label className="text-xs font-semibold text-muted-foreground">
                {t.selectAccount}
              </Label>
              <CxcSelect
                value={keyId}
                onValueChange={setKeyId}
                options={[
                  {
                    value: "",
                    label: defaultAccount
                      ? `${t.followDefault}（${defaultAccount.name}）`
                      : t.followDefault,
                  },
                  ...supplier.keys.map((key) => ({
                    value: key.id,
                    label: key.name,
                  })),
                ]}
              />
            </div>
          ) : null}

          {compatibleSuppliers.length === 0 ? (
            <p className="rounded-lg border border-amber-200 bg-amber-50 px-3 py-2 text-xs text-amber-800 dark:border-amber-500/30 dark:bg-amber-500/15 dark:text-amber-300">
              {t.protocolMissing}
            </p>
          ) : null}

          {mode === "relay" ? (
            <div className="rounded-lg border border-border bg-muted/35 px-3 py-2.5 text-xs">
              <p className="font-semibold text-foreground">
                {t.supplierModelsPreviewCount(
                  relayEnabledModelCount,
                  supplier?.models.length ?? 0,
                )}
              </p>
              <p className="mt-1 text-[11px] leading-relaxed text-muted-foreground">
                {t.supplierBindingHint}
              </p>
              {(agent === "antigravity" || agent === "agy") &&
              relayEnabledModelCount > 32 ? (
                <p className="mt-1.5 text-[11px] font-medium text-amber-700 dark:text-amber-300">
                  {t.antigravityLimitWarn(relayEnabledModelCount)}
                </p>
              ) : null}
            </div>
          ) : (
            <>
              <div className="space-y-1.5">
                <Label className="text-xs font-semibold text-muted-foreground">
                  {t.model}
                </Label>
                <ModelPicker
                  value={model}
                  models={supplier?.models ?? []}
                  placeholder={t.manualModel}
                  disabled={saving || !supplierId}
                  refreshing={refreshing}
                  refreshError={refreshError}
                  onChange={(next) => {
                    setModel(next);
                    syncAutoAlias(supplier, next);
                    applyModelDefaults(supplier, next);
                    setTestResult(null);
                  }}
                  onOpenChange={setPickerOpen}
                  onRefresh={async () => {
                    if (!supplierId) return;
                    setRefreshing(true);
                    setRefreshError(null);
                    try {
                      await onRefreshModels(supplierId);
                    } catch (refreshFailure) {
                      setRefreshError(errorText(refreshFailure));
                    } finally {
                      setRefreshing(false);
                    }
                  }}
                  t={t}
                />
              </div>

              <div className="space-y-1.5">
                <Label className="text-xs font-semibold text-muted-foreground">
                  {t.aliasLabel}
                </Label>
                <Input
                  value={alias}
                  onChange={(event) => {
                    setAliasTouched(true);
                    setAlias(event.target.value);
                  }}
                  placeholder={t.aliasPlaceholder}
                  className={`h-9 rounded-md bg-input font-mono text-xs ${
                    alias.trim() && aliasError
                      ? "border-red-400 focus-visible:ring-red-400/30"
                      : "border-border"
                  }`}
                />
                {alias.trim() && aliasError ? (
                  <p className="text-[11px] font-medium text-red-600 dark:text-red-400">
                    {aliasError}
                  </p>
                ) : overridesRelayModel ? (
                  <p className="text-[11px] font-medium text-primary">
                    {t.overrideHint}
                  </p>
                ) : (
                  <p className="text-[11px] text-muted-foreground">{t.aliasHint}</p>
                )}
              </div>
            </>
          )}

          <label className="flex cursor-pointer items-start gap-2.5 rounded-lg border border-border bg-muted/35 p-3">
            <input
              type="checkbox"
              checked={enabled}
              onChange={(event) => setEnabled(event.target.checked)}
              className="mt-0.5 size-4 rounded border-border accent-primary"
            />
            <span className="space-y-0.5">
              <span className="block text-xs font-semibold text-foreground">
                {t.routeEnabledLabel}
              </span>
              <span className="block text-[11px] leading-relaxed text-muted-foreground">
                {t.routeEnabledHint}
              </span>
            </span>
          </label>

          {mode === "single" && testResult ? (
            <div
              role="status"
              aria-live="polite"
              className={`rounded-lg border px-3 py-2 text-xs font-medium ${
                testResult.ok
                  ? "border-emerald-200 bg-emerald-50 text-emerald-700 dark:border-emerald-500/30 dark:bg-emerald-500/15 dark:text-emerald-300"
                  : "border-red-200 bg-red-50 text-red-700 dark:border-red-500/30 dark:bg-red-500/15 dark:text-red-300"
              }`}
            >
              {testResult.ok ? t.success : t.failed} · {testResult.latency_ms} ms
              {testResult.error ? ` · ${testResult.error}` : ""}
            </div>
          ) : null}

          {agent === "claude" || agent === "claude_desktop" ? (
            <div className="space-y-1.5 rounded-lg border border-border bg-muted/40 p-3">
              <Label className="text-xs font-semibold text-muted-foreground">
                {t.claudeBehavesAsLabel}
              </Label>
              <CxcSelect
                value={claudeBehavesAs}
                onValueChange={setClaudeBehavesAs}
                options={[
                  { value: "", label: t.claudeBehavesAsAuto },
                  ...CLAUDE_BEHAVES_AS_PRESETS.map((preset) => ({
                    value: preset,
                    label: preset,
                  })),
                ]}
              />
              <p className="text-[11px] text-muted-foreground">
                {t.claudeBehavesAsHint}
              </p>
            </div>
          ) : null}

          {capabilities.reasoning_effort ? (
            <div className="space-y-3 rounded-lg border border-border bg-muted/30 p-3">
              <div className="grid grid-cols-2 gap-3">
                <div className="space-y-1.5">
                  <Label className="text-xs font-semibold text-muted-foreground">
                    {t.reasoningEffort}
                  </Label>
                  <CxcSelect
                    value={reasoning}
                    onValueChange={setReasoning}
                    options={[
                      { value: "", label: t.none },
                      ...(supportedEfforts && supportedEfforts.length > 0
                        ? supportedEfforts
                        : REASONING_OPTIONS[agent]
                      ).map((item) => ({ value: item, label: item })),
                    ]}
                  />
                </div>
                {capabilities.plan_reasoning_effort ? (
                  <div className="space-y-1.5">
                    <Label className="text-xs font-semibold text-muted-foreground">
                      {t.planReasoningEffort}
                    </Label>
                    <CxcSelect
                      value={planReasoning}
                      onValueChange={setPlanReasoning}
                      options={[
                        { value: "", label: t.none },
                        ...(supportedEfforts && supportedEfforts.length > 0
                          ? supportedEfforts
                          : REASONING_OPTIONS[agent]
                        ).map((item) => ({ value: item, label: item })),
                      ]}
                    />
                  </div>
                ) : null}
              </div>

              {mode === "single" ? (
                <div className="space-y-1.5 border-t border-border/60 pt-2.5">
                <div className="flex items-center justify-between gap-2">
                  <Label className="text-[11px] font-semibold text-muted-foreground">
                    {t.supportedReasoningLabel}
                  </Label>
                  <Button
                    type="button"
                    size="xs"
                    variant="outline"
                    disabled={probingReasoning || saving || !supplierId || !model.trim()}
                    onClick={() => void runProbeReasoning()}
                  >
                    {probingReasoning ? (
                      <Loader2 className="size-3 animate-spin" />
                    ) : (
                      <Sparkles className="size-3" />
                    )}
                    {probingReasoning ? t.probingReasoning : t.probeReasoning}
                  </Button>
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {REASONING_OPTIONS[agent].map((lvl) => {
                    const active = supportedEfforts?.includes(lvl) ?? false;
                    return (
                      <button
                        key={lvl}
                        type="button"
                        onClick={() => toggleSupportedEffort(lvl)}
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
                <p className="text-[11px] leading-relaxed text-muted-foreground">
                  {t.supportedReasoningHint}
                </p>
                {reasoningNotice ? (
                  <p
                    role="status"
                    aria-live="polite"
                    className={`rounded-md border px-2.5 py-1.5 text-[11px] font-medium ${
                      reasoningNotice.kind === "ok"
                        ? "border-emerald-200 bg-emerald-50 text-emerald-700 dark:border-emerald-500/30 dark:bg-emerald-500/15 dark:text-emerald-300"
                        : reasoningNotice.kind === "warn"
                          ? "border-amber-200 bg-amber-50 text-amber-800 dark:border-amber-500/30 dark:bg-amber-500/15 dark:text-amber-200"
                          : "border-red-200 bg-red-50 text-red-700 dark:border-red-500/30 dark:bg-red-500/15 dark:text-red-300"
                    }`}
                  >
                    {reasoningNotice.text}
                  </p>
                ) : null}
                </div>
              ) : (
                <p className="text-[11px] text-muted-foreground">
                  {t.supplierFallbackDefaults}
                </p>
              )}
            </div>
          ) : null}

          {capabilities.claude_effort_lock || capabilities.claude_auth_mode ? (
            <div className="space-y-3 rounded-lg border border-border bg-muted/40 p-3">
              {capabilities.claude_effort_lock ? (
                <label className="flex cursor-pointer items-start gap-2.5">
                  <input
                    type="checkbox"
                    checked={claudeLockEffortEnv}
                    onChange={(event) => setClaudeLockEffortEnv(event.target.checked)}
                    className="mt-0.5 size-4 rounded border-border accent-primary"
                  />
                  <span className="space-y-0.5">
                    <span className="block text-xs font-semibold text-foreground">
                      {t.claudeLockEffortEnv}
                    </span>
                    <span className="block text-[11px] leading-relaxed text-muted-foreground">
                      {t.claudeLockEffortEnvHint}
                    </span>
                  </span>
                </label>
              ) : null}
              {capabilities.claude_auth_mode ? (
                <div className="space-y-1.5">
                  <Label className="text-xs font-semibold text-muted-foreground">
                    {t.claudeAuthMode}
                  </Label>
                  <CxcSelect
                    value={claudeAuthMode}
                    onValueChange={(value) => setClaudeAuthMode(value as ClaudeAuthMode)}
                    options={[
                      { value: "auth_token", label: t.claudeAuthToken },
                      { value: "api_key", label: t.claudeAuthApiKey },
                    ]}
                  />
                </div>
              ) : null}
            </div>
          ) : null}

          <div className="grid grid-cols-2 gap-3">
            {capabilities.context_length ? (
              <div className="space-y-1.5">
                <Label className="text-xs font-semibold text-muted-foreground">
                  {t.contextLength}
                </Label>
                {agent === "claude" || agent === "claude_desktop" ? (
                  <CxcSelect
                    value={context}
                    onValueChange={setContext}
                    options={[
                      { value: "", label: t.none },
                      { value: "1m", label: "1m" },
                    ]}
                  />
                ) : (
                  <Input
                    value={context}
                    onChange={(event) => setContext(event.target.value)}
                    placeholder="200k / 500k / 1m"
                    className="h-9 rounded-md border-border bg-input font-mono text-xs"
                  />
                )}
              </div>
            ) : null}
            {capabilities.compact_ratio ? (
              <div className="space-y-1.5">
                <Label className="text-xs font-semibold text-muted-foreground">
                  {t.compactRatio}
                </Label>
                <Input
                  type="number"
                  min={70}
                  max={100}
                  step={1}
                  value={compact}
                  onChange={(event) => setCompact(event.target.value)}
                  placeholder="70–100"
                  className="h-9 rounded-md border-border bg-input font-mono text-xs"
                />
              </div>
            ) : null}
          </div>

          {capabilities.claude_models ? (
            <div className="space-y-2 rounded-lg border border-border bg-muted/40 p-3">
              <Label className="text-xs font-semibold text-muted-foreground">
                {t.claudeModels}
              </Label>
              <div className="grid grid-cols-2 gap-2">
                {[
                  { label: t.opus, value: opus, set: setOpus },
                  { label: t.sonnet, value: sonnet, set: setSonnet },
                  { label: t.haiku, value: haiku, set: setHaiku },
                  { label: t.fable, value: fable, set: setFable },
                  { label: t.subagent, value: subagent, set: setSubagent },
                ].map((item) => (
                  <Input
                    key={item.label}
                    value={item.value}
                    onChange={(event) => item.set(event.target.value)}
                    placeholder={item.label}
                    className="h-8 rounded-md border-border bg-card font-mono text-xs"
                  />
                ))}
              </div>
              <p className="text-[11px] text-muted-foreground">{t.claudeModelsHint}</p>
            </div>
          ) : null}

          {capabilities.grok_web_search ? (
            <div className="space-y-2 rounded-lg border border-border bg-muted/40 p-3">
              <Label className="text-xs font-semibold text-muted-foreground">
                {t.webSearch}
              </Label>
              <CxcSelect
                value={webSearchMode}
                onValueChange={(value) => setWebSearchMode(value as GrokWebSearch["mode"])}
                options={[
                  { value: "follow", label: t.webSearchFollow },
                  { value: "keep", label: t.webSearchKeep },
                  { value: "unset", label: t.webSearchUnset },
                  { value: "model", label: t.webSearchModel },
                ]}
              />
              {webSearchMode === "model" ? (
                <Input
                  value={webSearchModel}
                  onChange={(event) => setWebSearchModel(event.target.value)}
                  placeholder={t.model}
                  className="h-8 rounded-md border-border bg-card font-mono text-xs"
                />
              ) : null}
            </div>
          ) : null}

          {error ? (
            <p className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 text-xs text-red-700 dark:border-red-500/30 dark:bg-red-500/15 dark:text-red-300">
              {error}
            </p>
          ) : null}
        </div>

        <DialogFooter className="mt-4 shrink-0 gap-2 border-t border-border pt-4">
          <Button variant="ghost" size="sm" onClick={onClose} disabled={saving}>
            {t.cancel}
          </Button>
          {mode === "single" ? (
            <Button
              variant="outline"
              size="sm"
              onClick={() => void runTest()}
              disabled={testing || saving || !supplierId || !model.trim()}
            >
              {testing ? (
                <Loader2 className="size-3.5 animate-spin" />
              ) : (
                <Activity className="size-3.5" />
              )}
              {t.test}
            </Button>
          ) : null}
          <Button size="sm" onClick={() => void submit(false)} disabled={saving}>
            {saving ? <Loader2 className="size-3.5 animate-spin" /> : null}
            {saving ? t.saving : t.save}
          </Button>
          {mode === "single" && !binding && enabled ? (
            <Button
              size="sm"
              variant="secondary"
              onClick={() => void submit(true)}
              disabled={saving}
            >
              {t.saveAndSetDefault}
            </Button>
          ) : null}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
