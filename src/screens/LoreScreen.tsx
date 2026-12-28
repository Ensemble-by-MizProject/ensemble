import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent as ReactKeyboardEvent,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { useI18n } from "../i18n";
import { api } from "../lib/tauri";
import type {
  LoreGraphConnectorDto,
  LoreGraphNodeDto,
  LoreWorkspaceDto,
} from "../types/ipc";
import { Button } from "../components/ui/Button";
import { Icon } from "../components/ui/Icon";
import { SelectField, type SelectOption } from "../components/ui/SelectField";
import { EmptyStateCard, ErrorStateCard, LoadingStateCard } from "../components/ui/StateCards";

export interface LoreScreenProps {
  initialTab?: LoreTabId;
  hasProject: boolean;
  projectTitle?: string;
  onBack: () => void;
  showHeaderBack?: boolean;
  onWorkspaceDirty?: () => void;
}

const NODE_TYPE_VALUES = [
  "character",
  "location",
  "event",
  "item",
  "faction",
  "concept",
  "plot_point",
] as const;

const ARROW_TYPE_VALUES: { value: string; key: "directional" | "mutual" | "undirected" | "severed" }[] = [
  { value: "->", key: "directional" },
  { value: "<->", key: "mutual" },
  { value: "--", key: "undirected" },
  { value: "-x", key: "severed" },
];

const NODE_COLOR_SWATCHES: { hex: string; key: "crimson" | "cobalt" | "amber" | "emerald" | "violet" | "slate" }[] = [
  { hex: "#990000", key: "crimson" },
  { hex: "#3b82f6", key: "cobalt" },
  { hex: "#f59e0b", key: "amber" },
  { hex: "#10b981", key: "emerald" },
  { hex: "#8b5cf6", key: "violet" },
  { hex: "#64748b", key: "slate" },
];

export type LoreTabId = "entities" | "timeline" | "conflicts" | "graph";

export const LORE_TAB_DEFS: { id: LoreTabId; icon: string }[] = [
  { id: "entities", icon: "category" },
  { id: "timeline", icon: "timeline" },
  { id: "conflicts", icon: "warning" },
  { id: "graph", icon: "account_tree" },
];

const ENTITY_CATEGORY_DEFS: { value: string; key: "location" | "character" | "faction" | "item" | "concept" | "event" }[] = [
  { value: "Location", key: "location" },
  { value: "Character", key: "character" },
  { value: "Faction", key: "faction" },
  { value: "Item", key: "item" },
  { value: "Concept", key: "concept" },
  { value: "Event", key: "event" },
];

function computeConnectorEndpoints(
  fromNode: LoreGraphNodeDto,
  toNode: LoreGraphNodeDto,
): { x1: number; y1: number; x2: number; y2: number; mx: number; my: number } {
  const cx1 = fromNode.x + fromNode.width / 2;
  const cy1 = fromNode.y + fromNode.height / 2;
  const cx2 = toNode.x + toNode.width / 2;
  const cy2 = toNode.y + toNode.height / 2;

  const dx = cx2 - cx1;
  const dy = cy2 - cy1;
  const len = Math.hypot(dx, dy) || 1;
  const ux = dx / len;
  const uy = dy / len;

  const padStart = Math.min(fromNode.width, fromNode.height) * 0.42;
  const padEnd = Math.min(toNode.width, toNode.height) * 0.46;

  const x1 = cx1 + ux * padStart;
  const y1 = cy1 + uy * padStart;
  const x2 = cx2 - ux * padEnd;
  const y2 = cy2 - uy * padEnd;

  return {
    x1,
    y1,
    x2,
    y2,
    mx: (x1 + x2) / 2,
    my: (y1 + y2) / 2,
  };
}

