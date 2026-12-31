import { useEffect, useRef } from "react";
import { Bot, Moon, Plus, RefreshCw, Search, Server, Settings2, Sun, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import type { Messages } from "@/lib/i18n";
import type { ProxyStatusSnapshot } from "@/lib/types";
import { DEFAULT_PROXY_PORT } from "@/lib/types";
import { WindowControls, WindowsWindowControls, isMac } from "./WindowControls";

export type Section = "suppliers" | "agents";

interface HeaderProps {
  section: Section;
  onSection: (section: Section) => void;
  search: string;
  onSearch: (value: string) => void;
  onAdd: () => void;
  addLabel: string;
  onRedetect: () => void;
  onSettings: () => void;
  onOpenProxySettings: () => void;
  proxyStatus: ProxyStatusSnapshot | null;
  theme: "light" | "dark";
  onToggleTheme: () => void;
  t: Messages;
}

const sections: { key: Section; icon: typeof Server; label: (t: Messages) => string }[] = [
  { key: "suppliers", icon: Server, label: (t) => t.sectionSuppliers },
  { key: "agents", icon: Bot, label: (t) => t.sectionAgents },
];

function wslLabel(status: ProxyStatusSnapshot | null, t: Messages): string | null {
  if (!status) return null;
  switch (status.wsl_bridge.kind) {
    case "direct_mirrored":
      return t.wslMirrored;
    case "bridged":
      return t.wslBridged(status.wsl_bridge.distro);
    case "unavailable":
      return `${t.wslUnavailable}: ${status.wsl_bridge.reason}`;
    default:
      return null;
  }
}

export function Header({
  section,
  onSection,
  search,
  onSearch,
  onAdd,
  addLabel,
  onRedetect,
  onSettings,
  onOpenProxySettings,
  proxyStatus,
  theme,
  onToggleTheme,
  t,
}: HeaderProps) {
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const focusSearch = (event: KeyboardEvent) => {
      if (!(event.metaKey || event.ctrlKey) || event.key.toLowerCase() !== "f") return;
      event.preventDefault();
      searchRef.current?.focus();
      searchRef.current?.select();
    };
    window.addEventListener("keydown", focusSearch);
    return () => window.removeEventListener("keydown", focusSearch);
  }, []);

  const placeholder =
    section === "suppliers"
      ? t.searchSuppliersPlaceholder
      : t.searchBindingsPlaceholder;

  const running = proxyStatus?.running ?? false;
  const port = proxyStatus?.port ?? DEFAULT_PROXY_PORT;
  const wslNote = wslLabel(proxyStatus, t);
  const statusDetail = running
    ? `127.0.0.1:${port}${wslNote ? ` · ${wslNote}` : ""}`
    : (proxyStatus?.error ?? `${t.proxyStopped} · :${port}`);

  return (
    <header
      data-tauri-drag-region
      className="sticky top-0 z-40 grid w-full grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-3 border-b border-border bg-card/95 px-5 py-2.5 backdrop-blur-md"
    >
      <div data-tauri-drag-region className="flex min-w-0 items-center justify-start gap-3">
        <WindowControls />
        <div data-tauri-drag-region className="flex shrink-0 select-none items-center gap-2">
          <div className="relative flex size-7 items-center justify-center overflow-hidden rounded-lg border border-border bg-card shadow-xs">
            <img src="/logo.png" alt="CXC" className="size-full object-cover" />
          </div>
          <h1 className="font-mono text-sm font-black leading-none tracking-tight text-foreground">
            CXC
          </h1>
        </div>

        <div className="flex h-8 items-center rounded-lg border border-border bg-muted/70 p-0.5">
          {sections.map(({ key, icon: Icon, label }) => (
            <button
              key={key}
              onClick={() => onSection(key)}
              className={`flex h-full items-center gap-1.5 rounded-md px-3 text-xs font-semibold transition-colors duration-150 ${
                section === key
                  ? "bg-card text-foreground shadow-xs"
                  : "text-muted-foreground hover:text-foreground"
              }`}
            >
              <Icon className="size-3.5" />
              {label(t)}
            </button>
          ))}
        </div>
      </div>

      <div className="group relative w-52 transition-[width] duration-200 focus-within:w-64 sm:w-60">
        <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground/70 transition-colors group-focus-within:text-primary" />
        <Input
          ref={searchRef}
          value={search}
          onChange={(event) => onSearch(event.target.value)}
          placeholder={placeholder}
          aria-label={t.searchPlaceholder}
          className="h-8 w-full rounded-md border border-border bg-muted/50 pl-8 pr-14 text-xs shadow-none transition-colors placeholder:text-muted-foreground/65 focus:border-primary focus:bg-background focus-visible:ring-0"
        />
        {search ? (
          <button
            type="button"
            onClick={() => {
              onSearch("");
              searchRef.current?.focus();
            }}
            aria-label={t.clearSearch}
            title={t.clearSearch}
            className="absolute right-2 top-1/2 flex size-5 -translate-y-1/2 items-center justify-center rounded text-muted-foreground hover:bg-muted hover:text-foreground"
          >
            <X className="size-3" />
          </button>
        ) : (
          <div className="pointer-events-none absolute right-2 top-1/2 flex -translate-y-1/2 items-center transition-opacity group-focus-within:opacity-0">
            <kbd className="hidden h-5 select-none items-center gap-0.5 rounded border border-border bg-card px-1.5 font-mono text-[10px] font-medium text-muted-foreground sm:inline-flex">
              {isMac ? "⌘F" : "Ctrl F"}
            </kbd>
          </div>
        )}
      </div>

      <div data-tauri-drag-region className="flex min-w-0 items-center justify-end gap-1.5">
        <TooltipProvider delayDuration={150}>
          <Tooltip>
            <TooltipTrigger asChild>
              <button
                type="button"
                onClick={onOpenProxySettings}
                aria-label={statusDetail}
                className={`inline-flex h-8 shrink-0 items-center gap-1.5 rounded-md border px-2 font-mono text-[11px] font-semibold transition-colors ${
                  running
                    ? "border-emerald-200 bg-emerald-50 text-emerald-700 hover:bg-emerald-100/80 dark:border-emerald-500/30 dark:bg-emerald-500/15 dark:text-emerald-300 dark:hover:bg-emerald-500/25"
                    : "border-red-200 bg-red-50 text-red-700 hover:bg-red-100/80 dark:border-red-500/30 dark:bg-red-500/15 dark:text-red-300 dark:hover:bg-red-500/25"
                }`}
              >
                <span
                  className={`size-2 rounded-full ${
                    running ? "bg-emerald-500" : "bg-red-500"
                  }`}
                />
                <span>:{port}</span>
              </button>
            </TooltipTrigger>
            <TooltipContent side="bottom" align="end" className="max-w-xs">
              <p className="font-semibold">
                {running ? t.proxyRunning : t.proxyStopped}
              </p>
              <p className="mt-0.5 font-mono text-[11px] opacity-85">{statusDetail}</p>
            </TooltipContent>
          </Tooltip>
        </TooltipProvider>

        {section === "suppliers" ? (
          <Button
            onClick={onAdd}
            size="sm"
            className="h-8 shrink-0 gap-1.5 rounded-md bg-primary px-2.5 text-xs font-semibold text-primary-foreground shadow-xs hover:bg-primary/90"
            title={addLabel}
          >
            <Plus className="size-3.5" />
            <span className="hidden lg:inline">{addLabel}</span>
          </Button>
        ) : (
          <Button
            variant="outline"
            size="icon"
            onClick={onRedetect}
            className="size-8 shrink-0 border-border bg-card text-muted-foreground hover:text-foreground"
            title={t.redetect}
            aria-label={t.redetect}
          >
            <RefreshCw className="size-3.5" />
          </Button>
        )}

        <Button
          variant="outline"
          size="icon"
          onClick={onToggleTheme}
          className="size-8 shrink-0 border-border bg-card text-muted-foreground hover:text-foreground"
          title={theme === "dark" ? t.themeLight : t.themeDark}
          aria-label={theme === "dark" ? t.themeLight : t.themeDark}
        >
          {theme === "dark" ? <Sun className="size-4" /> : <Moon className="size-4" />}
        </Button>
        <Button
          variant="outline"
          size="icon"
          onClick={onSettings}
          className="size-8 shrink-0 border-border bg-card text-muted-foreground hover:text-foreground"
          title={t.settingsTitle}
          aria-label={t.settingsTitle}
        >
          <Settings2 className="size-4" />
        </Button>
        <WindowsWindowControls />
      </div>
    </header>
  );
}
