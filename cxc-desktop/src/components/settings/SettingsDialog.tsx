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
import { CxcSelect } from "@/components/ui/select";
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
      return `${t.wslUnavailable}：${status.wsl_bridge.reason}`;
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
      <DialogContent className="flex max-h-[85vh] flex-col gap-0 overflow-hidden rounded-2xl border-border bg-card p-0 shadow-2xl sm:max-w-xl">
        <DialogHeader className="shrink-0 border-b border-border px-6 py-4">
          <DialogTitle className="text-base font-bold tracking-tight">
            {t.settingsTitle}
          </DialogTitle>
          <DialogDescription className="text-xs text-muted-foreground">
            {t.settingsDesc}
          </DialogDescription>
        </DialogHeader>

        <div className="flex min-h-0 flex-1 flex-col sm:flex-row">
          <nav className="flex shrink-0 gap-1 border-b border-border bg-muted/30 p-2 sm:w-40 sm:flex-col sm:border-b-0 sm:border-r">
            {tabs.map(({ id, icon: Icon, label }) => (
              <button
                key={id}
                type="button"
                onClick={() => setTab(id)}
                className={`flex items-center gap-2 rounded-lg px-3 py-2 text-left text-xs font-semibold transition-colors ${
                  tab === id
                    ? "bg-card text-foreground shadow-xs"
                    : "text-muted-foreground hover:bg-muted hover:text-foreground"
                }`}
              >
                <Icon className="size-3.5 shrink-0" />
                <span className="truncate">{label}</span>
              </button>
            ))}
          </nav>

          <div className="min-h-0 flex-1 overflow-y-auto p-5">
            {tab === "general" ? (
              <div className="space-y-4">
                <div className="flex items-center justify-between rounded-lg border border-border bg-muted/25 px-3.5 py-3">
                  <span className="text-xs font-semibold text-foreground">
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
                      size="xs"
                    />
                  </div>
                </div>

                <div className="flex items-center justify-between rounded-lg border border-border bg-muted/25 px-3.5 py-3">
                  <span className="text-xs font-semibold text-foreground">
                    {t.theme}
                  </span>
                  <div className="flex items-center gap-1 rounded-lg border border-border bg-card p-0.5">
                    <button
                      type="button"
                      onClick={() => onTheme("light")}
                      className={`flex items-center gap-1 rounded-md px-2.5 py-1 text-xs font-medium ${
                        theme === "light"
                          ? "bg-muted text-foreground"
                          : "text-muted-foreground hover:text-foreground"
                      }`}
                    >
                      <Sun className="size-3.5" />
                      {t.themeLight}
                    </button>
                    <button
                      type="button"
                      onClick={() => onTheme("dark")}
                      className={`flex items-center gap-1 rounded-md px-2.5 py-1 text-xs font-medium ${
                        theme === "dark"
                          ? "bg-muted text-foreground"
                          : "text-muted-foreground hover:text-foreground"
                      }`}
                    >
                      <Moon className="size-3.5" />
                      {t.themeDark}
                    </button>
                  </div>
                </div>

                <div className="space-y-2.5 rounded-lg border border-border bg-muted/25 px-3.5 py-3">
                  <div className="flex items-center justify-between">
                    <div>
                      <p className="text-xs font-semibold text-foreground">{t.about}</p>
                      <p className="text-[11px] text-muted-foreground">
                        {t.version} {version}
                      </p>
                    </div>
                    <Button
                      size="xs"
                      variant="outline"
                      onClick={() => void onCheckUpdate()}
                      disabled={updateStatus === "checking"}
                    >
                      {updateStatus === "checking" ? (
                        <Loader2 className="size-3 animate-spin" />
                      ) : (
                        <Download className="size-3" />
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
                      className="flex items-center justify-between gap-2 rounded-md border border-primary/30 bg-primary/10 px-2.5 py-2"
                    >
                      <span className="text-xs font-semibold text-primary">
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
                      className="flex items-center justify-between gap-2 rounded-md border border-red-200 bg-red-50 px-2.5 py-2 dark:border-red-500/30 dark:bg-red-500/15"
                    >
                      <span className="text-xs text-red-700 dark:text-red-300">
                        {t.updateFailed}：{updateError}
                      </span>
                      <Button size="xs" variant="outline" onClick={() => void onCheckUpdate()}>
                        {t.retry}
                      </Button>
                    </div>
                  ) : null}
                </div>

                <div className="rounded-lg border border-border">
                  <div className="flex items-center justify-between px-3 py-2">
                    <button
                      type="button"
                      onClick={() => setShowPath((v) => !v)}
                      className="flex items-center gap-1.5 text-xs font-semibold text-muted-foreground hover:text-foreground"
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
                    <div className="space-y-1.5 border-t border-border bg-muted/40 p-3">
                      <p className="text-[11px] font-medium text-muted-foreground">
                        {t.pathEnv}
                      </p>
                      <pre className="max-h-24 overflow-auto rounded bg-card p-2 font-mono text-[11px] leading-relaxed text-muted-foreground">
                        {pathEnv || "—"}
                      </pre>
                    </div>
                  ) : null}
                </div>
              </div>
            ) : null}

            {tab === "proxy" ? (
              <div className="space-y-4">
                <div
                  className={`rounded-lg border px-3.5 py-3 ${
                    running
                      ? "border-emerald-200 bg-emerald-50/70 dark:border-emerald-500/30 dark:bg-emerald-500/10"
                      : "border-red-200 bg-red-50/70 dark:border-red-500/30 dark:bg-red-500/10"
                  }`}
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <span
                        className={`size-2 rounded-full ${
                          running ? "bg-emerald-500" : "bg-red-500"
                        }`}
                      />
                      <span className="text-xs font-semibold text-foreground">
                        {running ? t.proxyRunning : t.proxyStopped}
                      </span>
                    </div>
                    <code className="font-mono text-[11px] text-foreground">
                      127.0.0.1:{proxyStatus?.port ?? config.proxy.port}
                    </code>
                  </div>
                  {proxyStatus?.error ? (
                    <p className="mt-1.5 flex items-start gap-1.5 text-[11px] text-red-700 dark:text-red-300">
                      <AlertTriangle className="mt-0.5 size-3.5 shrink-0" />
                      <span>{proxyStatus.error}</span>
                    </p>
                  ) : null}
                  <p className="mt-1.5 text-[11px] text-muted-foreground">
                    WSL：{wslStatusText(proxyStatus, t)}
                  </p>
                </div>

                <div className="space-y-2 rounded-lg border border-border bg-muted/25 p-3.5">
                  <Label className="text-xs font-semibold text-foreground">
                    {t.proxyPortLabel}
                  </Label>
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
                      className="h-8 w-32 rounded-md border-border bg-card font-mono text-xs"
                    />
                    <Button
                      size="xs"
                      variant="outline"
                      disabled={proxyBusy || portInput.trim() === String(config.proxy.port)}
                      onClick={requestSavePort}
                    >
                      {t.save}
                    </Button>
                  </div>
                  <p className="text-[11px] text-muted-foreground">{t.proxyPortHint}</p>
                  {confirmPort ? (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-amber-300 bg-amber-50 px-2.5 py-2 text-[11px] text-amber-800 dark:border-amber-500/40 dark:bg-amber-500/15 dark:text-amber-200">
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

                <div className="space-y-2 rounded-lg border border-border bg-muted/25 p-3.5">
                  <Label className="text-xs font-semibold text-foreground">
                    {t.proxyTokenLabel}
                  </Label>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <code className="min-w-0 flex-1 truncate rounded-md border border-border bg-card px-2.5 py-1.5 font-mono text-[11px] text-foreground">
                      {showToken ? config.proxy.token : maskToken(config.proxy.token)}
                    </code>
                    <Button
                      size="icon-xs"
                      variant="outline"
                      onClick={() => setShowToken((v) => !v)}
                      aria-label={showToken ? t.hideKey : t.showKey}
                      title={showToken ? t.hideKey : t.showKey}
                    >
                      {showToken ? <EyeOff className="size-3" /> : <Eye className="size-3" />}
                    </Button>
                    <Button
                      size="xs"
                      variant="outline"
                      onClick={() => void copyToken()}
                    >
                      {copiedToken ? (
                        <Check className="size-3 text-emerald-600 dark:text-emerald-400" />
                      ) : (
                        <Copy className="size-3" />
                      )}
                      {copiedToken ? t.copied : t.copyToken}
                    </Button>
                    <Button
                      size="xs"
                      variant="outline"
                      disabled={proxyBusy}
                      onClick={() => setConfirmResetToken(true)}
                      className="text-amber-700 hover:bg-amber-50 dark:text-amber-300 dark:hover:bg-amber-500/15"
                    >
                      <RotateCcw className="size-3" />
                      {t.resetToken}
                    </Button>
                  </div>
                  <p className="text-[11px] text-muted-foreground">{t.proxyTokenHint}</p>
                  {confirmResetToken ? (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-amber-300 bg-amber-50 px-2.5 py-2 text-[11px] text-amber-800 dark:border-amber-500/40 dark:bg-amber-500/15 dark:text-amber-200">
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

                <div className="space-y-2.5 rounded-lg border border-border bg-muted/25 p-3.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-foreground">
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
                      className="mt-0.5 size-4 rounded border-border accent-primary"
                    />
                    <span className="space-y-0.5">
                      <span className="block text-xs font-medium text-foreground">
                        {t.wslBridgeAutoLabel}
                      </span>
                      <span className="block text-[11px] leading-relaxed text-muted-foreground">
                        {t.wslBridgeAutoHint}
                      </span>
                    </span>
                  </label>
                </div>

                <label className="flex cursor-pointer items-start gap-2.5 rounded-lg border border-border bg-muted/25 p-3.5">
                  <input
                    type="checkbox"
                    checked={autostartEnabled}
                    onChange={(event) => void onToggleAutostart(event.target.checked)}
                    className="mt-0.5 size-4 rounded border-border accent-primary"
                  />
                  <span className="space-y-0.5">
                    <span className="block text-xs font-semibold text-foreground">
                      {t.autostartLabel}
                    </span>
                    <span className="block text-[11px] leading-relaxed text-muted-foreground">
                      {t.autostartHint}
                    </span>
                  </span>
                </label>

                {proxyNotice ? (
                  <p
                    role="status"
                    aria-live="polite"
                    className={`rounded-lg border px-3 py-2 text-xs font-medium ${
                      proxyNotice.kind === "success"
                        ? "border-emerald-200 bg-emerald-50 text-emerald-700 dark:border-emerald-500/30 dark:bg-emerald-500/15 dark:text-emerald-300"
                        : "border-red-200 bg-red-50 text-red-700 dark:border-red-500/30 dark:bg-red-500/15 dark:text-red-300"
                    }`}
                  >
                    {proxyNotice.text}
                  </p>
                ) : null}
              </div>
            ) : null}

            {tab === "sync" ? (
              <div className="space-y-3">
                <div className="flex items-center justify-between">
                  <Label className="text-xs font-bold text-foreground">
                    {t.syncTitle}
                  </Label>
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

                <div className="flex items-start gap-2 rounded-lg border border-sky-200 bg-sky-50/70 px-3 py-2 text-[11px] leading-relaxed text-sky-900 dark:border-sky-500/30 dark:bg-sky-500/10 dark:text-sky-200">
                  <ShieldAlert className="mt-0.5 size-3.5 shrink-0" />
                  <span>{t.syncPrivacyNote}</span>
                </div>

                <div className="space-y-1.5">
                  <Label className="text-xs font-medium text-muted-foreground">
                    {t.gistTokenLabel}
                  </Label>
                  <Input
                    value={sync.gist_token}
                    onChange={(event) => updateSync({ gist_token: event.target.value })}
                    placeholder="ghp_..."
                    type="password"
                    className="h-8 rounded-md border-border bg-input font-mono text-xs"
                  />
                </div>

                <div className="space-y-1.5">
                  <div className="flex items-center justify-between">
                    <Label className="text-xs font-medium text-muted-foreground">
                      {t.gistIdLabel}
                    </Label>
                    {gistUrl ? (
                      <button
                        type="button"
                        onClick={() => openExternal(gistUrl)}
                        className="flex items-center gap-1 text-xs font-medium text-primary hover:underline"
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
                    className="h-8 rounded-md border-border bg-input font-mono text-xs"
                  />
                </div>

                <div className="space-y-1.5">
                  <Label className="text-xs font-medium text-muted-foreground">
                    {t.secretKey}
                  </Label>
                  <Input
                    value={sync.secret_key ?? ""}
                    onChange={(event) => updateSync({ secret_key: event.target.value })}
                    placeholder={t.secretKeyOptional}
                    type="password"
                    className="h-8 rounded-md border-border bg-input font-mono text-xs"
                  />
                </div>

                <div className="flex flex-wrap items-center gap-1.5 pt-1">
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() => void test()}
                    disabled={testing}
                  >
                    {testing ? (
                      <Loader2 className="size-3 animate-spin" />
                    ) : (
                      <RefreshCw className="size-3" />
                    )}
                    {t.testConnection}
                  </Button>
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() => void runSync("push")}
                    disabled={Boolean(syncing)}
                  >
                    {syncing === "push" ? (
                      <Loader2 className="size-3 animate-spin" />
                    ) : (
                      <ArrowUpFromLine className="size-3" />
                    )}
                    {t.push}
                  </Button>
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() => setConfirmPull(true)}
                    disabled={Boolean(syncing)}
                  >
                    {syncing === "pull" ? (
                      <Loader2 className="size-3 animate-spin" />
                    ) : (
                      <ArrowDownToLine className="size-3" />
                    )}
                    {t.pull}
                  </Button>
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() => void runSync("merge")}
                    disabled={Boolean(syncing)}
                  >
                    {syncing === "merge" ? (
                      <Loader2 className="size-3 animate-spin" />
                    ) : (
                      <RefreshCw className="size-3" />
                    )}
                    {t.merge}
                  </Button>
                </div>

                {confirmPull ? (
                  <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-800 dark:border-amber-500/40 dark:bg-amber-500/15 dark:text-amber-200">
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
                    className={`rounded-lg border px-3 py-2 text-xs font-medium ${
                      syncNotice.kind === "success"
                        ? "border-emerald-200 bg-emerald-50 text-emerald-700 dark:border-emerald-500/30 dark:bg-emerald-500/15 dark:text-emerald-300"
                        : "border-red-200 bg-red-50 text-red-700 dark:border-red-500/30 dark:bg-red-500/15 dark:text-red-300"
                    }`}
                  >
                    {syncNotice.text}
                  </p>
                ) : null}
                {sync.last_synced_at ? (
                  <p className="text-[11px] text-muted-foreground">
                    {t.lastSynced}: {new Date(sync.last_synced_at).toLocaleString()}
                  </p>
                ) : null}
              </div>
            ) : null}
          </div>
        </div>

        <DialogFooter className="mt-0 shrink-0 gap-2 border-t border-border px-6 py-3.5">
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
