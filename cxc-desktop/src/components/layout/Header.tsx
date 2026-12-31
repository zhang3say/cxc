import { useEffect, useRef } from "react";
import { Bot, Moon, RefreshCw, Search, Server, Settings2, Sun, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { StatusDot } from "@/components/ui/status-dot";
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
  onRedetect: () => void;
  onSettings: () => void;
  onOpenProxySettings: () => void;
  proxyStatus: ProxyStatusSnapshot | null;
  theme: "light" | "dark";
  onToggleTheme: () => void;
  t: Messages;
}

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
      const openDialog = document.querySelector('[role="dialog"]');
      if (openDialog) {
        const dialogSearch = openDialog.querySelector<HTMLInputElement>(
          "[data-dialog-search]",
        );
        if (dialogSearch) {
          event.preventDefault();
          dialogSearch.focus();
          dialogSearch.select();
        }
        return;
      }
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
      className="sticky top-0 z-40 grid h-11 w-full shrink-0 grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-3 border-b border-border bg-card px-3.5"
    >
      <div data-tauri-drag-region className="flex min-w-0 items-center justify-start gap-3">
        <WindowControls />
        <div data-tauri-drag-region className="flex shrink-0 select-none items-center gap-2">
          <div className="relative flex size-6 items-center justify-center overflow-hidden rounded-md border border-border bg-card">
            <img src="/logo.png" alt="CXC" className="size-full object-cover" />
          </div>
          <h1 className="font-mono text-[13px] font-bold leading-none tracking-tight text-foreground">
            CXC
          </h1>
        </div>

        <SegmentedControl<Section>
          value={section}
          onChange={onSection}
          size="sm"
          ariaLabel={t.appName}
          options={[
            {
              value: "agents",
              label: t.sectionAgents,
              icon: <Bot className="size-3.5" />,
            },
            {
              value: "suppliers",
              label: t.sectionSuppliers,
              icon: <Server className="size-3.5" />,
            },
          ]}
        />
      </div>

      <div className="group relative w-56 transition-[width] duration-150 focus-within:w-72 sm:w-64">
        <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-subtle-foreground transition-colors duration-150 group-focus-within:text-primary" />
        <Input
          id="cxc-global-search"
          ref={searchRef}
          value={search}
          onChange={(event) => onSearch(event.target.value)}
          placeholder={placeholder}
          aria-label={t.searchPlaceholder}
          className="h-7 w-full pl-8 pr-14 text-xs"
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
            className="absolute right-1.5 top-1/2 flex size-5 -translate-y-1/2 items-center justify-center rounded text-subtle-foreground transition-colors hover:bg-accent hover:text-foreground"
          >
            <X className="size-3" />
          </button>
        ) : (
          <div className="pointer-events-none absolute right-2 top-1/2 flex -translate-y-1/2 items-center transition-opacity duration-150 group-focus-within:opacity-0">
            <kbd className="hidden select-none items-center font-mono text-xs text-subtle-foreground sm:inline-flex">
              {isMac ? "⌘F" : "Ctrl F"}
            </kbd>
          </div>
        )}
      </div>

      <div data-tauri-drag-region className="flex min-w-0 items-center justify-end gap-1">
        <TooltipProvider delayDuration={150}>
          <Tooltip>
            <TooltipTrigger asChild>
              <button
                type="button"
                onClick={onOpenProxySettings}
                aria-label={statusDetail}
                className={`inline-flex h-7 shrink-0 cursor-pointer items-center gap-1.5 rounded-md px-2 font-mono text-xs font-medium transition-opacity duration-150 hover:opacity-85 ${
                  running
                    ? "bg-status-ok-bg text-status-ok"
                    : "bg-status-danger-bg text-status-danger"
                }`}
              >
                <StatusDot tone={running ? "ok" : "danger"} size="sm" />
                <span>:{port}</span>
              </button>
            </TooltipTrigger>
            <TooltipContent
              side="bottom"
              align="end"
              sideOffset={8}
              hideArrow
              className="w-72 max-w-none space-y-1.5 rounded-lg border border-border-strong bg-popover p-3 text-left text-popover-foreground shadow-lg"
            >
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs font-semibold text-foreground">
                  {running ? t.proxyRunning : t.proxyStopped}
                </span>
                <span className="font-mono text-xs text-subtle-foreground">
                  :{port}
                </span>
              </div>
              <p className="font-mono text-xs text-muted-foreground">{statusDetail}</p>
              <p className="border-t border-border pt-1.5 text-xs leading-relaxed text-subtle-foreground">
                {t.proxyScopeNote}
              </p>
            </TooltipContent>
          </Tooltip>
        </TooltipProvider>

        <Button
          variant="ghost"
          size="icon-sm"
          onClick={onRedetect}
          title={t.redetect}
          aria-label={t.redetect}
        >
          <RefreshCw className="size-3.5" />
        </Button>

        <Button
          variant="ghost"
          size="icon-sm"
          onClick={onToggleTheme}
          title={theme === "dark" ? t.themeLight : t.themeDark}
          aria-label={theme === "dark" ? t.themeLight : t.themeDark}
        >
          {theme === "dark" ? <Sun className="size-3.5" /> : <Moon className="size-3.5" />}
        </Button>

        <Button
          variant="ghost"
          size="icon-sm"
          onClick={onSettings}
          title={t.settingsTitle}
          aria-label={t.settingsTitle}
        >
          <Settings2 className="size-3.5" />
        </Button>

        <WindowsWindowControls />
      </div>
    </header>
  );
}
