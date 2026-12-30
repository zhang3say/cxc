import { useEffect, useState } from "react";
import {
  ArrowDownToLine,
  ArrowUpFromLine,
  ChevronDown,
  ChevronRight,
  Cloud,
  Download,
  ExternalLink,
  FolderCog,
  Loader2,
  Moon,
  RefreshCw,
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
  CustomDirs,
  DetectedAgent,
  Env,
  SyncConfig,
  UpdateInfo,
  UpdateStatus,
} from "@/lib/types";
import { AGENT_KINDS, AGENT_LABELS, ENV_LABELS, defaultDirHint, emptyDirs } from "@/lib/types";

const GITHUB_TOKEN_URL =
  "https://github.com/settings/tokens/new?scopes=gist&description=CXC%20Config%20Sync";

function openExternal(url: string) {
  if (isTauri) {
    void openUrl(url);
  } else {
    window.open(url, "_blank", "noopener,noreferrer");
  }
}

type SettingsTab = "envs" | "sync" | "general";

interface SettingsDialogProps {
  open: boolean;
  config: Config;
  detected: DetectedAgent[];
  envs: Env[];
  t: Messages;
  lang: Lang;
  onLang: (lang: Lang) => void;
  theme: "light" | "dark";
  onTheme: (theme: "light" | "dark") => void;
  onClose: () => void;
  onSave: (customDirs: CustomDirs) => Promise<void>;
  onSyncSave: (sync: SyncConfig) => Promise<void>;
  onTestGist: (token: string, gistId: string) => Promise<string>;
  onSyncAction: (action: "push" | "pull" | "merge") => Promise<void>;
  version: string;
  updateStatus: UpdateStatus;
  updateInfo: UpdateInfo | null;
  updateError: string | null;
  onCheckUpdate: () => Promise<void>;
  onViewUpdate: () => void;
  pathEnv: string;
  onRedetect: () => Promise<void>;
}

