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
  Plus,
  RefreshCw,
  SlidersHorizontal,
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
import { Input } from "@/components/ui/input";
import { CxcSelect } from "@/components/ui/select";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { StatusDot, type StatusTone } from "@/components/ui/status-dot";
import { Switch } from "@/components/ui/switch";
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
  AgentSlotOptionsInput,
  AgentUsageSnapshot,
  ApplyPreview,
  ClaudeAuthMode,
  Config,
  DetectedAgent,
  Env,
  EnvInfo,
  GrokWebSearch,
  ModelTestResult,
  Protocol,
  ReasoningProbeReport,
  RouteOverrideInput,
} from "@/lib/types";
import {
  AGENT_KINDS,
  AGENT_LABELS,
  REASONING_OPTIONS,
  agentProxyUrl,
  defaultAlias,
  defaultRouteAlias,
  expandSlotRoutes,
  resolveAntigravityWireProtocol,
  slotOf,
  supportsOfficialUsage,
  usageCacheKey,
} from "@/lib/types";
import { ActiveRouteRow } from "./ActiveRouteRow";
import { AgentMark } from "./AgentMark";
import { CustomAliasDialog } from "./CustomAliasDialog";
import { ModelPickerDialog } from "./ModelPickerDialog";
import { HeaderUsageBar } from "./UsageBar";

