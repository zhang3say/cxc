import { useEffect, useState } from "react";
import {
  AlertTriangle,
  ArrowDownToLine,
  ArrowUpFromLine,
  Check,
  ChevronDown,
  ChevronRight,
  Cloud,
  Copy,
  Download,
  ExternalLink,
  Eye,
  EyeOff,
  Loader2,
  Moon,
  Network,
  RefreshCw,
  RotateCcw,
  ShieldAlert,
  SlidersHorizontal,
  Sun,
} from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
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
import { SegmentedControl } from "@/components/ui/segmented-control";
import { CxcSelect } from "@/components/ui/select";
import { StatusDot } from "@/components/ui/status-dot";
import { errorText } from "@/lib/utils";
import { isTauri } from "@/lib/api";
import type { Lang, Messages } from "@/lib/i18n";
import type {
  Config,
  ProxyStatusSnapshot,
  SyncConfig,
  UpdateInfo,
  UpdateStatus,
} from "@/lib/types";
import { maskToken } from "@/lib/types";

const GITHUB_TOKEN_URL =
  "https://github.com/settings/tokens/new?scopes=gist&description=CXC%20Config%20Sync";

function openExternal(url: string) {
  if (isTauri) {
    void openUrl(url);
  } else {
    window.open(url, "_blank", "noopener,noreferrer");
  }
}

export type SettingsTab = "general" | "proxy" | "sync";

interface SettingsDialogProps {
  open: boolean;
  initialTab?: SettingsTab;
  config: Config;
  proxyStatus: ProxyStatusSnapshot | null;
  autostartEnabled: boolean;
  t: Messages;
  lang: Lang;
  onLang: (lang: Lang) => void;
  theme: "light" | "dark";
  onTheme: (theme: "light" | "dark") => void;
  onClose: () => void;
  onSaveProxyPort: (port: number) => Promise<void>;
  onResetProxyToken: () => Promise<void>;
  onToggleWslBridge: (enabled: boolean) => Promise<void>;
  onReprobeWslBridge: () => Promise<void>;
  onToggleAutostart: (enabled: boolean) => Promise<void>;
  onSyncSave: (sync: SyncConfig) => Promise<void>;
  onTestGist: (token: string, gistId: string) => Promise<string>;
  onSyncAction: (action: "push" | "pull" | "merge") => Promise<SyncConfig | undefined>;
  version: string;
  updateStatus: UpdateStatus;
  updateInfo: UpdateInfo | null;
  updateError: string | null;
  onCheckUpdate: () => Promise<void>;
  onViewUpdate: () => void;
  pathEnv: string;
  onRedetect: () => Promise<void>;
}

function wslStatusText(status: ProxyStatusSnapshot | null, t: Messages): string {
  if (!status) return t.wslNotApplicable;
  switch (status.wsl_bridge.kind) {
    case "not_applicable":
      return t.wslNotApplicable;
    case "direct_mirrored":
      return t.wslMirrored;
    case "bridged":
      return t.wslBridged(status.wsl_bridge.distro);
    case "unavailable":
      return `${t.wslUnavailable}: ${status.wsl_bridge.reason}`;
  }
}

