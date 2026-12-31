import { useEffect, useMemo, useState } from "react";
import { Loader2 } from "lucide-react";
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
import { ModelPicker } from "@/components/ui/model-picker";
import { CxcSelect } from "@/components/ui/select";
import type { Messages } from "@/lib/i18n";
import type {
  AgentConfigInput,
  AgentKind,
  Env,
  Protocol,
  Supplier,
} from "@/lib/types";
import {
  AGENT_LABELS,
  CAPABILITIES,
  ENV_LABELS,
  PROTOCOL_FULL_LABELS,
  validateAlias,
} from "@/lib/types";
import { errorText } from "@/lib/utils";

interface CustomAliasDialogProps {
  open: boolean;
  agent: AgentKind;
  env: Env;
  lockedProtocol?: Protocol;
  suppliers: Supplier[];
  existingAliases: string[];
  t: Messages;
  saving: boolean;
  onClose: () => void;
  onSubmit: (input: AgentConfigInput, setDefault: boolean) => Promise<void>;
  onRefreshModels: (supplierId: string) => Promise<void>;
}

export function CustomAliasDialog({
  open,
  agent,
  env,
  lockedProtocol,
  suppliers,
  existingAliases,
  t,
  saving,
  onClose,
  onSubmit,
  onRefreshModels,
}: CustomAliasDialogProps) {
  const caps = CAPABILITIES[agent];
  const [protocol, setProtocol] = useState<Protocol>(
    lockedProtocol ?? caps.protocols[0],
  );
  const [supplierId, setSupplierId] = useState("");
  const [model, setModel] = useState("");
  const [alias, setAlias] = useState("");
  const [refreshing, setRefreshing] = useState(false);
  const [refreshError, setRefreshError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [pickerOpen, setPickerOpen] = useState(false);

  const effectiveProtocol = lockedProtocol ?? protocol;
  const compatibleSuppliers = useMemo(
    () => suppliers.filter((s) => s.protocols.includes(effectiveProtocol)),
    [suppliers, effectiveProtocol],
  );
  const activeSupplier = suppliers.find((s) => s.id === supplierId);
  const compatibleModels = useMemo(
    () =>
      (activeSupplier?.models ?? []).filter(
        (m) => !m.default_protocol || m.default_protocol === effectiveProtocol,
      ),
    [activeSupplier, effectiveProtocol],
  );

  const pickFirstCompatibleModel = (
    sup: Supplier | undefined,
    proto: Protocol,
  ) => {
    if (!sup) return "";
    const compat = sup.models.filter(
      (m) => !m.default_protocol || m.default_protocol === proto,
    );
    return (
      compat.find((m) => m.enabled !== false)?.model ?? compat[0]?.model ?? ""
    );
  };

  useEffect(() => {
    if (!open) return;
    if (lockedProtocol) {
      const firstSup = suppliers.find((s) =>
        s.protocols.includes(lockedProtocol),
      );
      setProtocol(lockedProtocol);
      setSupplierId(firstSup?.id ?? "");
      setModel(pickFirstCompatibleModel(firstSup, lockedProtocol));
    } else {
      const defaultProto = caps.protocols[0];
      const firstSup =
        suppliers.find((s) => s.protocols.includes(defaultProto)) ??
        suppliers.find((s) =>
          caps.protocols.some((p) => s.protocols.includes(p)),
        );
      const resolvedProto =
        firstSup && firstSup.protocols.includes(defaultProto)
          ? defaultProto
          : (caps.protocols.find((p) => firstSup?.protocols.includes(p)) ??
            defaultProto);
      setProtocol(resolvedProto);
      setSupplierId(firstSup?.id ?? "");
      setModel(pickFirstCompatibleModel(firstSup, resolvedProto));
    }
    setAlias("");
    setRefreshError(null);
    setError(null);
  }, [open, agent, env, lockedProtocol, suppliers, caps.protocols]);

  const handleProtocolChange = (next: Protocol) => {
    setProtocol(next);
    const matched =
      suppliers.find((s) => s.id === supplierId && s.protocols.includes(next)) ??
      suppliers.find((s) => s.protocols.includes(next));
    setSupplierId(matched?.id ?? "");
    setModel(pickFirstCompatibleModel(matched, next));
    setError(null);
  };

  const handleSupplierChange = (nextId: string) => {
    setSupplierId(nextId);
    const matched = suppliers.find((s) => s.id === nextId);
    setModel(pickFirstCompatibleModel(matched, effectiveProtocol));
    setError(null);
  };

  const aliasError = alias.trim() ? validateAlias(alias) : null;

  const submit = async () => {
    if (!supplierId) {
      setError(t.selectSupplier);
      return;
    }
    if (!model.trim()) {
      setError(t.selectModel);
      return;
    }
    const trimmedAlias = alias.trim();
    const validationErr = validateAlias(trimmedAlias);
    if (validationErr) {
      setError(validationErr);
      return;
    }
    if (existingAliases.includes(trimmedAlias)) {
      setError(`${t.aliasLabel}: ${trimmedAlias}`);
      return;
    }
    setError(null);
    await onSubmit(
      {
        supplier_id: supplierId,
        protocol: effectiveProtocol,
        model: model.trim(),
        alias: trimmedAlias,
        enabled: true,
      },
      false,
    );
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next && !pickerOpen) onClose();
      }}
    >
      <DialogContent className="sm:max-w-[460px]">
        <DialogHeader>
          <DialogTitle>{t.newCustomRoute}</DialogTitle>
          <DialogDescription>
            {AGENT_LABELS[agent]} · {ENV_LABELS[env]}
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-3.5 px-5 py-4">
          {lockedProtocol ? (
            <p className="rounded-md bg-accent/60 px-3 py-2 text-xs text-muted-foreground">
              {t.customAliasWireLockedHint(
                lockedProtocol === "genai"
                  ? t.antigravityWireGenai
                  : t.antigravityWireOpenai,
              )}
            </p>
          ) : caps.protocols.length > 1 ? (
            <div className="space-y-1.5">
              <Label>{t.protocols}</Label>
              <CxcSelect
                value={protocol}
                onValueChange={(value) => handleProtocolChange(value as Protocol)}
                options={caps.protocols.map((item) => ({
                  value: item,
                  label: PROTOCOL_FULL_LABELS[item],
                }))}
              />
            </div>
          ) : null}

          <div className="space-y-1.5">
            <Label>{t.selectSupplier}</Label>
            <CxcSelect
              value={supplierId}
              onValueChange={handleSupplierChange}
              placeholder={t.selectSupplier}
              options={compatibleSuppliers.map((item) => ({
                value: item.id,
                label: item.name,
              }))}
            />
          </div>

          <div className="space-y-1.5">
            <Label>{t.model}</Label>
            <ModelPicker
              value={model}
              models={compatibleModels}
              placeholder={t.manualModel}
              disabled={saving || !supplierId}
              refreshing={refreshing}
              refreshError={refreshError}
              onChange={(next) => {
                setModel(next);
                setError(null);
              }}
              onOpenChange={setPickerOpen}
              onRefresh={async () => {
                if (!supplierId) return;
                setRefreshing(true);
                setRefreshError(null);
                try {
                  await onRefreshModels(supplierId);
                } catch (err) {
                  setRefreshError(errorText(err));
                } finally {
                  setRefreshing(false);
                }
              }}
              t={t}
            />
          </div>

          <div className="space-y-1.5">
            <Label>{t.aliasLabel}</Label>
            <Input
              value={alias}
              onChange={(event) => {
                setAlias(event.target.value);
                setError(null);
              }}
              placeholder={t.aliasPlaceholder}
              className="font-mono text-xs"
            />
            {aliasError ? (
              <p className="text-xs font-medium text-status-danger">{aliasError}</p>
            ) : (
              <p className="text-xs text-subtle-foreground">{t.aliasHint}</p>
            )}
          </div>

          {error ? (
            <p className="rounded-md bg-status-danger-bg px-3 py-2 text-xs text-status-danger">
              {error}
            </p>
          ) : null}
        </div>

        <DialogFooter>
          <Button size="sm" variant="ghost" onClick={onClose} disabled={saving}>
            {t.cancel}
          </Button>
          <Button size="sm" onClick={() => void submit()} disabled={saving}>
            {saving ? <Loader2 className="size-3.5 animate-spin" /> : null}
            {t.addRouteAction}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