export function LoreScreen({
  initialTab = "entities",
  hasProject,
  projectTitle,
  onBack,
  showHeaderBack = true,
  onWorkspaceDirty,
}: LoreScreenProps) {
  const { t } = useI18n();
  const baseId = useId();
  const nodeTypeOptions = useMemo<SelectOption[]>(
    () =>
      NODE_TYPE_VALUES.map((value) => ({
        value,
        label: t(`lore.nodeType.${value}`),
      })),
    [t],
  );
  const arrowTypeOptions = useMemo<SelectOption[]>(
    () =>
      ARROW_TYPE_VALUES.map((item) => ({
        value: item.value,
        label: t(`lore.arrow.${item.key}`),
      })),
    [t],
  );
  const entityCategoryOptions = useMemo<SelectOption[]>(
    () =>
      ENTITY_CATEGORY_DEFS.map((item) => ({
        value: item.value,
        label: t(`lore.category.${item.key}`),
      })),
    [t],
  );
  const loreTabs = useMemo(
    () =>
      LORE_TAB_DEFS.map((tab) => ({
        ...tab,
        label: t(`lore.tab.${tab.id}`),
      })),
    [t],
  );
  const stageRef = useRef<HTMLDivElement | null>(null);
  const svgRef = useRef<SVGSVGElement | null>(null);
  const inspectorLabelRef = useRef<HTMLInputElement | null>(null);
  const hasAutoFittedRef = useRef(false);
  const latestDragPosRef = useRef<{ nodeId: string; x: number; y: number } | null>(null);
  const justDraggedNodeRef = useRef(false);
  const [activeTab, setActiveTab] = useState<LoreTabId>(initialTab);

  const [lore, setLore] = useState<LoreWorkspaceDto | null>(null);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState("");
  const [actionError, setActionError] = useState("");

  // Entity form state
  const [entName, setEntName] = useState("");
  const [entCategory, setEntCategory] = useState("Location");
  const [entDescription, setEntDescription] = useState("");
  const [entTags, setEntTags] = useState("");
  const [addingEntity, setAddingEntity] = useState(false);
  const [deletingEntityId, setDeletingEntityId] = useState<string | null>(null);

  // Timeline form state
  const [evTitle, setEvTitle] = useState("");
  const [evEra, setEvEra] = useState("");
  const [evSummary, setEvSummary] = useState("");
  const [evImpact, setEvImpact] = useState("");
  const [addingEvent, setAddingEvent] = useState(false);

  // Lore Graph DSL + interactive SVG canvas state
  const [dslDraft, setDslDraft] = useState("");
  const [applyingDsl, setApplyingDsl] = useState(false);
  const [dslError, setDslError] = useState("");
  const [showDslPane, setShowDslPane] = useState(true);
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const [selectedConnectorId, setSelectedConnectorId] = useState<string | null>(null);
  const [stageSize, setStageSize] = useState({ width: 800, height: 480 });
  const [camera, setCamera] = useState<{ x: number; y: number; zoom: number }>({
    x: 0,
    y: 0,
    zoom: 1,
  });
  const [isInteracting, setIsInteracting] = useState(false);
  const [connectMode, setConnectMode] = useState(false);
  const [connectSourceId, setConnectSourceId] = useState<string | null>(null);
  const [dragOffsets, setDragOffsets] = useState<Record<string, { x: number; y: number }>>({});
  const dragSessionRef = useRef<
    | {
        kind: "node";
        nodeId: string;
        startClientX: number;
        startClientY: number;
        origX: number;
        origY: number;
        zoomAtStart: number;
        moved: boolean;
      }
    | {
        kind: "pan";
        startClientX: number;
        startClientY: number;
        origCamX: number;
        origCamY: number;
        zoomAtStart: number;
      }
    | null
  >(null);

  const lockPageSelection = useCallback((active: boolean) => {
    document.body.classList.toggle("is-lore-dragging", active);
    if (active) {
      window.getSelection()?.removeAllRanges();
    }
  }, []);

  useEffect(() => {
    return () => {
      document.body.classList.remove("is-lore-dragging");
    };
  }, []);

  // Selected node inline inspector state
  const [nodeLabel, setNodeLabel] = useState("");
  const [nodeType, setNodeType] = useState("concept");
  const [nodeColor, setNodeColor] = useState("#3b82f6");
  const [nodeLoreId, setNodeLoreId] = useState("");
  const [nodeNotes, setNodeNotes] = useState("");
  const [savingNode, setSavingNode] = useState(false);
  const [connectTargetId, setConnectTargetId] = useState("");
  const [connectArrow, setConnectArrow] = useState("->");
  const [connectLabel, setConnectLabel] = useState("related");
  const [graphBusy, setGraphBusy] = useState(false);

  const loadLore = useCallback(async () => {
    if (!hasProject) {
      setLore(null);
      return;
    }
    setLoading(true);
    setLoadError("");
    try {
      const data = await api.getLoreWorkspace();
      setLore(data);
      setDslDraft(data.graph.rawDsl);
      setDslError("");
      if (data.graph.nodes.length > 0) {
        setSelectedNodeId((prev) =>
          prev && data.graph.nodes.some((n) => n.id === prev) ? prev : data.graph.nodes[0].id,
        );
      } else {
        setSelectedNodeId(null);
      }
    } catch (err) {
      setLoadError(
        err instanceof Error ? err.message : String(err || t("lore.loadErrorFallback")),
      );
    } finally {
      setLoading(false);
    }
  }, [hasProject, t]);

  useEffect(() => {
    void loadLore();
  }, [loadLore]);

  const handleTabKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    const idx = loreTabs.findIndex((tItem) => tItem.id === activeTab);
    if (event.key === "ArrowRight") {
      event.preventDefault();
      setActiveTab(loreTabs[(idx + 1) % loreTabs.length].id);
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      setActiveTab(loreTabs[(idx - 1 + loreTabs.length) % loreTabs.length].id);
    }
  };

  const handleAddEntity = async (event: FormEvent) => {
    event.preventDefault();
    if (addingEntity) return;
    const trimmedName = entName.trim();
    if (!trimmedName) {
      setActionError(t("lore.err.entityNameEmpty"));
      return;
    }

    setAddingEntity(true);
    setActionError("");
    try {
      const tags = entTags
        .split(",")
        .map((tag) => tag.trim())
        .filter(Boolean);
      const updated = await api.addLoreEntity(
        trimmedName,
        entCategory,
        entDescription.trim(),
        tags,
      );
      setLore(updated);
      setEntName("");
      setEntDescription("");
      setEntTags("");
      onWorkspaceDirty?.();
    } catch (err) {
      setActionError(
        err instanceof Error ? err.message : String(err || t("lore.err.addEntity")),
      );
    } finally {
      setAddingEntity(false);
    }
  };

  const handleDeleteEntity = async (id: string) => {
    if (deletingEntityId) return;
    setDeletingEntityId(id);
    setActionError("");
    try {
      const updated = await api.deleteLoreEntity(id);
      setLore(updated);
      onWorkspaceDirty?.();
    } catch (err) {
      setActionError(
        err instanceof Error ? err.message : String(err || t("lore.err.deleteEntity")),
      );
    } finally {
      setDeletingEntityId(null);
    }
  };

  const handleAddEvent = async (event: FormEvent) => {
    event.preventDefault();
    if (addingEvent) return;
    const trimmedTitle = evTitle.trim();
    if (!trimmedTitle) {
      setActionError(t("lore.err.eventTitleEmpty"));
      return;
    }

    setAddingEvent(true);
    setActionError("");
    try {
      const updated = await api.addLoreHistoryEvent(
        trimmedTitle,
        evEra.trim(),
        evSummary.trim(),
        evImpact.trim(),
      );
      setLore(updated);
      setEvTitle("");
      setEvEra("");
      setEvSummary("");
      setEvImpact("");
      onWorkspaceDirty?.();
    } catch (err) {
      setActionError(
        err instanceof Error ? err.message : String(err || t("lore.err.addEvent")),
      );
    } finally {
      setAddingEvent(false);
    }
  };

  const applyLoreGraphUpdate = useCallback(
    (updated: LoreWorkspaceDto, preferredNodeId?: string | null) => {
      setLore(updated);
      setDslDraft(updated.graph.rawDsl);
      setDslError("");
      if (preferredNodeId !== undefined) {
        setSelectedNodeId(preferredNodeId);
      } else if (updated.graph.nodes.length > 0) {
        setSelectedNodeId((prev) =>
          prev && updated.graph.nodes.some((n) => n.id === prev) ? prev : updated.graph.nodes[0].id,
        );
      } else {
        setSelectedNodeId(null);
      }
      onWorkspaceDirty?.();
    },
    [onWorkspaceDirty],
  );

  const handleApplyDsl = async () => {
    if (applyingDsl) return;
    setApplyingDsl(true);
    setDslError("");
    try {
      const updated = await api.updateLoreGraphDsl(dslDraft);
      applyLoreGraphUpdate(updated);
    } catch (err) {
      setDslError(
        err instanceof Error ? err.message : String(err || t("lore.err.parseDsl")),
      );
    } finally {
      setApplyingDsl(false);
    }
  };

  const clientPointToSvg = useCallback((clientX: number, clientY: number) => {
    const svg = svgRef.current;
    if (!svg) return { x: 0, y: 0 };
    const ctm = svg.getScreenCTM();
    if (ctm) {
      const pt = svg.createSVGPoint();
      pt.x = clientX;
      pt.y = clientY;
      const transformed = pt.matrixTransform(ctm.inverse());
      return { x: transformed.x, y: transformed.y };
    }
    const rect = svg.getBoundingClientRect();
    const vb = svg.viewBox.baseVal;
    const scaleX = vb.width / Math.max(rect.width, 1);
    const scaleY = vb.height / Math.max(rect.height, 1);
    return {
      x: vb.x + (clientX - rect.left) * scaleX,
      y: vb.y + (clientY - rect.top) * scaleY,
    };
  }, []);

  const displayedNodes = useMemo(() => {
    return (lore?.graph.nodes ?? []).map((n) => {
      const dragPos = dragOffsets[n.id];
      return dragPos ? { ...n, x: dragPos.x, y: dragPos.y } : n;
    });
  }, [lore?.graph.nodes, dragOffsets]);

  const graphNodesById = useMemo(() => {
    const map = new Map<string, LoreGraphNodeDto>();
    displayedNodes.forEach((n) => map.set(n.id, n));
    return map;
  }, [displayedNodes]);

  const fitViewToNodes = useCallback(
    (nodes: LoreGraphNodeDto[], sizeOverride?: { width: number; height: number }) => {
      const size = sizeOverride ?? stageSize;
      const w = Math.max(1, size.width);
      const h = Math.max(1, size.height);
      if (nodes.length === 0) {
        setCamera({ x: 0, y: 0, zoom: 1 });
        return;
      }
      let minX = Infinity;
      let minY = Infinity;
      let maxX = -Infinity;
      let maxY = -Infinity;
      nodes.forEach((n) => {
        minX = Math.min(minX, n.x);
        minY = Math.min(minY, n.y);
        maxX = Math.max(maxX, n.x + n.width);
        maxY = Math.max(maxY, n.y + n.height);
      });
      const pad = 64;
      const boxW = Math.max(1, maxX - minX + pad * 2);
      const boxH = Math.max(1, maxY - minY + pad * 2);
      const fitZoom = Math.min(1, Math.max(0.5, Math.min(w / boxW, h / boxH)));
      const centerX = (minX + maxX) / 2;
      const centerY = (minY + maxY) / 2;
      setCamera({
        x: centerX - w / (2 * fitZoom),
        y: centerY - h / (2 * fitZoom),
        zoom: Number(fitZoom.toFixed(4)),
      });
    },
    [stageSize],
  );

  // Measure the graph stage in CSS pixels so camera world units stay 1:1 with screen pixels.
  useEffect(() => {
    if (activeTab !== "graph") return;
    const stageEl = stageRef.current;
    if (!stageEl) return;

    const updateSize = (width: number, height: number) => {
      const nextW = Math.max(1, Math.round(width));
      const nextH = Math.max(1, Math.round(height));
      setStageSize((prev) =>
        prev.width === nextW && prev.height === nextH ? prev : { width: nextW, height: nextH },
      );
    };

    const rect = stageEl.getBoundingClientRect();
    if (rect.width > 0 && rect.height > 0) {
      updateSize(rect.width, rect.height);
    }

    const observer = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (!entry) return;
      updateSize(entry.contentRect.width, entry.contentRect.height);
    });
    observer.observe(stageEl);

    return () => {
      observer.disconnect();
    };
  }, [activeTab, displayedNodes.length]);

  // Attach a non-passive wheel listener so zooming never scrolls parent containers.
  useEffect(() => {
    if (activeTab !== "graph") return;
    const stageEl = stageRef.current;
    if (!stageEl) return;

    const handleWheel = (event: WheelEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.deltaY === 0) return;

      const rect = stageEl.getBoundingClientRect();
      const localX = event.clientX - rect.left;
      const localY = event.clientY - rect.top;
      const factor = event.deltaY < 0 ? 1.12 : 1 / 1.12;

      setCamera((prev) => {
        const nextZoom = Math.min(2.5, Math.max(0.35, prev.zoom * factor));
        const worldX = prev.x + localX / prev.zoom;
        const worldY = prev.y + localY / prev.zoom;
        return {
          x: worldX - localX / nextZoom,
          y: worldY - localY / nextZoom,
          zoom: Number(nextZoom.toFixed(4)),
        };
      });
    };

    stageEl.addEventListener("wheel", handleWheel, { passive: false });
    return () => {
      stageEl.removeEventListener("wheel", handleWheel);
    };
  }, [activeTab, displayedNodes.length]);

  // Reset auto-fit gate when project closes or switches.
  useEffect(() => {
    if (!hasProject) {
      hasAutoFittedRef.current = false;
    }
  }, [hasProject]);

  // Auto-fit once when a non-empty graph is first opened on the Graph tab.
  useEffect(() => {
    if (activeTab !== "graph" || hasAutoFittedRef.current) return;
    const nodes = lore?.graph.nodes ?? [];
    if (nodes.length === 0) return;
    const stageEl = stageRef.current;
    if (!stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    if (rect.width <= 1 || rect.height <= 1) return;
    const measured = {
      width: Math.max(1, Math.round(rect.width)),
      height: Math.max(1, Math.round(rect.height)),
    };
    hasAutoFittedRef.current = true;
    fitViewToNodes(nodes, measured);
  }, [activeTab, lore?.graph.nodes, fitViewToNodes]);

  const zoomAtViewportCenter = useCallback(
    (delta: number) => {
      const cx = stageSize.width / 2;
      const cy = stageSize.height / 2;
      setCamera((prev) => {
        const nextZoom = Math.min(2.5, Math.max(0.35, prev.zoom + delta));
        const worldX = prev.x + cx / prev.zoom;
        const worldY = prev.y + cy / prev.zoom;
        return {
          x: worldX - cx / nextZoom,
          y: worldY - cy / nextZoom,
          zoom: Number(nextZoom.toFixed(4)),
        };
      });
    },
    [stageSize.height, stageSize.width],
  );

  const svgViewBox = useMemo(
    () => ({
      minX: camera.x,
      minY: camera.y,
      width: stageSize.width / camera.zoom,
      height: stageSize.height / camera.zoom,
    }),
    [camera, stageSize],
  );

  const selectedNode = selectedNodeId ? graphNodesById.get(selectedNodeId) ?? null : null;
  const selectedConnector = useMemo(
    () => lore?.graph.connectors.find((c) => c.id === selectedConnectorId) ?? null,
    [lore?.graph.connectors, selectedConnectorId],
  );

  useEffect(() => {
    if (!selectedNode) return;
    setNodeLabel(selectedNode.label);
    setNodeType(selectedNode.nodeType || "concept");
    setNodeColor(/^#[0-9a-fA-F]{3,8}$/.test(selectedNode.color) ? selectedNode.color : "#3b82f6");
    setNodeLoreId(selectedNode.loreId || "");
    setNodeNotes(selectedNode.notes || "");
    const firstOther = displayedNodes.find((n) => n.id !== selectedNode.id);
    setConnectTargetId((prev) =>
      prev && prev !== selectedNode.id && displayedNodes.some((n) => n.id === prev)
        ? prev
        : firstOther?.id ?? "",
    );
  }, [selectedNode?.id, selectedNode?.label, selectedNode?.nodeType, selectedNode?.color, selectedNode?.loreId, selectedNode?.notes, displayedNodes]);

  const handleAddGraphNodeAt = async (x?: number, y?: number) => {
    if (graphBusy) return;
    const existingCount = lore?.graph.nodes.length ?? 0;
    const spawnX =
      typeof x === "number"
        ? x
        : existingCount === 0
          ? 80
          : 100 + (existingCount % 3) * 220;
    const spawnY =
      typeof y === "number"
        ? y
        : existingCount === 0
          ? 90
          : 100 + Math.floor(existingCount / 3) * 120;

    setGraphBusy(true);
    setActionError("");
    try {
      const updated = await api.upsertLoreGraphNode({
        label: t("lore.graph.defaultNodeLabel", { num: existingCount + 1 }),
        nodeType: "concept",
        x: Math.round(spawnX),
        y: Math.round(spawnY),
        color: "#3b82f6",
        notes: "",
      });
      const added = updated.graph.nodes[updated.graph.nodes.length - 1];
      setSelectedConnectorId(null);
      applyLoreGraphUpdate(updated, added?.id ?? null);
      requestAnimationFrame(() => inspectorLabelRef.current?.focus());
    } catch (err) {
      setActionError(err instanceof Error ? err.message : String(err));
    } finally {
      setGraphBusy(false);
    }
  };

  const handleSaveSelectedNode = async (event?: FormEvent) => {
    event?.preventDefault();
    if (!selectedNode || savingNode) return;
    if (!nodeLabel.trim()) {
      setActionError(t("lore.err.nodeLabelEmpty"));
      return;
    }
    setSavingNode(true);
    setActionError("");
    try {
      const updated = await api.upsertLoreGraphNode({
        id: selectedNode.id,
        label: nodeLabel.trim(),
        nodeType,
        x: selectedNode.x,
        y: selectedNode.y,
        color: nodeColor,
        notes: nodeNotes,
        loreId: nodeLoreId,
      });
      applyLoreGraphUpdate(updated, selectedNode.id);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : String(err));
    } finally {
      setSavingNode(false);
    }
  };

  const handleDeleteNode = async (id: string) => {
    if (graphBusy) return;
    setGraphBusy(true);
    setActionError("");
    try {
      const updated = await api.deleteLoreGraphNode(id);
      if (connectSourceId === id) setConnectSourceId(null);
      applyLoreGraphUpdate(updated, updated.graph.nodes[0]?.id ?? null);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : String(err));
    } finally {
      setGraphBusy(false);
    }
  };

  const handleConnectNodes = async (
    fromId: string,
    toId: string,
    arrow = "->",
    label = "related",
  ) => {
    if (graphBusy || !fromId || !toId || fromId === toId) return;
    setGraphBusy(true);
    setActionError("");
    try {
      const updated = await api.connectLoreGraphNodes(fromId, toId, arrow, label.trim() || "related");
      const newEdge = updated.graph.connectors[updated.graph.connectors.length - 1];
      applyLoreGraphUpdate(updated, fromId);
      if (newEdge) {
        setSelectedConnectorId(newEdge.id);
      }
    } catch (err) {
      setActionError(err instanceof Error ? err.message : String(err));
    } finally {
      setGraphBusy(false);
    }
  };

  const handleDeleteConnector = async (connectorId: string) => {
    if (graphBusy) return;
    setGraphBusy(true);
    setActionError("");
    try {
      const updated = await api.deleteLoreGraphConnector(connectorId);
      setSelectedConnectorId(null);
      applyLoreGraphUpdate(updated);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : String(err));
    } finally {
      setGraphBusy(false);
    }
  };

  const handleAutoLayout = async () => {
    if (graphBusy) return;
    setGraphBusy(true);
    setActionError("");
    try {
      const updated = await api.autoLayoutLoreGraph();
      applyLoreGraphUpdate(updated);
      fitViewToNodes(updated.graph.nodes);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : String(err));
    } finally {
      setGraphBusy(false);
    }
  };

  const handleNodePointerDown = (
    event: ReactPointerEvent<SVGGElement>,
    node: LoreGraphNodeDto,
  ) => {
    if (event.button !== 0 || connectMode) return;
    event.preventDefault();
    event.stopPropagation();
    try {
      svgRef.current?.setPointerCapture(event.pointerId);
    } catch {
      // Ignore pointer capture errors from synthetic events.
    }
    latestDragPosRef.current = null;
    dragSessionRef.current = {
      kind: "node",
      nodeId: node.id,
      startClientX: event.clientX,
      startClientY: event.clientY,
      origX: node.x,
      origY: node.y,
      zoomAtStart: camera.zoom,
      moved: false,
    };
    setIsInteracting(true);
    lockPageSelection(true);
  };

  const handleSvgPointerDown = (event: ReactPointerEvent<SVGSVGElement>) => {
    if (event.button !== 0) return;
    if (event.target !== event.currentTarget) return;
    event.preventDefault();
    try {
      svgRef.current?.setPointerCapture(event.pointerId);
    } catch {
      // Ignore pointer capture errors from synthetic events.
    }
    dragSessionRef.current = {
      kind: "pan",
      startClientX: event.clientX,
      startClientY: event.clientY,
      origCamX: camera.x,
      origCamY: camera.y,
      zoomAtStart: camera.zoom,
    };
    setIsInteracting(true);
    lockPageSelection(true);
  };

  const handleSvgPointerMove = (event: ReactPointerEvent<SVGSVGElement>) => {
    const sess = dragSessionRef.current;
    if (!sess) return;
    event.preventDefault();
    if (sess.kind === "node") {
      const dx = (event.clientX - sess.startClientX) / sess.zoomAtStart;
      const dy = (event.clientY - sess.startClientY) / sess.zoomAtStart;
      if (Math.hypot(dx, dy) > 2) {
        sess.moved = true;
      }
      if (sess.moved) {
        const nextX = Math.round((sess.origX + dx) * 10) / 10;
        const nextY = Math.round((sess.origY + dy) * 10) / 10;
        latestDragPosRef.current = { nodeId: sess.nodeId, x: nextX, y: nextY };
        setDragOffsets((prev) => ({ ...prev, [sess.nodeId]: { x: nextX, y: nextY } }));
      }
    } else if (sess.kind === "pan") {
      const dx = (event.clientX - sess.startClientX) / sess.zoomAtStart;
      const dy = (event.clientY - sess.startClientY) / sess.zoomAtStart;
      setCamera((prev) => ({
        ...prev,
        x: Math.round((sess.origCamX - dx) * 10) / 10,
        y: Math.round((sess.origCamY - dy) * 10) / 10,
      }));
    }
  };

  const endPointerSession = async (event: ReactPointerEvent<SVGSVGElement>, cancelled: boolean) => {
    const sess = dragSessionRef.current;
    dragSessionRef.current = null;
    setIsInteracting(false);
    lockPageSelection(false);
    if (!sess) return;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    const latestPos = latestDragPosRef.current;
    latestDragPosRef.current = null;
    if (sess.kind === "node" && sess.moved) {
      justDraggedNodeRef.current = true;
      const finalPos =
        !cancelled && latestPos && latestPos.nodeId === sess.nodeId
          ? { x: latestPos.x, y: latestPos.y }
          : !cancelled
            ? dragOffsets[sess.nodeId]
            : undefined;
      if (finalPos) {
        try {
          const updated = await api.moveLoreGraphNode(sess.nodeId, finalPos.x, finalPos.y);
          applyLoreGraphUpdate(updated, sess.nodeId);
        } catch (err) {
          setActionError(err instanceof Error ? err.message : String(err));
        } finally {
          setDragOffsets((prev) => {
            const next = { ...prev };
            delete next[sess.nodeId];
            return next;
          });
        }
      } else {
        setDragOffsets((prev) => {
          const next = { ...prev };
          delete next[sess.nodeId];
          return next;
        });
      }
    }
  };

  const handleSvgPointerUp = (event: ReactPointerEvent<SVGSVGElement>) => {
    void endPointerSession(event, false);
  };

  const handleSvgPointerCancel = (event: ReactPointerEvent<SVGSVGElement>) => {
    void endPointerSession(event, true);
  };

  const handleNodeClick = (event: ReactMouseEvent<SVGGElement>, node: LoreGraphNodeDto) => {
    event.stopPropagation();
    if (justDraggedNodeRef.current) {
      justDraggedNodeRef.current = false;
      return;
    }
    if (connectMode) {
      if (!connectSourceId) {
        setConnectSourceId(node.id);
        setSelectedNodeId(node.id);
        setSelectedConnectorId(null);
      } else if (connectSourceId === node.id) {
        setConnectSourceId(null);
      } else {
        const src = connectSourceId;
        setConnectMode(false);
        setConnectSourceId(null);
        void handleConnectNodes(src, node.id, "->", "related");
      }
      return;
    }
    setSelectedNodeId(node.id);
    setSelectedConnectorId(null);
  };

  const handleNodeKeyDown = (event: ReactKeyboardEvent<SVGGElement>, node: LoreGraphNodeDto) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      if (connectMode) {
        if (!connectSourceId) {
          setConnectSourceId(node.id);
          setSelectedNodeId(node.id);
        } else if (connectSourceId !== node.id) {
          const src = connectSourceId;
          setConnectMode(false);
          setConnectSourceId(null);
          void handleConnectNodes(src, node.id, "->", "related");
        }
        return;
      }
      setSelectedNodeId(node.id);
      setSelectedConnectorId(null);
      if (event.key === "Enter") {
        requestAnimationFrame(() => inspectorLabelRef.current?.focus());
      }
      return;
    }

    if (event.key === "Delete" || event.key === "Backspace") {
      event.preventDefault();
      void handleDeleteNode(node.id);
      return;
    }

    const step = event.shiftKey ? 4 : 16;
    let dx = 0;
    let dy = 0;
    if (event.key === "ArrowLeft") dx = -step;
    else if (event.key === "ArrowRight") dx = step;
    else if (event.key === "ArrowUp") dy = -step;
    else if (event.key === "ArrowDown") dy = step;
    if (dx !== 0 || dy !== 0) {
      event.preventDefault();
      void api
        .moveLoreGraphNode(node.id, node.x + dx, node.y + dy)
        .then((updated) => applyLoreGraphUpdate(updated, node.id))
        .catch((err) => setActionError(err instanceof Error ? err.message : String(err)));
    }
  };

  const entityLinkOptions: SelectOption[] = useMemo(
    () => [
      { value: "", label: t("lore.graph.noneUnlinked") },
      ...(lore?.entities ?? []).map((e) => ({
        value: e.id,
        label: `${e.name} (${e.category})`,
      })),
    ],
    [lore?.entities, t],
  );

  const connectTargetOptions: SelectOption[] = useMemo(
    () =>
      displayedNodes
        .filter((n) => n.id !== selectedNodeId)
        .map((n) => ({ value: n.id, label: `${n.label} (#${n.id})` })),
    [displayedNodes, selectedNodeId],
  );

  return (
    <section className="lore-screen" aria-label={t("lore.ariaLabel")}>
      <header className="lore-screen__header">
        <div className="lore-screen__header-left">
          {showHeaderBack && (
            <>
              <Button variant="text" size="sm" icon="arrow_back" onClick={onBack}>
                {t("lore.backToEditor")}
              </Button>
              <span className="lore-screen__divider" aria-hidden="true" />
            </>
          )}
          <div className="lore-screen__title-group">
            <Icon name="account_tree" size={20} className="lore-screen__icon" />
            <div>
              <h1 className="lore-screen__title">{t("lore.title")}</h1>
              {projectTitle && (
                <p className="lore-screen__subtitle">{projectTitle}</p>
              )}
            </div>
          </div>
        </div>

        <div
          className="editor-mode-track"
          role="tablist"
          aria-label={t("lore.tabsAria")}
          onKeyDown={handleTabKeyDown}
        >
          {loreTabs.map((tab) => {
            const isSelected = activeTab === tab.id;
            const badgeCount =
              tab.id === "entities"
                ? lore?.entities.length
                : tab.id === "timeline"
                  ? lore?.historyEvents.length
                  : tab.id === "conflicts"
                    ? lore?.conflicts.length
                    : lore?.graph.nodes.length;

            return (
              <button
                key={tab.id}
                type="button"
                role="tab"
                id={`${baseId}-tab-${tab.id}`}
                aria-selected={isSelected}
                aria-controls={`${baseId}-panel-${tab.id}`}
                className={`editor-mode-tab${isSelected ? " is-active" : ""}`}
                onClick={() => setActiveTab(tab.id)}
              >
                <Icon name={tab.icon} size={15} />
                <span>{tab.label}</span>
                {lore && badgeCount !== undefined && (
                  <span className="lore-tab-count">{badgeCount}</span>
                )}
              </button>
            );
          })}
        </div>
      </header>

      <div className={`lore-screen__body${activeTab === "graph" ? " is-graph-tab" : ""}`}>
        {!hasProject ? (
          <div className="lore-screen__center-state">
            <EmptyStateCard
              icon="folder_off"
              title={t("lore.noProjectTitle")}
              description={t("lore.noProjectDesc")}
              actionLabel={t("lore.backToEditor")}
              actionIcon="arrow_back"
              onAction={onBack}
            />
          </div>
        ) : loading && !lore ? (
          <div className="lore-screen__center-state">
            <LoadingStateCard
              title={t("lore.loadingTitle")}
              detail={t("lore.loadingDetail")}
            />
          </div>
        ) : loadError && !lore ? (
          <div className="lore-screen__center-state">
            <ErrorStateCard
              title={t("lore.loadErrorTitle")}
              cause={loadError}
              onRetry={() => void loadLore()}
            />
          </div>
        ) : lore ? (
          <>
            {actionError && (
              <div className="modal-alert is-error lore-screen__alert" role="alert">
                <Icon name="error" size={18} />
                <span>{actionError}</span>
              </div>
            )}

            {activeTab === "entities" && (
              <div
                id={`${baseId}-panel-entities`}
                role="tabpanel"
                aria-labelledby={`${baseId}-tab-entities`}
                className="lore-two-col"
              >
                <div className="lore-list-col">
                  <div className="lore-col-header">
                    <h2 className="lore-col-header__title">
                      {t("lore.entities.heading", { count: lore.entities.length })}
                    </h2>
                  </div>

                  {lore.entities.length === 0 ? (
                    <EmptyStateCard
                      icon="category"
                      title={t("lore.entities.emptyTitle")}
                      description={t("lore.entities.emptyDesc")}
                    />
                  ) : (
                    <div className="lore-card-list" role="list">
                      {lore.entities.map((entity) => (
                        <article key={entity.id} className="lore-card" role="listitem">
                          <div className="lore-card__header">
                            <div className="lore-card__title-group">
                              <h3 className="lore-card__title">{entity.name}</h3>
                              <span className="status-pill">{entity.category}</span>
                            </div>
                            <Button
                              variant="icon"
                              size="sm"
                              icon="delete"
                              aria-label={t("lore.entities.deleteAria", { name: entity.name })}
                              disabled={deletingEntityId === entity.id}
                              onClick={() => void handleDeleteEntity(entity.id)}
                            />
                          </div>
                          {entity.description && (
                            <p className="lore-card__body">{entity.description}</p>
                          )}
                          {(entity.tags.length > 0 || entity.chaptersReferenced.length > 0) && (
                            <div className="lore-card__footer">
                              {entity.tags.map((tag) => (
                                <span key={tag} className="tag-chip">
                                  {tag}
                                </span>
                              ))}
                              {entity.chaptersReferenced.map((ch) => (
                                <span key={ch} className="tag-chip is-muted">
                                  {t("lore.entities.chapterShort", { chapter: ch })}
                                </span>
                              ))}
                            </div>
                          )}
                        </article>
                      ))}
                    </div>
                  )}
                </div>

                <aside className="lore-form-col" aria-label={t("lore.entities.formAria")}>
                  <form className="lore-panel-form" onSubmit={handleAddEntity}>
                    <h2 className="lore-panel-form__title">{t("lore.entities.formTitle")}</h2>

                    <div className="form-field">
                      <label htmlFor={`${baseId}-ent-name`} className="form-field__label">
                        {t("lore.entities.nameLabel")}
                      </label>
                      <input
                        id={`${baseId}-ent-name`}
                        type="text"
                        className="form-input"
                        value={entName}
                        onChange={(e) => setEntName(e.target.value)}
                        placeholder={t("lore.entities.namePlaceholder")}
                        disabled={addingEntity}
                      />
                    </div>

                    <SelectField
                      id={`${baseId}-ent-cat`}
                      label={t("lore.entities.categoryLabel")}
                      value={entCategory}
                      options={entityCategoryOptions}
                      onChange={setEntCategory}
                      disabled={addingEntity}
                    />

                    <div className="form-field">
                      <label htmlFor={`${baseId}-ent-desc`} className="form-field__label">
                        {t("lore.entities.descLabel")}
                      </label>
                      <textarea
                        id={`${baseId}-ent-desc`}
                        rows={4}
                        className="form-textarea"
                        value={entDescription}
                        onChange={(e) => setEntDescription(e.target.value)}
                        placeholder={t("lore.entities.descPlaceholder")}
                        disabled={addingEntity}
                      />
                    </div>

                    <div className="form-field">
                      <label htmlFor={`${baseId}-ent-tags`} className="form-field__label">
                        {t("lore.entities.tagsLabel")}
                      </label>
                      <input
                        id={`${baseId}-ent-tags`}
                        type="text"
                        className="form-input"
                        value={entTags}
                        onChange={(e) => setEntTags(e.target.value)}
                        placeholder={t("lore.entities.tagsPlaceholder")}
                        disabled={addingEntity}
                      />
                    </div>

                    <Button
                      type="submit"
                      variant="primary"
                      icon="add"
                      disabled={addingEntity}
                      fullWidth
                    >
                      {addingEntity ? t("lore.entities.adding") : t("lore.entities.addBtn")}
                    </Button>
                  </form>
                </aside>
              </div>
            )}

            {activeTab === "timeline" && (
              <div
                id={`${baseId}-panel-timeline`}
                role="tabpanel"
                aria-labelledby={`${baseId}-tab-timeline`}
                className="lore-two-col"
              >
                <div className="lore-list-col">
                  <div className="lore-col-header">
                    <h2 className="lore-col-header__title">
                      {t("lore.timeline.heading", { count: lore.historyEvents.length })}
                    </h2>
                  </div>

                  {lore.historyEvents.length === 0 ? (
                    <EmptyStateCard
                      icon="timeline"
                      title={t("lore.timeline.emptyTitle")}
                      description={t("lore.timeline.emptyDesc")}
                    />
                  ) : (
                    <div className="lore-card-list" role="list">
                      {lore.historyEvents.map((ev) => (
                        <article key={ev.id} className="lore-card" role="listitem">
                          <div className="lore-card__header">
                            <div className="lore-card__title-group">
                              <h3 className="lore-card__title">{ev.title}</h3>
                              {ev.eraOrDate && (
                                <span className="status-pill">{ev.eraOrDate}</span>
                              )}
                            </div>
                            <span className="tag-chip is-muted">
                              {t("lore.timeline.chapterLabel", { chapter: ev.storyChapter })}
                            </span>
                          </div>
                          {ev.summary && <p className="lore-card__body">{ev.summary}</p>}
                          {ev.impact && (
                            <p className="lore-card__impact">
                              <strong>{t("lore.timeline.impactPrefix")}</strong> {ev.impact}
                            </p>
                          )}
                        </article>
                      ))}
                    </div>
                  )}
                </div>

                <aside className="lore-form-col" aria-label={t("lore.timeline.formAria")}>
                  <form className="lore-panel-form" onSubmit={handleAddEvent}>
                    <h2 className="lore-panel-form__title">{t("lore.timeline.formTitle")}</h2>

                    <div className="form-field">
                      <label htmlFor={`${baseId}-ev-title`} className="form-field__label">
                        {t("lore.timeline.titleLabel")}
                      </label>
                      <input
                        id={`${baseId}-ev-title`}
                        type="text"
                        className="form-input"
                        value={evTitle}
                        onChange={(e) => setEvTitle(e.target.value)}
                        placeholder={t("lore.timeline.titlePlaceholder")}
                        disabled={addingEvent}
                      />
                    </div>

                    <div className="form-field">
                      <label htmlFor={`${baseId}-ev-era`} className="form-field__label">
                        {t("lore.timeline.eraLabel")}
                      </label>
                      <input
                        id={`${baseId}-ev-era`}
                        type="text"
                        className="form-input"
                        value={evEra}
                        onChange={(e) => setEvEra(e.target.value)}
                        placeholder={t("lore.timeline.eraPlaceholder")}
                        disabled={addingEvent}
                      />
                    </div>

                    <div className="form-field">
                      <label htmlFor={`${baseId}-ev-summary`} className="form-field__label">
                        {t("lore.timeline.summaryLabel")}
                      </label>
                      <textarea
                        id={`${baseId}-ev-summary`}
                        rows={3}
                        className="form-textarea"
                        value={evSummary}
                        onChange={(e) => setEvSummary(e.target.value)}
                        placeholder={t("lore.timeline.summaryPlaceholder")}
                        disabled={addingEvent}
                      />
                    </div>

                    <div className="form-field">
                      <label htmlFor={`${baseId}-ev-impact`} className="form-field__label">
                        {t("lore.timeline.impactLabel")}
                      </label>
                      <textarea
                        id={`${baseId}-ev-impact`}
                        rows={3}
                        className="form-textarea"
                        value={evImpact}
                        onChange={(e) => setEvImpact(e.target.value)}
                        placeholder={t("lore.timeline.impactPlaceholder")}
                        disabled={addingEvent}
                      />
                    </div>

                    <Button
                      type="submit"
                      variant="primary"
                      icon="add"
                      disabled={addingEvent}
                      fullWidth
                    >
                      {addingEvent ? t("lore.timeline.adding") : t("lore.timeline.addBtn")}
                    </Button>
                  </form>
                </aside>
              </div>
            )}

            {activeTab === "conflicts" && (
              <div
                id={`${baseId}-panel-conflicts`}
                role="tabpanel"
                aria-labelledby={`${baseId}-tab-conflicts`}
                className="lore-conflicts-pane"
              >
                <div className="lore-col-header">
                  <h2 className="lore-col-header__title">
                    {t("lore.conflicts.heading", { count: lore.conflicts.length })}
                  </h2>
                </div>

                {lore.conflicts.length === 0 ? (
                  <EmptyStateCard
                    icon="verified"
                    title={t("lore.conflicts.emptyTitle")}
                    description={t("lore.conflicts.emptyDesc")}
                  />
                ) : (
                  <div className="lore-card-list" role="list">
                    {lore.conflicts.map((conflict) => {
                      const sevLower = conflict.severity.toLowerCase();
                      const sevTone =
                        sevLower.includes("high") || sevLower.includes("err")
                          ? "is-danger"
                          : sevLower.includes("warn") || sevLower.includes("med")
                            ? "is-warning"
                            : "";
                      return (
                        <article key={conflict.id} className="lore-card" role="listitem">
                          <div className="lore-card__header">
                            <div className="lore-card__title-group">
                              <Icon
                                name={sevTone === "is-danger" ? "error" : "warning"}
                                size={18}
                                className={`lore-conflict-icon ${sevTone}`}
                              />
                              <h3 className="lore-card__title">{conflict.title}</h3>
                            </div>
                            <div className="lore-card__badges">
                              <span className={`status-pill ${sevTone}`}>{conflict.severity}</span>
                              <span className="status-pill">{conflict.status}</span>
                            </div>
                          </div>
                          <p className="lore-card__body">{conflict.description}</p>
                          <div className="lore-card__footer">
                            <span className="tag-chip is-muted">
                              {t("lore.conflicts.chapterVs", {
                                a: conflict.chapterA,
                                b: conflict.chapterB,
                              })}
                            </span>
                          </div>
                        </article>
                      );
                    })}
                  </div>
                )}
              </div>
            )}

            {activeTab === "graph" && (
              <div
                id={`${baseId}-panel-graph`}
                role="tabpanel"
                aria-labelledby={`${baseId}-tab-graph`}
                className={`lore-graph-split${showDslPane ? "" : " is-canvas-only"}`}
              >
                <div className="lore-graph-canvas-pane">
                  <div className="lore-graph-toolbar">
                    <div className="lore-graph-toolbar__meta">
                      <h2 className="lore-col-header__title">
                        {lore.graph.title || t("lore.graph.defaultTitle")}
                      </h2>
                      <span className="lore-graph-toolbar__counts">
                        {t("lore.graph.counts", {
                          nodes: lore.graph.nodes.length,
                          nodeUnit:
                            lore.graph.nodes.length === 1
                              ? t("lore.graph.nodeOne")
                              : t("lore.graph.nodeMany"),
                          edges: lore.graph.connectors.length,
                          edgeUnit:
                            lore.graph.connectors.length === 1
                              ? t("lore.graph.edgeOne")
                              : t("lore.graph.edgeMany"),
                        })}
                      </span>
                    </div>
                    <div className="lore-graph-toolbar__controls">
                      <Button
                        variant="tonal"
                        size="sm"
                        icon="add"
                        disabled={graphBusy}
                        onClick={() => void handleAddGraphNodeAt()}
                      >
                        {t("lore.graph.addNode")}
                      </Button>
                      <Button
                        variant={connectMode ? "primary" : "outlined"}
                        size="sm"
                        icon="conversion_path"
                        aria-pressed={connectMode}
                        disabled={graphBusy || displayedNodes.length < 2}
                        onClick={() => {
                          setConnectMode((prev) => !prev);
                          setConnectSourceId(selectedNodeId);
                        }}
                      >
                        {connectMode
                          ? connectSourceId
                            ? t("lore.graph.pickTarget")
                            : t("lore.graph.pickSource")
                          : t("lore.graph.connect")}
                      </Button>
                      <Button
                        variant="outlined"
                        size="sm"
                        icon="auto_awesome_mosaic"
                        disabled={graphBusy || displayedNodes.length === 0}
                        onClick={() => void handleAutoLayout()}
                      >
                        {t("lore.graph.autoLayout")}
                      </Button>
                      <Button
                        variant="icon"
                        size="sm"
                        icon="zoom_out"
                        aria-label={t("lore.graph.zoomOutAria")}
                        onClick={() => zoomAtViewportCenter(-0.15)}
                      />
                      <span className="lore-graph-zoom-pct">{Math.round(camera.zoom * 100)}%</span>
                      <Button
                        variant="icon"
                        size="sm"
                        icon="zoom_in"
                        aria-label={t("lore.graph.zoomInAria")}
                        onClick={() => zoomAtViewportCenter(0.15)}
                      />
                      <Button
                        variant="outlined"
                        size="sm"
                        onClick={() => fitViewToNodes(lore.graph.nodes)}
                      >
                        {t("lore.graph.resetView")}
                      </Button>
                      <Button
                        variant="outlined"
                        size="sm"
                        icon="code"
                        aria-pressed={showDslPane}
                        onClick={() => setShowDslPane((v) => !v)}
                      >
                        {showDslPane ? t("lore.graph.hideDsl") : t("lore.graph.showDsl")}
                      </Button>
                    </div>
                  </div>

                  {connectMode && (
                    <div className="lore-connect-banner" role="status">
                      <Icon name="conversion_path" size={16} />
                      <span>
                        {connectSourceId
                          ? t("lore.graph.connectBannerSource", {
                              source: graphNodesById.get(connectSourceId)?.label ?? connectSourceId,
                            })
                          : t("lore.graph.connectBannerIdle")}
                      </span>
                      <Button
                        variant="text"
                        size="sm"
                        onClick={() => {
                          setConnectMode(false);
                          setConnectSourceId(null);
                        }}
                      >
                        {t("lore.graph.cancel")}
                      </Button>
                    </div>
                  )}

                  {displayedNodes.length === 0 ? (
                    <EmptyStateCard
                      icon="account_tree"
                      title={t("lore.graph.emptyTitle")}
                      description={t("lore.graph.emptyDesc")}
                      actionLabel={t("lore.graph.addFirstNode")}
                      actionIcon="add"
                      onAction={() => void handleAddGraphNodeAt(80, 90)}
                    />
                  ) : (
                    <div
                      ref={stageRef}
                      className={`lore-svg-stage${connectMode ? " is-connect-mode" : ""}${isInteracting ? " is-dragging" : ""}`}
                    >
                      <svg
                        ref={svgRef}
                        className="lore-svg"
                        viewBox={`${svgViewBox.minX} ${svgViewBox.minY} ${svgViewBox.width} ${svgViewBox.height}`}
                        role="region"
                        aria-label={t("lore.graph.canvasAria", { title: lore.graph.title })}
                        onPointerDown={handleSvgPointerDown}
                        onPointerMove={handleSvgPointerMove}
                        onPointerUp={handleSvgPointerUp}
                        onPointerCancel={handleSvgPointerCancel}
                        onDoubleClick={(e) => {
                          if (e.target !== e.currentTarget) return;
                          const pt = clientPointToSvg(e.clientX, e.clientY);
                          void handleAddGraphNodeAt(pt.x - 85, pt.y - 36);
                        }}
                      >
                        <defs>
                          <marker
                            id={`${baseId}-arrow`}
                            viewBox="0 0 10 10"
                            refX="9"
                            refY="5"
                            markerWidth="7"
                            markerHeight="7"
                            orient="auto-start-reverse"
                          >
                            <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--color-border-outline)" />
                          </marker>
                          <marker
                            id={`${baseId}-arrow-active`}
                            viewBox="0 0 10 10"
                            refX="9"
                            refY="5"
                            markerWidth="7"
                            markerHeight="7"
                            orient="auto-start-reverse"
                          >
                            <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--color-accent-text)" />
                          </marker>
                        </defs>

                        {lore.graph.connectors.map((conn: LoreGraphConnectorDto, idx) => {
                          const fromNode = graphNodesById.get(conn.fromId);
                          const toNode = graphNodesById.get(conn.toId);
                          if (!fromNode || !toNode) return null;
                          const pts = computeConnectorEndpoints(fromNode, toNode);
                          const hasEndArrow = conn.style.includes("->");
                          const hasStartArrow = conn.style.startsWith("<");
                          const isBroken = conn.style === "-x";
                          const isEdgeSelected = selectedConnectorId === conn.id;
                          const markerRef = isEdgeSelected
                            ? `url(#${baseId}-arrow-active)`
                            : `url(#${baseId}-arrow)`;

                          return (
                            <g
                              key={conn.id || `${conn.fromId}-${conn.toId}-${idx}`}
                              className={`lore-svg-edge${isEdgeSelected ? " is-selected" : ""}`}
                              role="button"
                              tabIndex={0}
                              aria-label={t("lore.graph.edgeAria", {
                                from: fromNode.label,
                                to: toNode.label,
                                label: conn.label || conn.style,
                              })}
                              aria-pressed={isEdgeSelected}
                              onClick={(e) => {
                                e.stopPropagation();
                                setSelectedConnectorId(conn.id);
                                setSelectedNodeId(null);
                              }}
                              onKeyDown={(e) => {
                                if (e.key === "Enter" || e.key === " ") {
                                  e.preventDefault();
                                  setSelectedConnectorId(conn.id);
                                  setSelectedNodeId(null);
                                } else if (e.key === "Delete" || e.key === "Backspace") {
                                  e.preventDefault();
                                  void handleDeleteConnector(conn.id);
                                }
                              }}
                            >
                              <line
                                x1={pts.x1}
                                y1={pts.y1}
                                x2={pts.x2}
                                y2={pts.y2}
                                stroke="transparent"
                                strokeWidth={14}
                              />
                              <line
                                x1={pts.x1}
                                y1={pts.y1}
                                x2={pts.x2}
                                y2={pts.y2}
                                stroke={
                                  isBroken
                                    ? "var(--color-status-danger)"
                                    : isEdgeSelected
                                      ? "var(--color-accent-text)"
                                      : "var(--color-border-outline)"
                                }
                                strokeWidth={isEdgeSelected ? 2.75 : 2}
                                strokeDasharray={isBroken ? "5 4" : undefined}
                                markerEnd={hasEndArrow ? markerRef : undefined}
                                markerStart={hasStartArrow ? markerRef : undefined}
                              />
                              {conn.label && (
                                <g transform={`translate(${pts.mx}, ${pts.my})`}>
                                  <rect
                                    x={-Math.max(28, conn.label.length * 3.6 + 8)}
                                    y={-10}
                                    width={Math.max(56, conn.label.length * 7.2 + 16)}
                                    height={20}
                                    rx={6}
                                    fill={
                                      isEdgeSelected
                                        ? "var(--color-accent-tonal-bg)"
                                        : "var(--color-surface-elevated)"
                                    }
                                    stroke={
                                      isEdgeSelected
                                        ? "var(--color-focus-ring)"
                                        : "var(--color-border-subtle)"
                                    }
                                  />
                                  <text
                                    x={0}
                                    y={4}
                                    textAnchor="middle"
                                    className="lore-svg-edge__label"
                                  >
                                    {conn.label}
                                  </text>
                                </g>
                              )}
                            </g>
                          );
                        })}

                        {displayedNodes.map((node) => {
                          const isSelected = node.id === selectedNodeId;
                          const isConnectSrc = connectMode && connectSourceId === node.id;
                          const accent = /^#[0-9a-fA-F]{3,8}$/.test(node.color)
                            ? node.color
                            : "var(--color-accent-primary)";
                          return (
                            <g
                              key={node.id}
                              transform={`translate(${node.x}, ${node.y})`}
                              className={`lore-svg-node${isSelected ? " is-selected" : ""}${isConnectSrc ? " is-connect-source" : ""}`}
                              role="button"
                              tabIndex={0}
                              aria-label={t("lore.graph.nodeAria", {
                                label: node.label,
                                type: node.nodeType,
                              })}
                              aria-pressed={isSelected}
                              onPointerDown={(e) => handleNodePointerDown(e, node)}
                              onClick={(e) => handleNodeClick(e, node)}
                              onDoubleClick={(e) => {
                                e.stopPropagation();
                                setSelectedNodeId(node.id);
                                setSelectedConnectorId(null);
                                requestAnimationFrame(() => inspectorLabelRef.current?.focus());
                              }}
                              onKeyDown={(e) => handleNodeKeyDown(e, node)}
                            >
                              <rect
                                x={0}
                                y={0}
                                width={node.width}
                                height={node.height}
                                rx={10}
                                fill="var(--color-surface-elevated)"
                                stroke={
                                  isConnectSrc || isSelected
                                    ? "var(--color-focus-ring)"
                                    : "var(--color-border-outline)"
                                }
                                strokeWidth={isConnectSrc || isSelected ? 2.5 : 1.25}
                              />
                              <rect
                                x={0}
                                y={0}
                                width={6}
                                height={node.height}
                                rx={3}
                                fill={accent}
                              />
                              <text x={16} y={24} className="lore-svg-node__type">
                                {node.nodeType.toUpperCase()}
                              </text>
                              <text x={16} y={46} className="lore-svg-node__label">
                                {node.label.length > 20
                                  ? `${node.label.slice(0, 19)}...`
                                  : node.label}
                              </text>
                              <text x={16} y={64} className="lore-svg-node__id">
                                #{node.id}
                              </text>
                            </g>
                          );
                        })}
                      </svg>
                    </div>
                  )}

                  {selectedNode && (
                    <form
                      className="lore-node-inspector"
                      onSubmit={(e) => void handleSaveSelectedNode(e)}
                    >
                      <div className="lore-node-inspector__top">
                        <span className="lore-node-inspector__heading">
                          {t("lore.graph.editing")} <code>#{selectedNode.id}</code>
                        </span>
                        <span className="lore-node-inspector__coords">
                          pos({Math.round(selectedNode.x)}, {Math.round(selectedNode.y)})
                        </span>
                        <div className="lore-node-inspector__top-actions">
                          <Button
                            type="submit"
                            variant="tonal"
                            size="sm"
                            icon="save"
                            disabled={savingNode || graphBusy}
                          >
                            {savingNode ? t("lore.graph.saving") : t("lore.graph.saveNode")}
                          </Button>
                          <Button
                            type="button"
                            variant="outlined"
                            size="sm"
                            icon="delete"
                            disabled={graphBusy}
                            onClick={() => void handleDeleteNode(selectedNode.id)}
                          >
                            {t("lore.graph.delete")}
                          </Button>
                        </div>
                      </div>

                      <div className="lore-node-inspector__grid">
                        <div className="form-field">
                          <label htmlFor={`${baseId}-insp-label`} className="form-field__label">
                            {t("lore.graph.label")}
                          </label>
                          <input
                            ref={inspectorLabelRef}
                            id={`${baseId}-insp-label`}
                            type="text"
                            className="form-input"
                            value={nodeLabel}
                            onChange={(e) => setNodeLabel(e.target.value)}
                          />
                        </div>

                        <SelectField
                          id={`${baseId}-insp-type`}
                          label={t("lore.graph.nodeType")}
                          value={nodeType}
                          options={nodeTypeOptions}
                          onChange={setNodeType}
                        />

                        <SelectField
                          id={`${baseId}-insp-entity`}
                          label={t("lore.graph.linkedEntity")}
                          value={nodeLoreId}
                          options={entityLinkOptions}
                          onChange={setNodeLoreId}
                        />

                        <div className="form-field">
                          <span className="form-field__label">{t("lore.graph.accentStripe")}</span>
                          <div className="lore-swatch-row" role="group" aria-label={t("lore.graph.accentGroupAria")}>
                            {NODE_COLOR_SWATCHES.map((sw) => {
                              const active = nodeColor.toLowerCase() === sw.hex;
                              const swatchName = t(`lore.color.${sw.key}`);
                              return (
                                <button
                                  key={sw.hex}
                                  type="button"
                                  className={`lore-swatch-btn${active ? " is-active" : ""}`}
                                  style={{ backgroundColor: sw.hex }}
                                  aria-label={`${swatchName} (${sw.hex})`}
                                  aria-pressed={active}
                                  title={swatchName}
                                  onClick={() => setNodeColor(sw.hex)}
                                />
                              );
                            })}
                          </div>
                        </div>
                      </div>

                      <div className="lore-node-inspector__row2">
                        <div className="form-field lore-node-inspector__notes-field">
                          <label htmlFor={`${baseId}-insp-notes`} className="form-field__label">
                            {t("lore.graph.notes")}
                          </label>
                          <input
                            id={`${baseId}-insp-notes`}
                            type="text"
                            className="form-input"
                            value={nodeNotes}
                            placeholder={t("lore.graph.notesPlaceholder")}
                            onChange={(e) => setNodeNotes(e.target.value)}
                          />
                        </div>

                        {connectTargetOptions.length > 0 && (
                          <div className="lore-connect-inline">
                            <SelectField
                              id={`${baseId}-insp-target`}
                              label={t("lore.graph.connectTo")}
                              value={connectTargetId}
                              options={connectTargetOptions}
                              onChange={setConnectTargetId}
                            />
                            <SelectField
                              id={`${baseId}-insp-arrow`}
                              label={t("lore.graph.arrow")}
                              value={connectArrow}
                              options={arrowTypeOptions}
                              onChange={setConnectArrow}
                            />
                            <div className="form-field">
                              <label htmlFor={`${baseId}-insp-rel`} className="form-field__label">
                                {t("lore.graph.relation")}
                              </label>
                              <input
                                id={`${baseId}-insp-rel`}
                                type="text"
                                className="form-input"
                                value={connectLabel}
                                placeholder={t("lore.graph.relationPlaceholder")}
                                onChange={(e) => setConnectLabel(e.target.value)}
                              />
                            </div>
                            <Button
                              type="button"
                              variant="outlined"
                              size="sm"
                              icon="add_link"
                              disabled={!connectTargetId || graphBusy}
                              onClick={() =>
                                void handleConnectNodes(
                                  selectedNode.id,
                                  connectTargetId,
                                  connectArrow,
                                  connectLabel,
                                )
                              }
                            >
                              {t("lore.graph.link")}
                            </Button>
                          </div>
                        )}
                      </div>
                    </form>
                  )}

                  {selectedConnector && !selectedNode && (
                    <div className="lore-node-inspector" role="region" aria-label={t("lore.graph.selectedConnAria")}>
                      <div className="lore-node-inspector__top">
                        <span className="lore-node-inspector__heading">
                          {t("lore.graph.edgeLabel")} <code>{selectedConnector.fromId}</code>{" "}
                          <strong>{selectedConnector.style}</strong>{" "}
                          <code>{selectedConnector.toId}</code>
                          {selectedConnector.label ? ` ("${selectedConnector.label}")` : ""}
                        </span>
                        <div className="lore-node-inspector__top-actions">
                          <Button
                            type="button"
                            variant="outlined"
                            size="sm"
                            icon="link_off"
                            disabled={graphBusy}
                            onClick={() => void handleDeleteConnector(selectedConnector.id)}
                          >
                            {t("lore.graph.removeConn")}
                          </Button>
                        </div>
                      </div>
                    </div>
                  )}
                </div>

                {showDslPane && (
                  <aside className="lore-dsl-pane" aria-label={t("lore.graph.dslAria")}>
                    <div className="lore-dsl-pane__header">
                      <label htmlFor={`${baseId}-grph-dsl`} className="form-field__label">
                        {t("lore.graph.dslLabel")}
                      </label>
                      <div className="lore-dsl-pane__actions">
                        <Button
                          variant="outlined"
                          size="sm"
                          onClick={() => {
                            setDslDraft(lore.graph.rawDsl);
                            setDslError("");
                          }}
                          disabled={applyingDsl}
                        >
                          {t("lore.graph.revert")}
                        </Button>
                        <Button
                          variant="primary"
                          size="sm"
                          icon="play_arrow"
                          onClick={() => void handleApplyDsl()}
                          disabled={applyingDsl}
                        >
                          {applyingDsl ? t("lore.graph.applying") : t("lore.graph.applyDsl")}
                        </Button>
                      </div>
                    </div>

                    {dslError && (
                      <div className="modal-alert is-error" role="alert">
                        <Icon name="error" size={18} />
                        <span>{dslError}</span>
                      </div>
                    )}

                    <textarea
                      id={`${baseId}-grph-dsl`}
                      className="lore-dsl-textarea"
                      value={dslDraft}
                      onChange={(e) => setDslDraft(e.target.value)}
                      spellCheck={false}
                      aria-describedby={`${baseId}-grph-help`}
                    />

                    <p id={`${baseId}-grph-help`} className="form-field__helper">
                      {t("lore.graph.dslHelpPrefix")}{" "}
                      <code>node id [label=&quot;Name&quot;, type=&quot;location&quot;, pos(80, 90)]</code>{" "}
                      {t("lore.graph.dslHelpMid")}{" "}
                      <code>from_id -&gt; to_id [label=&quot;relation&quot;]</code>.{" "}
                      {t("lore.graph.dslHelpSuffix")}
                    </p>
                  </aside>
                )}
              </div>
            )}
          </>
        ) : null}
      </div>
    </section>
  );
}