export function SettingsDialog({
  open,
  initialTab = "general",
  config,
  proxyStatus,
  autostartEnabled,
  t,
  lang,
  onLang,
  theme,
  onTheme,
  onClose,
  onSaveProxyPort,
  onResetProxyToken,
  onToggleWslBridge,
  onReprobeWslBridge,
  onToggleAutostart,
  onSyncSave,
  onTestGist,
  onSyncAction,
  version,
  updateStatus,
  updateInfo,
  updateError,
  onCheckUpdate,
  onViewUpdate,
  pathEnv,
  onRedetect,
}: SettingsDialogProps) {
  const [tab, setTab] = useState<SettingsTab>(initialTab);
  const [sync, setSync] = useState<SyncConfig>(
    config.sync ?? { gist_token: "", gist_id: "" },
  );
  const [portInput, setPortInput] = useState(String(config.proxy.port));
  const [confirmPort, setConfirmPort] = useState(false);
  const [confirmResetToken, setConfirmResetToken] = useState(false);
  const [showToken, setShowToken] = useState(false);
  const [copiedToken, setCopiedToken] = useState(false);
  const [proxyBusy, setProxyBusy] = useState(false);
  const [reprobing, setReprobing] = useState(false);
  const [proxyNotice, setProxyNotice] = useState<{
    kind: "success" | "error";
    text: string;
  } | null>(null);
  const [showPath, setShowPath] = useState(false);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [syncing, setSyncing] = useState<string | null>(null);
  const [confirmPull, setConfirmPull] = useState(false);
  const [syncNotice, setSyncNotice] = useState<{
    kind: "success" | "error";
    text: string;
  } | null>(null);

  useEffect(() => {
    if (!open) {
      setConfirmPull(false);
      setConfirmPort(false);
      setConfirmResetToken(false);
      setShowToken(false);
      return;
    }
    setTab(initialTab);
    setSync(config.sync ?? { gist_token: "", gist_id: "" });
    setPortInput(String(config.proxy.port));
    setSyncNotice(null);
    setProxyNotice(null);
    setConfirmPull(false);
    setConfirmPort(false);
    setConfirmResetToken(false);
  }, [open, initialTab, config.sync, config.proxy.port]);

  const updateSync = (patch: Partial<SyncConfig>) => {
    setSync((current) => ({ ...current, ...patch }));
    setSyncNotice(null);
  };

  const requestSavePort = () => {
    const parsed = Number(portInput.trim());
    if (!Number.isInteger(parsed) || parsed < 1024 || parsed > 65535) {
      setProxyNotice({ kind: "error", text: t.proxyPortInvalid });
      return;
    }
    setProxyNotice(null);
    setConfirmPort(true);
  };

  const applySavePort = async () => {
    const parsed = Number(portInput.trim());
    setConfirmPort(false);
    setProxyBusy(true);
    setProxyNotice(null);
    try {
      await onSaveProxyPort(parsed);
      setProxyNotice({ kind: "success", text: t.proxyPortSaved });
    } catch (err) {
      setProxyNotice({ kind: "error", text: errorText(err) });
    } finally {
      setProxyBusy(false);
    }
  };

  const applyResetToken = async () => {
    setConfirmResetToken(false);
    setProxyBusy(true);
    setProxyNotice(null);
    try {
      await onResetProxyToken();
      setProxyNotice({ kind: "success", text: t.tokenResetDone });
    } catch (err) {
      setProxyNotice({ kind: "error", text: errorText(err) });
    } finally {
      setProxyBusy(false);
    }
  };

  const copyToken = async () => {
    if (!config.proxy.token || !navigator.clipboard) return;
    try {
      await navigator.clipboard.writeText(config.proxy.token);
      setCopiedToken(true);
      window.setTimeout(() => setCopiedToken(false), 1600);
    } catch {
      // 剪贴板不可用时静默忽略
    }
  };

  const reprobe = async () => {
    setReprobing(true);
    setProxyNotice(null);
    try {
      await onReprobeWslBridge();
    } catch (err) {
      setProxyNotice({ kind: "error", text: errorText(err) });
    } finally {
      setReprobing(false);
    }
  };

  const saveSync = async () => {
    setSaving(true);
    setSyncNotice(null);
    try {
      await onSyncSave(sync);
      setSyncNotice({ kind: "success", text: t.settingsSaved });
    } catch (saveError) {
      setSyncNotice({ kind: "error", text: errorText(saveError) });
    } finally {
      setSaving(false);
    }
  };

  const test = async () => {
    setTesting(true);
    setSyncNotice(null);
    try {
      const login = await onTestGist(sync.gist_token, sync.gist_id);
      setSyncNotice({ kind: "success", text: `GitHub: ${login}` });
    } catch (testError) {
      setSyncNotice({ kind: "error", text: errorText(testError) });
    } finally {
      setTesting(false);
    }
  };

  const runSync = async (action: "push" | "pull" | "merge") => {
    setSyncing(action);
    setConfirmPull(false);
    setSyncNotice(null);
    try {
      await onSyncSave(sync);
      const updatedSync = await onSyncAction(action);
      if (updatedSync) {
        setSync(updatedSync);
      }
      setSyncNotice({ kind: "success", text: t.syncDone });
    } catch (syncError) {
      setSyncNotice({ kind: "error", text: errorText(syncError) });
    } finally {
      setSyncing(null);
    }
  };

  const gistId = sync.gist_id.trim();
  const gistUrl = !gistId
    ? null
    : /^https:\/\/gist\.github\.com\//i.test(gistId)
      ? gistId
      : /^[A-Za-z0-9._-]+$/.test(gistId)
        ? `https://gist.github.com/${encodeURIComponent(gistId)}`
        : null;

  const tabs: { id: SettingsTab; icon: typeof Cloud; label: string }[] = [
    { id: "general", icon: SlidersHorizontal, label: t.tabGeneral },
    { id: "proxy", icon: Network, label: t.tabProxy },
    { id: "sync", icon: Cloud, label: t.tabSync },
  ];

  const running = proxyStatus?.running ?? false;

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="max-h-[85vh] sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>{t.settingsTitle}</DialogTitle>
          <DialogDescription>{t.settingsDesc}</DialogDescription>
        </DialogHeader>

        <div className="flex min-h-0 flex-1 flex-col sm:flex-row">
          <nav className="flex shrink-0 gap-1 border-b border-border bg-background p-2 sm:w-40 sm:flex-col sm:border-r sm:border-b-0">
            {tabs.map(({ id, icon: Icon, label }) => {
              const active = tab === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => setTab(id)}
                  className={`relative flex cursor-pointer items-center gap-2 rounded-md px-3 py-2 text-left text-xs font-medium transition-colors duration-150 ${
                    active
                      ? "bg-primary/[0.08] text-foreground"
                      : "text-muted-foreground hover:bg-accent hover:text-foreground"
                  }`}
                >
                  {active ? (
                    <span
                      aria-hidden="true"
                      className="absolute top-1.5 bottom-1.5 left-0 hidden w-[2.5px] rounded-full bg-primary sm:block"
                    />
                  ) : null}
                  <Icon className="size-3.5 shrink-0" />
                  <span className="truncate">{label}</span>
                </button>
              );
            })}
          </nav>

          <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
            {tab === "general" ? (
              <div className="divide-y divide-border">
                <div className="flex items-center justify-between gap-3 py-3 first:pt-0">
                  <span className="text-[13px] font-medium text-foreground">
                    {t.language}
                  </span>
                  <div className="w-36">
                    <CxcSelect
                      value={lang}
                      onValueChange={(value) => onLang(value as Lang)}
                      options={[
                        { value: "zh", label: "简体中文" },
                        { value: "en", label: "English" },
                      ]}
                      size="sm"
                    />
                  </div>
                </div>

                <div className="flex items-center justify-between gap-3 py-3">
                  <span className="text-[13px] font-medium text-foreground">
                    {t.theme}
                  </span>
                  <SegmentedControl<"light" | "dark">
                    value={theme}
                    onChange={onTheme}
                    size="sm"
                    options={[
                      {
                        value: "light",
                        label: t.themeLight,
                        icon: <Sun className="size-3.5" />,
                      },
                      {
                        value: "dark",
                        label: t.themeDark,
                        icon: <Moon className="size-3.5" />,
                      },
                    ]}
                  />
                </div>

                <div className="space-y-2.5 py-3">
                  <div className="flex items-center justify-between gap-3">
                    <div>
                      <p className="text-[13px] font-medium text-foreground">{t.about}</p>
                      <p className="text-xs text-muted-foreground">
                        {t.version} {version}
                      </p>
                    </div>
                    <Button
                      size="sm"
                      variant="outline"
                      onClick={() => void onCheckUpdate()}
                      disabled={updateStatus === "checking"}
                    >
                      {updateStatus === "checking" ? (
                        <Loader2 className="size-3.5 animate-spin" />
                      ) : (
                        <Download className="size-3.5" />
                      )}
                      {updateStatus === "checking" ? t.checkingUpdate : t.update}
                    </Button>
                  </div>
                  {updateStatus === "latest" ? (
                    <p
                      role="status"
                      aria-live="polite"
                      className="text-xs text-muted-foreground"
                    >
                      {t.upToDate} · {version}
                    </p>
                  ) : null}
                  {updateStatus === "available" && updateInfo ? (
                    <div
                      role="status"
                      aria-live="polite"
                      className="flex items-center justify-between gap-2 rounded-md bg-primary/10 px-3 py-2"
                    >
                      <span className="text-xs font-medium text-primary">
                        {t.newVersion(updateInfo.latest_version)}
                      </span>
                      <Button size="xs" variant="outline" onClick={onViewUpdate}>
                        {t.viewUpdate}
                      </Button>
                    </div>
                  ) : null}
                  {updateStatus === "error" ? (
                    <div
                      role="status"
                      aria-live="polite"
                      className="flex items-center justify-between gap-2 rounded-md bg-status-danger-bg px-3 py-2"
                    >
                      <span className="text-xs text-status-danger">
                        {t.updateFailed}: {updateError}
                      </span>
                      <Button size="xs" variant="outline" onClick={() => void onCheckUpdate()}>
                        {t.retry}
                      </Button>
                    </div>
                  ) : null}
                </div>

                <div className="py-3 last:pb-0">
                  <div className="flex items-center justify-between">
                    <button
                      type="button"
                      onClick={() => setShowPath((v) => !v)}
                      className="flex cursor-pointer items-center gap-1.5 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground"
                    >
                      {showPath ? (
                        <ChevronDown className="size-3.5" />
                      ) : (
                        <ChevronRight className="size-3.5" />
                      )}
                      <span>{t.envDiagnostics}</span>
                    </button>
                    <Button size="xs" variant="outline" onClick={() => void onRedetect()}>
                      <RefreshCw className="size-3" />
                      {t.redetect}
                    </Button>
                  </div>
                  {showPath ? (
                    <div className="mt-2.5 space-y-1.5">
                      <p className="text-xs text-subtle-foreground">{t.pathEnv}</p>
                      <pre className="max-h-24 overflow-auto rounded-md border border-border bg-background p-2.5 font-mono text-xs leading-relaxed text-muted-foreground">
                        {pathEnv || "—"}
                      </pre>
                    </div>
                  ) : null}
                </div>
              </div>
            ) : null}

            {tab === "proxy" ? (
              <div className="divide-y divide-border">
                <div
                  className={`mb-1 rounded-lg px-3.5 py-3 ${
                    running ? "bg-status-ok-bg" : "bg-status-danger-bg"
                  }`}
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <StatusDot tone={running ? "ok" : "danger"} size="sm" />
                      <span
                        className={`text-xs font-medium ${
                          running ? "text-status-ok" : "text-status-danger"
                        }`}
                      >
                        {running ? t.proxyRunning : t.proxyStopped}
                      </span>
                    </div>
                    <code className="font-mono text-xs text-foreground">
                      127.0.0.1:{proxyStatus?.port ?? config.proxy.port}
                    </code>
                  </div>
                  {proxyStatus?.error ? (
                    <p className="mt-1.5 flex items-start gap-1.5 text-xs text-status-danger">
                      <AlertTriangle className="mt-0.5 size-3.5 shrink-0" />
                      <span>{proxyStatus.error}</span>
                    </p>
                  ) : null}
                  <p className="mt-1 text-xs text-muted-foreground">
                    WSL: {wslStatusText(proxyStatus, t)}
                  </p>
                </div>

                <p className="py-3 text-xs leading-relaxed text-muted-foreground">
                  {t.proxyScopeNote}
                </p>

                <div className="space-y-2 py-3.5">
                  <Label>{t.proxyPortLabel}</Label>
                  <div className="flex items-center gap-2">
                    <Input
                      type="number"
                      min={1024}
                      max={65535}
                      value={portInput}
                      onChange={(event) => {
                        setPortInput(event.target.value);
                        setConfirmPort(false);
                      }}
                      className="h-7 w-32 font-mono text-xs"
                    />
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={proxyBusy || portInput.trim() === String(config.proxy.port)}
                      onClick={requestSavePort}
                    >
                      {t.save}
                    </Button>
                  </div>
                  <p className="text-xs text-subtle-foreground">{t.proxyPortHint}</p>
                  {confirmPort ? (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-md bg-status-warn-bg px-3 py-2 text-xs text-status-warn">
                      <span>{t.proxyPortConfirm}</span>
                      <div className="flex items-center gap-1.5">
                        <Button
                          size="xs"
                          variant="outline"
                          onClick={() => setConfirmPort(false)}
                        >
                          {t.cancel}
                        </Button>
                        <Button
                          size="xs"
                          disabled={proxyBusy}
                          onClick={() => void applySavePort()}
                        >
                          {t.save}
                        </Button>
                      </div>
                    </div>
                  ) : null}
                </div>

                <div className="space-y-2 py-3.5">
                  <Label>{t.proxyTokenLabel}</Label>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <code className="min-w-0 flex-1 truncate rounded-md border border-border bg-background px-2.5 py-1.5 font-mono text-xs text-foreground">
                      {showToken ? config.proxy.token : maskToken(config.proxy.token)}
                    </code>
                    <Button
                      size="icon-sm"
                      variant="outline"
                      onClick={() => setShowToken((v) => !v)}
                      aria-label={showToken ? t.hideKey : t.showKey}
                      title={showToken ? t.hideKey : t.showKey}
                    >
                      {showToken ? <EyeOff className="size-3.5" /> : <Eye className="size-3.5" />}
                    </Button>
                    <Button
                      size="sm"
                      variant="outline"
                      onClick={() => void copyToken()}
                    >
                      {copiedToken ? (
                        <Check className="size-3.5 text-status-ok" />
                      ) : (
                        <Copy className="size-3.5" />
                      )}
                      {copiedToken ? t.copied : t.copyToken}
                    </Button>
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={proxyBusy}
                      onClick={() => setConfirmResetToken(true)}
                      className="text-status-warn hover:bg-status-warn-bg hover:text-status-warn"
                    >
                      <RotateCcw className="size-3.5" />
                      {t.resetToken}
                    </Button>
                  </div>
                  <p className="text-xs text-subtle-foreground">{t.proxyTokenHint}</p>
                  {confirmResetToken ? (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-md bg-status-warn-bg px-3 py-2 text-xs text-status-warn">
                      <span>{t.resetTokenConfirm}</span>
                      <div className="flex items-center gap-1.5">
                        <Button
                          size="xs"
                          variant="outline"
                          onClick={() => setConfirmResetToken(false)}
                        >
                          {t.cancel}
                        </Button>
                        <Button
                          size="xs"
                          variant="destructive"
                          disabled={proxyBusy}
                          onClick={() => void applyResetToken()}
                        >
                          {t.resetToken}
                        </Button>
                      </div>
                    </div>
                  ) : null}
                </div>

                <div className="space-y-2 py-3.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[13px] font-medium text-foreground">
                      {t.wslBridgeTitle}
                    </span>
                    <Button
                      size="xs"
                      variant="outline"
                      disabled={reprobing}
                      onClick={() => void reprobe()}
                    >
                      {reprobing ? (
                        <Loader2 className="size-3 animate-spin" />
                      ) : (
                        <RefreshCw className="size-3" />
                      )}
                      {t.wslBridgeReprobe}
                    </Button>
                  </div>
                  <label className="flex cursor-pointer items-start gap-2.5">
                    <input
                      type="checkbox"
                      checked={config.proxy.auto_start_wsl_bridge}
                      onChange={(event) => void onToggleWslBridge(event.target.checked)}
                      className="mt-0.5 size-3.5 rounded accent-primary"
                    />
                    <span className="space-y-0.5">
                      <span className="block text-xs font-medium text-foreground">
                        {t.wslBridgeAutoLabel}
                      </span>
                      <span className="block text-xs leading-relaxed text-muted-foreground">
                        {t.wslBridgeAutoHint}
                      </span>
                    </span>
                  </label>
                </div>

                <label className="flex cursor-pointer items-start gap-2.5 py-3.5 last:pb-0">
                  <input
                    type="checkbox"
                    checked={autostartEnabled}
                    onChange={(event) => void onToggleAutostart(event.target.checked)}
                    className="mt-0.5 size-3.5 rounded accent-primary"
                  />
                  <span className="space-y-0.5">
                    <span className="block text-[13px] font-medium text-foreground">
                      {t.autostartLabel}
                    </span>
                    <span className="block text-xs leading-relaxed text-muted-foreground">
                      {t.autostartHint}
                    </span>
                  </span>
                </label>

                {proxyNotice ? (
                  <div className="pt-3">
                    <p
                      role="status"
                      aria-live="polite"
                      className={`rounded-md px-3 py-2 text-xs font-medium ${
                        proxyNotice.kind === "success"
                          ? "bg-status-ok-bg text-status-ok"
                          : "bg-status-danger-bg text-status-danger"
                      }`}
                    >
                      {proxyNotice.text}
                    </p>
                  </div>
                ) : null}
              </div>
            ) : null}

            {tab === "sync" ? (
              <div className="space-y-3.5">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[13px] font-medium text-foreground">
                    {t.syncTitle}
                  </span>
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() => openExternal(GITHUB_TOKEN_URL)}
                  >
                    <ExternalLink className="size-3" />
                    {t.createToken}
                  </Button>
                </div>
                <p className="text-xs leading-relaxed text-muted-foreground">
                  {t.syncHint}
                </p>

                <div className="flex items-start gap-2 rounded-md bg-primary/10 px-3 py-2 text-xs leading-relaxed text-primary">
                  <ShieldAlert className="mt-0.5 size-3.5 shrink-0" />
                  <span>{t.syncPrivacyNote}</span>
                </div>

                <div className="space-y-1.5">
                  <Label>{t.gistTokenLabel}</Label>
                  <Input
                    value={sync.gist_token}
                    onChange={(event) => updateSync({ gist_token: event.target.value })}
                    placeholder="ghp_..."
                    type="password"
                    className="font-mono text-xs"
                  />
                </div>

                <div className="space-y-1.5">
                  <div className="flex items-center justify-between">
                    <Label>{t.gistIdLabel}</Label>
                    {gistUrl ? (
                      <button
                        type="button"
                        onClick={() => openExternal(gistUrl)}
                        className="flex cursor-pointer items-center gap-1 text-xs font-medium text-primary hover:underline"
                      >
                        {t.openGist}
                        <ExternalLink className="size-3" />
                      </button>
                    ) : null}
                  </div>
                  <Input
                    value={sync.gist_id}
                    onChange={(event) => updateSync({ gist_id: event.target.value })}
                    placeholder="gist_id"
                    className="font-mono text-xs"
                  />
                </div>

                <div className="space-y-1.5">
                  <Label>{t.secretKey}</Label>
                  <Input
                    value={sync.secret_key ?? ""}
                    onChange={(event) => updateSync({ secret_key: event.target.value })}
                    placeholder={t.secretKeyOptional}
                    type="password"
                    className="font-mono text-xs"
                  />
                </div>

                <div className="flex flex-wrap items-center gap-1.5 border-t border-border pt-3">
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => void test()}
                    disabled={testing}
                  >
                    {testing ? (
                      <Loader2 className="size-3.5 animate-spin" />
                    ) : (
                      <RefreshCw className="size-3.5" />
                    )}
                    {t.testConnection}
                  </Button>
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => void runSync("push")}
                    disabled={Boolean(syncing)}
                  >
                    {syncing === "push" ? (
                      <Loader2 className="size-3.5 animate-spin" />
                    ) : (
                      <ArrowUpFromLine className="size-3.5" />
                    )}
                    {t.push}
                  </Button>
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => setConfirmPull(true)}
                    disabled={Boolean(syncing)}
                  >
                    {syncing === "pull" ? (
                      <Loader2 className="size-3.5 animate-spin" />
                    ) : (
                      <ArrowDownToLine className="size-3.5" />
                    )}
                    {t.pull}
                  </Button>
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => void runSync("merge")}
                    disabled={Boolean(syncing)}
                  >
                    {syncing === "merge" ? (
                      <Loader2 className="size-3.5 animate-spin" />
                    ) : (
                      <RefreshCw className="size-3.5" />
                    )}
                    {t.merge}
                  </Button>
                </div>

                {confirmPull ? (
                  <div className="flex flex-wrap items-center justify-between gap-2 rounded-md bg-status-warn-bg px-3 py-2 text-xs text-status-warn">
                    <span>覆盖拉取会替换本地全部中转站与路由（保留本机代理与接入状态），确认继续？</span>
                    <div className="flex items-center gap-1.5">
                      <Button
                        size="xs"
                        variant="outline"
                        onClick={() => setConfirmPull(false)}
                      >
                        {t.cancel}
                      </Button>
                      <Button
                        size="xs"
                        variant="destructive"
                        disabled={Boolean(syncing)}
                        onClick={() => void runSync("pull")}
                      >
                        {t.pull}
                      </Button>
                    </div>
                  </div>
                ) : null}

                {syncNotice ? (
                  <p
                    role="status"
                    aria-live="polite"
                    className={`rounded-md px-3 py-2 text-xs font-medium ${
                      syncNotice.kind === "success"
                        ? "bg-status-ok-bg text-status-ok"
                        : "bg-status-danger-bg text-status-danger"
                    }`}
                  >
                    {syncNotice.text}
                  </p>
                ) : null}
                {sync.last_synced_at ? (
                  <p className="text-xs text-subtle-foreground">
                    {t.lastSynced}: {new Date(sync.last_synced_at).toLocaleString()}
                  </p>
                ) : null}
              </div>
            ) : null}
          </div>
        </div>

        <DialogFooter>
          <Button variant="ghost" size="sm" onClick={onClose} disabled={saving}>
            {t.close}
          </Button>
          {tab === "sync" ? (
            <Button size="sm" onClick={() => void saveSync()} disabled={saving}>
              {saving ? <Loader2 className="size-3.5 animate-spin" /> : null}
              {saving ? t.saving : t.save}
            </Button>
          ) : null}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
