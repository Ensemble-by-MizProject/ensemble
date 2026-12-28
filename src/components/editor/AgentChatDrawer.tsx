import { useCallback, useEffect, useId, useMemo, useRef, useState, type FormEvent } from "react";
import { useI18n } from "../../i18n";
import { api, copyToClipboard } from "../../lib/tauri";
import type {
  AgentChatMessageDto,
  AgentConversationDto,
  AgentConversationKind,
  AgentConversationSummaryDto,
  AgentExecutionMode,
  AgentModelInfoDto,
  AgentParticipantConfigDto,
  ContextDiagnosticsDto,
  Haa2aTurnOrder,
  PeerQuotaBoardDto,
  ThemeStateDto,
} from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import { SelectField } from "../ui/SelectField";
import { AgentContextModal } from "./AgentContextModal";
import { AgentMarkdown } from "./AgentMarkdown";
import { AgentModelPicker } from "./AgentModelPicker";

export interface AgentChatDrawerProps {
  open: boolean;
  projectKey: string;
  chapterTitle: string;
  getChapterContext: () => string;
  themeState: ThemeStateDto;
  onClose: () => void;
  onInsertText?: (text: string) => void;
  onOpenSettings: () => void;
}

interface SideAnswerState {
  question: string;
  answer: string;
  loading: boolean;
  error: string | null;
  turnId: string;
}

type DrawerView = "chat" | "history";
type DrawerPanelPopover = "none" | "stats" | "quota";
type DrawerTab = "chat" | "orchestrate" | "haa2a";

const SIDE_CMD_PREFIX = "/yeah-side-question";
const SIDE_SHORT_PREFIX = "/side";

const SLASH_COMMANDS = [
  {
    cmd: "/plan",
    icon: "account_tree",
    labelKey: "agentDrawer.slashPlanLabel",
    descKey: "agentDrawer.slashPlanDesc",
  },
  {
    cmd: "/follow-up",
    icon: "quiz",
    labelKey: "agentDrawer.slashFollowUpLabel",
    descKey: "agentDrawer.slashFollowUpDesc",
  },
  {
    cmd: "/compact",
    icon: "compress",
    labelKey: "agentDrawer.slashCompactLabel",
    descKey: "agentDrawer.slashCompactDesc",
  },
  {
    cmd: "/yeah-side-question",
    icon: "help",
    labelKey: "agentDrawer.slashSideLabel",
    descKey: "agentDrawer.slashSideDesc",
  },
] as const;

function detectLeadingSlashCommand(text: string): { cmd: string; body: string } | null {
  const m = /^(\/plan|\/follow-up|\/grill-me|\/compact|\/yeah-side-question|\/side)(?=\s|$)([\s\S]*)$/i.exec(
    text.trimStart(),
  );
  if (!m) return null;
  const raw = m[1].toLowerCase();
  const cmd =
    raw === "/grill-me" ? "/follow-up" : raw === "/side" ? "/yeah-side-question" : raw;
  return { cmd, body: (m[2] || "").trim() };
}

const DEFAULT_HAA2A_ROSTER: AgentParticipantConfigDto[] = [
  {
    alias: "Lead",
    providerId: "antigravity",
    model: "gemini-4-neon-high",
    role: "Lead planner and reviewer",
    enabled: true,
  },
  {
    alias: "Critic",
    providerId: "antigravity",
    model: "claude-sonnet-5-5-medium",
    role: "Continuity and voice critic",
    enabled: true,
  },
  {
    alias: "Drafter",
    providerId: "antigravity",
    model: "gemini-helium-low",
    role: "Fast low-cost executor",
    enabled: true,
  },
];

function verdictBadgeText(verdict: string | null | undefined): string | null {
  if (verdict === "approved") return "APPROVED";
  if (verdict === "revise") return "REVISE";
  if (verdict === "needs-human-review") return "NEEDS REVIEW";
  return null;
}

function mcpPolicyLabel(mode: string): string {
  if (mode === "read-only") return "Read-only";
  if (mode === "always-allow") return "Always allow";
  return "Ask before write";
}

function formatRelativeTime(iso: string): string {
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return "";
  const diffSec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
  if (diffSec < 60) return "now";
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `${diffMin}m`;
  const diffHr = Math.floor(diffMin / 60);
  if (diffHr < 24) return `${diffHr}h`;
  const diffDay = Math.floor(diffHr / 24);
  if (diffDay < 30) return `${diffDay}d`;
  const diffMo = Math.floor(diffDay / 30);
  return `${diffMo}mo`;
}

