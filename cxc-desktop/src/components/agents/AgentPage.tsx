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
  PanelLeftClose,
  PanelLeftOpen,
  Plug,
  Plus,
  RefreshCw,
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
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import type { Messages } from "@/lib/i18n";
import type {
  AgentConfig,
  AgentConfigInput,
  AgentKind,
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
  defaultBinding,
  defaultRouteAlias,
  expandSlotRoutes,
  maskToken,
  slotOf,
} from "@/lib/types";
import { AgentMark } from "./AgentMark";
import { BindingRow } from "./BindingRow";
import { BindingDialog, type BindingPrefill } from "./BindingDialog";
import { SupplierBindingCard } from "./SupplierBindingCard";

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

function stateDotClass(
  state?: DetectedAgent["managed_state"],
  connected?: boolean,
  installed?: boolean,
) {
  if (!installed) return "bg-muted-foreground/30";
  if (state === "drifted") return "bg-amber-500";
  if (connected || state === "active") return "bg-emerald-500";
  return "bg-muted-foreground/40";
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
  onDeleteSupplierBinding,
  onToggleSupplierBindingEnabled,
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
  const [previewState, setPreviewState] = useState<{
    open: boolean;
    loading: boolean;
    data: ApplyPreview | null;
    error: string | null;
  }>({ open: false, loading: false, data: null, error: null });
  const previewReqIdRef = useRef(0);
  const [copiedPath, setCopiedPath] = useState(false);
  const [copiedProxyUrl, setCopiedProxyUrl] = useState(false);
  const [copiedToken, setCopiedToken] = useState(false);
  const [showUndetected, setShowUndetected] = useState(false);
  const [saving, setSaving] = useState(false);
  const [testingId, setTestingId] = useState<string | null>(null);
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

  const visible = useMemo(() => {
    const query = search.trim().toLowerCase();
    if (!query) return bindings;
    const agentTerms = `${AGENT_LABELS[activeAgent]} ${selectedInfo?.label ?? ""}`;
    return bindings.filter((binding) => {
      const supplier = config.suppliers.find((item) => item.id === binding.supplier_id);
      return [binding.alias, binding.model, supplier?.name ?? "", agentTerms]
        .join(" ")
        .toLowerCase()
        .includes(query);
    });
  }, [bindings, search, config.suppliers, activeAgent, selectedInfo]);

  const visibleSupplierBindings = useMemo(() => {
    const query = search.trim().toLowerCase();
    if (!query) return supplierBindings;
    const agentTerms = `${AGENT_LABELS[activeAgent]} ${selectedInfo?.label ?? ""}`;
    return supplierBindings.filter((sb) => {
      const supplier = config.suppliers.find((item) => item.id === sb.supplier_id);
      const modelNames = supplier?.models.map((m) => m.model).join(" ") ?? "";
      return [supplier?.name ?? "", supplier?.base_url ?? "", modelNames, agentTerms]
        .join(" ")
        .toLowerCase()
        .includes(query);
    });
  }, [supplierBindings, search, config.suppliers, activeAgent, selectedInfo]);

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

  const test = async (binding: AgentConfig) => {
    setTestingId(binding.id);
    try {
      await onTest(
        binding.supplier_id,
        binding.model,
        binding.protocol,
        binding.key_id,
      );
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

  const copyText = async (
    text: string,
    setter: (value: boolean) => void,
  ) => {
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
      <div className="flex flex-1 flex-col items-center justify-center gap-2 py-20 text-center">
        <p className="text-sm font-medium text-muted-foreground">{t.noInstalledAgents}</p>
        <p className="text-xs text-muted-foreground/70">{t.noInstalledAgentsHint}</p>
      </div>
    );
  }

  const isDrifted = detection?.managed_state === "drifted";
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
          className={`flex shrink-0 flex-col border-b border-border bg-card transition-[width] duration-200 ease-[cubic-bezier(0.22,1,0.36,1)] motion-reduce:transition-none md:h-full md:border-b-0 md:border-r ${
            collapsed ? "md:w-[60px]" : "md:w-60"
          }`}
        >
          <div
            className={`flex shrink-0 items-center px-3 pt-3 pb-1.5 ${
              collapsed ? "md:justify-center md:px-2" : "justify-between"
            }`}
          >
            <span
              className={`text-xs font-semibold text-muted-foreground ${
                collapsed ? "md:hidden" : ""
              }`}
            >
              {t.sectionAgents}
            </span>
            <button
              type="button"
              onClick={toggleCollapsed}
              aria-label={collapsed ? t.expandAgents : t.collapseAgents}
              aria-expanded={!collapsed}
              aria-controls="agent-nav-items"
              title={collapsed ? t.expandAgents : t.collapseAgents}
              className="hidden shrink-0 rounded-md p-1 text-muted-foreground transition-colors duration-150 hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/40 md:block"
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
                const dotColor = stateDotClass(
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
                        className={`group relative flex w-full items-center gap-2.5 rounded-md px-2.5 py-2 text-left transition-colors duration-150 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/40 ${
                          collapsed
                            ? "md:flex-col md:justify-center md:gap-1 md:px-1"
                            : ""
                        } ${draggingKey === item.key ? "cursor-grabbing opacity-40" : ""} ${
                          dropTarget?.key === item.key
                            ? dropTarget.after
                              ? "after:absolute after:inset-x-2 after:-bottom-[2px] after:z-10 after:h-[2px] after:rounded-full after:bg-primary"
                              : "before:absolute before:inset-x-2 before:-top-[2px] before:z-10 before:h-[2px] before:rounded-full before:bg-primary"
                            : ""
                        } ${
                          selected
                            ? "bg-primary/[0.09] text-foreground"
                            : "text-muted-foreground hover:bg-muted/70 hover:text-foreground"
                        }`}
                      >
                        {selected ? (
                          <span
                            aria-hidden="true"
                            className={`absolute left-0 top-1.5 bottom-1.5 w-[2.5px] rounded-full bg-primary ${
                              collapsed ? "md:hidden" : ""
                            }`}
                          />
                        ) : null}
                        <span className="relative shrink-0">
                          <AgentMark agent={item.kind} />
                          {collapsed ? (
                            <span
                              className={`absolute -right-0.5 -bottom-0.5 hidden size-2 rounded-full ring-2 ring-card md:block ${dotColor}`}
                              title={dotTitle}
                            />
                          ) : null}
                        </span>
                        <span
                          className={`min-w-0 flex-1 leading-tight ${
                            collapsed ? "md:hidden" : ""
                          }`}
                        >
                          <span className="flex items-center gap-1.5">
                            <span className="truncate text-[13px] font-semibold text-foreground">
                              {AGENT_LABELS[item.kind]}
                            </span>
                            {item.info.host ? null : (
                              <span className="shrink-0 rounded bg-muted px-1 py-px text-[10px] font-medium text-muted-foreground">
                                {ENV_SHORT(item.info.label)}
                              </span>
                            )}
                          </span>
                          <span
                            className={`mt-0.5 block truncate font-mono text-[11px] ${
                              item.detection?.managed_state === "drifted"
                                ? "font-semibold text-amber-600 dark:text-amber-400"
                                : "text-muted-foreground"
                            }`}
                          >
                            {subtitle}
                          </span>
                        </span>
                        <span
                          className={`size-2 shrink-0 rounded-full ${dotColor} ${
                            collapsed ? "md:hidden" : ""
                          }`}
                          title={dotTitle}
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
                          className={`shrink-0 cursor-grab touch-none select-none items-center rounded p-0.5 active:cursor-grabbing ${
                            collapsed ? "hidden" : "hidden md:flex"
                          }`}
                          title={t.dragToReorder}
                        >
                          <GripVertical
                            className={`size-3 text-muted-foreground/50 transition-opacity duration-150 group-hover:opacity-100 ${
                              draggingKey === item.key ? "opacity-100" : "opacity-0"
                            }`}
                            aria-hidden="true"
                          />
                        </span>
                        {collapsed && !item.info.host ? (
                          <span className="hidden text-[10px] font-medium text-muted-foreground md:block">
                            {ENV_SHORT(item.info.label)}
                          </span>
                        ) : null}
                      </button>
                    </TooltipTrigger>
                    {collapsed ? (
                      <TooltipContent
                        side="right"
                        sideOffset={8}
                        className="hidden md:inline-flex"
                      >
                        <span className="font-semibold">{itemName}</span>
                        <span className="text-background/70">
                          {t.bindings} {item.count}
                        </span>
                      </TooltipContent>
                    ) : null}
                  </Tooltip>
                );
              })}
            </div>

            {undetected.length > 0 && !collapsed ? (
              <div className="mt-2.5 border-t border-border/70 pt-2.5">
                <button
                  type="button"
                  onClick={() => setShowUndetected((v) => !v)}
                  className="flex w-full items-center justify-between rounded-md px-2 py-1 text-[11px] font-semibold text-muted-foreground transition-colors duration-150 hover:bg-muted/70 hover:text-foreground"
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
                          className={`flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs transition-colors duration-150 ${
                            selected
                              ? "bg-muted font-semibold text-foreground"
                              : "text-muted-foreground hover:bg-muted/50 hover:text-foreground"
                          }`}
                        >
                          <span className="opacity-50">
                            <AgentMark agent={item.kind} />
                          </span>
                          <span className="min-w-0 flex-1 truncate">
                            {AGENT_LABELS[item.kind]}
                          </span>
                          <span className="shrink-0 text-[10px] text-muted-foreground/80">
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

      <div className="min-h-0 min-w-0 flex-1 overflow-y-auto overscroll-contain">
        <div className="mx-auto w-full max-w-[960px] space-y-3 px-6 py-5">
        <header className="border-b border-border pb-3.5">
          <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
            <div className="flex min-w-0 items-center gap-2.5">
              <AgentMark agent={activeAgent} />
              <div className="flex min-w-0 flex-wrap items-baseline gap-x-2.5 gap-y-0.5">
                <h2 className="truncate text-base font-bold tracking-tight text-foreground">
                  {selectedTitle}
                </h2>
                <span
                  className={`inline-flex shrink-0 items-center gap-1.5 text-xs font-medium ${
                    isDrifted
                      ? "text-amber-700 dark:text-amber-300"
                      : connected
                        ? "text-emerald-700 dark:text-emerald-400"
                        : "text-muted-foreground"
                  }`}
                >
                  <span
                    className={`size-1.5 rounded-full ${
                      isDrifted
                        ? "bg-amber-500"
                        : connected
                          ? "bg-emerald-500"
                          : "bg-muted-foreground/45"
                    }`}
                  />
                  {isDrifted
                    ? t.statusDrifted
                    : connected
                      ? t.statusActive
                      : t.statusDisconnected}
                </span>
                <span className="shrink-0 text-xs tabular-nums text-muted-foreground">
                  {t.bindings} {expandedRoutes.length}
                </span>
              </div>
            </div>

            <div className="flex shrink-0 items-center gap-1">
              <TooltipProvider delayDuration={180}>
                <Tooltip>
                  <TooltipTrigger asChild>
                    <Button
                      size="icon-sm"
                      variant="ghost"
                      disabled={busy || saving || !hasEnabled}
                      onClick={() => void openPreview()}
                      aria-label={t.previewWrite}
                      className="text-muted-foreground hover:text-foreground"
                    >
                      <Eye className="size-3.5" />
                    </Button>
                  </TooltipTrigger>
                  <TooltipContent side="bottom">{t.previewWrite}</TooltipContent>
                </Tooltip>

                {connected ? (
                  <>
                    <Tooltip>
                      <TooltipTrigger asChild>
                        <Button
                          size="icon-sm"
                          variant="ghost"
                          disabled={busy || saving || !hasEnabled}
                          onClick={() => void onRewrite()}
                          aria-label={t.rewrite}
                          className="text-muted-foreground hover:text-foreground"
                        >
                          <RefreshCw className="size-3.5" />
                        </Button>
                      </TooltipTrigger>
                      <TooltipContent side="bottom">{t.rewrite}</TooltipContent>
                    </Tooltip>
                    <Tooltip>
                      <TooltipTrigger asChild>
                        <Button
                          size="icon-sm"
                          variant="ghost"
                          disabled={busy || saving}
                          onClick={() => void onDisconnect()}
                          aria-label={t.disconnect}
                          className="text-amber-600 hover:bg-amber-500/10 hover:text-amber-700 dark:text-amber-400"
                        >
                          <Unplug className="size-3.5" />
                        </Button>
                      </TooltipTrigger>
                      <TooltipContent side="bottom">{t.disconnect}</TooltipContent>
                    </Tooltip>
                  </>
                ) : (
                  <Button
                    size="sm"
                    variant="outline"
                    disabled={busy || saving || !hasEnabled}
                    onClick={() => void onConnect()}
                    className="mr-1 border-emerald-300/80 text-emerald-700 hover:bg-emerald-50 dark:border-emerald-500/40 dark:text-emerald-300 dark:hover:bg-emerald-500/15"
                    title={!hasEnabled ? t.noEnabledRoutesHint : undefined}
                  >
                    <Plug className="size-3.5" />
                    {t.connectProxy}
                  </Button>
                )}
              </TooltipProvider>

              <Button
                size="sm"
                onClick={() =>
                  setDialog({
                    open: true,
                    binding: null,
                    supplierBinding: null,
                    prefill: null,
                  })
                }
                disabled={busy || saving}
                className="ml-1 gap-1.5 bg-primary text-primary-foreground hover:bg-primary/90"
              >
                <Plus className="size-3.5" />
                {t.newBinding}
              </Button>
            </div>
          </div>

          <div className="mt-2 flex flex-wrap items-center gap-x-2 gap-y-1 text-[11.5px] text-muted-foreground">
            {compactVersion ? (
              <span
                className="shrink-0 font-mono text-[11px]"
                title={versionMetaTitle}
              >
                {compactVersion}
              </span>
            ) : (
              <span className="shrink-0 text-[11px]" title={versionMetaTitle}>
                {sourceLabel(detection, t)}
              </span>
            )}

            {displayPath ? (
              <>
                <span className="text-border">·</span>
                <button
                  type="button"
                  onClick={() => void copyText(displayPath, setCopiedPath)}
                  className="inline-flex max-w-[260px] items-center gap-1 font-mono text-[11px] text-muted-foreground transition-colors hover:text-foreground"
                  title={`${t.copyPath}：${displayPath}`}
                >
                  <span className="truncate">{displayPath}</span>
                  {copiedPath ? (
                    <Check className="size-3 shrink-0 text-emerald-600 dark:text-emerald-400" />
                  ) : (
                    <Copy className="size-2.5 shrink-0 opacity-60" />
                  )}
                </button>
              </>
            ) : null}

            <span className="text-border">·</span>
            <button
              type="button"
              onClick={() => void copyText(localProxyUrl, setCopiedProxyUrl)}
              className="inline-flex max-w-full items-center gap-1 font-mono text-[11px] text-foreground/80 transition-colors hover:text-primary"
              title={`${t.copyUrl}：${localProxyUrl}`}
            >
              <span className="truncate">{compactProxyLabel}</span>
              {copiedProxyUrl ? (
                <Check className="size-3 shrink-0 text-emerald-600 dark:text-emerald-400" />
              ) : (
                <Copy className="size-2.5 shrink-0 opacity-60" />
              )}
            </button>
          </div>

          {isAntigravityShared ? (
            <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-2.5">
              <div className="min-w-0">
                <span className="text-[11px] font-semibold text-foreground">
                  {t.antigravityWireLabel}
                </span>
                <span className="ml-2 text-[11px] text-muted-foreground">
                  {t.antigravitySharedHint}
                </span>
              </div>
              <div className="flex shrink-0 items-center gap-0.5 rounded-md border border-border bg-muted/60 p-0.5">
                {(
                  [
                    { value: "chat_completions" as Protocol, label: t.antigravityWireOpenai },
                    { value: "genai" as Protocol, label: t.antigravityWireGenai },
                  ] as const
                ).map((option) => (
                  <button
                    key={option.value}
                    type="button"
                    disabled={busy || saving}
                    onClick={() => void onSetWireProtocol(option.value)}
                    className={`rounded px-2 py-0.5 text-[11px] font-medium transition-colors ${
                      sharedWireProtocol === option.value
                        ? "bg-card text-foreground shadow-xs"
                        : "text-muted-foreground hover:text-foreground"
                    }`}
                  >
                    {option.label}
                  </button>
                ))}
              </div>
              {sharedEnabledCount > 32 ? (
                <p className="w-full text-[11px] text-amber-700 dark:text-amber-300">
                  {t.antigravityLimitWarn(sharedEnabledCount)}
                </p>
              ) : null}
            </div>
          ) : null}

          {activeAgent === "claude" ? (
            <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-2.5 text-[11px]">
              <span className="min-w-0 text-muted-foreground">
                <span className="font-semibold text-foreground">
                  {t.claudeDesktopTitle}：
                </span>
                {t.claudeDesktopHint}
              </span>
              <div className="flex shrink-0 items-center gap-1.5">
                <code className="rounded bg-muted px-1.5 py-0.5 font-mono text-[10.5px] text-foreground">
                  {maskToken(config.proxy.token)}
                </code>
                <Button
                  size="xs"
                  variant="ghost"
                  onClick={() => void copyText(localProxyUrl, setCopiedProxyUrl)}
                >
                  {copiedProxyUrl ? (
                    <Check className="size-3 text-emerald-600 dark:text-emerald-400" />
                  ) : (
                    <Copy className="size-3" />
                  )}
                  {copiedProxyUrl ? t.copied : t.copyUrl}
                </Button>
                <Button
                  size="xs"
                  variant="ghost"
                  onClick={() => void copyText(config.proxy.token, setCopiedToken)}
                >
                  {copiedToken ? (
                    <Check className="size-3 text-emerald-600 dark:text-emerald-400" />
                  ) : (
                    <Copy className="size-3" />
                  )}
                  {copiedToken ? t.copied : t.copyToken}
                </Button>
              </div>
            </div>
          ) : null}

          {isDrifted && connected ? (
            <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-amber-300/80 bg-amber-50/80 px-3 py-1.5 text-xs text-amber-800 dark:border-amber-500/40 dark:bg-amber-500/15 dark:text-amber-200">
              <div className="flex min-w-0 items-center gap-2">
                <AlertTriangle className="size-3.5 shrink-0" />
                <span className="font-medium">{t.driftedBanner}</span>
                {detection?.drift_reason ? (
                  <span className="truncate font-mono text-[11px] opacity-85">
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
            <div className="mt-2 space-y-1">
              {detection.warnings.map((warning, index) => (
                <div
                  key={`${index}-${warning}`}
                  className="flex items-start gap-1.5 text-[11px] text-amber-700 dark:text-amber-300"
                >
                  <AlertTriangle className="mt-0.5 size-3 shrink-0" />
                  <span>{warning}</span>
                </div>
              ))}
            </div>
          ) : null}
        </header>

        <div className="space-y-2">
          {bindings.length === 0 && supplierBindings.length === 0 ? (
            <div className="flex flex-col items-center gap-3 rounded-xl border border-dashed border-border bg-card py-14 text-center">
              <p className="text-sm text-muted-foreground">{t.noBindings}</p>
              <Button
                size="sm"
                onClick={() =>
                  setDialog({
                    open: true,
                    binding: null,
                    supplierBinding: null,
                    prefill: null,
                  })
                }
              >
                <Plus className="size-3.5" />
                {t.newBinding}
              </Button>
            </div>
          ) : visible.length === 0 && visibleSupplierBindings.length === 0 ? (
            <div className="rounded-xl border border-dashed border-border bg-card py-12 text-center text-xs text-muted-foreground">
              {t.emptySearch}
            </div>
          ) : (
            <>
              {visibleSupplierBindings.map((sb) => (
                <SupplierBindingCard
                  key={sb.id}
                  binding={sb}
                  supplier={config.suppliers.find(
                    (item) => item.id === sb.supplier_id,
                  )}
                  expandedRoutes={expandedRoutes}
                  singleBindings={bindings}
                  defaultAliasValue={currentDefaultAlias}
                  busy={busy || saving}
                  t={t}
                  onToggleEnabled={() => void onToggleSupplierBindingEnabled(sb)}
                  onEdit={() =>
                    setDialog({
                      open: true,
                      binding: null,
                      supplierBinding: sb,
                      prefill: null,
                    })
                  }
                  onDelete={() => onDeleteSupplierBinding(sb)}
                  onSetDefaultAlias={(alias) => void onSetDefaultAlias(alias)}
                  onOverrideModel={(supplierId, model, protocol, keyId) =>
                    setDialog({
                      open: true,
                      binding: null,
                      supplierBinding: null,
                      prefill: {
                        supplier_id: supplierId,
                        model,
                        protocol,
                        key_id: keyId,
                      },
                    })
                  }
                />
              ))}
              {visible.map((binding) => (
                <BindingRow
                  key={binding.id}
                  binding={binding}
                  supplier={config.suppliers.find(
                    (item) => item.id === binding.supplier_id,
                  )}
                  isDefault={binding.id === defaultId}
                  busy={busy || saving}
                  testing={testingId === binding.id}
                  t={t}
                  onSetDefault={() => void onSetDefault(binding)}
                  onToggleEnabled={() => void onToggleEnabled(binding)}
                  onEdit={() =>
                    setDialog({
                      open: true,
                      binding,
                      supplierBinding: null,
                      prefill: null,
                    })
                  }
                  onDelete={() => void onDelete(binding)}
                  onTest={() => void test(binding)}
                />
              ))}
            </>
          )}
        </div>
        </div>
      </div>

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
        <DialogContent className="flex max-h-[82vh] flex-col gap-0 overflow-hidden rounded-2xl border-border bg-card p-6 shadow-xl sm:max-w-xl">
          <DialogHeader className="mb-4 shrink-0 border-b border-border pb-3">
            <DialogTitle className="flex items-center gap-2 text-base font-bold">
              <FileCode2 className="size-4 text-primary" />
              {t.previewWriteTitle}
            </DialogTitle>
            <DialogDescription className="text-xs text-muted-foreground">
              {t.previewWriteDesc}
            </DialogDescription>
          </DialogHeader>

          <div className="min-h-0 space-y-4 overflow-y-auto pr-1">
            {previewState.loading ? (
              <p className="py-6 text-center text-xs text-muted-foreground">
                {t.loading}
              </p>
            ) : previewState.error ? (
              <p className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 text-xs text-red-700 dark:border-red-500/30 dark:bg-red-500/15 dark:text-red-300">
                {previewState.error}
              </p>
            ) : previewState.data ? (
              <>
                {previewState.data.files.map((file) => (
                  <div
                    key={file.path}
                    className="overflow-hidden rounded-lg border border-border"
                  >
                    <div className="flex items-center justify-between gap-2 border-b border-border bg-muted/60 px-3 py-2">
                      <span className="truncate font-mono text-[11px] font-medium text-foreground">
                        {file.path}
                      </span>
                      <span className="shrink-0 rounded bg-card px-1.5 py-0.5 text-[10px] font-semibold text-muted-foreground">
                        {file.exists ? t.fileExists : t.fileNew}
                      </span>
                    </div>
                    <div className="divide-y divide-border bg-card">
                      {file.changes.map((change) => (
                        <div
                          key={change.key}
                          className="grid grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)] gap-3 px-3 py-2 font-mono text-[11px]"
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
                        className="rounded-md border border-amber-200 bg-amber-50 px-3 py-2 text-xs text-amber-800 dark:border-amber-500/30 dark:bg-amber-500/15 dark:text-amber-200"
                      >
                        {note}
                      </p>
                    ))}
                  </div>
                ) : null}
              </>
            ) : null}
          </div>

          <DialogFooter className="mt-4 shrink-0 border-t border-border pt-3">
            <Button size="sm" variant="outline" onClick={closePreview}>
              {t.close}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