export function SettingsDialog({
  open,
  config,
  detected,
  envs,
  t,
  lang,
  onLang,
  theme,
  onTheme,
  onClose,
  onSave,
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
  const [tab, setTab] = useState<SettingsTab>("envs");
  const [dirs, setDirs] = useState<CustomDirs>(config.custom_dirs ?? emptyDirs());
  const [sync, setSync] = useState<SyncConfig>(
    config.sync ?? { gist_token: "", gist_id: "" },
  );
  const [showPath, setShowPath] = useState(false);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [syncing, setSyncing] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [syncNotice, setSyncNotice] = useState<{
    kind: "success" | "error";
    text: string;
  } | null>(null);

  useEffect(() => {
    if (!open) return;
    setDirs(config.custom_dirs ?? emptyDirs());
    setSync(config.sync ?? { gist_token: "", gist_id: "" });
    setMessage(null);
    setError(null);
    setSyncNotice(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const updateSync = (patch: Partial<SyncConfig>) => {
    setSync((current) => ({ ...current, ...patch }));
    setSyncNotice(null);
  };

  const visibleEnvs = envs.length ? envs : (["wsl"] as Env[]);

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      await onSave(dirs);
      await onSyncSave(sync);
      setMessage(t.settingsSaved);
    } catch (saveError) {
      setError(errorText(saveError));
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
    setSyncNotice(null);
    try {
      await onSyncSave(sync);
      await onSyncAction(action);
      setSync((current) => ({
        ...current,
        last_synced_at: new Date().toISOString(),
      }));
      setSyncNotice({ kind: "success", text: t.syncDone });
    } catch (syncError) {
      setSyncNotice({ kind: "error", text: errorText(syncError) });
    } finally {
      setSyncing(null);
    }
  };

  const gistId = sync.gist_id.trim();
  const gistUrl = /^https?:\/\//.test(gistId)
    ? gistId
    : `https://gist.github.com/${gistId}`;

  const tabs: { id: SettingsTab; icon: typeof FolderCog; label: string }[] = [
    { id: "envs", icon: FolderCog, label: t.tabEnvsAndDirs },
    { id: "sync", icon: Cloud, label: t.tabSync },
    { id: "general", icon: SlidersHorizontal, label: t.tabGeneral },
  ];

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="flex max-h-[88vh] flex-col gap-0 overflow-hidden rounded-2xl border-border bg-card p-0 shadow-2xl sm:max-w-2xl">
        <DialogHeader className="shrink-0 border-b border-border px-6 py-4">
          <DialogTitle className="text-base font-bold tracking-tight">
            {t.settingsTitle}
          </DialogTitle>
          <DialogDescription className="text-xs text-muted-foreground">
            {t.customDirsDesc}
          </DialogDescription>
        </DialogHeader>

        <div className="flex min-h-0 flex-1 flex-col sm:flex-row">
          <nav className="flex shrink-0 gap-1 border-b border-border bg-muted/30 p-2 sm:w-44 sm:flex-col sm:border-b-0 sm:border-r">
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
            {tab === "envs" ? (
              <div className="space-y-4">
                <div className="flex items-center justify-between">
                  <Label className="text-xs font-bold text-foreground">
                    {t.customDirs}
                  </Label>
                  <Button size="xs" variant="outline" onClick={() => void onRedetect()}>
                    <RefreshCw className="size-3" />
                    {t.redetect}
                  </Button>
                </div>

                <div className="space-y-3">
                  {AGENT_KINDS.map((kind) => (
                    <div
                      key={kind}
                      className="space-y-2 rounded-lg border border-border bg-muted/25 p-3"
                    >
                      <span className="text-xs font-semibold text-foreground">
                        {AGENT_LABELS[kind]}
                      </span>
                      <div className="space-y-2">
                        {visibleEnvs.map((env) => {
                          const det = detected.find(
                            (item) => item.kind === kind && item.env === env,
                          );
                          return (
                            <div key={env} className="space-y-1">
                              <div className="flex items-center justify-between gap-2 text-[11px]">
                                <span className="font-semibold uppercase tracking-wide text-muted-foreground">
                                  {ENV_LABELS[env]}
                                </span>
                                {det ? (
                                  <span className="truncate font-mono text-[10px] text-muted-foreground">
                                    {det.config_source === "custom"
                                      ? t.sourceCustom
                                      : det.config_source === "env_var"
                                        ? det.config_source_detail ?? t.sourceEnvVar
                                        : t.sourceDefault}
                                    {det.version ? ` · ${det.version}` : ""}
                                  </span>
                                ) : null}
                              </div>
                              <Input
                                value={dirs[kind]?.[env] ?? ""}
                                onChange={(event) =>
                                  setDirs((current) => ({
                                    ...current,
                                    [kind]: {
                                      ...current[kind],
                                      [env]: event.target.value,
                                    },
                                  }))
                                }
                                placeholder={defaultDirHint(kind, env)}
                                className="h-8 rounded-md border-border bg-card font-mono text-[11px]"
                              />
                            </div>
                          );
                        })}
                      </div>
                    </div>
                  ))}
                </div>

                <div className="rounded-lg border border-border">
                  <button
                    type="button"
                    onClick={() => setShowPath((v) => !v)}
                    className="flex w-full items-center justify-between px-3 py-2 text-xs font-semibold text-muted-foreground hover:text-foreground"
                  >
                    <span>{t.pathEnv}</span>
                    {showPath ? (
                      <ChevronDown className="size-3.5" />
                    ) : (
                      <ChevronRight className="size-3.5" />
                    )}
                  </button>
                  {showPath ? (
                    <pre className="max-h-24 overflow-auto border-t border-border bg-muted/40 p-2.5 font-mono text-[11px] leading-relaxed text-muted-foreground">
                      {pathEnv || "—"}
                    </pre>
                  ) : null}
                </div>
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
                    {gistId ? (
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
                    onClick={() => void runSync("pull")}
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
              </div>
            ) : null}
          </div>
        </div>

        <div className="shrink-0 space-y-2 border-t border-border px-6 py-3.5">
          {message ? (
            <p className="rounded-lg border border-emerald-200 bg-emerald-50 px-3 py-1.5 text-xs font-medium text-emerald-700 dark:border-emerald-500/30 dark:bg-emerald-500/15 dark:text-emerald-300">
              {message}
            </p>
          ) : null}
          {error ? (
            <p className="rounded-lg border border-red-200 bg-red-50 px-3 py-1.5 text-xs font-medium text-red-700 dark:border-red-500/30 dark:bg-red-500/15 dark:text-red-300">
              {error}
            </p>
          ) : null}
          <DialogFooter className="mt-0 gap-2">
            <Button variant="ghost" size="sm" onClick={onClose} disabled={saving}>
              {t.close}
            </Button>
            <Button size="sm" onClick={() => void save()} disabled={saving}>
              {saving ? <Loader2 className="size-3.5 animate-spin" /> : null}
              {saving ? t.saving : t.save}
            </Button>
          </DialogFooter>
        </div>
      </DialogContent>
    </Dialog>
  );
}
