import { useEffect, useState } from "react";
import { Check, Eye, EyeOff, Loader2, Plus, Star, Trash2 } from "lucide-react";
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
import { errorText } from "@/lib/utils";
import type { Messages } from "@/lib/i18n";
import type { Supplier, SupplierInput, SupplierKeyInput } from "@/lib/types";

interface SupplierDialogProps {
  open: boolean;
  supplier: Supplier | null;
  t: Messages;
  saving: boolean;
  onClose: () => void;
  onSubmit: (input: SupplierInput) => Promise<void>;
}

interface KeyDraft {
  id?: string;
  name: string;
  apiKey: string;
  remark: string;
  masked: string;
  savedKey: string;
  revealed: boolean;
}

function maskKey(key: string): string {
  const trimmed = key.trim();
  if (trimmed.length <= 8) return "••••";
  return `${trimmed.slice(0, 4)}…${trimmed.slice(-4)}`;
}

export function SupplierDialog({
  open,
  supplier,
  t,
  saving,
  onClose,
  onSubmit,
}: SupplierDialogProps) {
  const [name, setName] = useState("");
  const [baseUrl, setBaseUrl] = useState("");
  const [remark, setRemark] = useState("");
  const [keys, setKeys] = useState<KeyDraft[]>([]);
  const [defaultKeyId, setDefaultKeyId] = useState<string | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setName(supplier?.name ?? "");
    setBaseUrl(supplier?.base_url ?? "");
    setRemark(supplier?.remark ?? "");
    setKeys(
      supplier && supplier.keys.length
        ? supplier.keys.map((key) => ({
            id: key.id,
            name: key.name,
            apiKey: "",
            remark: key.remark ?? "",
            masked: maskKey(key.api_key),
            savedKey: key.api_key,
            revealed: false,
          }))
        : [
            {
              name: "默认",
              apiKey: "",
              remark: "",
              masked: "",
              savedKey: "",
              revealed: false,
            },
          ],
    );
    setDefaultKeyId(supplier?.default_key_id ?? undefined);
    setError(null);
  }, [open, supplier]);

  const updateKey = (index: number, patch: Partial<KeyDraft>) => {
    setKeys((current) =>
      current.map((key, position) =>
        position === index ? { ...key, ...patch } : key,
      ),
    );
  };

  const addKey = () => {
    setKeys((current) => [
      ...current,
      {
        name: "",
        apiKey: "",
        remark: "",
        masked: "",
        savedKey: "",
        revealed: false,
      },
    ]);
  };

  const toggleReveal = (index: number) => {
    setKeys((current) =>
      current.map((key, position) => {
        if (position !== index) return key;
        if (!key.revealed) {
          return { ...key, revealed: true, apiKey: key.apiKey || key.savedKey };
        }
        const unchanged = key.apiKey === key.savedKey;
        return { ...key, revealed: false, apiKey: unchanged ? "" : key.apiKey };
      }),
    );
  };

  const removeKey = (index: number) => {
    setKeys((current) => {
      const next = current.filter((_, position) => position !== index);
      if (defaultKeyId && !next.some((key) => key.id === defaultKeyId)) {
        setDefaultKeyId(next[0]?.id);
      }
      return next;
    });
  };

  const submit = async () => {
    if (!name.trim()) {
      setError(t.supplierName);
      return;
    }
    if (!baseUrl.trim()) {
      setError(t.baseUrl);
      return;
    }
    if (keys.length === 0) {
      setError(t.atLeastOneKey);
      return;
    }
    const payloadKeys: SupplierKeyInput[] = keys.map((key) => ({
      id: key.id,
      name: key.name.trim(),
      api_key: key.apiKey.trim(),
      remark: key.remark.trim() || undefined,
    }));
    if (payloadKeys.some((key) => !key.name)) {
      setError(t.keyNameRequired);
      return;
    }
    if (payloadKeys.some((key, index) => !key.api_key && !keys[index].masked)) {
      setError(t.apiKey);
      return;
    }
    setError(null);
    try {
      await onSubmit({
        name: name.trim(),
        base_url: baseUrl.trim(),
        remark: remark.trim() || undefined,
        keys: payloadKeys,
        default_key_id: defaultKeyId,
      });
    } catch (submitError) {
      setError(errorText(submitError));
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="max-h-[88vh] sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{supplier ? t.editSupplier : t.addSupplier}</DialogTitle>
          <DialogDescription>{t.supplierDialogHint}</DialogDescription>
        </DialogHeader>

        <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
          <div className="space-y-1.5">
            <Label>{t.supplierName}</Label>
            <Input
              value={name}
              onChange={(event) => setName(event.target.value)}
              placeholder="openrouter"
            />
          </div>

          <div className="space-y-1.5">
            <Label>{t.baseUrl}</Label>
            <Input
              value={baseUrl}
              onChange={(event) => setBaseUrl(event.target.value)}
              placeholder="https://api.example.com/v1"
              className="font-mono text-xs"
            />
          </div>

          <div className="space-y-1.5">
            <Label>{t.remark}</Label>
            <Input
              value={remark}
              onChange={(event) => setRemark(event.target.value)}
              placeholder={t.remark}
            />
          </div>

          <div className="space-y-2 border-t border-border pt-3.5">
            <div className="flex items-center justify-between">
              <Label>
                {t.accounts} ({keys.length})
              </Label>
              <Button size="xs" variant="outline" onClick={addKey} disabled={saving}>
                <Plus className="size-3" />
                {t.addAccount}
              </Button>
            </div>

            <div className="divide-y divide-border">
              {keys.map((key, index) => {
                const isDefault = key.id != null && key.id === defaultKeyId;
                return (
                  <div
                    key={key.id ?? `new-${index}`}
                    data-account-index={index}
                    className="space-y-2 py-3 first:pt-1 last:pb-1"
                  >
                    <div className="flex items-center gap-1.5">
                      <Input
                        value={key.name}
                        onChange={(event) =>
                          updateKey(index, { name: event.target.value })
                        }
                        placeholder={t.accountName}
                        className="h-7 flex-1 text-xs"
                      />
                      {isDefault ? (
                        <span className="inline-flex shrink-0 items-center gap-1 px-1.5 text-xs font-medium text-primary">
                          <Check className="size-3" />
                          {t.defaultAccount}
                        </span>
                      ) : (
                        <Button
                          size="xs"
                          variant="ghost"
                          disabled={saving || key.id == null}
                          onClick={() => setDefaultKeyId(key.id)}
                          title={t.setDefault}
                        >
                          <Star className="size-3" />
                          {t.setDefault}
                        </Button>
                      )}
                      <Button
                        size="icon-xs"
                        variant="ghost"
                        disabled={saving || keys.length <= 1}
                        onClick={() => removeKey(index)}
                        className="text-status-danger hover:bg-status-danger-bg hover:text-status-danger"
                        title={t.delete}
                        aria-label={t.delete}
                      >
                        <Trash2 className="size-3" />
                      </Button>
                    </div>

                    <div className="flex items-center gap-1.5">
                      <div className="relative flex-1">
                        <Input
                          type={key.revealed ? "text" : "password"}
                          value={key.apiKey}
                          onChange={(event) =>
                            updateKey(index, { apiKey: event.target.value })
                          }
                          placeholder={
                            key.masked ? `${key.masked}（${t.keepKeyHint}）` : "sk-..."
                          }
                          className="h-7 pr-8 font-mono text-xs"
                        />
                        <Button
                          type="button"
                          size="icon-xs"
                          variant="ghost"
                          disabled={saving}
                          onClick={() => toggleReveal(index)}
                          aria-label={key.revealed ? t.hideKey : t.showKey}
                          title={key.revealed ? t.hideKey : t.showKey}
                          className="absolute top-1/2 right-0.5 -translate-y-1/2"
                        >
                          {key.revealed ? (
                            <EyeOff className="size-3" />
                          ) : (
                            <Eye className="size-3" />
                          )}
                        </Button>
                      </div>
                      <Input
                        value={key.remark}
                        onChange={(event) =>
                          updateKey(index, { remark: event.target.value })
                        }
                        placeholder={t.remark}
                        className="h-7 w-32 text-xs"
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          </div>

          <p className="border-t border-border pt-3 text-xs leading-relaxed text-subtle-foreground">
            {t.protocolAutoProbe}
          </p>

          {error ? (
            <p className="rounded-md bg-status-danger-bg px-3 py-2 text-xs text-status-danger">
              {error}
            </p>
          ) : null}
        </div>

        <DialogFooter>
          <Button variant="ghost" size="sm" onClick={onClose} disabled={saving}>
            {t.cancel}
          </Button>
          <Button size="sm" onClick={() => void submit()} disabled={saving}>
            {saving ? <Loader2 className="size-3.5 animate-spin" /> : null}
            {saving ? t.saving : t.save}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