export function AgentChatDrawer({
  open,
  projectKey,
  chapterTitle,
  themeState,
  onClose,
  onInsertText,
  onOpenSettings,
}: AgentChatDrawerProps) {
  const { t } = useI18n();
  const promptId = useId();
  const newAliasId = useId();
  const s = themeState.settings;

  const [view, setView] = useState<DrawerView>("chat");
  const [chats, setChats] = useState<AgentConversationSummaryDto[]>([]);
  const [activeConv, setActiveConv] = useState<AgentConversationDto | null>(null);
  const [models, setModels] = useState<AgentModelInfoDto[]>([]);
  const [quotaBoard, setQuotaBoard] = useState<PeerQuotaBoardDto | null>(null);
  const [contextDiag, setContextDiag] = useState<ContextDiagnosticsDto | null>(null);
  const [contextPopupOpen, setContextPopupOpen] = useState(false);
  const [contextLoading, setContextLoading] = useState(false);
  const [compacting, setCompacting] = useState(false);
  const [activePopover, setActivePopover] = useState<DrawerPanelPopover>("none");
  const [moreMenuOpen, setMoreMenuOpen] = useState(false);
  const [configExpanded, setConfigExpanded] = useState(false);

  const [editingChatId, setEditingChatId] = useState<string | null>(null);
  const [editingTitleDraft, setEditingTitleDraft] = useState("");
  const [headerRenaming, setHeaderRenaming] = useState(false);
  const [headerTitleDraft, setHeaderTitleDraft] = useState("");

  const [tab, setTab] = useState<DrawerTab>("chat");
  const [providerId, setProviderId] = useState(s.antigravityEnabled ? "antigravity" : "codex");
  const codex = providerId === "codex";
  const defaultModel = codex ? s.codexDefaultModel : s.antigravityDefaultModel;
  const [model, setModel] = useState(defaultModel);
  const [plannerModel, setPlannerModel] = useState(defaultModel || (codex ? "" : "gemini-4-neon-high"));
  const [workerModel, setWorkerModel] = useState(codex ? defaultModel : "gemini-helium-low");
  const providerFor = (id: string) => models.find(m => m.id === id)?.providerId ?? providerId;
  const [maxReviewRounds, setMaxReviewRounds] = useState(2);
  const [requireReview, setRequireReview] = useState(true);

  const [haa2aOrder, setHaa2aOrder] = useState<Haa2aTurnOrder>("in-order");
  const [participants, setParticipants] = useState<AgentParticipantConfigDto[]>(
    () => codex ? DEFAULT_HAA2A_ROSTER.map(p => ({ ...p, providerId, model: defaultModel })) : DEFAULT_HAA2A_ROSTER,
  );
  const [cheapExecutorModel, setCheapExecutorModel] = useState(workerModel);
  const [addingAlias, setAddingAlias] = useState("");
  const [addingRole, setAddingRole] = useState("");

  const [referencedChatIds, setReferencedChatIds] = useState<string[]>([]);
  const [execMode, setExecMode] = useState<AgentExecutionMode>(
    s.antigravityExecutionMode === "full-power" ? "full-power" : "safe-mode",
  );

  const [prompt, setPrompt] = useState("");
  const [slashMenuOpen, setSlashMenuOpen] = useState(false);
  const [actionsMenuOpen, setActionsMenuOpen] = useState(false);
  const [streaming, setStreaming] = useState(false);
  const [streamingText, setStreamingText] = useState("");
  const [streamingThinking, setStreamingThinking] = useState("");
  const [liveSteps, setLiveSteps] = useState<AgentChatMessageDto[]>([]);
  const [activePhase, setActivePhase] = useState<string | null>(null);
  const [browserNotice, setBrowserNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [sideState, setSideState] = useState<SideAnswerState | null>(null);

  const activeTurnRef = useRef<string | null>(null);
  const feedEndRef = useRef<HTMLDivElement | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const composerRef = useRef<HTMLDivElement | null>(null);
  const moreMenuRef = useRef<HTMLDivElement | null>(null);

  const activeSlash = useMemo(() => detectLeadingSlashCommand(prompt), [prompt]);

  useEffect(() => {
    if (!slashMenuOpen && !actionsMenuOpen && !moreMenuOpen) return;
    const onPointer = (e: MouseEvent) => {
      const target = e.target as Node;
      if (composerRef.current && !composerRef.current.contains(target)) {
        setSlashMenuOpen(false);
        setActionsMenuOpen(false);
      }
      if (moreMenuRef.current && !moreMenuRef.current.contains(target)) {
        setMoreMenuOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setSlashMenuOpen(false);
        setActionsMenuOpen(false);
        setMoreMenuOpen(false);
      }
    };
    document.addEventListener("mousedown", onPointer);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onPointer);
      document.removeEventListener("keydown", onKey);
    };
  }, [slashMenuOpen, actionsMenuOpen, moreMenuOpen]);

  const applySlashCommand = (cmd: string) => {
    setPrompt((prev) => {
      const stripped = prev
        .trimStart()
        .replace(
          /^(\/plan|\/follow-up|\/grill-me|\/compact|\/yeah-side-question|\/side)(?=\s|$)\s*/i,
          "",
        )
        .replace(/^\/\S*\s?/, "");
      return `${cmd} ${stripped}`;
    });
    setSlashMenuOpen(false);
    setActionsMenuOpen(false);
    window.requestAnimationFrame(() => textareaRef.current?.focus());
  };

  const clearLeadingSlashCommand = () => {
    setPrompt((prev) =>
      prev
        .trimStart()
        .replace(
          /^(\/plan|\/follow-up|\/grill-me|\/compact|\/yeah-side-question|\/side)(?=\s|$)\s*/i,
          "",
        ),
    );
    window.requestAnimationFrame(() => textareaRef.current?.focus());
  };

  const switchProvider = useCallback((id: string) => {
    const next = id === "codex" ? s.codexDefaultModel : s.antigravityDefaultModel;
    const worker = id === "codex" ? next : "gemini-helium-low";
    setProviderId(id);
    setModel(next);
    setPlannerModel(next || (id === "codex" ? "" : "gemini-4-neon-high"));
    setWorkerModel(worker);
    setCheapExecutorModel(worker);
    setParticipants(prev => prev.map((p, index) => ({
      ...p, providerId: id,
      model: id === "codex" ? next : DEFAULT_HAA2A_ROSTER[index]?.model ?? worker,
    })));
    setContextDiag(null);
  }, [s.codexDefaultModel, s.antigravityDefaultModel]);

  useEffect(() => {
    if (!s.codexEnabled && !s.antigravityEnabled) return;
    if (codex ? !s.codexEnabled : !s.antigravityEnabled) {
      switchProvider(codex ? "antigravity" : "codex");
    }
  }, [codex, s.codexEnabled, s.antigravityEnabled, switchProvider]);

  const refreshChats = useCallback(async () => {
    try {
      setChats(await api.agentsListProjectChats(projectKey));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, [projectKey]);

  const refreshListsAndModels = useCallback(async () => {
    try {
      const ids = [s.antigravityEnabled && "antigravity", s.codexEnabled && "codex"]
        .filter((id): id is string => Boolean(id));
      await Promise.all([
        refreshChats(),
        Promise.all(ids.map(id => api.agentsListModels(id).catch(() => [])))
          .then(lists => setModels(lists.flat())),
        api.agentsGetPeerQuotaBoard().then(setQuotaBoard),
      ]);
    } catch {
      // Non-blocking refresh
    }
  }, [refreshChats, s.antigravityEnabled, s.codexEnabled]);

  const refreshContextDiagnostics = useCallback(
    async (chatId?: string, modelOverride?: string) => {
      setContextLoading(true);
      try {
        const diag = await api.agentsGetContextDiagnostics(
          projectKey,
          chatId,
          modelOverride ?? model,
          providerId,
        );
        setContextDiag(diag);
      } catch {
        // Non-blocking diagnostics refresh
      } finally {
        setContextLoading(false);
      }
    },
    [projectKey, model, providerId],
  );

  useEffect(() => {
    if (open && activeConv?.chatId) void refreshContextDiagnostics(activeConv.chatId);
  }, [open, activeConv?.chatId, refreshContextDiagnostics]);

  const loadConversation = useCallback(
    async (chatId?: string) => {
      try {
        const conv = await api.agentsLoadProjectChat(projectKey, chatId);
        setActiveConv(conv);
        const lastProvider = conv.kind === "haa2a"
          ? conv.participants.find(p => p.enabled)?.providerId
          : [...conv.messages].reverse().find(m => m.role === "assistant")?.providerId;
        if ((lastProvider === "codex" && s.codexEnabled) ||
            (lastProvider === "antigravity" && s.antigravityEnabled)) {
          switchProvider(lastProvider);
        }
        if (conv.kind === "haa2a") {
          setTab("haa2a");
          const available = conv.participants.filter(p =>
            p.providerId === "codex" ? s.codexEnabled : s.antigravityEnabled);
          if (available.length) setParticipants(available);
        } else if (conv.kind === "orchestrate") {
          setTab("orchestrate");
        } else {
          setTab("chat");
        }
        setReferencedChatIds((prev) => prev.filter((id) => id !== conv.chatId));

      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
    },
    [projectKey, s.codexEnabled, s.antigravityEnabled, switchProvider],
  );

  useEffect(() => {
    if (!open) return;
    void refreshListsAndModels();
    void loadConversation();
  }, [open, projectKey, refreshListsAndModels, loadConversation]);

  useEffect(() => {
    if (!open) return;
    let unlistenChat: (() => void) | null = null;
    let unlistenSide: (() => void) | null = null;
    let disposed = false;

    void api
      .onAgentChatStream((ev) => {
        if (disposed || ev.turn_id !== activeTurnRef.current) return;
        if (ev.kind === "thinking-delta") {
          setStreamingThinking((prev) => prev + ev.text);
        } else if (ev.kind === "text-delta") {
          setStreamingText((prev) => prev + ev.text);
        } else if (ev.kind === "phase") {
          setActivePhase(ev.label);
        } else if (ev.kind === "step-message") {
          setStreamingText("");
          setStreamingThinking("");
          setLiveSteps((prev) => [
            ...prev,
            {
              id: `live-${Date.now()}-${prev.length}`,
              role: "assistant",
              senderAlias: ev.sender_alias,
              providerId: ev.provider_id,
              model: ev.model,
              turnKind: ev.turn_kind,
              reviewVerdict: ev.review_verdict,
              text: ev.text,
              thinkingText: ev.thinking_text ?? null,
              durationSeconds: ev.duration_seconds,
              usageTokens: ev.usage_tokens,
              createdAt: new Date().toISOString(),
            },
          ]);
        } else if (ev.kind === "browser-setup-required") {
          setBrowserNotice(ev.message);
        } else if (ev.kind === "error") {
          setError(ev.message);
        }
      })
      .then((fn) => {
        if (disposed) fn();
        else unlistenChat = fn;
      });

    void api
      .onAgentSideQuestionStream((ev) => {
        if (disposed) return;
        setSideState((prev) => {
          if (!prev || prev.turnId !== ev.turn_id) return prev;
          if (ev.kind === "text-delta") return { ...prev, answer: prev.answer + ev.text };
          if (ev.kind === "error") return { ...prev, loading: false, error: ev.message };
          if (ev.kind === "done") return { ...prev, loading: false, answer: prev.answer || ev.result.responseText };
          return prev;
        });
      })
      .then((fn) => {
        if (disposed) fn();
        else unlistenSide = fn;
      });

    return () => {
      disposed = true;
      unlistenChat?.();
      unlistenSide?.();
    };
  }, [open]);

  const messages = activeConv?.messages ?? [];
  const statsList = useMemo(
    () => Object.values(activeConv?.agentStats ?? {}),
    [activeConv?.agentStats],
  );
  const minQuota = quotaBoard?.entries.find((e) => e.providerId === providerId)?.minRemainingPercent;

  useEffect(() => {
    if (view === "chat") {
      feedEndRef.current?.scrollIntoView({ block: "end" });
    }
  }, [messages.length, liveSteps.length, streamingText, view]);

  const askSideQuestion = useCallback(
    async (question: string) => {
      const clean = question.trim();
      if (!clean) return;
      const turnId = `side-${Date.now()}`;
      setSideState({ question: clean, answer: "", loading: true, error: null, turnId });
      try {
        const res = await api.agentsAskSideQuestion({
          turnId,
          providerId,
          question: clean,
          model: codex ? model : model || "gemini-helium-low",
        });
        setSideState((prev) =>
          prev && prev.turnId === turnId
            ? { ...prev, loading: false, answer: res.responseText || prev.answer }
            : prev,
        );
      } catch (err) {
        setSideState((prev) =>
          prev && prev.turnId === turnId
            ? { ...prev, loading: false, error: err instanceof Error ? err.message : String(err) }
            : prev,
        );
      }
    },
    [model, providerId, codex],
  );

  const handleCopyId = async (chatId: string) => {
    try {
      await copyToClipboard(chatId);
      setCopiedId(chatId);
      window.setTimeout(() => setCopiedId((prev) => (prev === chatId ? null : prev)), 1400);
    } catch {
      // Non-blocking
    }
  };

  const handleCreateChat = async (
    kind: AgentConversationKind =
      tab === "haa2a" ? "haa2a" : tab === "orchestrate" ? "orchestrate" : "direct",
  ) => {
    try {
      const created = await api.agentsCreateProjectChat(
        projectKey,
        kind,
        undefined,
        kind === "haa2a" ? participants : undefined,
      );
      setActiveConv(created);
      setView("chat");
      setActivePopover("none");
      setMoreMenuOpen(false);
      setError(null);
      setBrowserNotice(null);
      void refreshChats();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleRenameCommit = async (chatId: string, nextTitle: string, isHeader = false) => {
    const clean = nextTitle.trim();
    if (!clean) {
      setEditingChatId(null);
      setHeaderRenaming(false);
      return;
    }
    try {
      const updated = await api.agentsRenameProjectChat(projectKey, chatId, clean);
      if (activeConv?.chatId === chatId) setActiveConv(updated);
      setChats((prev) =>
        prev.map((c) => (c.chatId === chatId ? { ...c, title: updated.title, titleLockedByUser: true } : c)),
      );
      setEditingChatId(null);
      if (isHeader) setHeaderRenaming(false);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleForkChat = async (chatId: string) => {
    try {
      const forked = await api.agentsForkProjectChat(projectKey, chatId);
      setActiveConv(forked);
      setView("chat");
      setMoreMenuOpen(false);
      setError(null);
      void refreshChats();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleDeleteChat = async (chatId: string) => {
    try {
      const nextList = await api.agentsDeleteProjectChat(projectKey, chatId);
      setChats(nextList);
      setReferencedChatIds((prev) => prev.filter((id) => id !== chatId));
      if (activeConv?.chatId === chatId) {
        await loadConversation(nextList[0]?.chatId);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleCompactChat = useCallback(
    async (focusInstructions?: string) => {
      if (compacting || streaming) return;
      setCompacting(true);
      setError(null);
      try {
        const resp = await api.agentsCompactProjectChat({
          projectKey,
          chatId: activeConv?.chatId,
          focusInstructions: focusInstructions?.trim() || undefined,
          providerId,
          model,
        });
        setActiveConv(resp.conversation);
        setContextDiag(resp.diagnostics);
        void refreshChats();
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      } finally {
        setCompacting(false);
      }
    },
    [compacting, streaming, projectKey, activeConv?.chatId, model, providerId, refreshChats],
  );

  const handleClearChat = async () => {
    if (!activeConv) return;
    try {
      const cleared = await api.agentsClearProjectChat(projectKey, activeConv.chatId);
      setActiveConv(cleared);
      setLiveSteps([]);
      setMoreMenuOpen(false);
      setError(null);
      void refreshContextDiagnostics(cleared.chatId);
      void refreshChats();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleSubmit = async (e?: FormEvent) => {
    e?.preventDefault();
    const trimmed = prompt.trim();
    if (!trimmed) return;
    setSlashMenuOpen(false);
    setActionsMenuOpen(false);
    setView("chat");

    const lower = trimmed.toLowerCase();
    const isSideCmd =
      lower === SIDE_CMD_PREFIX ||
      lower.startsWith(`${SIDE_CMD_PREFIX} `) ||
      lower === SIDE_SHORT_PREFIX ||
      lower.startsWith(`${SIDE_SHORT_PREFIX} `);
    if (isSideCmd) {
      const q = trimmed.replace(/^(\/yeah-side-question|\/side)\s*/i, "").trim();
      setPrompt("");
      await askSideQuestion(q);
      return;
    }

    const slash = detectLeadingSlashCommand(trimmed);
    if (slash?.cmd === "/compact") {
      setPrompt("");
      await handleCompactChat(slash.body);
      return;
    }

    const isPlanSlash = slash?.cmd === "/plan";
    const isFollowUpSlash = slash?.cmd === "/follow-up";
    const forcePlanExecute = isPlanSlash;

    if (streaming) return;
    const turnId = `turn-${Date.now()}`;
    activeTurnRef.current = turnId;
    setPrompt("");
    setError(null);
    setBrowserNotice(null);
    setStreaming(true);
    setStreamingText("");
    setStreamingThinking("");
    setLiveSteps([]);
    setActivePhase(
      isFollowUpSlash
        ? t("agentDrawer.followUpPhase")
        : tab === "orchestrate" || (tab === "chat" && isPlanSlash)
          ? t("agentDrawer.phaseStarting")
          : tab === "haa2a"
            ? forcePlanExecute
              ? t("agentDrawer.haa2aPlanPhase")
              : t("agentDrawer.haa2aPhase")
            : t("agentDrawer.thinking"),
    );

    const optimisticUser: AgentChatMessageDto = {
      id: `${turnId}-user`,
      chatId: activeConv?.chatId,
      role: "user",
      senderAlias: t("agentDrawer.you"),
      providerId: "human",
      model: "",
      turnKind: tab,
      text: trimmed,
      createdAt: new Date().toISOString(),
    };
    setActiveConv((prev) =>
      prev ? { ...prev, messages: [...prev.messages, optimisticUser] } : prev,
    );

    try {
      if (tab === "haa2a") {
        const lead = participants.find((p) => p.enabled) ?? participants[0] ?? DEFAULT_HAA2A_ROSTER[0];
        const execAlias =
          participants.find((p) => p.model === cheapExecutorModel)?.alias || "Drafter";
        const resp = await api.agentsRunHaa2aTurn({
          turnId,
          projectKey,
          chatId: activeConv?.chatId,
          prompt: trimmed,
          order: haa2aOrder,
          executionMode: codex ? "safe-mode" : execMode,
          participants,
          planAndExecute: forcePlanExecute,
          leadAlias: lead.alias,
          leadProvider: lead.providerId,
          leadModel: lead.model || undefined,
          executorAlias: execAlias,
          executorProvider: providerFor(cheapExecutorModel),
          executorModel: cheapExecutorModel || undefined,
          maxReviewRounds,
          referencedChatIds,
        });
        setActiveConv(resp.conversation);
      } else {
        const effectiveOrchestrate =
          isFollowUpSlash ? false : tab === "orchestrate" || isPlanSlash;
        const resp = await api.agentsSendMessage({
          turnId,
          projectKey,
          chatId: activeConv?.chatId,
          providerId,
          prompt: trimmed,
          model,
          executionMode: codex ? "safe-mode" : execMode,
          orchestrate: effectiveOrchestrate,
          plannerProvider: providerFor(plannerModel),
          plannerModel: plannerModel || undefined,
          plannerAlias: "Agent A",
          workerProvider: providerFor(workerModel),
          workerModel: workerModel || undefined,
          workerAlias: "Agent B",
          maxReviewRounds,
          requirePlannerReview: isFollowUpSlash ? false : requireReview || isPlanSlash,
          referencedChatIds,
        });
        if (resp.result.browserWarning) setBrowserNotice(resp.result.browserWarning);
        setActiveConv(resp.conversation);
      }
      void refreshChats();
      void refreshContextDiagnostics(activeConv?.chatId);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      activeTurnRef.current = null;
      setStreaming(false);
      setStreamingText("");
      setStreamingThinking("");
      setLiveSteps([]);
      setActivePhase(null);
    }
  };

  const handleAddParticipant = () => {
    const clean = addingAlias.trim();
    if (!clean) return;
    setParticipants((prev) => [
      ...prev,
      {
        alias: clean,
        providerId,
        model: codex ? defaultModel : "gemini-helium-low",
        role: addingRole.trim() || "Collaborator",
        enabled: true,
      },
    ]);
    setAddingAlias("");
    setAddingRole("");
  };

  if (!open) return null;

  const headerTitle =
    view === "history"
      ? t("agentDrawer.chatsHeading")
      : activeConv?.title || t("agentDrawer.title");

  return (
    <aside className="agent-drawer" aria-label={t("agentDrawer.ariaLabel")}>
      <header className="agent-drawer__header is-slim">
        <div className="agent-drawer__title-group">
          <Button
            variant="icon"
            size="sm"
            icon={view === "history" ? "arrow_back" : "history"}
            aria-label={
              view === "history"
                ? t("agentDrawer.backToChat")
                : t("agentDrawer.switchChatTooltip")
            }
            title={
              view === "history"
                ? t("agentDrawer.backToChat")
                : t("agentDrawer.switchChatTooltip")
            }
            onClick={() => {
              setMoreMenuOpen(false);
              setActivePopover("none");
              setView((prev) => (prev === "history" ? "chat" : "history"));
            }}
          />
          {headerRenaming && activeConv && view === "chat" ? (
            <input
              type="text"
              autoFocus
              className="agent-drawer__title-input"
              aria-label={t("agentDrawer.renameChat")}
              value={headerTitleDraft}
              onChange={(e) => setHeaderTitleDraft(e.target.value)}
              onBlur={() => void handleRenameCommit(activeConv.chatId, headerTitleDraft, true)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  void handleRenameCommit(activeConv.chatId, headerTitleDraft, true);
                } else if (e.key === "Escape") {
                  setHeaderRenaming(false);
                }
              }}
            />
          ) : (
            <h2
              className="agent-drawer__title"
              title={
                view === "chat" && activeConv
                  ? `${activeConv.title} (${t("agentDrawer.renameHint")})`
                  : headerTitle
              }
              onDoubleClick={() => {
                if (view === "chat" && activeConv) {
                  setHeaderTitleDraft(activeConv.title);
                  setHeaderRenaming(true);
                }
              }}
            >
              {headerTitle}
            </h2>
          )}
        </div>

        <div className="agent-drawer__header-actions">
          <button
            type="button"
            className={`agent-drawer__ctx-pill${
              contextDiag && contextDiag.percentUsed >= contextDiag.autoCompactThresholdPercent
                ? " is-danger"
                : contextDiag?.nearAutoCompact
                  ? " is-warn"
                  : ""
            }`}
            aria-label={t("agentDrawer.contextDiagTitle")}
            title={t("agentDrawer.contextDiagTitle")}
            onClick={() => {
              setMoreMenuOpen(false);
              setContextPopupOpen(true);
              void refreshContextDiagnostics(activeConv?.chatId);
            }}
          >
            <Icon name="donut_large" size={13} />
            <span>
              {contextDiag ? `${Math.round(contextDiag.percentUsed)}%` : "CTX"}
            </span>
          </button>

          <Button
            variant="icon"
            size="sm"
            icon="edit_square"
            aria-label={t("agentDrawer.newChat")}
            title={t("agentDrawer.newChat")}
            onClick={() => void handleCreateChat()}
          />

          <div ref={moreMenuRef} className="agent-drawer__more-anchor">
            <Button
              variant="icon"
              size="sm"
              icon="more_horiz"
              aria-haspopup="menu"
              aria-expanded={moreMenuOpen}
              aria-label={t("agentDrawer.moreActions")}
              title={t("agentDrawer.moreActions")}
              onClick={() => setMoreMenuOpen((prev) => !prev)}
            />
            {moreMenuOpen && (
              <div
                className="agent-drawer__menu"
                role="menu"
                aria-label={t("agentDrawer.moreActions")}
              >
                {activeConv && (
                  <>
                    <button
                      type="button"
                      role="menuitem"
                      className="agent-drawer__menu-item"
                      onClick={() => {
                        setMoreMenuOpen(false);
                        setView("chat");
                        setHeaderTitleDraft(activeConv.title);
                        setHeaderRenaming(true);
                      }}
                    >
                      <Icon name="edit" size={15} />
                      <span>{t("agentDrawer.renameChat")}</span>
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className="agent-drawer__menu-item"
                      onClick={() => void handleForkChat(activeConv.chatId)}
                    >
                      <Icon name="fork_right" size={15} />
                      <span>{t("agentDrawer.forkChat")}</span>
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className="agent-drawer__menu-item"
                      onClick={() => {
                        setMoreMenuOpen(false);
                        setContextPopupOpen(true);
                        void refreshContextDiagnostics(activeConv.chatId);
                      }}
                    >
                      <Icon name="donut_large" size={15} />
                      <span>{t("agentDrawer.contextDiagTitle")}</span>
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className="agent-drawer__menu-item"
                      disabled={compacting || streaming}
                      onClick={() => {
                        setMoreMenuOpen(false);
                        void handleCompactChat();
                      }}
                    >
                      <Icon name="compress" size={15} />
                      <span>{t("agentDrawer.compactNowBtn")}</span>
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className="agent-drawer__menu-item"
                      onClick={() => {
                        setMoreMenuOpen(false);
                        setView("chat");
                        setActivePopover((prev) => (prev === "stats" ? "none" : "stats"));
                      }}
                    >
                      <Icon name="monitoring" size={15} />
                      <span>{t("agentDrawer.statsHeading")}</span>
                    </button>
                  </>
                )}
                <button
                  type="button"
                  role="menuitem"
                  className="agent-drawer__menu-item"
                  onClick={() => {
                    setMoreMenuOpen(false);
                    setView("chat");
                    setActivePopover((prev) => (prev === "quota" ? "none" : "quota"));
                  }}
                >
                  <Icon name="data_usage" size={15} />
                  <span>
                    {minQuota !== null && minQuota !== undefined
                      ? `${t("agentDrawer.quotaLabel")} (${minQuota}%)`
                      : t("agentDrawer.quotaHeading")}
                  </span>
                </button>
                {activeConv && (
                  <button
                    type="button"
                    role="menuitem"
                    className="agent-drawer__menu-item"
                    onClick={() => void handleCopyId(activeConv.chatId)}
                  >
                    <Icon name={copiedId === activeConv.chatId ? "check" : "content_copy"} size={15} />
                    <span className="agent-drawer__menu-text">
                      <span>
                        {copiedId === activeConv.chatId
                          ? t("settings.mcp.copied")
                          : t("agentDrawer.copyIdForAgents")}
                      </span>
                      <code>{activeConv.chatId}</code>
                    </span>
                  </button>
                )}
                <button
                  type="button"
                  role="menuitem"
                  className="agent-drawer__menu-item"
                  onClick={() => {
                    setMoreMenuOpen(false);
                    setView("history");
                  }}
                >
                  <Icon name="link" size={15} />
                  <span>{t("agentDrawer.refChatsBtn")}</span>
                </button>
                {activeConv && messages.length > 0 && (
                  <>
                    <div className="agent-drawer__menu-divider" />
                    <button
                      type="button"
                      role="menuitem"
                      className="agent-drawer__menu-item is-danger"
                      onClick={() => void handleClearChat()}
                    >
                      <Icon name="delete_sweep" size={15} />
                      <span>{t("agentDrawer.clearMessages")}</span>
                    </button>
                  </>
                )}
              </div>
            )}
          </div>

          <Button
            variant="icon"
            size="sm"
            icon="tune"
            aria-label={t("agentDrawer.openSettings")}
            title={t("agentDrawer.openSettings")}
            onClick={onOpenSettings}
          />
          <Button
            variant="icon"
            size="sm"
            icon="close"
            aria-label={t("agentDrawer.hide")}
            title={t("agentDrawer.hide")}
            onClick={onClose}
          />
        </div>
      </header>

      {view === "history" ? (
        <div className="agent-drawer__history">
          <div className="agent-drawer__history-head">
            <span className="agent-drawer__hint">{t("agentDrawer.historySubtitle")}</span>
            <Button
              variant="tonal"
              size="sm"
              icon="add"
              onClick={() => void handleCreateChat()}
            >
              {t("agentDrawer.newChat")}
            </Button>
          </div>
          {chats.length === 0 ? (
            <div className="agent-drawer__empty">
              <Icon name="forum" size={24} />
              <p>{t("agentDrawer.historyEmpty")}</p>
            </div>
          ) : (
            <div className="agent-drawer__history-list" role="list">
              {chats.map((c) => {
                const isCurrent = c.chatId === activeConv?.chatId;
                const isRef = referencedChatIds.includes(c.chatId);
                const isEditing = editingChatId === c.chatId;
                return (
                  <div
                    key={c.chatId}
                    role="listitem"
                    className={`agent-drawer__history-item${isCurrent ? " is-active" : ""}`}
                  >
                    <div className="agent-drawer__history-main">
                      {isEditing ? (
                        <input
                          type="text"
                          autoFocus
                          className="agent-drawer__mini-input"
                          aria-label={t("agentDrawer.renameChat")}
                          value={editingTitleDraft}
                          onChange={(e) => setEditingTitleDraft(e.target.value)}
                          onBlur={() => void handleRenameCommit(c.chatId, editingTitleDraft)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") {
                              e.preventDefault();
                              void handleRenameCommit(c.chatId, editingTitleDraft);
                            } else if (e.key === "Escape") {
                              setEditingChatId(null);
                            }
                          }}
                        />
                      ) : (
                        <button
                          type="button"
                          className="agent-drawer__history-pick"
                          onClick={() => {
                            void loadConversation(c.chatId);
                            setView("chat");
                          }}
                        >
                          <span className="agent-drawer__history-title">{c.title}</span>
                          <span className="agent-drawer__history-time">
                            {formatRelativeTime(c.updatedAt)}
                          </span>
                        </button>
                      )}
                      <div className="agent-drawer__history-sub">
                        <div className="agent-drawer__history-tags">
                          {c.kind !== "direct" && (
                            <span className="agent-provider-badge">{c.kind}</span>
                          )}
                          {c.forkedFrom && (
                            <span className="agent-provider-badge">{t("agentDrawer.forkBadge")}</span>
                          )}
                          {isRef && (
                            <span className="agent-provider-badge is-ok">
                              {t("agentDrawer.linkedBadge")}
                            </span>
                          )}
                        </div>
                        <div className="agent-drawer__history-actions">
                          <button
                            type="button"
                            className="agent-drawer__side-close"
                            title={t("agentDrawer.renameChat")}
                            aria-label={t("agentDrawer.renameChat")}
                            onClick={() => {
                              setEditingChatId(c.chatId);
                              setEditingTitleDraft(c.title);
                            }}
                          >
                            <Icon name="edit" size={13} />
                          </button>
                          <button
                            type="button"
                            className="agent-drawer__side-close"
                            title={t("agentDrawer.forkChat")}
                            aria-label={t("agentDrawer.forkChat")}
                            onClick={() => void handleForkChat(c.chatId)}
                          >
                            <Icon name="fork_right" size={13} />
                          </button>
                          {!isCurrent && (
                            <button
                              type="button"
                              className={`agent-drawer__side-close${isRef ? " is-active" : ""}`}
                              title={t("agentDrawer.referenceChatTooltip")}
                              aria-label={t("agentDrawer.referenceChatTooltip")}
                              onClick={() =>
                                setReferencedChatIds((prev) =>
                                  prev.includes(c.chatId)
                                    ? prev.filter((id) => id !== c.chatId)
                                    : [...prev, c.chatId],
                                )
                              }
                            >
                              <Icon name="link" size={13} />
                            </button>
                          )}
                          <button
                            type="button"
                            className="agent-drawer__side-close"
                            title={t("agentDrawer.copyIdForAgents")}
                            aria-label={t("agentDrawer.copyIdForAgents")}
                            onClick={() => void handleCopyId(c.chatId)}
                          >
                            <Icon name={copiedId === c.chatId ? "check" : "tag"} size={13} />
                          </button>
                          <button
                            type="button"
                            className="agent-drawer__side-close"
                            title={t("common.remove")}
                            aria-label={t("common.remove")}
                            onClick={() => void handleDeleteChat(c.chatId)}
                          >
                            <Icon name="delete" size={13} />
                          </button>
                        </div>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      ) : (
        <>
          {activePopover === "stats" && (
            <div className="agent-drawer__popover" role="region" aria-label={t("agentDrawer.statsHeading")}>
              <div className="agent-drawer__popover-head">
                <strong>{t("agentDrawer.statsHeading")}</strong>
                <button
                  type="button"
                  className="agent-drawer__side-close"
                  aria-label={t("common.close")}
                  onClick={() => setActivePopover("none")}
                >
                  <Icon name="close" size={14} />
                </button>
              </div>
              {statsList.length === 0 ? (
                <p className="agent-drawer__hint">{t("agentDrawer.statsEmpty")}</p>
              ) : (
                <div className="agent-drawer__stats-list">
                  {statsList.map((st) => (
                    <div key={st.agentKey} className="agent-drawer__stat-card">
                      <div className="agent-drawer__stat-top">
                        <strong>{st.alias}</strong>
                        <span className="agent-provider-badge">{st.lastStatus || "ready"}</span>
                      </div>
                      <div className="agent-drawer__stat-meta">
                        <code>{st.model || "auto"}</code>
                      </div>
                      <div className="agent-drawer__stat-grid">
                        <span>{t("agentDrawer.statTurns", { count: st.turnsCompleted })}</span>
                        <span>{t("agentDrawer.statTokens", { count: st.totalTokens })}</span>
                        <span>{`${st.avgDurationSeconds.toFixed(1)}s avg`}</span>
                        <span>{t("agentDrawer.statReviews", { ok: st.reviewsApproved, rev: st.revisionsRequested })}</span>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          {activePopover === "quota" && quotaBoard && (
            <div className="agent-drawer__popover" role="region" aria-label={t("agentDrawer.quotaHeading")}>
              <div className="agent-drawer__popover-head">
                <strong>{t("agentDrawer.quotaHeading")}</strong>
                <button
                  type="button"
                  className="agent-drawer__side-close"
                  aria-label={t("common.close")}
                  onClick={() => setActivePopover("none")}
                >
                  <Icon name="close" size={14} />
                </button>
              </div>
              <p className="agent-drawer__hint">{quotaBoard.cloudOnlyNotice}</p>
              {quotaBoard.entries.map((entry) => (
                <div key={entry.providerId} className="agent-drawer__quota-entry">
                  <span>{entry.displayName}</span>
                  <strong>{entry.statusSummary}</strong>
                </div>
              ))}
            </div>
          )}

          {(tab === "orchestrate" || tab === "haa2a") && (
            <div className="agent-drawer__config-bar">
              <button
                type="button"
                className="agent-drawer__config-pill"
                aria-expanded={configExpanded}
                onClick={() => setConfigExpanded((prev) => !prev)}
              >
                <Icon name={tab === "orchestrate" ? "account_tree" : "groups"} size={14} />
                <span>
                  {tab === "orchestrate"
                    ? `${t("agentDrawer.modeOrchestrate")} · Agent A -> Agent B`
                    : `${t("agentDrawer.modeHaa2a")} · ${haa2aOrder === "all-at-once" ? t("agentDrawer.orderAllAtOnce") : t("agentDrawer.orderInOrder")} · ${participants.filter((p) => p.enabled).length} agents`}
                </span>
                <Icon name={configExpanded ? "expand_less" : "expand_more"} size={15} />
              </button>

              {configExpanded && tab === "orchestrate" && (
                <div className="agent-drawer__config-body">
                  <AgentModelPicker
                    label={t("agentDrawer.plannerLabel")}
                    value={plannerModel}
                    models={models}
                    compact
                    onViewUsage={() => setActivePopover("quota")}
                    onChange={setPlannerModel}
                  />
                  <AgentModelPicker
                    label={t("agentDrawer.workerLabel")}
                    value={workerModel}
                    models={models}
                    compact
                    hintCheap
                    onViewUsage={() => setActivePopover("quota")}
                    onChange={setWorkerModel}
                  />
                  <div className="agent-drawer__verify-row">
                    <label className="agent-drawer__check-inline">
                      <input
                        type="checkbox"
                        checked={requireReview}
                        onChange={(e) => setRequireReview(e.target.checked)}
                      />
                      <span>{t("agentDrawer.requireReview")}</span>
                    </label>
                    <div className="agent-drawer__rounds-pick">
                      <span>{t("agentDrawer.maxRounds")}</span>
                      <SelectField
                        label={t("agentDrawer.maxRounds")}
                        hideLabel
                        size="sm"
                        width="auto"
                        menuMinWidth={72}
                        className="agent-drawer__rounds-select"
                        value={String(maxReviewRounds)}
                        options={[
                          { value: "1", label: "1" },
                          { value: "2", label: "2" },
                          { value: "3", label: "3" },
                        ]}
                        onChange={(val) => setMaxReviewRounds(Number(val))}
                      />
                    </div>
                  </div>
                </div>
              )}

              {configExpanded && tab === "haa2a" && (
                <div className="agent-drawer__config-body">
                  <div
                    className="agent-drawer__order-row"
                    role="radiogroup"
                    aria-label={t("agentDrawer.haa2aOrderAria")}
                  >
                    <button
                      type="button"
                      role="radio"
                      aria-checked={haa2aOrder === "in-order"}
                      className={`agent-drawer__chip-btn${haa2aOrder === "in-order" ? " is-active" : ""}`}
                      onClick={() => setHaa2aOrder("in-order")}
                    >
                      <Icon name="format_list_numbered" size={13} />
                      <span>{t("agentDrawer.orderInOrder")}</span>
                    </button>
                    <button
                      type="button"
                      role="radio"
                      aria-checked={haa2aOrder === "all-at-once"}
                      className={`agent-drawer__chip-btn${haa2aOrder === "all-at-once" ? " is-active" : ""}`}
                      onClick={() => setHaa2aOrder("all-at-once")}
                    >
                      <Icon name="bolt" size={13} />
                      <span>{t("agentDrawer.orderAllAtOnce")}</span>
                    </button>
                  </div>

                  <div className="agent-drawer__roster">
                    {participants.map((p, idx) => (
                      <div key={`${p.alias}-${idx}`} className="agent-drawer__roster-row">
                        <input
                          type="checkbox"
                          checked={p.enabled}
                          aria-label={p.alias}
                          onChange={(e) =>
                            setParticipants((prev) =>
                              prev.map((item, i) =>
                                i === idx ? { ...item, enabled: e.target.checked } : item,
                              ),
                            )
                          }
                        />
                        <span className="agent-drawer__roster-name" title={p.role}>
                          {p.alias}
                        </span>
                        <div className="agent-drawer__roster-model">
                          <AgentModelPicker
                            value={p.model || ""}
                            models={models}
                            compact
                            hintCheap={p.alias.toLowerCase().includes("draft")}
                            ariaLabel={`${p.alias} model`}
                            onChange={(nextModel) =>
                              setParticipants((prev) =>
                                prev.map((item, i) =>
                                  i === idx ? { ...item, model: nextModel, providerId: providerFor(nextModel) } : item,
                                ),
                              )
                            }
                          />
                        </div>
                        {participants.length > 1 && (
                          <button
                            type="button"
                            className="agent-drawer__side-close"
                            aria-label={t("common.remove")}
                            onClick={() =>
                              setParticipants((prev) => prev.filter((_, i) => i !== idx))
                            }
                          >
                            <Icon name="close" size={12} />
                          </button>
                        )}
                      </div>
                    ))}
                    <div className="agent-drawer__add-agent">
                      <label htmlFor={newAliasId} className="sr-only">
                        {t("agentDrawer.addAgentPlaceholder")}
                      </label>
                      <input
                        id={newAliasId}
                        type="text"
                        className="agent-drawer__mini-input"
                        placeholder={t("agentDrawer.addAgentPlaceholder")}
                        value={addingAlias}
                        onChange={(e) => setAddingAlias(e.target.value)}
                      />
                      <input
                        type="text"
                        className="agent-drawer__mini-input"
                        placeholder={t("agentDrawer.addRolePlaceholder")}
                        value={addingRole}
                        onChange={(e) => setAddingRole(e.target.value)}
                      />
                      <button
                        type="button"
                        className="agent-drawer__mini-btn"
                        disabled={!addingAlias.trim()}
                        onClick={handleAddParticipant}
                      >
                        <Icon name="person_add" size={12} />
                      </button>
                    </div>
                  </div>

                  <AgentModelPicker
                    label={t("agentDrawer.cheapExecutorLabel")}
                    value={cheapExecutorModel}
                    models={models}
                    compact
                    hintCheap
                    onChange={setCheapExecutorModel}
                  />
                </div>
              )}
            </div>
          )}

          {browserNotice && (
            <div className="agent-drawer__notice is-warn" role="alert">
              <Icon name="warning" size={15} />
              <span>{browserNotice}</span>
            </div>
          )}

          {sideState && (
            <div className="agent-drawer__side-card" role="complementary" aria-label={t("agentDrawer.sideTitle")}>
              <div className="agent-drawer__side-head">
                <strong>{t("agentDrawer.sideTitle")}</strong>
                <button
                  type="button"
                  className="agent-drawer__side-close"
                  aria-label={t("agentDrawer.sideDismiss")}
                  onClick={() => setSideState(null)}
                >
                  <Icon name="close" size={14} />
                </button>
              </div>
              <p className="agent-drawer__side-q">{sideState.question}</p>
              {sideState.loading && !sideState.answer ? (
                <M3LoadingIndicator size="compact" label={t("agentDrawer.sideLoading")} />
              ) : sideState.error ? (
                <p className="agent-drawer__side-err">{sideState.error}</p>
              ) : (
                <AgentMarkdown text={sideState.answer} className="agent-drawer__side-a" />
              )}
              {!sideState.loading && sideState.answer && (
                <div className="agent-drawer__msg-actions">
                  <Button
                    variant="text"
                    size="sm"
                    icon="content_copy"
                    onClick={() => void copyToClipboard(sideState.answer)}
                  >
                    {t("agentDrawer.copy")}
                  </Button>
                </div>
              )}
            </div>
          )}

          <div className="agent-drawer__feed" role="log" aria-live="polite">
            {messages.length === 0 && !streaming && (
              <div className="agent-drawer__empty">
                <Icon name="forum" size={24} />
                <p>{t("agentDrawer.emptyTitle")}</p>
                <p className="agent-drawer__hint">
                  {tab === "haa2a"
                    ? t("agentDrawer.haa2aEmptyHint")
                    : t("agentDrawer.emptyHint", { chapter: chapterTitle })}
                </p>
              </div>
            )}

            {[...messages, ...liveSteps].map((msg) => {
              if (msg.role === "system" || msg.turnKind === "compaction") {
                return (
                  <div key={msg.id} className="agent-drawer__system-pill" role="status">
                    <Icon name="compress" size={13} />
                    <span>{msg.text}</span>
                  </div>
                );
              }
              const verdictLabel = verdictBadgeText(msg.reviewVerdict);
              const tok = msg.usageTokens?.totalTokens ?? 0;
              const thinkTok = msg.usageTokens?.thinkingTokens ?? 0;
              const dur = msg.durationSeconds ?? 0;
              const showThoughts = Boolean(s.antigravityShowThoughts) && Boolean(msg.thinkingText?.trim());
              return (
                <article key={msg.id} className={`agent-drawer__msg is-${msg.role}`}>
                  <div className="agent-drawer__msg-meta">
                    <span className="agent-drawer__sender">
                      <span>
                        {msg.senderAlias ||
                          (msg.role === "user" ? t("agentDrawer.you") : msg.providerId)}
                      </span>
                      {verdictLabel && (
                        <span className={`agent-drawer__verdict-pill is-${msg.reviewVerdict}`}>
                          {verdictLabel}
                        </span>
                      )}
                    </span>
                    {msg.model && <code>{msg.model}</code>}
                  </div>
                  {showThoughts && msg.thinkingText && (
                    <details className="agent-drawer__thoughts">
                      <summary className="agent-drawer__thoughts-summary">
                        <Icon name="psychology" size={14} />
                        <span>{t("agentDrawer.thoughtsLabel")}</span>
                        {thinkTok > 0 && (
                          <span className="agent-drawer__thoughts-tok">{`${thinkTok} tok`}</span>
                        )}
                        <Icon
                          name="expand_more"
                          size={15}
                          className="agent-drawer__thoughts-chev"
                        />
                      </summary>
                      <div className="agent-drawer__thoughts-body">
                        <AgentMarkdown text={msg.thinkingText} />
                      </div>
                    </details>
                  )}
                  {msg.role === "assistant" ? (
                    <AgentMarkdown text={msg.text} className="agent-drawer__msg-body" />
                  ) : (
                    <p className="agent-drawer__msg-body">{msg.text}</p>
                  )}
                  {(tok > 0 || dur > 0) && msg.role === "assistant" && (
                    <div className="agent-drawer__msg-stats">
                      {dur > 0 && <span>{`${dur.toFixed(1)}s`}</span>}
                      {tok > 0 && <span>{`${tok} tok`}</span>}
                      {msg.turnKind && <span>{msg.turnKind}</span>}
                    </div>
                  )}
                  {msg.orchestratorTrace && msg.orchestratorTrace.length > 0 && (
                    <ul className="agent-drawer__trace">
                      {msg.orchestratorTrace.map((line, i) => (
                        <li key={i}>{line}</li>
                      ))}
                    </ul>
                  )}
                  {msg.role === "assistant" && msg.text && (
                    <div className="agent-drawer__msg-actions">
                      <Button
                        variant="text"
                        size="sm"
                        icon="content_copy"
                        onClick={() => void copyToClipboard(msg.text)}
                      >
                        {t("agentDrawer.copy")}
                      </Button>
                      {onInsertText && (
                        <Button
                          variant="text"
                          size="sm"
                          icon="input"
                          onClick={() => onInsertText(msg.text)}
                        >
                          {t("agentDrawer.insert")}
                        </Button>
                      )}
                    </div>
                  )}
                </article>
              );
            })}

            {streaming && (
              <article className="agent-drawer__msg is-assistant">
                <div className="agent-drawer__msg-meta">
                  <M3LoadingIndicator
                    size="compact"
                    label={activePhase || t("agentDrawer.thinking")}
                  />
                  <span>{activePhase || t("agentDrawer.thinking")}</span>
                </div>
                {Boolean(s.antigravityShowThoughts) && streamingThinking && (
                  <details className="agent-drawer__thoughts" open>
                    <summary className="agent-drawer__thoughts-summary">
                      <Icon name="psychology" size={14} />
                      <span>{t("agentDrawer.thoughtsLiveLabel")}</span>
                      <Icon
                        name="expand_more"
                        size={15}
                        className="agent-drawer__thoughts-chev"
                      />
                    </summary>
                    <div className="agent-drawer__thoughts-body">
                      <AgentMarkdown text={streamingThinking} />
                    </div>
                  </details>
                )}
                {streamingText && (
                  <AgentMarkdown text={streamingText} className="agent-drawer__msg-body" />
                )}
              </article>
            )}

            {error && (
              <div className="agent-drawer__notice is-error" role="alert">
                <Icon name="error" size={15} />
                <span>{error}</span>
              </div>
            )}
            <div ref={feedEndRef} />
          </div>
        </>
      )}

      <form className="agent-drawer__composer" onSubmit={(e) => void handleSubmit(e)}>
        <div ref={composerRef} className="agent-drawer__composer-card">
          {(slashMenuOpen || actionsMenuOpen) && (
            <div
              className="agent-drawer__slash-menu"
              role="menu"
              aria-label={t("agentDrawer.slashMenuAria")}
            >
              {SLASH_COMMANDS.map((item) => (
                <button
                  key={item.cmd}
                  type="button"
                  role="menuitem"
                  className="agent-drawer__slash-item"
                  onClick={() => applySlashCommand(item.cmd)}
                >
                  <Icon name={item.icon} size={15} />
                  <span className="agent-drawer__slash-text">
                    <span className="agent-drawer__slash-cmd">{t(item.labelKey)}</span>
                    <span className="agent-drawer__slash-desc">{t(item.descKey)}</span>
                  </span>
                </button>
              ))}
              {actionsMenuOpen && (
                <>
                  <div className="agent-drawer__menu-divider" />
                  {!codex && (
                  <button
                    type="button"
                    role="menuitem"
                    className="agent-drawer__slash-item"
                    onClick={() => {
                      setExecMode((prev) =>
                        prev === "safe-mode" ? "full-power" : "safe-mode",
                      );
                      setActionsMenuOpen(false);
                    }}
                  >
                    <Icon name={execMode === "safe-mode" ? "shield" : "language"} size={15} />
                    <span className="agent-drawer__slash-text">
                      <span className="agent-drawer__slash-cmd is-plain">
                        {execMode === "safe-mode"
                          ? t("agentDrawer.modeSafeShort")
                          : t("agentDrawer.modeFullShort")}
                      </span>
                      <span className="agent-drawer__slash-desc">
                        {t("agentDrawer.toggleExecModeHint")}
                      </span>
                    </span>
                  </button>
                  )}
                  <button
                    type="button"
                    role="menuitem"
                    className="agent-drawer__slash-item"
                    onClick={() => {
                      setActionsMenuOpen(false);
                      onOpenSettings();
                    }}
                  >
                    <Icon name="policy" size={15} />
                    <span className="agent-drawer__slash-text">
                      <span className="agent-drawer__slash-cmd is-plain">
                        {`MCP: ${mcpPolicyLabel(s.mcpAccessMode)}`}
                      </span>
                      <span className="agent-drawer__slash-desc">
                        {t("agentDrawer.mcpPolicyTooltip")}
                      </span>
                    </span>
                  </button>
                  <button
                    type="button"
                    role="menuitem"
                    className="agent-drawer__slash-item"
                    onClick={() => {
                      setActionsMenuOpen(false);
                      setView("history");
                    }}
                  >
                    <Icon name="link" size={15} />
                    <span className="agent-drawer__slash-text">
                      <span className="agent-drawer__slash-cmd is-plain">
                        {t("agentDrawer.refChatsBtn")}
                      </span>
                      <span className="agent-drawer__slash-desc">
                        {t("agentDrawer.referenceChatTooltip")}
                      </span>
                    </span>
                  </button>
                </>
              )}
            </div>
          )}

          <div className="agent-drawer__composer-top">
            <div className="agent-drawer__mode-pills" role="tablist" aria-label={t("agentDrawer.modeAria")}>
              {(
                [
                  { id: "chat" as DrawerTab, label: t("agentDrawer.modeChat") },
                  { id: "orchestrate" as DrawerTab, label: t("agentDrawer.modeOrchestrate") },
                  { id: "haa2a" as DrawerTab, label: t("agentDrawer.modeHaa2a") },
                ] as const
              ).map((item) => (
                <button
                  key={item.id}
                  type="button"
                  role="tab"
                  aria-selected={tab === item.id}
                  className={`agent-drawer__mode-pill${tab === item.id ? " is-active" : ""}`}
                  onClick={() => setTab(item.id)}
                >
                  {item.label}
                </button>
              ))}
            </div>
            {s.codexEnabled && (s.antigravityEnabled ? (
              <SelectField
                label={t("settings.codex.provider")}
                hideLabel
                size="sm"
                width="auto"
                menuMinWidth={132}
                className="agent-drawer__provider-select"
                value={providerId}
                disabled={streaming || compacting}
                options={[
                  { value: "antigravity", label: "Antigravity" },
                  { value: "codex", label: "Codex" },
                ]}
                onChange={(val) => switchProvider(val)}
              />
            ) : <span className="agent-drawer__hint">Codex</span>)}
            {referencedChatIds.length > 0 && (
              <button
                type="button"
                className="agent-drawer__cmd-chip is-muted"
                onClick={() => setView("history")}
                title={t("agentDrawer.referenceChatTooltip")}
              >
                <Icon name="link" size={11} />
                <span>{t("agentDrawer.refCount", { count: referencedChatIds.length })}</span>
              </button>
            )}
            {activeSlash && (
              <span className="agent-drawer__cmd-chip">
                <code>{activeSlash.cmd}</code>
                <button
                  type="button"
                  className="agent-drawer__cmd-clear"
                  aria-label={t("agentDrawer.slashClear")}
                  onClick={clearLeadingSlashCommand}
                >
                  <Icon name="close" size={12} />
                </button>
              </span>
            )}
          </div>

          <label htmlFor={promptId} className="sr-only">
            {t("agentDrawer.composerLabel")}
          </label>
          <textarea
            ref={textareaRef}
            id={promptId}
            rows={2}
            className="agent-drawer__textarea is-embedded"
            placeholder={
              tab === "haa2a"
                ? t("agentDrawer.haa2aPlaceholder")
                : t("agentDrawer.composerPlaceholder")
            }
            value={prompt}
            onChange={(e) => {
              const nextVal = e.target.value;
              setPrompt(nextVal);
              if (/^\/[a-z-]*$/i.test(nextVal)) {
                setActionsMenuOpen(false);
                setSlashMenuOpen(true);
              } else if (slashMenuOpen) {
                setSlashMenuOpen(false);
              }
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape" && (slashMenuOpen || actionsMenuOpen)) {
                e.preventDefault();
                setSlashMenuOpen(false);
                setActionsMenuOpen(false);
                return;
              }
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                void handleSubmit();
              }
            }}
          />

          <div className="agent-drawer__composer-footer">
            <button
              type="button"
              className="agent-drawer__plus-btn"
              aria-haspopup="menu"
              aria-expanded={actionsMenuOpen || slashMenuOpen}
              aria-label={t("agentDrawer.actionsMenuAria")}
              title={t("agentDrawer.actionsMenuAria")}
              onClick={() => {
                setSlashMenuOpen(false);
                setActionsMenuOpen((prev) => !prev);
              }}
            >
              <Icon name="add" size={17} />
            </button>

            <div className="agent-drawer__composer-right">
              {tab === "chat" && (
                <AgentModelPicker
                  value={model}
                  models={models.filter(m => m.providerId === providerId)}
                  align="right"
                  placement="up"
                  compact
                  borderless
                  onRefresh={() => void refreshListsAndModels()}
                  onViewUsage={() => {
                    setView("chat");
                    setActivePopover("quota");
                  }}
                  onChange={setModel}
                />
              )}
              {streaming ? (
                <Button
                  type="button"
                  variant="tonal"
                  size="sm"
                  icon="stop"
                  onClick={() => {
                    if (activeTurnRef.current) {
                      void api.agentsCancelTurn(providerId, activeTurnRef.current);
                    }
                  }}
                >
                  {t("agentDrawer.cancel")}
                </Button>
              ) : (
                <Button
                  type="submit"
                  variant="primary"
                  size="sm"
                  icon="arrow_upward"
                  aria-label={
                    tab === "orchestrate"
                      ? t("agentDrawer.orchestrateSend")
                      : t("agentDrawer.send")
                  }
                  disabled={!prompt.trim()}
                >
                  {tab === "orchestrate"
                    ? t("agentDrawer.orchestrateSend")
                    : t("agentDrawer.send")}
                </Button>
              )}
            </div>
          </div>
        </div>
      </form>
      <AgentContextModal
        open={contextPopupOpen}
        diagnostics={contextDiag}
        quotaBoard={quotaBoard}
        loading={contextLoading}
        compacting={compacting}
        error={error}
        onClose={() => setContextPopupOpen(false)}
        onRefresh={() => {
          void refreshListsAndModels();
          void refreshContextDiagnostics(activeConv?.chatId);
        }}
        onCompact={(focus) => void handleCompactChat(focus)}
        onOpenSettings={() => {
          setContextPopupOpen(false);
          onOpenSettings();
        }}
      />
    </aside>
  );
}
