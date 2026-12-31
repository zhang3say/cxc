import { useEffect, useMemo, useRef, useState } from "react";
import type { PointerEvent as ReactPointerEvent } from "react";
import {
  AlertTriangle,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  Eye,
  FileCode2,
  GripVertical,
  MoreHorizontal,
  PanelLeftClose,
  PanelLeftOpen,
  Plug,
  Plus,
  RefreshCw,
  SlidersHorizontal,
  Unplug,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { StatusDot, type StatusTone } from "@/components/ui/status-dot";
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { api } from "@/lib/api";
import type { Messages } from "@/lib/i18n";
import type {
  AgentConfig,
  AgentConfigInput,
  AgentKind,
  AgentUsageSnapshot,
  ApplyPreview,
  Config,
  DetectedAgent,
  Env,
  EnvInfo,
  ModelTestResult,
  Protocol,
  ReasoningProbeReport,
  SupplierBinding,
  SupplierBindingInput,
} from "@/lib/types";
import {
  AGENT_KINDS,
  AGENT_LABELS,
  agentProxyUrl,
  defaultAlias,
  defaultBinding,
  defaultRouteAlias,
  expandSlotRoutes,
  slotOf,
  supportsOfficialUsage,
  usageCacheKey,
} from "@/lib/types";
import { ActiveRouteRow } from "./ActiveRouteRow";
import { AgentMark } from "./AgentMark";
import { BindingDialog, type BindingPrefill } from "./BindingDialog";
import { ModelPickerDialog } from "./ModelPickerDialog";
import { HeaderUsageBar, SidebarUsageLine } from "./UsageBar";

interface AgentPageProps {
  config: Config;
  detected: DetectedAgent[];
  envInfos: EnvInfo[];
  agent: AgentKind;
  env: Env;
  search: string;
  onSelect: (agent: AgentKind, env: Env) => void;
  t: Messages;
  busy: boolean;
  onAdd: (input: AgentConfigInput, setDefault: boolean) => Promise<void>;
  onEdit: (id: string, input: AgentConfigInput) => Promise<void>;
  onDelete: (binding: AgentConfig) => Promise<void>;
  onSetDefault: (binding: AgentConfig) => Promise<void>;
  onSetDefaultAlias: (alias: string) => Promise<void>;
  onToggleEnabled: (binding: AgentConfig) => Promise<void>;
  onAddSupplierBinding: (input: SupplierBindingInput) => Promise<void>;
  onEditSupplierBinding: (id: string, input: SupplierBindingInput) => Promise<void>;
  onDeleteSupplierBinding: (binding: SupplierBinding) => void;
  onToggleSupplierBindingEnabled: (binding: SupplierBinding) => Promise<void>;
  onToggleAgentModel: (
    supplierId: string,
    model: string,
    enabled: boolean,
  ) => Promise<void>;
  onSetAgentSupplierModels: (
    supplierId: string,
    enabled: boolean,
  ) => Promise<void>;
  onSetAgentAllModels: (enabled: boolean) => Promise<void>;
  onSetWireProtocol: (protocol: Protocol) => Promise<void>;
  onConnect: () => Promise<void>;
  onRewrite: () => Promise<void>;
  onDisconnect: () => Promise<void>;
  onPreview: () => Promise<ApplyPreview>;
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

function agentTitle(kind: AgentKind, info: EnvInfo): string {
  return info.host ? AGENT_LABELS[kind] : `${AGENT_LABELS[kind]} · ${info.label}`;
}

const COLLAPSED_KEY = "cxc.agents.sidebar-collapsed";
const ORDER_KEY = "cxc.agents.order";
const ENV_SHORT = (label: string) => label.split(/[\s(]/)[0];

function readOrder(): string[] {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(ORDER_KEY) ?? "[]");
    return Array.isArray(parsed)
      ? parsed.filter((item): item is string => typeof item === "string")
      : [];
  } catch {
    return [];
  }
}

function statusToneOf(
  state?: DetectedAgent["managed_state"],
  connected?: boolean,
  installed?: boolean,
): StatusTone {
  if (!installed) return "idle";
  if (state === "drifted") return "warn";
  if (connected || state === "active") return "ok";
  return "idle";
}

function sourceLabel(detection: DetectedAgent | undefined, t: Messages): string {
  if (!detection) return t.sourceDefault;
  if (detection.config_source === "env_var") {
    return detection.config_source_detail
      ? `${t.sourceEnvVar}: ${detection.config_source_detail}`
      : t.sourceEnvVar;
  }
  return t.sourceDefault;
}

export function AgentPage({
  config,
  detected,
  envInfos,
  agent,
  env,
  search,
  onSelect,
  t,
  busy,
  onAdd,
  onEdit,
  onDelete,
  onSetDefault,
  onSetDefaultAlias,
  onToggleEnabled,
  onAddSupplierBinding,
  onEditSupplierBinding,
  onDeleteSupplierBinding: _onDeleteSupplierBinding,
  onToggleSupplierBindingEnabled: _onToggleSupplierBindingEnabled,
  onToggleAgentModel,
  onSetAgentSupplierModels,
  onSetAgentAllModels,
  onSetWireProtocol,
  onConnect,
  onRewrite,
  onDisconnect,
  onPreview,
  onTest,
  onProbeReasoning,
  onRefreshModels,
}: AgentPageProps) {
  const [dialog, setDialog] = useState<{
    open: boolean;
    binding: AgentConfig | null;
    supplierBinding: SupplierBinding | null;
    prefill: BindingPrefill | null;
  }>({
    open: false,
    binding: null,
    supplierBinding: null,
    prefill: null,
  });
  const [pickerOpen, setPickerOpen] = useState(false);
  const [previewState, setPreviewState] = useState<{
    open: boolean;
    loading: boolean;
    data: ApplyPreview | null;
    error: string | null;
  }>({ open: false, loading: false, data: null, error: null });
  const previewReqIdRef = useRef(0);
  const [moreOpen, setMoreOpen] = useState(false);
  const moreMenuRef = useRef<HTMLDivElement>(null);
  const [copiedPath, setCopiedPath] = useState(false);
  const [copiedProxyUrl, setCopiedProxyUrl] = useState(false);
  const [showUndetected, setShowUndetected] = useState(false);
  const [saving, setSaving] = useState(false);
  const [testingId, setTestingId] = useState<string | null>(null);
  const [usageMap, setUsageMap] = useState<Record<string, AgentUsageSnapshot>>({});
  const [usageLoading, setUsageLoading] = useState<Record<string, boolean>>({});
  const fetchedUsageKeysRef = useRef<Set<string>>(new Set());
  const [collapsed, setCollapsed] = useState(
    () => localStorage.getItem(COLLAPSED_KEY) === "1",
  );
  const [order, setOrder] = useState<string[]>(readOrder);
  const [draggingKey, setDraggingKey] = useState<string | null>(null);
  const [dropTarget, setDropTarget] = useState<{
    key: string;
    after: boolean;
  } | null>(null);
  const pointerDrag = useRef<{
    key: string;
    pointerId: number;
    startX: number;
    startY: number;
    moved: boolean;
    target: { key: string; after: boolean } | null;
  } | null>(null);

  const saveOrder = (keys: string[]) => {
    setOrder(keys);
    localStorage.setItem(ORDER_KEY, JSON.stringify(keys));
  };

  const toggleCollapsed = () => {
    setCollapsed((value) => {
      localStorage.setItem(COLLAPSED_KEY, value ? "0" : "1");
      return !value;
    });
  };

  const orderedInfos = useMemo(
    () => [...envInfos].sort((a, b) => Number(b.host) - Number(a.host)),
    [envInfos],
  );

  const { navigation, undetected } = useMemo(() => {
    const installedList: {
      key: string;
      kind: AgentKind;
      info: EnvInfo;
      count: number;
      connected: boolean;
      detection: DetectedAgent | undefined;
      defaultAlias?: string;
    }[] = [];
    const missingList: typeof installedList = [];

    for (const kind of AGENT_KINDS) {
      for (const info of orderedInfos) {
        if (kind === "claude_desktop" && info.env !== "windows") continue;
        const detection = detected.find(
          (item) => item.kind === kind && item.env === info.env,
        );
        const slot = slotOf(config, kind, info.env);
        const expandedCount = expandSlotRoutes(config, kind, info.env).length;
        const entry = {
          key: `${kind}:${info.env}`,
          kind,
          info,
          count: expandedCount,
          connected: Boolean(slot?.connected),
          detection,
          defaultAlias: defaultRouteAlias(config, kind, info.env),
        };
        if (detection?.installed || detection?.configured) {
          installedList.push(entry);
        } else {
          missingList.push(entry);
        }
      }
    }

    const rank = new Map(order.map((key, index) => [key, index]));
    installedList.sort((a, b) => {
      const aRank = rank.get(a.key);
      const bRank = rank.get(b.key);
      if (aRank === undefined && bRank === undefined) return 0;
      if (aRank === undefined) return 1;
      if (bRank === undefined) return -1;
      return aRank - bRank;
    });
    return { navigation: installedList, undetected: missingList };
  }, [config, detected, orderedInfos, order]);

  const allItems = useMemo(() => [...navigation, ...undetected], [navigation, undetected]);
  const currentItem = allItems.find(
    (item) => item.kind === agent && item.info.env === env,
  );
  const activeItem = currentItem ?? navigation[0] ?? undetected[0];
  const activeAgent = activeItem?.kind ?? agent;
  const activeEnv = activeItem?.info.env ?? env;

  useEffect(() => {
    if (currentItem || !activeItem) return;
    onSelect(activeItem.kind, activeItem.info.env);
  }, [activeItem, currentItem, onSelect]);

  useEffect(() => {
    setMoreOpen(false);
  }, [activeAgent, activeEnv]);

  const fetchUsage = async (
    targetAgent: AgentKind,
    targetEnv: Env,
    forceRefresh: boolean,
  ) => {
    if (!supportsOfficialUsage(targetAgent)) return;
    const key = usageCacheKey(targetAgent, targetEnv);
    setUsageLoading((current) => ({ ...current, [key]: true }));
    try {
      const snap = await api.getAgentUsage(targetAgent, targetEnv, forceRefresh);
      setUsageMap((current) => ({ ...current, [key]: snap }));
    } catch {
      // 官方额度查询失败时静默忽略，不干扰主流程
    } finally {
      setUsageLoading((current) => ({ ...current, [key]: false }));
    }
  };

  // 打开后对已安装且支持官方额度查询的 Agent 懒加载一次（零后台定时轮询）。
  useEffect(() => {
    for (const item of navigation) {
      if (!item.detection?.installed) continue;
      if (!supportsOfficialUsage(item.kind)) continue;
      const key = usageCacheKey(item.kind, item.info.env);
      if (fetchedUsageKeysRef.current.has(key)) continue;
      fetchedUsageKeysRef.current.add(key);
      void fetchUsage(item.kind, item.info.env, false);
    }
  }, [navigation]);

  useEffect(() => {
    if (!moreOpen) return;
    const handlePointerDown = (event: PointerEvent) => {
      if (!moreMenuRef.current?.contains(event.target as Node)) {
        setMoreOpen(false);
      }
    };
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setMoreOpen(false);
    };
    document.addEventListener("pointerdown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("pointerdown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [moreOpen]);

  useEffect(
    () => () => {
      document.body.style.userSelect = "";
      document.body.style.cursor = "";
    },
    [],
  );

  const slot = slotOf(config, activeAgent, activeEnv);
  const bindings = slot?.bindings ?? [];
  const supplierBindings = slot?.supplier_bindings ?? [];
  const expandedRoutes = useMemo(
    () => expandSlotRoutes(config, activeAgent, activeEnv),
    [config, activeAgent, activeEnv],
  );
  const connected = Boolean(slot?.connected);
  const currentDefaultAlias = defaultRouteAlias(config, activeAgent, activeEnv);
  const defaultId =
    slot?.default_alias
      ? null
      : (defaultBinding(config, activeAgent, activeEnv)?.id ?? null);
  const hasEnabled = expandedRoutes.length > 0;
  const detection = detected.find(
    (item) => item.kind === activeAgent && item.env === activeEnv,
  );
  const selectedInfo = activeItem?.info;
  const selectedTitle = selectedInfo
    ? agentTitle(activeAgent, selectedInfo)
    : AGENT_LABELS[activeAgent];
  const displayPath = detection?.config_path ?? detection?.config_dir ?? "";

  const isAntigravityShared =
    activeAgent === "antigravity" || activeAgent === "agy";
  const sharedWireProtocol: Protocol =
    slot?.antigravity_wire_protocol ??
    slotOf(
      config,
      activeAgent === "antigravity" ? "agy" : "antigravity",
      activeEnv,
    )?.antigravity_wire_protocol ??
    "chat_completions";

  const sharedEnabledCount = useMemo(() => {
    if (!isAntigravityShared) return 0;
    const ag = expandSlotRoutes(config, "antigravity", activeEnv, sharedWireProtocol);
    const agy = expandSlotRoutes(config, "agy", activeEnv, sharedWireProtocol);
    const aliases = new Set<string>();
    for (const r of [...ag, ...agy]) {
      aliases.add(r.alias);
    }
    return aliases.size;
  }, [isAntigravityShared, config, activeEnv, sharedWireProtocol]);

  const localProxyUrl = agentProxyUrl(
    activeAgent,
    activeEnv,
    config.proxy.port,
    isAntigravityShared ? sharedWireProtocol : undefined,
  );

  const visibleRoutes = useMemo(() => {
    const query = search.trim().toLowerCase();
    if (!query) return expandedRoutes;
    const agentTerms = `${AGENT_LABELS[activeAgent]} ${selectedInfo?.label ?? ""}`;
    return expandedRoutes.filter((route) =>
      [route.alias, route.real_model, route.supplier_name, agentTerms]
        .join(" ")
        .toLowerCase()
        .includes(query),
    );
  }, [expandedRoutes, search, activeAgent, selectedInfo]);

  const moveItem = (fromKey: string, toKey: string, after: boolean) => {
    if (fromKey === toKey) return;
    const keys = navigation.map((item) => item.key);
    if (!keys.includes(fromKey) || !keys.includes(toKey)) return;
    const next = keys.filter((key) => key !== fromKey);
    const targetIndex = next.indexOf(toKey);
    if (targetIndex < 0) return;
    next.splice(targetIndex + (after ? 1 : 0), 0, fromKey);
    saveOrder(next);
  };

  const moveBy = (key: string, delta: -1 | 1) => {
    const keys = navigation.map((item) => item.key);
    const index = keys.indexOf(key);
    const nextIndex = index + delta;
    if (index < 0 || nextIndex < 0 || nextIndex >= keys.length) return;
    const next = [...keys];
    [next[index], next[nextIndex]] = [next[nextIndex], next[index]];
    saveOrder(next);
  };

  const resetPointerDrag = () => {
    pointerDrag.current = null;
    setDraggingKey(null);
    setDropTarget(null);
    document.body.style.userSelect = "";
    document.body.style.cursor = "";
  };

  const findDropTargetAt = (clientX: number, clientY: number) => {
    const dragged = pointerDrag.current;
    if (!dragged) return null;
    const element = document.elementFromPoint(clientX, clientY);
    const row = element?.closest<HTMLElement>("[data-agent-key]");
    const key = row?.dataset.agentKey;
    if (!row || !key || key === dragged.key) return null;
    const rect = row.getBoundingClientRect();
    return { key, after: clientY > rect.top + rect.height / 2 };
  };

  const startPointerDrag = (
    event: ReactPointerEvent<HTMLSpanElement>,
    key: string,
  ) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    pointerDrag.current = {
      key,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      moved: false,
      target: null,
    };
    event.currentTarget.setPointerCapture(event.pointerId);
    setDraggingKey(key);
    setDropTarget(null);
    document.body.style.userSelect = "none";
    document.body.style.cursor = "grabbing";
  };

  const movePointerDrag = (event: ReactPointerEvent<HTMLSpanElement>) => {
    const dragged = pointerDrag.current;
    if (!dragged || dragged.pointerId !== event.pointerId) return;
    event.preventDefault();
    if (!dragged.moved) {
      const distance = Math.hypot(
        event.clientX - dragged.startX,
        event.clientY - dragged.startY,
      );
      if (distance < 4) return;
      dragged.moved = true;
    }

    const scroller = document.getElementById("agent-nav-items")?.parentElement;
    if (scroller) {
      const rect = scroller.getBoundingClientRect();
      if (event.clientY < rect.top + 32) scroller.scrollTop -= 10;
      else if (event.clientY > rect.bottom - 32) scroller.scrollTop += 10;
    }

    const target = findDropTargetAt(event.clientX, event.clientY);
    dragged.target = target;
    setDropTarget((current) =>
      current?.key === target?.key && current?.after === target?.after
        ? current
        : target,
    );
  };

  const endPointerDrag = (event: ReactPointerEvent<HTMLSpanElement>) => {
    const dragged = pointerDrag.current;
    if (!dragged || dragged.pointerId !== event.pointerId) return;
    event.preventDefault();
    event.stopPropagation();
    if (dragged.moved && dragged.target) {
      moveItem(dragged.key, dragged.target.key, dragged.target.after);
    }
    resetPointerDrag();
  };

  const cancelPointerDrag = (event: ReactPointerEvent<HTMLSpanElement>) => {
    if (pointerDrag.current?.pointerId !== event.pointerId) return;
    resetPointerDrag();
  };

  const submit = async (input: AgentConfigInput, setDefault: boolean) => {
    setSaving(true);
    try {
      if (dialog.binding) {
        await onEdit(dialog.binding.id, input);
      } else {
        await onAdd(input, setDefault);
      }
      setDialog({ open: false, binding: null, supplierBinding: null, prefill: null });
    } finally {
      setSaving(false);
    }
  };

  const submitSupplier = async (input: SupplierBindingInput) => {
    setSaving(true);
    try {
      if (dialog.supplierBinding) {
        await onEditSupplierBinding(dialog.supplierBinding.id, input);
      } else {
        await onAddSupplierBinding(input);
      }
      setDialog({ open: false, binding: null, supplierBinding: null, prefill: null });
    } finally {
      setSaving(false);
    }
  };

  const testRoute = async (
    routeKey: string,
    supplierId: string,
    model: string,
    protocol: Protocol,
    keyId?: string,
  ) => {
    setTestingId(routeKey);
    try {
      await onTest(supplierId, model, protocol, keyId);
    } finally {
      setTestingId(null);
    }
  };

  const openPreview = async () => {
    const reqId = ++previewReqIdRef.current;
    setPreviewState({ open: true, loading: true, data: null, error: null });
    try {
      const data = await onPreview();
      if (reqId !== previewReqIdRef.current) return;
      setPreviewState({ open: true, loading: false, data, error: null });
    } catch (error) {
      if (reqId !== previewReqIdRef.current) return;
      setPreviewState({
        open: true,
        loading: false,
        data: null,
        error: error instanceof Error ? error.message : String(error),
      });
    }
  };

  const closePreview = () => {
    previewReqIdRef.current += 1;
    setPreviewState((current) => ({ ...current, open: false }));
  };

  const copyText = async (text: string, setter: (value: boolean) => void) => {
    if (!text || !navigator.clipboard) return;
    try {
      await navigator.clipboard.writeText(text);
      setter(true);
      window.setTimeout(() => setter(false), 1600);
    } catch {
      // 剪贴板不可用时不误报
    }
  };

  if (navigation.length === 0 && undetected.length === 0) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-2 bg-card py-20 text-center">
        <p className="text-[13px] font-medium text-muted-foreground">
          {t.noInstalledAgents}
        </p>
        <p className="text-xs text-subtle-foreground">{t.noInstalledAgentsHint}</p>
      </div>
    );
  }

  const isDrifted = detection?.managed_state === "drifted";
  const activeTone: StatusTone = isDrifted
    ? "warn"
    : connected
      ? "ok"
      : "idle";
  const compactVersion = detection?.version
    ? detection.version.replace(/\s*[([].*$/, "").trim()
    : "";
  const compactProxyLabel = localProxyUrl.replace(/^https?:\/\//, "");
  const versionMetaTitle = [
    detection?.version ? `${t.cliVersion}: ${detection.version}` : "",
    detection?.install_source ? `${t.installSource}: ${detection.install_source}` : "",
    sourceLabel(detection, t),
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <div className="flex h-full min-h-0 w-full flex-col md:flex-row">
      <TooltipProvider delayDuration={200}>
        <nav
          aria-label={t.sectionAgents}
          className={`flex shrink-0 flex-col border-b border-border bg-background transition-[width] duration-200 ease-[var(--ease-out)] motion-reduce:transition-none md:h-full md:border-b-0 md:border-r ${
            collapsed ? "md:w-[58px]" : "md:w-[248px]"
          }`}
        >
          <div
            className={`flex shrink-0 items-center px-3 pt-3 pb-2 ${
              collapsed ? "md:justify-center md:px-2" : "justify-between"
            }`}
          >
            <span
              className={`truncate text-xs font-medium text-muted-foreground ${
                collapsed ? "md:hidden" : ""
              }`}
            >
              {t.detectedAgentsHeader(navigation.length)}
            </span>
            <button
              type="button"
              onClick={toggleCollapsed}
              aria-label={collapsed ? t.expandAgents : t.collapseAgents}
              aria-expanded={!collapsed}
              aria-controls="agent-nav-items"
              title={collapsed ? t.expandAgents : t.collapseAgents}
              className="hidden shrink-0 cursor-pointer rounded-md p-1 text-subtle-foreground transition-colors duration-150 hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/30 md:block"
            >
              {collapsed ? (
                <PanelLeftOpen className="size-3.5" />
              ) : (
                <PanelLeftClose className="size-3.5" />
              )}
            </button>
          </div>

          <div className="max-h-56 min-h-0 flex-1 overflow-y-auto overscroll-contain px-2 pb-3 md:max-h-none">
            <div id="agent-nav-items" className="space-y-0.5">
              {navigation.map((item) => {
                const selected = item.key === activeItem?.key;
                const itemName = item.info.host
                  ? AGENT_LABELS[item.kind]
                  : `${AGENT_LABELS[item.kind]} · ${item.info.label}`;
                const subtitle =
                  item.detection?.managed_state === "drifted"
                    ? t.statusDrifted
                    : item.connected
                      ? (item.defaultAlias ?? t.statusActive)
                      : t.statusDisconnected;
                const tone = statusToneOf(
                  item.detection?.managed_state,
                  item.connected,
                  item.detection?.installed,
                );
                const dotTitle =
                  item.detection?.managed_state === "drifted"
                    ? t.statusDrifted
                    : item.connected
                      ? t.statusActive
                      : t.statusDisconnected;
                return (
                  <Tooltip key={item.key}>
                    <TooltipTrigger asChild>
                      <button
                        type="button"
                        onClick={() => onSelect(item.kind, item.info.env)}
                        data-agent-key={item.key}
                        onKeyDown={(event) => {
                          if (
                            !event.altKey ||
                            (event.key !== "ArrowUp" && event.key !== "ArrowDown")
                          ) {
                            return;
                          }
                          event.preventDefault();
                          moveBy(item.key, event.key === "ArrowUp" ? -1 : 1);
                        }}
                        aria-label={`${itemName}, ${t.bindings} ${item.count}`}
                        aria-current={selected ? "true" : undefined}
                        aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown"
                        className={`group relative flex w-full cursor-pointer items-center gap-2.5 rounded-lg px-2.5 py-2 text-left transition-colors duration-150 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/30 ${
                          collapsed ? "md:justify-center md:px-1" : ""
                        } ${draggingKey === item.key ? "cursor-grabbing opacity-40" : ""} ${
                          dropTarget?.key === item.key
                            ? dropTarget.after
                              ? "after:absolute after:inset-x-2 after:-bottom-[2px] after:z-10 after:h-[2px] after:rounded-full after:bg-primary"
                              : "before:absolute before:inset-x-2 before:-top-[2px] before:z-10 before:h-[2px] before:rounded-full before:bg-primary"
                            : ""
                        } ${
                          selected
                            ? "bg-primary/[0.08] text-foreground"
                            : "text-muted-foreground hover:bg-accent hover:text-foreground"
                        }`}
                      >
                        <span className="relative shrink-0">
                          <AgentMark agent={item.kind} />
                          {collapsed ? (
                            <StatusDot
                              tone={tone}
                              title={dotTitle}
                              className="absolute -right-0.5 -bottom-0.5 hidden ring-2 ring-background md:block"
                            />
                          ) : null}
                        </span>

                        <span
                          className={`min-w-0 flex-1 leading-tight ${
                            collapsed ? "md:hidden" : ""
                          }`}
                        >
                          <span className="flex items-center gap-1">
                            <span className="truncate text-[13px] font-medium text-foreground">
                              {AGENT_LABELS[item.kind]}
                            </span>
                            {item.info.host ? null : (
                              <span className="shrink-0 text-xs text-subtle-foreground">
                                · {ENV_SHORT(item.info.label)}
                              </span>
                            )}
                          </span>
                          <span
                            className={`mt-0.5 block truncate font-mono text-xs ${
                              item.detection?.managed_state === "drifted"
                                ? "font-medium text-status-warn"
                                : "text-subtle-foreground"
                            }`}
                          >
                            {subtitle}
                          </span>
                          <SidebarUsageLine
                            snapshot={usageMap[usageCacheKey(item.kind, item.info.env)]}
                            t={t}
                          />
                        </span>

                        <StatusDot
                          tone={tone}
                          title={dotTitle}
                          className={collapsed ? "md:hidden" : ""}
                        />

                        <span
                          onPointerDown={(event) => startPointerDrag(event, item.key)}
                          onPointerMove={movePointerDrag}
                          onPointerUp={endPointerDrag}
                          onPointerCancel={cancelPointerDrag}
                          onLostPointerCapture={cancelPointerDrag}
                          onClick={(event) => {
                            event.preventDefault();
                            event.stopPropagation();
                          }}
                          className={`shrink-0 cursor-grab touch-none select-none items-center rounded active:cursor-grabbing ${
                            collapsed
                              ? "hidden"
                              : draggingKey === item.key
                                ? "hidden md:flex md:w-3.5"
                                : "hidden overflow-hidden md:flex md:w-0 md:group-hover:w-3.5"
                          }`}
                          title={t.dragToReorder}
                        >
                          <GripVertical
                            className={`size-3 text-subtle-foreground/70 ${
                              draggingKey === item.key ? "opacity-100" : "opacity-0 group-hover:opacity-100"
                            }`}
                            aria-hidden="true"
                          />
                        </span>
                      </button>
                    </TooltipTrigger>
                    {collapsed ? (
                      <TooltipContent
                        side="right"
                        sideOffset={8}
                        className="hidden md:inline-flex"
                      >
                        <span className="font-semibold">{itemName}</span>
                        <span className="opacity-75">
                          {t.bindings} {item.count}
                        </span>
                      </TooltipContent>
                    ) : null}
                  </Tooltip>
                );
              })}
            </div>

            {undetected.length > 0 && !collapsed ? (
              <div className="mt-2.5 border-t border-border pt-2.5">
                <button
                  type="button"
                  onClick={() => setShowUndetected((v) => !v)}
                  className="flex w-full cursor-pointer items-center justify-between rounded-md px-2 py-1 text-xs font-medium text-subtle-foreground transition-colors duration-150 hover:bg-accent hover:text-foreground"
                >
                  <span>
                    {t.undetectedAgents} ({undetected.length})
                  </span>
                  {showUndetected ? (
                    <ChevronDown className="size-3.5" />
                  ) : (
                    <ChevronRight className="size-3.5" />
                  )}
                </button>
                {showUndetected ? (
                  <div className="mt-1 space-y-0.5">
                    {undetected.map((item) => {
                      const selected = item.key === activeItem?.key;
                      return (
                        <button
                          key={item.key}
                          type="button"
                          onClick={() => onSelect(item.kind, item.info.env)}
                          className={`flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs transition-colors duration-150 ${
                            selected
                              ? "bg-accent font-medium text-foreground"
                              : "text-muted-foreground hover:bg-accent/70 hover:text-foreground"
                          }`}
                        >
                          <span className="opacity-55">
                            <AgentMark agent={item.kind} />
                          </span>
                          <span className="min-w-0 flex-1 truncate">
                            {AGENT_LABELS[item.kind]}
                          </span>
                          <span className="shrink-0 text-xs text-subtle-foreground">
                            {ENV_SHORT(item.info.label)}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                ) : null}
              </div>
            ) : null}
          </div>
        </nav>
      </TooltipProvider>

      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-card">
        <header className="shrink-0 border-b border-border px-6 py-3.5">
          <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
            <div className="flex min-w-0 items-center gap-2.5">
              <AgentMark agent={activeAgent} />
              <h2 className="truncate text-base font-semibold tracking-tight text-foreground">
                {selectedTitle}
              </h2>
              <span
                className={`inline-flex shrink-0 items-center gap-1.5 text-xs font-medium ${
                  isDrifted
                    ? "text-status-warn"
                    : connected
                      ? "text-status-ok"
                      : "text-subtle-foreground"
                }`}
              >
                <StatusDot tone={activeTone} size="sm" />
                {isDrifted
                  ? t.statusDrifted
                  : connected
                    ? t.statusActive
                    : t.statusDisconnected}
              </span>
              <span className="shrink-0 text-xs tabular-nums text-subtle-foreground">
                · {expandedRoutes.length} {t.bindings}
              </span>
            </div>

            <div className="flex shrink-0 items-center gap-1.5">
              {connected ? (
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={busy || saving}
                  onClick={() => void onDisconnect()}
                  className="text-muted-foreground hover:bg-status-warn-bg hover:text-status-warn"
                >
                  <Unplug className="size-3.5" />
                  {t.disconnect}
                </Button>
              ) : (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={busy || saving || !hasEnabled}
                  onClick={() => void onConnect()}
                  className="border-border-strong text-status-ok hover:bg-status-ok-bg hover:text-status-ok"
                  title={!hasEnabled ? t.noEnabledRoutesHint : undefined}
                >
                  <Plug className="size-3.5" />
                  {t.connectProxy}
                </Button>
              )}

              <Button
                size="sm"
                onClick={() => setPickerOpen(true)}
                disabled={busy || saving}
              >
                <SlidersHorizontal className="size-3.5" />
                {t.selectModels}
              </Button>

              <div ref={moreMenuRef} className="relative">
                <Button
                  size="icon-sm"
                  variant="ghost"
                  onClick={() => setMoreOpen((open) => !open)}
                  aria-label={t.moreActions}
                  aria-expanded={moreOpen}
                  title={t.moreActions}
                >
                  <MoreHorizontal className="size-4" />
                </Button>

                {moreOpen ? (
                  <div className="absolute right-0 top-full z-50 mt-1.5 w-80 overflow-hidden rounded-lg border border-border-strong bg-popover text-popover-foreground shadow-lg">
                    <div className="space-y-2 px-3.5 py-3 text-xs">
                      <div className="flex items-center justify-between gap-2">
                        <span className="font-medium text-muted-foreground">
                          {t.agentDetailsTitle}
                        </span>
                        <span
                          className="truncate font-mono text-subtle-foreground"
                          title={versionMetaTitle}
                        >
                          {compactVersion || sourceLabel(detection, t)}
                        </span>
                      </div>

                      {displayPath ? (
                        <div className="space-y-0.5">
                          <span className="block text-subtle-foreground">
                            {t.configPath}
                          </span>
                          <button
                            type="button"
                            onClick={() => void copyText(displayPath, setCopiedPath)}
                            className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-md px-1.5 py-1 text-left font-mono text-foreground transition-colors duration-150 hover:bg-accent"
                            title={`${t.copyPath}: ${displayPath}`}
                          >
                            <span className="truncate">{displayPath}</span>
                            {copiedPath ? (
                              <Check className="size-3.5 shrink-0 text-status-ok" />
                            ) : (
                              <Copy className="size-3 shrink-0 text-subtle-foreground" />
                            )}
                          </button>
                        </div>
                      ) : null}

                      <div className="space-y-0.5">
                        <span className="block text-subtle-foreground">
                          {t.proxyLocalUrlLabel}
                        </span>
                        <button
                          type="button"
                          onClick={() =>
                            void copyText(localProxyUrl, setCopiedProxyUrl)
                          }
                          className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-md px-1.5 py-1 text-left font-mono text-foreground transition-colors duration-150 hover:bg-accent"
                          title={`${t.copyUrl}: ${localProxyUrl}`}
                        >
                          <span className="truncate">{compactProxyLabel}</span>
                          {copiedProxyUrl ? (
                            <Check className="size-3.5 shrink-0 text-status-ok" />
                          ) : (
                            <Copy className="size-3 shrink-0 text-subtle-foreground" />
                          )}
                        </button>
                      </div>
                    </div>

                    <div className="border-t border-border p-1">
                      <button
                        type="button"
                        disabled={busy || saving}
                        onClick={() => {
                          setMoreOpen(false);
                          setDialog({
                            open: true,
                            binding: null,
                            supplierBinding: null,
                            prefill: null,
                          });
                        }}
                        className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-xs text-foreground transition-colors duration-150 hover:bg-accent disabled:pointer-events-none disabled:opacity-45"
                      >
                        <Plus className="size-3.5 text-muted-foreground" />
                        <span>{t.newCustomRoute}</span>
                      </button>

                      <button
                        type="button"
                        disabled={busy || saving || !hasEnabled}
                        onClick={() => {
                          setMoreOpen(false);
                          void openPreview();
                        }}
                        className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-xs text-foreground transition-colors duration-150 hover:bg-accent disabled:pointer-events-none disabled:opacity-45"
                      >
                        <Eye className="size-3.5 text-muted-foreground" />
                        <span>{t.previewWrite}</span>
                      </button>

                      {connected ? (
                        <button
                          type="button"
                          disabled={busy || saving || !hasEnabled}
                          onClick={() => {
                            setMoreOpen(false);
                            void onRewrite();
                          }}
                          className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-xs text-foreground transition-colors duration-150 hover:bg-accent disabled:pointer-events-none disabled:opacity-45"
                        >
                          <RefreshCw className="size-3.5 text-muted-foreground" />
                          <span>{t.rewrite}</span>
                        </button>
                      ) : null}
                    </div>
                  </div>
                ) : null}
              </div>
            </div>
          </div>

          <TooltipProvider delayDuration={180}>
            <HeaderUsageBar
              snapshot={usageMap[usageCacheKey(activeAgent, activeEnv)]}
              loading={Boolean(usageLoading[usageCacheKey(activeAgent, activeEnv)])}
              t={t}
              onRefresh={() => void fetchUsage(activeAgent, activeEnv, true)}
            />
          </TooltipProvider>

          {isAntigravityShared ? (
            <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-border pt-2.5">
              <div className="min-w-0 text-xs">
                <span className="font-medium text-foreground">
                  {t.antigravityWireLabel}
                </span>
                <span className="ml-2 text-muted-foreground">
                  {t.antigravitySharedHint}
                </span>
              </div>
              <SegmentedControl<Protocol>
                value={sharedWireProtocol}
                onChange={(next) => void onSetWireProtocol(next)}
                size="sm"
                disabled={busy || saving}
                ariaLabel={t.antigravityWireLabel}
                options={[
                  { value: "chat_completions", label: t.antigravityWireOpenai },
                  { value: "genai", label: t.antigravityWireGenai },
                ]}
              />
              {sharedEnabledCount > 32 ? (
                <p className="w-full text-xs text-status-warn">
                  {t.antigravityLimitWarn(sharedEnabledCount)}
                </p>
              ) : null}
            </div>
          ) : null}

          {isDrifted && connected ? (
            <div className="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-lg bg-status-warn-bg px-3 py-2 text-xs text-status-warn">
              <div className="flex min-w-0 items-center gap-2">
                <AlertTriangle className="size-3.5 shrink-0" />
                <span className="font-medium">{t.driftedBanner}</span>
                {detection?.drift_reason ? (
                  <span className="truncate font-mono opacity-85">
                    ({detection.drift_reason})
                  </span>
                ) : null}
              </div>
              <Button
                size="xs"
                variant="outline"
                disabled={busy || saving}
                onClick={() => void onRewrite()}
              >
                <RefreshCw className="size-3" />
                {t.reapply}
              </Button>
            </div>
          ) : null}

          {detection?.warnings?.length ? (
            <div className="mt-2.5 space-y-1">
              {detection.warnings.map((warning, index) => (
                <div
                  key={`${index}-${warning}`}
                  className="flex items-start gap-1.5 text-xs text-status-warn"
                >
                  <AlertTriangle className="mt-0.5 size-3.5 shrink-0" />
                  <span>{warning}</span>
                </div>
              ))}
            </div>
          ) : null}
        </header>

        <div className="flex-1 overflow-y-auto overscroll-contain px-6 py-4">
          <div className="w-full">
            {expandedRoutes.length === 0 ? (
              <div className="flex flex-col items-center gap-3 rounded-lg border border-dashed border-border py-14 text-center">
                <p className="text-[13px] text-muted-foreground">{t.noBindings}</p>
                <Button
                  size="sm"
                  onClick={() => setPickerOpen(true)}
                  disabled={busy || saving}
                >
                  <SlidersHorizontal className="size-3.5" />
                  {t.selectModels}
                </Button>
              </div>
            ) : visibleRoutes.length === 0 ? (
              <div className="rounded-lg border border-dashed border-border py-12 text-center text-xs text-muted-foreground">
                {t.emptySearch}
              </div>
            ) : (
              <div>
                {visibleRoutes.map((route) => {
                  const supplier = config.suppliers.find(
                    (item) => item.id === route.supplier_id,
                  );
                  const singleBinding = !route.from_supplier_binding
                    ? bindings.find((b) => b.id === route.binding_id)
                    : undefined;
                  const parentSb = route.supplier_binding_id
                    ? supplierBindings.find(
                        (sb) => sb.id === route.supplier_binding_id,
                      )
                    : undefined;
                  const keyId = singleBinding?.key_id ?? parentSb?.key_id;
                  const isRouteDefault = route.alias === currentDefaultAlias;
                  const isCustomAlias = Boolean(
                    singleBinding &&
                      singleBinding.alias.trim() &&
                      singleBinding.alias.trim() !==
                        defaultAlias(supplier, route.real_model),
                  );
                  return (
                    <ActiveRouteRow
                      key={route.binding_id}
                      route={route}
                      supplier={supplier}
                      singleBinding={singleBinding}
                      isDefault={isRouteDefault}
                      busy={busy || saving}
                      testing={testingId === route.binding_id}
                      t={t}
                      onSetDefault={() => {
                        if (singleBinding) {
                          void onSetDefault(singleBinding);
                        } else {
                          void onSetDefaultAlias(route.alias);
                        }
                      }}
                      onTest={() =>
                        void testRoute(
                          route.binding_id,
                          route.supplier_id,
                          route.real_model,
                          route.protocol,
                          keyId,
                        )
                      }
                      onConfigure={() => {
                        if (singleBinding) {
                          setDialog({
                            open: true,
                            binding: singleBinding,
                            supplierBinding: null,
                            prefill: null,
                          });
                        } else {
                          setDialog({
                            open: true,
                            binding: null,
                            supplierBinding: null,
                            prefill: {
                              supplier_id: route.supplier_id,
                              model: route.real_model,
                              protocol: route.protocol,
                              key_id: keyId,
                            },
                          });
                        }
                      }}
                      onDisable={() => {
                        if (isCustomAlias && singleBinding) {
                          void onToggleEnabled(singleBinding);
                        } else {
                          void onToggleAgentModel(
                            route.supplier_id,
                            route.real_model,
                            false,
                          );
                        }
                      }}
                      onDeleteCustom={
                        isCustomAlias && singleBinding
                          ? () => void onDelete(singleBinding)
                          : undefined
                      }
                    />
                  );
                })}
              </div>
            )}
          </div>
        </div>
      </div>

      <ModelPickerDialog
        open={pickerOpen}
        onClose={() => setPickerOpen(false)}
        config={config}
        agent={activeAgent}
        env={activeEnv}
        t={t}
        busy={busy || saving}
        onToggleModel={onToggleAgentModel}
        onSetSupplierModels={onSetAgentSupplierModels}
        onSetAllModels={onSetAgentAllModels}
      />

      <BindingDialog
        open={dialog.open}
        agent={activeAgent}
        env={activeEnv}
        envLabel={selectedInfo?.label}
        binding={dialog.binding}
        supplierBinding={dialog.supplierBinding}
        existingSupplierBindings={supplierBindings}
        prefill={dialog.prefill}
        existingAliases={bindings.map((b) => b.alias)}
        suppliers={config.suppliers}
        isDefault={dialog.binding?.id === defaultId}
        t={t}
        saving={saving}
        onClose={() =>
          setDialog({
            open: false,
            binding: null,
            supplierBinding: null,
            prefill: null,
          })
        }
        onSubmit={submit}
        onSubmitSupplier={submitSupplier}
        onTest={onTest}
        onProbeReasoning={onProbeReasoning}
        onRefreshModels={onRefreshModels}
      />

      <Dialog
        open={previewState.open}
        onOpenChange={(open) => {
          if (!open) closePreview();
        }}
      >
        <DialogContent className="max-h-[82vh] sm:max-w-xl">
          <DialogHeader>
            <DialogTitle className="flex items-center gap-2">
              <FileCode2 className="size-4 text-primary" />
              {t.previewWriteTitle}
            </DialogTitle>
            <DialogDescription>{t.previewWriteDesc}</DialogDescription>
          </DialogHeader>

          <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
            {previewState.loading ? (
              <p className="py-6 text-center text-xs text-muted-foreground">
                {t.loading}
              </p>
            ) : previewState.error ? (
              <p className="rounded-lg bg-status-danger-bg px-3 py-2 text-xs text-status-danger">
                {previewState.error}
              </p>
            ) : previewState.data ? (
              <>
                {previewState.data.files.map((file) => (
                  <div
                    key={file.path}
                    className="overflow-hidden rounded-lg border border-border"
                  >
                    <div className="flex items-center justify-between gap-2 border-b border-border bg-background px-3 py-2">
                      <span className="truncate font-mono text-xs font-medium text-foreground">
                        {file.path}
                      </span>
                      <span className="shrink-0 text-xs text-subtle-foreground">
                        {file.exists ? t.fileExists : t.fileNew}
                      </span>
                    </div>
                    <div className="divide-y divide-border bg-card">
                      {file.changes.map((change) => (
                        <div
                          key={change.key}
                          className="grid grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)] gap-3 px-3 py-2 font-mono text-xs"
                        >
                          <span className="truncate text-muted-foreground">
                            {change.key}
                          </span>
                          <span className="truncate text-foreground" title={change.value}>
                            {change.value}
                          </span>
                        </div>
                      ))}
                    </div>
                  </div>
                ))}
                {previewState.data.notes.length ? (
                  <div className="space-y-1.5">
                    {previewState.data.notes.map((note, index) => (
                      <p
                        key={`${index}-${note}`}
                        className="rounded-md bg-status-warn-bg px-3 py-2 text-xs text-status-warn"
                      >
                        {note}
                      </p>
                    ))}
                  </div>
                ) : null}
              </>
            ) : null}
          </div>

          <DialogFooter>
            <Button size="sm" variant="outline" onClick={closePreview}>
              {t.close}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
