import { RefreshCw } from "lucide-react";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import type { Messages } from "@/lib/i18n";
import type { AgentUsageSnapshot, UsageGroup, UsageWindow } from "@/lib/types";

function shortGroupName(name: string): string {
  const lower = name.toLowerCase();
  if (lower.includes("gemini")) return "Gemini";
  if (lower.includes("claude") && lower.includes("gpt")) return "Claude/GPT";
  return name.replace(/\s+models?$/i, "").trim() || name;
}

function formatWindowLabel(window: UsageWindow, t: Messages): string {
  if (window.window === "weekly" || window.label === "weekly") return t.usageWeekly;
  return window.label || window.window;
}

function formatPercent(value: number): string {
  return `${Math.round(value)}%`;
}

function formatResetTime(iso?: string): string | null {
  if (!iso) return null;
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return null;
  const diffMs = date.getTime() - Date.now();
  if (diffMs <= 0) return null;
  const pad = (n: number) => String(n).padStart(2, "0");
  if (diffMs < 24 * 3600_000) {
    return `${pad(date.getHours())}:${pad(date.getMinutes())}`;
  }
  return `${date.getMonth() + 1}/${date.getDate()} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

function barFillClass(remaining: number): string {
  if (remaining < 10) return "bg-status-danger";
  if (remaining <= 30) return "bg-status-warn-dot";
  return "bg-primary";
}

function percentTextClass(remaining: number): string {
  if (remaining < 10) return "text-status-danger";
  if (remaining <= 30) return "text-status-warn";
  return "text-foreground";
}

/** 取一个模型组最有代表性的展示窗口（优先选剩余更紧缺的窗口，相等时优先 weekly）。 */
function primaryWindowOf(group: UsageGroup): UsageWindow | undefined {
  if (group.windows.length === 0) return undefined;
  return [...group.windows].sort((a, b) => {
    if (a.remaining_percent !== b.remaining_percent) {
      return a.remaining_percent - b.remaining_percent;
    }
    return a.window === "weekly" ? -1 : b.window === "weekly" ? 1 : 0;
  })[0];
}

interface CompactItem {
  key: string;
  label: string;
  remaining: number;
}

function buildCompactItems(
  snapshot: AgentUsageSnapshot,
  t: Messages,
): CompactItem[] {
  if (snapshot.groups.length > 1) {
    // 多模型组并行展示（如 Antigravity: Gemini 49% · Claude/GPT 88%）
    return snapshot.groups.flatMap((group) => {
      const win = primaryWindowOf(group);
      if (!win) return [];
      return [
        {
          key: group.name,
          label: shortGroupName(group.name),
          remaining: win.remaining_percent,
        },
      ];
    });
  }
  const single = snapshot.groups[0];
  if (!single) return [];
  // 单模型组并行展示全部窗口（如 Codex: 5h 76% · 周 38%）
  return single.windows.map((win) => ({
    key: `${single.name}:${win.window}`,
    label: formatWindowLabel(win, t),
    remaining: win.remaining_percent,
  }));
}

export function SidebarUsageLine({
  snapshot,
  t,
}: {
  snapshot: AgentUsageSnapshot | undefined;
  t: Messages;
}) {
  if (!snapshot || snapshot.availability !== "available" || snapshot.groups.length === 0) {
    return null;
  }
  const items = buildCompactItems(snapshot, t);
  if (items.length === 0) return null;

  return (
    <span className="mt-0.5 flex items-center gap-1.5 truncate font-mono text-xs tabular-nums text-subtle-foreground">
      {items.map((item, idx) => (
        <span key={item.key} className="inline-flex items-center gap-1">
          {idx > 0 ? <span className="opacity-50">·</span> : null}
          <span>{item.label}</span>
          <span
            className={
              item.remaining <= 30
                ? percentTextClass(item.remaining)
                : "text-muted-foreground"
            }
          >
            {formatPercent(item.remaining)}
          </span>
        </span>
      ))}
    </span>
  );
}

export function HeaderUsageBar({
  snapshot,
  loading,
  t,
  onRefresh,
}: {
  snapshot: AgentUsageSnapshot | undefined;
  loading: boolean;
  t: Messages;
  onRefresh: () => void;
}) {
  if (!snapshot || snapshot.availability !== "available" || snapshot.groups.length === 0) {
    return null;
  }

  const items = buildCompactItems(snapshot, t);
  if (items.length === 0) return null;

  return (
    <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
      <Tooltip>
        <TooltipTrigger asChild>
          <div className="inline-flex cursor-default flex-wrap items-center gap-x-3 gap-y-1">
            <span className="text-subtle-foreground">
              {t.usageTitle}
              {snapshot.plan ? ` (${snapshot.plan})` : ""}
            </span>
            {items.map((item) => (
              <span
                key={item.key}
                className="inline-flex items-center gap-1.5 font-mono tabular-nums"
              >
                <span className="text-muted-foreground">{item.label}</span>
                <span className="h-1.5 w-10 overflow-hidden rounded-full bg-muted">
                  <span
                    className={`block h-full rounded-full transition-[width] duration-200 ${barFillClass(item.remaining)}`}
                    style={{ width: `${Math.max(0, Math.min(100, item.remaining))}%` }}
                  />
                </span>
                <span className={`font-medium ${percentTextClass(item.remaining)}`}>
                  {formatPercent(item.remaining)}
                </span>
              </span>
            ))}
          </div>
        </TooltipTrigger>
        <TooltipContent side="bottom" align="start" className="max-w-xs space-y-2 p-3">
          <div className="flex items-center justify-between gap-4">
            <span className="font-semibold">{t.usageTitle}</span>
            {snapshot.plan ? (
              <span className="font-mono text-xs opacity-75">{snapshot.plan}</span>
            ) : null}
          </div>
          <div className="space-y-1.5">
            {snapshot.groups.map((group) => (
              <div key={group.name} className="space-y-0.5">
                {snapshot.groups.length > 1 ? (
                  <div className="text-xs font-medium opacity-90">{group.name}</div>
                ) : null}
                {group.windows.map((win) => {
                  const reset = formatResetTime(win.resets_at);
                  return (
                    <div
                      key={`${group.name}:${win.window}`}
                      className="flex items-center justify-between gap-4 font-mono text-xs tabular-nums"
                    >
                      <span className="opacity-80">
                        {formatWindowLabel(win, t)} {t.usageRemaining}{" "}
                        <strong>{formatPercent(win.remaining_percent)}</strong>
                      </span>
                      {reset ? (
                        <span className="opacity-65">
                          {t.usageResetAt} {reset}
                        </span>
                      ) : null}
                    </div>
                  );
                })}
              </div>
            ))}
          </div>
        </TooltipContent>
      </Tooltip>

      <button
        type="button"
        disabled={loading}
        onClick={onRefresh}
        title={t.usageRefresh}
        aria-label={t.usageRefresh}
        className="inline-flex size-5 cursor-pointer items-center justify-center rounded text-subtle-foreground transition-colors duration-150 hover:bg-accent hover:text-foreground disabled:pointer-events-none disabled:opacity-45"
      >
        <RefreshCw className={`size-3 ${loading ? "animate-spin" : ""}`} />
      </button>
    </div>
  );
}
