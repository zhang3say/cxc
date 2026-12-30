import { useEffect, useMemo, useRef, useState } from "react";
import { Activity, Check, Copy, Eye, EyeOff, Loader2 } from "lucide-react";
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
  AgyMode,
  ClaudeAuthMode,
  Config,
  Env,
  GrokWebSearch,
  ModelTestResult,
  Protocol,
} from "@/lib/types";
import {
  AGENT_LABELS,
  CAPABILITIES,
  ENV_LABELS,
  PROTOCOL_FULL_LABELS,
  REASONING_OPTIONS,
  effectiveKey,
} from "@/lib/types";

interface BindingDialogProps {
  open: boolean;
  agent: AgentKind;
  env: Env;
  envLabel?: string;
  binding: AgentConfig | null;
  suppliers: Config["suppliers"];
  isActive: boolean;
  t: Messages;
  saving: boolean;
  onClose: () => void;
  onSubmit: (input: AgentConfigInput, activate: boolean) => Promise<void>;
  onTest: (
    supplierId: string,
    model: string,
    protocol: Protocol,
    keyId?: string,
  ) => Promise<ModelTestResult>;
  onRefreshModels: (supplierId: string) => Promise<void>;
}

export function BindingDialog({
  open,
  agent,
  env,
  envLabel,
  binding,
  suppliers,
  isActive,
  t,
  saving,
  onClose,
  onSubmit,
  onTest,
  onRefreshModels,
}: BindingDialogProps) {
  const capabilities = CAPABILITIES[agent];
  const [protocol, setProtocol] = useState<Protocol>(capabilities.protocols[0]);
  const [supplierId, setSupplierId] = useState("");
  const [keyId, setKeyId] = useState<string>("");
  const [model, setModel] = useState("");
  const [reasoning, setReasoning] = useState("");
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
  const [agyMode, setAgyMode] = useState<AgyMode>("shared_gateway");
  const [copiedCmd, setCopiedCmd] = useState(false);
  const [showExportKey, setShowExportKey] = useState(false);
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

  const allowedProtocols = useMemo(() => {
    if (agent === "agy" && agyMode === "standalone_gemini") {
      return ["genai"] as Protocol[];
    }
    return capabilities.protocols;
  }, [agent, agyMode, capabilities.protocols]);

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
      setShowExportKey(false);
      return;
    }
    const key = `${agent}:${env}:${binding?.id ?? "new"}`;
    if (initializedKey === key) return;

    const initialProtocol =
      binding?.protocol && capabilities.protocols.includes(binding.protocol)
        ? binding.protocol
        : capabilities.protocols[0];
    const initialSupplier =
      suppliers.find((item) => item.id === binding?.supplier_id) ??
      suppliers.find((item) => item.protocols.includes(initialProtocol));

    setProtocol(initialProtocol);
    setSupplierId(initialSupplier?.id ?? "");
    setKeyId(binding?.key_id ?? "");
    setModel(binding?.model ?? initialSupplier?.models[0]?.model ?? "");
    setReasoning(binding?.reasoning_effort ?? "");
    setPlanReasoning(binding?.plan_reasoning_effort ?? "");
    setContext(binding?.context_length ?? "");
    setCompact(binding?.compact_ratio != null ? String(binding.compact_ratio) : "");
    setOpus(binding?.claude_models?.opus ?? "");
    setSonnet(binding?.claude_models?.sonnet ?? "");
    setHaiku(binding?.claude_models?.haiku ?? "");
    setFable(binding?.claude_models?.fable ?? "");
    setSubagent(binding?.claude_models?.subagent ?? "");
    setClaudeLockEffortEnv(Boolean(binding?.claude_lock_effort_env));
    setClaudeAuthMode(binding?.claude_auth_mode ?? "auth_token");
    setAgyMode(binding?.agy_mode ?? "shared_gateway");
    setWebSearchMode(binding?.grok_web_search?.mode ?? "follow");
    setWebSearchModel(
      binding?.grok_web_search?.mode === "model" ? binding.grok_web_search.model : "",
    );
    setError(null);
    setTestResult(null);
    setRefreshError(null);
    setInitializedKey(key);
  }, [open, agent, env, binding, suppliers, capabilities.protocols, initializedKey]);

  const chooseAgyMode = (nextMode: AgyMode) => {
    setAgyMode(nextMode);
    if (nextMode === "standalone_gemini" && protocol !== "genai") {
      chooseProtocol("genai");
    }
  };

  const chooseProtocol = (next: Protocol) => {
    setProtocol(next);
    setTestResult(null);
    if (!supplier?.protocols.includes(next)) {
      const fallback = suppliers.find((item) => item.protocols.includes(next));
      setSupplierId(fallback?.id ?? "");
      if (fallback && !fallback.models.some((item) => item.model === model)) {
        setModel(fallback.models[0]?.model ?? "");
      }
    }
  };

  const chooseSupplier = (nextId: string) => {
    setSupplierId(nextId);
    setTestResult(null);
    setKeyId("");
    const next = suppliers.find((item) => item.id === nextId);
    if (next && !next.models.some((item) => item.model === model)) {
      setModel(next.models[0]?.model ?? "");
    }
  };

  const defaultAccount = effectiveKey(supplier, undefined);
  const selectedAccount = effectiveKey(supplier, keyId || undefined);
  const rawApiKey = selectedAccount?.api_key ?? "";
  const maskedApiKey = rawApiKey
    ? rawApiKey.length <= 8
      ? "••••"
      : `${rawApiKey.slice(0, 4)}…${rawApiKey.slice(-4)}`
    : "<YOUR_KEY>";
  const formatEnvCmd = (val: string) => {
    if (env === "windows") {
      return `$env:GEMINI_API_KEY='${val.replace(/'/g, "''")}'`;
    }
    return `export GEMINI_API_KEY='${val.replace(/'/g, "'\\''")}'`;
  };
  const envExportCmdDisplay = formatEnvCmd(
    showExportKey && rawApiKey ? rawApiKey : maskedApiKey,
  );
  const envExportCmdCopy = formatEnvCmd(rawApiKey || "<YOUR_KEY>");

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
      reasoning_effort: capabilities.reasoning_effort ? reasoning || undefined : undefined,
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
      grok_web_search: capabilities.grok_web_search
        ? webSearchMode === "model"
          ? { mode: "model", model: webSearchModel.trim() }
          : { mode: webSearchMode }
        : undefined,
      agy_mode: capabilities.agy_mode ? agyMode : undefined,
    };
  };

  const submit = async (activate: boolean) => {
    const input = buildInput();
    if (!input) return;
    try {
      await onSubmit(input, activate);
    } catch (submitError) {
      setError(errorText(submitError));
    }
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

  const copyEnvCommand = async () => {
    if (!navigator.clipboard) return;
    try {
      await navigator.clipboard.writeText(envExportCmdCopy);
      setCopiedCmd(true);
      window.setTimeout(() => setCopiedCmd(false), 1600);
    } catch {
      // 剪贴板不可用时静默忽略，避免误报成功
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
            {binding ? t.editBinding : t.newBinding}
          </DialogTitle>
          <DialogDescription className="text-xs text-muted-foreground">
            {AGENT_LABELS[agent]} · {envLabel ?? ENV_LABELS[env]}
            {isActive ? ` · ${t.inUse}` : ""}
          </DialogDescription>
        </DialogHeader>

        <div className="min-h-0 space-y-4 overflow-y-auto pr-1">
          {capabilities.agy_mode ? (
            <div className="space-y-1.5">
              <Label className="text-xs font-semibold text-muted-foreground">
                {t.agyModeLabel}
              </Label>
              <CxcSelect
                value={agyMode}
                onValueChange={(value) => chooseAgyMode(value as AgyMode)}
                options={[
                  { value: "shared_gateway", label: t.agyModeShared },
                  { value: "standalone_gemini", label: t.agyModeStandalone },
                ]}
              />
              {agyMode === "shared_gateway" ? (
                <p className="text-[11px] leading-relaxed text-muted-foreground">
                  {t.agySharedHint}
                </p>
              ) : (
                <div className="space-y-1.5 rounded-lg border border-border bg-muted/50 p-2.5">
                  <p className="text-[11px] leading-relaxed text-muted-foreground">
                    {t.agyStandaloneHint}
                  </p>
                  <div className="flex items-center gap-1.5">
                    <code className="min-w-0 flex-1 truncate rounded bg-card px-2 py-1 font-mono text-[11px] text-foreground">
                      {envExportCmdDisplay}
                    </code>
                    {rawApiKey ? (
                      <Button
                        type="button"
                        size="xs"
                        variant="outline"
                        aria-label={showExportKey ? "隐藏 Key" : "显示 Key"}
                        onClick={() => setShowExportKey((v) => !v)}
                      >
                        {showExportKey ? (
                          <EyeOff className="size-3" />
                        ) : (
                          <Eye className="size-3" />
                        )}
                      </Button>
                    ) : null}
                    <Button
                      type="button"
                      size="xs"
                      variant="outline"
                      onClick={() => void copyEnvCommand()}
                    >
                      {copiedCmd ? (
                        <Check className="size-3 text-emerald-600 dark:text-emerald-400" />
                      ) : (
                        <Copy className="size-3" />
                      )}
                      {copiedCmd ? t.copied : t.copyEnvCmd}
                    </Button>
                  </div>
                </div>
              )}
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
                  label: item.name,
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

          {testResult ? (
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

          {capabilities.reasoning_effort ? (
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
                    ...REASONING_OPTIONS[agent].map((item) => ({ value: item, label: item })),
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
                      ...REASONING_OPTIONS[agent].map((item) => ({ value: item, label: item })),
                    ]}
                  />
                </div>
              ) : null}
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
                {agent === "claude" ? (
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
          <Button
            variant="outline"
            size="sm"
            onClick={() => void runTest()}
            disabled={testing || saving || !supplierId || !model.trim()}
          >
            {testing ? <Loader2 className="size-3.5 animate-spin" /> : <Activity className="size-3.5" />}
            {t.test}
          </Button>
          <Button size="sm" onClick={() => void submit(false)} disabled={saving}>
            {saving ? <Loader2 className="size-3.5 animate-spin" /> : null}
            {saving ? t.saving : t.save}
          </Button>
          {!binding ? (
            <Button
              size="sm"
              variant="secondary"
              onClick={() => void submit(true)}
              disabled={saving}
            >
              {t.saveAndActivate}
            </Button>
          ) : null}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