interface AgentPageProps {
  config: Config;
  detected: DetectedAgent[];
  envInfos: EnvInfo[];
  agent: AgentKind;
  env: Env;
  search: string;
  onSelect: (agent: AgentKind, env: Env) => void;
  onRedetect: () => Promise<void>;
  t: Messages;
  busy: boolean;
  onAdd: (input: AgentConfigInput, setDefault: boolean) => Promise<void>;
  onDelete: (binding: AgentConfig) => Promise<void>;
  onSetDefault: (binding: AgentConfig) => Promise<void>;
  onSetDefaultAlias: (alias: string) => Promise<void>;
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
  onUpsertRouteOverride: (input: RouteOverrideInput) => Promise<void>;
  onResetRouteOverride: (bindingId: string) => Promise<void>;
  onUpdateSlotOptions: (input: AgentSlotOptionsInput) => Promise<void>;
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

const COLLAPSED_KEY = "cxc.agents.sidebar-collapsed";
const ORDER_KEY = "cxc.agents.order";

function envShortLabel(env: Env, t: Messages): string {
  return env === "windows" ? t.envShortWin : t.envShortWsl;
}

function readOrder(): AgentKind[] {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(ORDER_KEY) ?? "[]");
    if (!Array.isArray(parsed)) return [];
    const seen = new Set<AgentKind>();
    const out: AgentKind[] = [];
    for (const raw of parsed) {
      if (typeof raw !== "string") continue;
      // 兼容旧版 "codex:wsl" 键格式，去重聚合为工具级顺序。
      const kind = raw.split(":")[0] as AgentKind;
      if (AGENT_KINDS.includes(kind) && !seen.has(kind)) {
        seen.add(kind);
        out.push(kind);
      }
    }
    return out;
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
  onRedetect,
  t,
  busy,
  onAdd,
  onDelete,
  onSetDefault,
  onSetDefaultAlias,
  onToggleAgentModel,
  onSetAgentSupplierModels,
  onSetAgentAllModels,
  onUpsertRouteOverride,
  onResetRouteOverride,
  onUpdateSlotOptions,
  onSetWireProtocol,
  onConnect,
  onRewrite,
  onDisconnect,
  onPreview,
  onTest,
  onProbeReasoning,
  onRefreshModels,
}: AgentPageProps) {
  const [pickerOpen, setPickerOpen] = useState(false);
  const [aliasDialogOpen, setAliasDialogOpen] = useState(false);
  const [expandedRouteId, setExpandedRouteId] = useState<string | null>(null);
  const [claudeRolesOpen, setClaudeRolesOpen] = useState(false);
  const claudeRolesRef = useRef<HTMLDivElement>(null);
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
  const [order, setOrder] = useState<AgentKind[]>(readOrder);
  const [draggingKind, setDraggingKind] = useState<AgentKind | null>(null);
  const [dropTarget, setDropTarget] = useState<{
    kind: AgentKind;
    after: boolean;
  } | null>(null);
  const pointerDrag = useRef<{
    kind: AgentKind;
    pointerId: number;
    startX: number;
    startY: number;
    moved: boolean;
    target: { kind: AgentKind; after: boolean } | null;
  } | null>(null);

  const [roleDraft, setRoleDraft] = useState({
    opus: "",
    sonnet: "",
    haiku: "",
    fable: "",
    subagent: "",
  });
  const [grokModelDraft, setGrokModelDraft] = useState("");

  const saveOrder = (kinds: AgentKind[]) => {
    setOrder(kinds);
    localStorage.setItem(ORDER_KEY, JSON.stringify(kinds));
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

  // 将 7 种 Agent 按工具聚合为「已检测」与「未检测到」。
  const { toolGroups, undetectedTools } = useMemo(() => {
    const installed: {
      kind: AgentKind;
      envEntries: {
        info: EnvInfo;
        detection: DetectedAgent | undefined;
        connected: boolean;
        routeCount: number;
        defaultAlias?: string;
      }[];
      tone: StatusTone;
      anyConnected: boolean;
      subtitle: string;
    }[] = [];
    const missing: AgentKind[] = [];

    for (const kind of AGENT_KINDS) {
      const envEntries: (typeof installed)[number]["envEntries"] = [];
      for (const info of orderedInfos) {
        if (kind === "claude_desktop" && info.env !== "windows") continue;
        const detection = detected.find(
          (item) => item.kind === kind && item.env === info.env,
        );
        if (!detection?.installed && !detection?.configured) continue;
        const slot = slotOf(config, kind, info.env);
        const filterProto =
          kind === "antigravity" || kind === "agy"
            ? resolveAntigravityWireProtocol(config, info.env)
            : undefined;
        const routes = expandSlotRoutes(config, kind, info.env);
        envEntries.push({
          info,
          detection,
          connected: Boolean(slot?.connected),
          routeCount: routes.length,
          defaultAlias: defaultRouteAlias(config, kind, info.env, filterProto),
        });
      }

      if (envEntries.length === 0) {
        missing.push(kind);
        continue;
      }

      const anyDrifted = envEntries.some(
        (e) => e.detection?.managed_state === "drifted",
      );
      const activeEnvs = envEntries.filter((e) => e.connected);
      const anyConnected = activeEnvs.length > 0;
      const tone: StatusTone = anyDrifted
        ? "warn"
        : anyConnected
          ? "ok"
          : "idle";

      let subtitle = t.statusDisconnected;
      if (anyDrifted) {
        subtitle = t.statusDrifted;
      } else if (activeEnvs.length >= 2) {
        subtitle = t.dualEnvConnected;
      } else if (activeEnvs.length === 1) {
        const entry = activeEnvs[0];
        const modelText = entry.defaultAlias ?? t.statusActive;
        subtitle =
          envEntries.length > 1
            ? `${envShortLabel(entry.info.env, t)} · ${modelText}`
            : modelText;
      } else {
        const draftCount = envEntries.reduce((acc, e) => acc + e.routeCount, 0);
        if (draftCount > 0) {
          subtitle = `${t.statusDisconnected} · ${draftCount}`;
        }
      }

      installed.push({
        kind,
        envEntries,
        tone,
        anyConnected,
        subtitle,
      });
    }

    const rank = new Map(order.map((kind, index) => [kind, index]));
    installed.sort((a, b) => {
      const aRank = rank.get(a.kind);
      const bRank = rank.get(b.kind);
      if (aRank === undefined && bRank === undefined) return 0;
      if (aRank === undefined) return 1;
      if (bRank === undefined) return -1;
      return aRank - bRank;
    });

    return { toolGroups: installed, undetectedTools: missing };
  }, [config, detected, orderedInfos, order, t]);

  // 顶栏搜索同时过滤左侧已检测 Agent 列表（匹配工具名或其任意环境下的模型/别名/中转站）。
  const filteredToolGroups = useMemo(() => {
    const query = search.trim().toLowerCase();
    if (!query) return toolGroups;
    return toolGroups.filter((group) => {
      if (AGENT_LABELS[group.kind].toLowerCase().includes(query)) return true;
      return group.envEntries.some((entry) =>
        expandSlotRoutes(config, group.kind, entry.info.env).some((route) =>
          [route.alias, route.real_model, route.supplier_name]
            .join(" ")
            .toLowerCase()
            .includes(query),
        ),
      );
    });
  }, [toolGroups, search, config]);

  const activeInstalledGroup = toolGroups.find((g) => g.kind === agent);
  const isUndetectedSelected =
    !activeInstalledGroup && undetectedTools.includes(agent);
  const fallbackGroup = toolGroups[0];
  const activeAgent: AgentKind = activeInstalledGroup
    ? activeInstalledGroup.kind
    : isUndetectedSelected
      ? agent
      : (fallbackGroup?.kind ?? agent);

  const activeGroup = toolGroups.find((g) => g.kind === activeAgent);
  const activeEnvEntry =
    activeGroup?.envEntries.find((e) => e.info.env === env) ??
    activeGroup?.envEntries[0];
  const activeEnv: Env = activeEnvEntry?.info.env ?? env;

  useEffect(() => {
    if (!activeGroup) return;
    if (activeAgent !== agent || activeEnv !== env) {
      onSelect(activeAgent, activeEnv);
    }
  }, [activeAgent, activeEnv, activeGroup, agent, env, onSelect]);

  useEffect(() => {
    setMoreOpen(false);
    setClaudeRolesOpen(false);
    setExpandedRouteId(null);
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
      // 官方额度查询失败时静默忽略
    } finally {
      setUsageLoading((current) => ({ ...current, [key]: false }));
    }
  };

  useEffect(() => {
    for (const group of toolGroups) {
      if (!supportsOfficialUsage(group.kind)) continue;
      for (const entry of group.envEntries) {
        if (!entry.detection?.installed) continue;
        const key = usageCacheKey(group.kind, entry.info.env);
        if (fetchedUsageKeysRef.current.has(key)) continue;
        fetchedUsageKeysRef.current.add(key);
        void fetchUsage(group.kind, entry.info.env, false);
      }
    }
  }, [toolGroups]);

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

  useEffect(() => {
    if (!claudeRolesOpen) return;
    const handlePointerDown = (event: PointerEvent) => {
      if (!claudeRolesRef.current?.contains(event.target as Node)) {
        setClaudeRolesOpen(false);
      }
    };
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setClaudeRolesOpen(false);
    };
    document.addEventListener("pointerdown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("pointerdown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [claudeRolesOpen]);

  useEffect(
    () => () => {
      document.body.style.userSelect = "";
      document.body.style.cursor = "";
    },
    [],
  );

  const slot = slotOf(config, activeAgent, activeEnv);
  const bindings = slot?.bindings ?? [];
  const expandedRoutes = useMemo(
    () => expandSlotRoutes(config, activeAgent, activeEnv),
    [config, activeAgent, activeEnv],
  );
  const connected = Boolean(slot?.connected);
  const isAntigravityShared =
    activeAgent === "antigravity" || activeAgent === "agy";
  const sharedWireProtocol: Protocol = isAntigravityShared
    ? resolveAntigravityWireProtocol(config, activeEnv)
    : "chat_completions";
  const sharedWireLabel =
    sharedWireProtocol === "genai"
      ? t.antigravityWireGenai
      : t.antigravityWireOpenai;
  const altWireProtocol: Protocol =
    sharedWireProtocol === "genai" ? "chat_completions" : "genai";
  const altWireLabel =
    altWireProtocol === "genai"
      ? t.antigravityWireGenai
      : t.antigravityWireOpenai;
  const currentDefaultAlias = defaultRouteAlias(
    config,
    activeAgent,
    activeEnv,
    isAntigravityShared ? sharedWireProtocol : undefined,
  );
  const detection = activeEnvEntry?.detection;
  const displayPath = detection?.config_path ?? detection?.config_dir ?? "";

  // 槽位级 Agent 专属设置（兼容读取历史路由级字段）。
  const activeClaudeModels =
    slot?.claude_models ??
    bindings.find((b) => b.enabled && b.claude_models)?.claude_models;
  const activeClaudeAuthMode: ClaudeAuthMode =
    slot?.claude_auth_mode ??
    bindings.find((b) => b.enabled && b.claude_auth_mode)?.claude_auth_mode ??
    "auth_token";
  const activeClaudeLockEffort = Boolean(
    slot?.claude_lock_effort_env ??
      bindings.find((b) => b.enabled && b.claude_lock_effort_env)
        ?.claude_lock_effort_env,
  );
  const activeGrokWebSearch: GrokWebSearch =
    slot?.grok_web_search ??
    bindings.find((b) => b.enabled && b.grok_web_search)?.grok_web_search ?? {
      mode: "follow",
    };
  const activePlanEffort =
    slot?.plan_reasoning_effort ??
    bindings.find((b) => b.enabled && b.plan_reasoning_effort)
      ?.plan_reasoning_effort ??
    "";

  useEffect(() => {
    setRoleDraft({
      opus: activeClaudeModels?.opus ?? "",
      sonnet: activeClaudeModels?.sonnet ?? "",
      haiku: activeClaudeModels?.haiku ?? "",
      fable: activeClaudeModels?.fable ?? "",
      subagent: activeClaudeModels?.subagent ?? "",
    });
  }, [
    activeAgent,
    activeEnv,
    activeClaudeModels?.opus,
    activeClaudeModels?.sonnet,
    activeClaudeModels?.haiku,
    activeClaudeModels?.fable,
    activeClaudeModels?.subagent,
  ]);

  useEffect(() => {
    setGrokModelDraft(
      activeGrokWebSearch.mode === "model" ? activeGrokWebSearch.model : "",
    );
  }, [activeGrokWebSearch]);

  const sharedEnabledCount = useMemo(() => {
    if (!isAntigravityShared) return 0;
    const ag = expandSlotRoutes(
      config,
      "antigravity",
      activeEnv,
      sharedWireProtocol,
    );
    const agy = expandSlotRoutes(config, "agy", activeEnv, sharedWireProtocol);
    const aliases = new Set<string>();
    for (const r of [...ag, ...agy]) aliases.add(r.alias);
    return aliases.size;
  }, [isAntigravityShared, config, activeEnv, sharedWireProtocol]);

  const wireMatchedRoutes = useMemo(
    () =>
      isAntigravityShared
        ? expandedRoutes.filter((r) => r.protocol === sharedWireProtocol)
        : expandedRoutes,
    [isAntigravityShared, expandedRoutes, sharedWireProtocol],
  );
  const wireMismatchedRoutes = useMemo(
    () =>
      isAntigravityShared
        ? expandedRoutes.filter((r) => r.protocol !== sharedWireProtocol)
        : [],
    [isAntigravityShared, expandedRoutes, sharedWireProtocol],
  );
  const canApplyRoutes = wireMatchedRoutes.length > 0;
  const applyDisabledTitle =
    !canApplyRoutes && wireMismatchedRoutes.length > 0
      ? t.antigravityWireMismatchAll(sharedWireLabel, wireMismatchedRoutes.length)
      : undefined;

  const localProxyUrl = agentProxyUrl(
    activeAgent,
    activeEnv,
    config.proxy.port,
    isAntigravityShared ? sharedWireProtocol : undefined,
  );

  const visibleRoutes = useMemo(() => {
    const query = search.trim().toLowerCase();
    if (!query) return expandedRoutes;
    if (AGENT_LABELS[activeAgent].toLowerCase().includes(query)) {
      return expandedRoutes;
    }
    return expandedRoutes.filter((route) =>
      [route.alias, route.real_model, route.supplier_name]
        .join(" ")
        .toLowerCase()
        .includes(query),
    );
  }, [expandedRoutes, search, activeAgent]);

  const moveItem = (fromKind: AgentKind, toKind: AgentKind, after: boolean) => {
    if (fromKind === toKind) return;
    const kinds = toolGroups.map((item) => item.kind);
    if (!kinds.includes(fromKind) || !kinds.includes(toKind)) return;
    const next = kinds.filter((k) => k !== fromKind);
    const targetIndex = next.indexOf(toKind);
    if (targetIndex < 0) return;
    next.splice(targetIndex + (after ? 1 : 0), 0, fromKind);
    saveOrder(next);
  };

  const moveBy = (kind: AgentKind, delta: -1 | 1) => {
    const kinds = toolGroups.map((item) => item.kind);
    const index = kinds.indexOf(kind);
    const nextIndex = index + delta;
    if (index < 0 || nextIndex < 0 || nextIndex >= kinds.length) return;
    const next = [...kinds];
    [next[index], next[nextIndex]] = [next[nextIndex], next[index]];
    saveOrder(next);
  };

  const resetPointerDrag = () => {
    pointerDrag.current = null;
    setDraggingKind(null);
    setDropTarget(null);
    document.body.style.userSelect = "";
    document.body.style.cursor = "";
  };

  const findDropTargetAt = (clientX: number, clientY: number) => {
    const dragged = pointerDrag.current;
    if (!dragged) return null;
    const element = document.elementFromPoint(clientX, clientY);
    const row = element?.closest<HTMLElement>("[data-agent-kind]");
    const kind = row?.dataset.agentKind as AgentKind | undefined;
    if (!row || !kind || kind === dragged.kind) return null;
    const rect = row.getBoundingClientRect();
    return { kind, after: clientY > rect.top + rect.height / 2 };
  };

  const startPointerDrag = (
    event: ReactPointerEvent<HTMLSpanElement>,
    kind: AgentKind,
  ) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    pointerDrag.current = {
      kind,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      moved: false,
      target: null,
    };
    event.currentTarget.setPointerCapture(event.pointerId);
    setDraggingKind(kind);
    setDropTarget(null);
    document.body.style.userSelect = "none";
    document.body.style.cursor = "grabbing";
  };

  const movePointerDrag = (event: ReactPointerEvent<HTMLSpanElement>) => {
    const dragged = pointerDrag.current;
    if (!dragged || dragged.pointerId !== event.pointerId) return;
    event.preventDefault();
    if (!dragged.moved) {
      if (
        Math.hypot(
          event.clientX - dragged.startX,
          event.clientY - dragged.startY,
        ) < 4
      ) {
        return;
      }
      dragged.moved = true;
    }
    const target = findDropTargetAt(event.clientX, event.clientY);
    dragged.target = target;
    setDropTarget((current) =>
      current?.kind === target?.kind && current?.after === target?.after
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
      moveItem(dragged.kind, dragged.target.kind, dragged.target.after);
    }
    resetPointerDrag();
  };

  const cancelPointerDrag = (event: ReactPointerEvent<HTMLSpanElement>) => {
    if (pointerDrag.current?.pointerId !== event.pointerId) return;
    resetPointerDrag();
  };

  const submitCustomAlias = async (
    input: AgentConfigInput,
    setDefault: boolean,
  ) => {
    setSaving(true);
    try {
      await onAdd(input, setDefault);
      setAliasDialogOpen(false);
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
      // 忽略剪贴板权限错误
    }
  };

  const saveClaudeOptions = (
    overrides?: Partial<AgentSlotOptionsInput>,
  ) => {
    void onUpdateSlotOptions({
      claude_models: {
        opus: roleDraft.opus.trim() || undefined,
        sonnet: roleDraft.sonnet.trim() || undefined,
        haiku: roleDraft.haiku.trim() || undefined,
        fable: roleDraft.fable.trim() || undefined,
        subagent: roleDraft.subagent.trim() || undefined,
      },
      claude_auth_mode: activeClaudeAuthMode,
      claude_lock_effort_env: activeClaudeLockEffort,
      ...overrides,
    });
  };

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

  const configuredRolesCount = [
    activeClaudeModels?.opus,
    activeClaudeModels?.sonnet,
    activeClaudeModels?.haiku,
    activeClaudeModels?.fable,
    activeClaudeModels?.subagent,
  ].filter(Boolean).length;

  return (
    <div className="flex h-full min-h-0 w-full flex-col md:flex-row">
      <TooltipProvider delayDuration={200}>
        <nav
          aria-label={t.sectionAgents}
          className={`flex shrink-0 flex-col border-b border-border bg-background transition-[width] duration-200 ease-[var(--ease-out)] motion-reduce:transition-none md:h-full md:border-b-0 md:border-r ${
            collapsed ? "md:w-[58px]" : "md:w-[232px]"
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
              {t.detectedAgentsHeader(toolGroups.length)}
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
              {filteredToolGroups.length === 0 ? (
                <p className="px-2 py-8 text-center text-xs text-subtle-foreground">
                  {t.emptySearch}
                </p>
              ) : (
                filteredToolGroups.map((group) => {
                  const selected = group.kind === activeAgent;
                  const itemName = AGENT_LABELS[group.kind];
                  return (
                    <Tooltip key={group.kind}>
                      <TooltipTrigger asChild>
                        <button
                          type="button"
                          onClick={() => {
                            const targetEnv =
                              group.envEntries.find((e) => e.info.env === env)
                                ?.info.env ?? group.envEntries[0].info.env;
                            onSelect(group.kind, targetEnv);
                          }}
                          data-agent-kind={group.kind}
                          onKeyDown={(event) => {
                            if (
                              !event.altKey ||
                              (event.key !== "ArrowUp" &&
                                event.key !== "ArrowDown")
                            ) {
                              return;
                            }
                            event.preventDefault();
                            moveBy(
                              group.kind,
                              event.key === "ArrowUp" ? -1 : 1,
                            );
                          }}
                          aria-label={itemName}
                          aria-current={selected ? "true" : undefined}
                          aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown"
                          className={`group relative flex h-[54px] w-full cursor-pointer items-center gap-2.5 rounded-lg px-2.5 text-left transition-colors duration-150 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/30 ${
                            collapsed ? "md:justify-center md:px-1" : ""
                          } ${draggingKind === group.kind ? "cursor-grabbing opacity-40" : ""} ${
                            dropTarget?.kind === group.kind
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
                            <AgentMark agent={group.kind} />
                            {collapsed ? (
                              <StatusDot
                                tone={group.tone}
                                className="absolute -right-0.5 -bottom-0.5 hidden ring-2 ring-background md:block"
                              />
                            ) : null}
                          </span>

                          <span
                            className={`min-w-0 flex-1 leading-tight ${
                              collapsed ? "md:hidden" : ""
                            }`}
                          >
                            <span className="flex items-center justify-between gap-2">
                              <span className="truncate text-[13px] font-medium text-foreground">
                                {itemName}
                              </span>
                              <StatusDot tone={group.tone} size="sm" />
                            </span>
                            <span
                              className={`mt-0.5 block truncate text-xs ${
                                group.tone === "warn"
                                  ? "font-medium text-status-warn"
                                  : group.anyConnected
                                    ? "font-mono text-muted-foreground"
                                    : "text-subtle-foreground"
                              }`}
                            >
                              {group.subtitle}
                            </span>
                          </span>

                          <span
                            onPointerDown={(event) =>
                              startPointerDrag(event, group.kind)
                            }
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
                                : draggingKind === group.kind
                                  ? "hidden md:flex md:w-3.5"
                                  : "hidden overflow-hidden md:flex md:w-0 md:group-hover:w-3.5"
                            }`}
                            title={t.dragToReorder}
                          >
                            <GripVertical
                              className={`size-3 text-subtle-foreground/70 ${
                                draggingKind === group.kind
                                  ? "opacity-100"
                                  : "opacity-0 group-hover:opacity-100"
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
                        </TooltipContent>
                      ) : null}
                    </Tooltip>
                  );
                })
              )}
            </div>

            {undetectedTools.length > 0 && !collapsed ? (
              <div className="mt-2.5 border-t border-border pt-2.5">
                <button
                  type="button"
                  onClick={() => setShowUndetected((v) => !v)}
                  className="flex w-full cursor-pointer items-center justify-between rounded-md px-2 py-1 text-xs font-medium text-subtle-foreground transition-colors duration-150 hover:bg-accent hover:text-foreground"
                >
                  <span>
                    {t.undetectedAgents} ({undetectedTools.length})
                  </span>
                  {showUndetected ? (
                    <ChevronDown className="size-3.5" />
                  ) : (
                    <ChevronRight className="size-3.5" />
                  )}
                </button>
                {showUndetected ? (
                  <div className="mt-1 space-y-0.5">
                    {undetectedTools.map((kind) => {
                      const selected = kind === activeAgent;
                      return (
                        <button
                          key={kind}
                          type="button"
                          onClick={() => {
                            const firstEnv =
                              orderedInfos[0]?.env ?? "wsl";
                            onSelect(kind, firstEnv);
                          }}
                          className={`flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs transition-colors duration-150 ${
                            selected
                              ? "bg-accent font-medium text-foreground"
                              : "text-muted-foreground hover:bg-accent/70 hover:text-foreground"
                          }`}
                        >
                          <span className="opacity-55">
                            <AgentMark agent={kind} />
                          </span>
                          <span className="min-w-0 flex-1 truncate">
                            {AGENT_LABELS[kind]}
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
        {!activeGroup ? (
          <div className="flex flex-1 flex-col items-center justify-center gap-3 px-8 py-20 text-center">
            <div className="opacity-70">
              <AgentMark agent={activeAgent} />
            </div>
            <h2 className="text-base font-semibold tracking-tight text-foreground">
              {AGENT_LABELS[activeAgent]}
            </h2>
            <p className="max-w-sm text-xs leading-relaxed text-muted-foreground">
              {toolGroups.length === 0 && undetectedTools.length === 0
                ? t.noInstalledAgentsHint
                : t.undetectedDetailDesc(AGENT_LABELS[activeAgent])}
            </p>
            <Button
              size="sm"
              variant="outline"
              disabled={busy || saving}
              onClick={() => void onRedetect()}
              className="mt-1"
            >
              <RefreshCw className="size-3.5" />
              {t.redetect}
            </Button>
          </div>
        ) : (
          <>
            <header className="shrink-0 border-b border-border px-6 py-3.5">
              <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
                <div className="flex min-w-0 items-center gap-2.5">
                  <AgentMark agent={activeAgent} />
                  <h2 className="truncate text-base font-semibold tracking-tight text-foreground">
                    {AGENT_LABELS[activeAgent]}
                  </h2>

                  {activeGroup.envEntries.length > 1 ? (
                    <div className="flex shrink-0 rounded-md border border-border bg-background p-0.5 text-xs">
                      {activeGroup.envEntries.map((entry) => {
                        const isSelected = entry.info.env === activeEnv;
                        const tone = statusToneOf(
                          entry.detection?.managed_state,
                          entry.connected,
                          entry.detection?.installed,
                        );
                        return (
                          <button
                            key={entry.info.env}
                            type="button"
                            onClick={() => onSelect(activeAgent, entry.info.env)}
                            className={`inline-flex cursor-pointer items-center gap-1.5 rounded px-2 py-0.5 font-medium transition-colors duration-150 ${
                              isSelected
                                ? "bg-card text-foreground shadow-sm"
                                : "text-muted-foreground hover:text-foreground"
                            }`}
                          >
                            <StatusDot tone={tone} size="sm" />
                            <span>{envShortLabel(entry.info.env, t)}</span>
                          </button>
                        );
                      })}
                    </div>
                  ) : activeEnvEntry && !activeEnvEntry.info.host ? (
                    <span className="shrink-0 text-xs text-subtle-foreground">
                      · {envShortLabel(activeEnvEntry.info.env, t)}
                    </span>
                  ) : null}

                  <span className="shrink-0 text-xs tabular-nums text-subtle-foreground">
                    {expandedRoutes.length} {t.bindings}
                  </span>
                </div>

                <div className="flex shrink-0 items-center gap-2">
                  {expandedRoutes.length === 0 ? (
                    <span className="hidden text-xs text-subtle-foreground sm:inline">
                      {t.autoConnectHint}
                    </span>
                  ) : connected ? (
                    <div className="flex items-center gap-2 text-xs">
                      <span className="inline-flex items-center gap-1.5 font-medium text-status-ok">
                        <StatusDot tone="ok" size="sm" />
                        <span>{t.autoConnectedStatus}</span>
                      </span>
                      <button
                        type="button"
                        disabled={busy || saving}
                        onClick={() => void onDisconnect()}
                        className="cursor-pointer text-xs text-subtle-foreground transition-colors duration-150 hover:text-status-warn hover:underline disabled:opacity-45"
                      >
                        {t.disconnect}
                      </button>
                    </div>
                  ) : (
                    <div className="flex items-center gap-2 text-xs">
                      <span className="text-subtle-foreground">
                        {t.statusDisconnected}
                      </span>
                      <Button
                        size="xs"
                        variant="outline"
                        disabled={busy || saving || !canApplyRoutes}
                        title={applyDisabledTitle}
                        onClick={() => void onConnect()}
                      >
                        {t.reconnectProxy}
                      </Button>
                    </div>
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
                                onClick={() =>
                                  void copyText(displayPath, setCopiedPath)
                                }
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
                              <span className="truncate">
                                {compactProxyLabel}
                              </span>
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
                              setAliasDialogOpen(true);
                            }}
                            className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-xs text-foreground transition-colors duration-150 hover:bg-accent disabled:pointer-events-none disabled:opacity-45"
                          >
                            <Plus className="size-3.5 text-muted-foreground" />
                            <span>{t.newCustomRoute}</span>
                          </button>

                          <button
                            type="button"
                            disabled={busy || saving || !canApplyRoutes}
                            title={applyDisabledTitle}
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
                              disabled={busy || saving || !canApplyRoutes}
                              title={applyDisabledTitle}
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
                  loading={Boolean(
                    usageLoading[usageCacheKey(activeAgent, activeEnv)],
                  )}
                  t={t}
                  onRefresh={() => void fetchUsage(activeAgent, activeEnv, true)}
                />
              </TooltipProvider>

              {isAntigravityShared ? (
                <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2 border-t border-border pt-2.5">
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
                      {
                        value: "chat_completions",
                        label: t.antigravityWireOpenai,
                      },
                      { value: "genai", label: t.antigravityWireGenai },
                    ]}
                  />
                  {sharedEnabledCount > 32 ? (
                    <p className="w-full text-xs text-status-warn">
                      {t.antigravityLimitWarn(sharedEnabledCount)}
                    </p>
                  ) : null}
                  {wireMismatchedRoutes.length > 0 &&
                  wireMatchedRoutes.length === 0 ? (
                    <div className="flex w-full flex-wrap items-center justify-between gap-2 rounded-md bg-status-warn-bg px-3 py-2 text-xs text-status-warn">
                      <div className="flex min-w-0 items-center gap-2">
                        <AlertTriangle className="size-3.5 shrink-0" />
                        <span>
                          {t.antigravityWireMismatchAll(
                            sharedWireLabel,
                            wireMismatchedRoutes.length,
                          )}
                        </span>
                      </div>
                      <Button
                        size="xs"
                        variant="outline"
                        disabled={busy || saving}
                        onClick={() => void onSetWireProtocol(altWireProtocol)}
                      >
                        {t.antigravitySwitchWire(altWireLabel)}
                      </Button>
                    </div>
                  ) : wireMismatchedRoutes.length > 0 ? (
                    <p className="flex w-full items-center gap-1.5 text-xs text-status-warn">
                      <AlertTriangle className="size-3.5 shrink-0" />
                      <span>
                        {t.antigravityWireMismatchPartial(
                          sharedWireLabel,
                          wireMismatchedRoutes.length,
                        )}
                      </span>
                    </p>
                  ) : null}
                </div>
              ) : null}

              {activeAgent === "claude" ? (
                <div
                  ref={claudeRolesRef}
                  className="relative mt-2.5 flex flex-wrap items-center justify-between gap-2 border-t border-border pt-2 text-xs"
                >
                  <span className="truncate text-subtle-foreground">
                    {t.agentLevelBadge} ·{" "}
                    {t.claudeRolesSummary(
                      configuredRolesCount,
                      activeClaudeAuthMode === "api_key"
                        ? "API Key"
                        : "Bearer Token",
                    )}
                  </span>
                  <button
                    type="button"
                    onClick={() => setClaudeRolesOpen((v) => !v)}
                    className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded px-2 py-1 text-xs font-medium text-muted-foreground transition-colors duration-150 hover:bg-accent hover:text-foreground"
                  >
                    <span>{t.configureRoleMapping}</span>
                    <ChevronDown className="size-3.5" />
                  </button>

                  {claudeRolesOpen ? (
                    <div className="absolute right-0 top-full z-40 mt-1 w-80 space-y-3 rounded-lg border border-border-strong bg-popover p-3.5 text-left text-popover-foreground shadow-lg">
                      <div>
                        <p className="text-xs font-semibold text-foreground">
                          {t.claudeRolesTitle}
                        </p>
                        <p className="mt-0.5 text-xs text-subtle-foreground">
                          {t.claudeRolesDesc}
                        </p>
                      </div>

                      <div className="grid grid-cols-2 gap-2">
                        {(
                          [
                            { key: "opus", label: t.opus },
                            { key: "sonnet", label: t.sonnet },
                            { key: "haiku", label: t.haiku },
                            { key: "fable", label: t.fable },
                            { key: "subagent", label: t.subagent },
                          ] as const
                        ).map((field) => (
                          <label key={field.key} className="space-y-1">
                            <span className="block text-xs text-muted-foreground">
                              {field.label}
                            </span>
                            <Input
                              value={roleDraft[field.key]}
                              onChange={(event) =>
                                setRoleDraft((prev) => ({
                                  ...prev,
                                  [field.key]: event.target.value,
                                }))
                              }
                              onBlur={() => saveClaudeOptions()}
                              placeholder={t.allFollowDefaultModel}
                              className="h-7 font-mono text-xs"
                            />
                          </label>
                        ))}
                      </div>

                      <div className="flex items-center justify-between gap-2 border-t border-border pt-2.5">
                        <span className="text-xs text-muted-foreground">
                          {t.claudeAuthMode}
                        </span>
                        <SegmentedControl<ClaudeAuthMode>
                          value={activeClaudeAuthMode}
                          onChange={(next) =>
                            saveClaudeOptions({ claude_auth_mode: next })
                          }
                          size="sm"
                          options={[
                            { value: "auth_token", label: "Bearer" },
                            { value: "api_key", label: "API Key" },
                          ]}
                        />
                      </div>

                      <div className="flex items-center justify-between gap-3 border-t border-border pt-2.5">
                        <span className="text-xs text-muted-foreground">
                          {t.claudeLockEffortEnv}
                        </span>
                        <Switch
                          size="sm"
                          checked={activeClaudeLockEffort}
                          onCheckedChange={(checked) =>
                            saveClaudeOptions({
                              claude_lock_effort_env: checked,
                            })
                          }
                        />
                      </div>
                    </div>
                  ) : null}
                </div>
              ) : null}

              {activeAgent === "claude_desktop" ? (
                <div className="mt-2.5 flex items-center justify-between gap-2 border-t border-border pt-2 text-xs">
                  <span className="text-subtle-foreground">
                    {t.agentLevelBadge} · {t.claudeAuthMode}
                  </span>
                  <SegmentedControl<ClaudeAuthMode>
                    value={activeClaudeAuthMode}
                    onChange={(next) =>
                      void onUpdateSlotOptions({ claude_auth_mode: next })
                    }
                    size="sm"
                    disabled={busy || saving}
                    options={[
                      { value: "auth_token", label: "Bearer" },
                      { value: "api_key", label: "API Key" },
                    ]}
                  />
                </div>
              ) : null}

              {activeAgent === "grok" ? (
                <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2 border-t border-border pt-2 text-xs">
                  <span className="text-subtle-foreground">
                    {t.agentLevelBadge} · {t.webSearch}
                  </span>
                  <div className="flex items-center gap-2">
                    <CxcSelect
                      value={activeGrokWebSearch.mode}
                      disabled={busy || saving}
                      size="sm"
                      onValueChange={(val) => {
                        const mode = val as GrokWebSearch["mode"];
                        if (mode === "model") {
                          void onUpdateSlotOptions({
                            grok_web_search: {
                              mode: "model",
                              model: grokModelDraft.trim() || "grok-3",
                            },
                          });
                        } else {
                          void onUpdateSlotOptions({
                            grok_web_search: { mode },
                          });
                        }
                      }}
                      options={[
                        { value: "follow", label: t.webSearchFollow },
                        { value: "keep", label: t.webSearchKeep },
                        { value: "unset", label: t.webSearchUnset },
                        { value: "model", label: t.webSearchModel },
                      ]}
                      triggerClassName="w-auto h-7 border-transparent bg-transparent px-2 gap-1 text-xs font-medium text-foreground hover:border-border hover:bg-accent"
                      contentClassName="min-w-[140px]"
                    />
                    {activeGrokWebSearch.mode === "model" ? (
                      <Input
                        value={grokModelDraft}
                        onChange={(event) =>
                          setGrokModelDraft(event.target.value)
                        }
                        onBlur={() => {
                          if (!grokModelDraft.trim()) return;
                          void onUpdateSlotOptions({
                            grok_web_search: {
                              mode: "model",
                              model: grokModelDraft.trim(),
                            },
                          });
                        }}
                        placeholder={t.model}
                        className="h-7 w-36 font-mono text-xs"
                      />
                    ) : null}
                  </div>
                </div>
              ) : null}

              {activeAgent === "codex" && expandedRoutes.length > 0 ? (
                <div className="mt-2.5 flex items-center justify-between gap-2 border-t border-border pt-2 text-xs">
                  <span className="text-subtle-foreground">
                    {t.agentLevelBadge} · {t.planReasoningEffort}
                  </span>
                  <CxcSelect
                    value={activePlanEffort}
                    disabled={busy || saving}
                    size="sm"
                    onValueChange={(next) =>
                      void onUpdateSlotOptions({
                        plan_reasoning_effort: next || undefined,
                      })
                    }
                    options={[
                      { value: "", label: t.none },
                      ...REASONING_OPTIONS.codex.map((lvl) => ({
                        value: lvl,
                        label: lvl,
                      })),
                    ]}
                    triggerClassName="w-auto h-7 border-transparent bg-transparent px-2 gap-1 text-xs font-medium text-foreground hover:border-border hover:bg-accent"
                    contentClassName="min-w-[112px]"
                  />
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
                    <p className="text-[13px] font-medium text-foreground">
                      {t.noBindings}
                    </p>
                    <p className="max-w-sm text-xs text-subtle-foreground">
                      {t.noModelsEmptyDesc(envShortLabel(activeEnv, t))}
                    </p>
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
                      const isRouteDefault =
                        route.alias === currentDefaultAlias;
                      const isCustomAlias = Boolean(
                        singleBinding &&
                          singleBinding.alias.trim() &&
                          singleBinding.alias.trim() !==
                            defaultAlias(supplier, route.real_model),
                      );
                      return (
                        <ActiveRouteRow
                          key={route.binding_id}
                          agent={activeAgent}
                          route={route}
                          supplier={supplier}
                          singleBinding={singleBinding}
                          isDefault={isRouteDefault}
                          wireMismatch={
                            isAntigravityShared &&
                            route.protocol !== sharedWireProtocol
                          }
                          activeWireProtocol={
                            isAntigravityShared ? sharedWireProtocol : undefined
                          }
                          expanded={expandedRouteId === route.binding_id}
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
                              route.key_id,
                            )
                          }
                          onToggleExpand={() =>
                            setExpandedRouteId((current) =>
                              current === route.binding_id
                                ? null
                                : route.binding_id,
                            )
                          }
                          onRemove={() => {
                            if (isCustomAlias && singleBinding) {
                              void onDelete(singleBinding);
                            } else {
                              void onToggleAgentModel(
                                route.supplier_id,
                                route.real_model,
                                false,
                              );
                            }
                          }}
                          onSaveOverride={onUpsertRouteOverride}
                          onResetOverride={onResetRouteOverride}
                          onProbeReasoning={onProbeReasoning}
                        />
                      );
                    })}
                  </div>
                )}
              </div>
            </div>
          </>
        )}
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
        onSwitchWireProtocol={
          isAntigravityShared ? onSetWireProtocol : undefined
        }
      />

      <CustomAliasDialog
        open={aliasDialogOpen}
        agent={activeAgent}
        env={activeEnv}
        lockedProtocol={isAntigravityShared ? sharedWireProtocol : undefined}
        suppliers={config.suppliers}
        existingAliases={bindings.map((b) => b.alias)}
        t={t}
        saving={saving}
        onClose={() => setAliasDialogOpen(false)}
        onSubmit={submitCustomAlias}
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
                          <span
                            className="truncate text-foreground"
                            title={change.value}
                          >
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
