import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { useI18n } from "../../i18n";
import {
  cancelStoreTurn,
  compactProjectChat,
  createStoreChat,
  getAgentChatDraft,
  hydrateProjectSession,
  jumpToLatest,
  loadNewerBlock,
  loadOlderBlock,
  patchAgentChatSession,
  refreshChats as refreshStoreChats,
  refreshContextDiagnostics as refreshStoreContextDiagnostics,
  refreshListsAndModels as refreshStoreListsAndModels,
  runStoreSideQuestion,
  sendStoreMessage,
  setAgentChatDraft,
  setConversationFromFull,
  switchSessionProvider,
  useAgentChatSession,
  WINDOW_PAGE_SIZE,
  type DrawerTab,
  type DrawerView,
  type SideAnswerState,
} from "../../lib/agentChatStore";
import { api, copyToClipboard } from "../../lib/tauri";
import type {
  AgentConversationKind,
  AgentExecutionMode,
  AgentParticipantConfigDto,
  Haa2aTurnOrder,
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

type DrawerPanelPopover = "none" | "stats" | "quota";

const SIDE_CMD_PREFIX = "/yeah-side-question";
const SIDE_SHORT_PREFIX = "/side";

const SLASH_COMMANDS = [
  {
    cmd: "/agents-only-until-done",
    icon: "groups",
    labelKey: "agentDrawer.slashAgentsLabel",
    descKey: "agentDrawer.slashAgentsDesc",
  },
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
  const m = /^(\/agents-only-until-done|\/plan|\/follow-up|\/grill-me|\/compact|\/yeah-side-question|\/side)(?=\s|$)([\s\S]*)$/i.exec(
    text.trimStart(),
  );
  if (!m) return null;
  const raw = m[1].toLowerCase();
  const cmd =
    raw === "/grill-me" ? "/follow-up" : raw === "/side" ? "/yeah-side-question" : raw;
  return { cmd, body: (m[2] || "").trim() };
}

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
  const sess = useAgentChatSession(projectKey);

  // Ephemeral UI chrome only; drafts, messages, live turns, and settings live in agentChatStore.
  const [contextPopupOpen, setContextPopupOpen] = useState(false);
  const [activePopover, setActivePopover] = useState<DrawerPanelPopover>("none");
  const [moreMenuOpen, setMoreMenuOpen] = useState(false);
  const [configExpanded, setConfigExpanded] = useState(false);
  const [editingChatId, setEditingChatId] = useState<string | null>(null);
  const [editingTitleDraft, setEditingTitleDraft] = useState("");
  const [headerRenaming, setHeaderRenaming] = useState(false);
  const [headerTitleDraft, setHeaderTitleDraft] = useState("");
  const [addingAlias, setAddingAlias] = useState("");
  const [addingRole, setAddingRole] = useState("");
  const [slashMenuOpen, setSlashMenuOpen] = useState(false);
  const [actionsMenuOpen, setActionsMenuOpen] = useState(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const {
    view,
    tab,
    chats,
    conversation: activeConv,
    models,
    quotaBoard,
    contextDiag,
    contextLoading,
    compacting,
    providerId,
    model,
    plannerModel,
    workerModel,
    plannerProvider,
    workerProvider,
    maxAutonomousCalls,
    maxReviewRounds,
    requireReview,
    haa2aOrder,
    participants,
    referencedChatIds,
    execMode,
    showThoughtsLocal,
    streaming,
    streamingText,
    streamingThinking,
    liveSteps,
    liveActivitySteps,
    activePhase,
    browserNotice,
    error,
    sideState,
    loadingOlder,
    loadingNewer,
  } = sess;

  const codex = providerId === "codex";
  const usesAntigravity = tab === "haa2a"
    ? participants.some((p) => p.enabled && p.providerId === "antigravity")
    : tab === "orchestrate" ? workerProvider === "antigravity" : !codex;
  const prompt = getAgentChatDraft(sess);

  const setView = useCallback(
    (next: DrawerView | ((p: DrawerView) => DrawerView)) =>
      patchAgentChatSession(projectKey, (p) => ({
        view: typeof next === "function" ? next(p.view) : next,
      })),
    [projectKey],
  );
  const setTab = useCallback(
    (next: DrawerTab) => patchAgentChatSession(projectKey, { tab: next }),
    [projectKey],
  );
  const setModel = useCallback(
    (next: string) => patchAgentChatSession(projectKey, { model: next }),
    [projectKey],
  );
  const setPlannerModel = useCallback(
    (next: string, provider = plannerProvider) =>
      patchAgentChatSession(projectKey, { plannerModel: next, plannerProvider: provider }),
    [projectKey, plannerProvider],
  );
  const setWorkerModel = useCallback(
    (next: string, provider = workerProvider) =>
      patchAgentChatSession(projectKey, { workerModel: next, workerProvider: provider }),
    [projectKey, workerProvider],
  );
  const setMaxReviewRounds = useCallback(
    (next: number) => patchAgentChatSession(projectKey, { maxReviewRounds: next }),
    [projectKey],
  );
  const setRequireReview = useCallback(
    (next: boolean | ((p: boolean) => boolean)) =>
      patchAgentChatSession(projectKey, (p) => ({
        requireReview: typeof next === "function" ? next(p.requireReview) : next,
      })),
    [projectKey],
  );
  const setHaa2aOrder = useCallback(
    (next: Haa2aTurnOrder) => patchAgentChatSession(projectKey, { haa2aOrder: next }),
    [projectKey],
  );
  const setParticipants = useCallback(
    (next: AgentParticipantConfigDto[] | ((p: AgentParticipantConfigDto[]) => AgentParticipantConfigDto[])) =>
      patchAgentChatSession(projectKey, (p) => ({
        participants: typeof next === "function" ? next(p.participants) : next,
      })),
    [projectKey],
  );
  const setReferencedChatIds = useCallback(
    (next: string[] | ((p: string[]) => string[])) =>
      patchAgentChatSession(projectKey, (p) => ({
        referencedChatIds: typeof next === "function" ? next(p.referencedChatIds) : next,
      })),
    [projectKey],
  );
  const setExecMode = useCallback(
    (next: AgentExecutionMode | ((p: AgentExecutionMode) => AgentExecutionMode)) =>
      patchAgentChatSession(projectKey, (p) => ({
        execMode: typeof next === "function" ? next(p.execMode) : next,
      })),
    [projectKey],
  );
  const setShowThoughtsLocal = useCallback(
    (next: boolean | ((p: boolean) => boolean)) =>
      patchAgentChatSession(projectKey, (p) => ({
        showThoughtsLocal: typeof next === "function" ? next(p.showThoughtsLocal) : next,
      })),
    [projectKey],
  );
  const setError = useCallback(
    (next: string | null) => patchAgentChatSession(projectKey, { error: next }),
    [projectKey],
  );
  const setSideState = useCallback(
    (next: SideAnswerState | null) => patchAgentChatSession(projectKey, { sideState: next }),
    [projectKey],
  );
  const setPrompt = useCallback(
    (next: string | ((prev: string) => string)) => {
      const current = getAgentChatDraft(sess);
      const val = typeof next === "function" ? next(current) : next;
      setAgentChatDraft(projectKey, sess.activeChatId, val);
    },
    [projectKey, sess],
  );

  const feedRef = useRef<HTMLDivElement | null>(null);
  const feedEndRef = useRef<HTMLDivElement | null>(null);
  const stickToBottomRef = useRef(true);
  const pendingPrependRef = useRef<{ prevHeight: number; prevTop: number } | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const imageInput = useRef<HTMLInputElement>(null);
  const [images, setImages] = useState<{ url: string; name: string; size: number }[]>([]);
  const [readingImages, setReadingImages] = useState(false);
  const imageBatch = useRef(0);
  useLayoutEffect(() => {
    imageBatch.current++;
    setImages([]);
    setReadingImages(false);
  }, [projectKey, sess.activeChatId]);

  const attachImages = async (files: File[]) => {
    if (!files.length || readingImages || streaming) return;
    const batch = ++imageBatch.current;
    setReadingImages(true);
    setError(null);
    try {
      if (files.length + images.length > 4 ||
          [...images, ...files].reduce((sum, file) => sum + file.size, 0) > 5 * 1024 * 1024 ||
          files.some((file) => !["image/png", "image/jpeg", "image/webp"].includes(file.type))) {
        throw new Error();
      }
      const added = await Promise.all(files.map(async (file) => {
        const url = await new Promise<string>((resolve, reject) => {
          const reader = new FileReader();
          reader.onload = () => resolve(String(reader.result));
          reader.onerror = reject;
          reader.readAsDataURL(file);
        });
        const preview = new Image();
        preview.src = url;
        await preview.decode();
        return { url, name: file.name, size: file.size };
      }));
      if (imageBatch.current === batch) setImages((prev) => [...prev, ...added]);
    } catch {
      if (imageBatch.current === batch) setError(t("agentDrawer.imageError"));
    } finally {
      if (imageBatch.current === batch) setReadingImages(false);
    }
  };
  useLayoutEffect(() => {
    const input = textareaRef.current;
    if (!input || !open) return;
    let width = input.clientWidth;
    const resize = () => {
      input.style.height = "auto";
      input.style.height = `${input.scrollHeight}px`;
    };
    resize();
    const observer = new ResizeObserver(() => {
      if (width !== input.clientWidth) {
        width = input.clientWidth;
        resize();
      }
    });
    observer.observe(input);
    return () => observer.disconnect();
  }, [open, prompt, view]);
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
          /^(\/agents-only-until-done|\/plan|\/follow-up|\/grill-me|\/compact|\/yeah-side-question|\/side)(?=\s|$)\s*/i,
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
          /^(\/agents-only-until-done|\/plan|\/follow-up|\/grill-me|\/compact|\/yeah-side-question|\/side)(?=\s|$)\s*/i,
          "",
        ),
    );
    window.requestAnimationFrame(() => textareaRef.current?.focus());
  };

  const switchProvider = useCallback(
    (id: string) => {
      switchSessionProvider(projectKey, id, {
        onlyProvider: !(s.codexEnabled && s.antigravityEnabled),
        antigravityDefaultModel: s.antigravityDefaultModel,
        codexDefaultModel: s.codexDefaultModel,
      });
    },
    [projectKey, s.codexDefaultModel, s.antigravityDefaultModel, s.codexEnabled, s.antigravityEnabled],
  );

  useEffect(() => {
    if (s.codexEnabled === s.antigravityEnabled) return;
    const only = s.codexEnabled ? "codex" : "antigravity";
    if (providerId !== only || plannerProvider !== only || workerProvider !== only ||
        participants.some((p) => p.providerId !== only)) {
      switchProvider(only);
    }
  }, [providerId, plannerProvider, workerProvider, participants, s.codexEnabled, s.antigravityEnabled, switchProvider]);

  const refreshChats = useCallback(async () => {
    await refreshStoreChats(projectKey);
  }, [projectKey]);

  const refreshListsAndModels = useCallback(async (force = false) => {
    await refreshStoreListsAndModels(
      projectKey,
      {
        antigravityEnabled: s.antigravityEnabled,
        codexEnabled: s.codexEnabled,
      },
      force,
    );
  }, [projectKey, s.antigravityEnabled, s.codexEnabled]);

  const refreshContextDiagnostics = useCallback(
    async (chatId?: string, modelOverride?: string) => {
      await refreshStoreContextDiagnostics(projectKey, chatId, modelOverride);
    },
    [projectKey],
  );

  useEffect(() => {
    if (open && activeConv?.chatId) void refreshContextDiagnostics(activeConv.chatId);
  }, [open, activeConv?.chatId, model, providerId, refreshContextDiagnostics]);

  const loadConversation = useCallback(
    async (chatId?: string) => {
      stickToBottomRef.current = true;
      await hydrateProjectSession(
        projectKey,
        {
          antigravityEnabled: s.antigravityEnabled,
          codexEnabled: s.codexEnabled,
          antigravityDefaultModel: s.antigravityDefaultModel,
          codexDefaultModel: s.codexDefaultModel,
          execMode: s.antigravityExecutionMode === "full-power" ? "full-power" : "safe-mode",
        },
        chatId,
        Boolean(chatId),
      );
    },
    [
      projectKey,
      s.antigravityEnabled,
      s.codexEnabled,
      s.antigravityDefaultModel,
      s.codexDefaultModel,
      s.antigravityExecutionMode,
    ],
  );

  useEffect(() => {
    if (!open) return;
    void refreshListsAndModels(false);
    void loadConversation();
  }, [open, projectKey, refreshListsAndModels, loadConversation]);

  const messages = activeConv?.messages ?? [];
  const statsList = useMemo(
    () => Object.values(activeConv?.agentStats ?? {}),
    [activeConv?.agentStats],
  );
  const minQuota = quotaBoard?.entries.find((e) => e.providerId === providerId)?.minRemainingPercent;

  const triggerLoadOlder = useCallback(() => {
    const el = feedRef.current;
    if (!activeConv?.hasOlder || loadingOlder) return;
    if (el) {
      pendingPrependRef.current = { prevHeight: el.scrollHeight, prevTop: el.scrollTop };
    }
    void loadOlderBlock(projectKey).then((ok) => {
      if (!ok) {
        pendingPrependRef.current = null;
      }
    });
  }, [activeConv?.hasOlder, loadingOlder, projectKey]);

  const handleFeedScroll = useCallback(() => {
    const el = feedRef.current;
    if (!el) return;
    const distFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    stickToBottomRef.current = !activeConv?.hasNewer && distFromBottom < 140;
    if (el.scrollTop < 120 && activeConv?.hasOlder && !loadingOlder) {
      triggerLoadOlder();
    } else if (distFromBottom < 120 && activeConv?.hasNewer && !loadingNewer) {
      void loadNewerBlock(projectKey);
    }
  }, [activeConv?.hasOlder, activeConv?.hasNewer, loadingOlder, loadingNewer, projectKey, triggerLoadOlder]);

  useEffect(() => {
    const el = feedRef.current;
    const pending = pendingPrependRef.current;
    if (!el || !pending) return;
    pendingPrependRef.current = null;
    window.requestAnimationFrame(() => {
      el.scrollTop = pending.prevTop + (el.scrollHeight - pending.prevHeight);
    });
  }, [messages.length, activeConv?.windowStart]);

  useEffect(() => {
    if (view === "chat" && stickToBottomRef.current && !activeConv?.hasNewer && !pendingPrependRef.current) {
      feedEndRef.current?.scrollIntoView({ block: "end" });
    }
  }, [messages.length, liveSteps.length, streamingText, view, activeConv?.hasNewer, error, streaming]);

  const askSideQuestion = useCallback(
    async (question: string) => {
      await runStoreSideQuestion(projectKey, question);
    },
    [projectKey],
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
      stickToBottomRef.current = true;
      await createStoreChat(
        projectKey,
        kind === "direct" ? "chat" : kind,
        kind === "haa2a" ? participants : undefined,
      );
      setActivePopover("none");
      setMoreMenuOpen(false);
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
      if (activeConv?.chatId === chatId) setConversationFromFull(projectKey, updated);
      patchAgentChatSession(projectKey, (prev) => ({
        chats: prev.chats.map((c) =>
          c.chatId === chatId ? { ...c, title: updated.title, titleLockedByUser: true } : c,
        ),
      }));
      setEditingChatId(null);
      if (isHeader) setHeaderRenaming(false);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleForkChat = async (chatId: string) => {
    try {
      const forked = await api.agentsForkProjectChat(projectKey, chatId);
      stickToBottomRef.current = true;
      setConversationFromFull(projectKey, forked);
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
      patchAgentChatSession(projectKey, (prev) => ({
        chats: nextList,
        referencedChatIds: prev.referencedChatIds.filter((id) => id !== chatId),
      }));
      if (activeConv?.chatId === chatId) {
        await loadConversation(nextList[0]?.chatId);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleCompactChat = useCallback(
    async (focusInstructions?: string) => {
      await compactProjectChat(projectKey, focusInstructions);
    },
    [projectKey],
  );

  const handleClearChat = async () => {
    if (!activeConv) return;
    try {
      const cleared = await api.agentsClearProjectChat(projectKey, activeConv.chatId);
      setConversationFromFull(projectKey, cleared);
      patchAgentChatSession(projectKey, { liveSteps: [], liveActivitySteps: [], error: null });
      setMoreMenuOpen(false);
      void refreshContextDiagnostics(cleared.chatId);
      void refreshChats();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleSubmit = async (e?: FormEvent) => {
    e?.preventDefault();
    const trimmed = prompt.trim() || (images.length ? t("agentDrawer.describeImages") : "");
    if (!trimmed || readingImages || streaming || compacting) return;
    const slash = detectLeadingSlashCommand(trimmed);
    if (slash?.cmd === "/agents-only-until-done" && tab !== "haa2a") {
      setError(t("agentDrawer.haaOnly"));
      return;
    }
    if (images.length && (slash?.cmd === "/compact" || slash?.cmd === SIDE_CMD_PREFIX)) {
      setError(t("agentDrawer.imageCommandError"));
      return;
    }
    if (tab === "haa2a" && slash?.cmd === "/plan" &&
        !participants.some((p) => p.enabled && p.alias.trim().toLowerCase() === "drafter")) {
      setError(t("agentDrawer.enableDrafter"));
      return;
    }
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

    if (slash?.cmd === "/compact") {
      setPrompt("");
      await handleCompactChat(slash.body);
      return;
    }

    const isPlanSlash = slash?.cmd === "/plan";
    const isFollowUpSlash = slash?.cmd === "/follow-up";
    stickToBottomRef.current = true;
    const batch = imageBatch.current;
    const sent = await sendStoreMessage(projectKey, {
      trimmed,
      images: images.map((image) => image.url),
      youLabel: t("agentDrawer.you"),
      initialPhase: isFollowUpSlash
        ? t("agentDrawer.followUpPhase")
        : tab === "orchestrate" || (tab === "chat" && isPlanSlash)
          ? t("agentDrawer.phaseStarting")
          : tab === "haa2a"
            ? isPlanSlash
              ? t("agentDrawer.haa2aPlanPhase")
              : t("agentDrawer.haa2aPhase")
            : t("agentDrawer.thinking"),
      isPlanSlash,
      isFollowUpSlash,
    });
    if (sent && batch === imageBatch.current) setImages([]);
  };

  const handleAddParticipant = () => {
    const clean = addingAlias.trim();
    if (!clean) return;
    const roomProvider = participants.find((p) => p.enabled)?.providerId ?? providerId;
    setParticipants((prev) => [
      ...prev,
      {
        alias: clean,
        providerId: roomProvider,
        model: roomProvider === "codex" ? s.codexDefaultModel : "gemini-helium-low",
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
                    setShowThoughtsLocal((prev) => !prev);
                    setMoreMenuOpen(false);
                  }}
                >
                  <Icon name="psychology" size={15} />
                  <span>
                    {showThoughtsLocal
                      ? t("agentDrawer.hideActivityThoughts")
                      : t("agentDrawer.showActivityThoughts")}
                  </span>
                </button>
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
                            onChange={(nextModel, provider) =>
                              setParticipants((prev) =>
                                prev.map((item, i) =>
                                  i === idx ? { ...item, model: nextModel, providerId: provider ?? item.providerId } : item,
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

                  <div className="agent-drawer__rounds-pick">
                    <span>{t("agentDrawer.callLimit")}</span>
                    <SelectField
                      label={t("agentDrawer.callLimit")}
                      className="agent-drawer__rounds-select"
                      hideLabel
                      size="sm"
                      width="auto"
                      menuMinWidth={72}
                      value={String(maxAutonomousCalls)}
                      options={Array.from({ length: 8 }, (_, i) => ({ value: String(i + 1), label: String(i + 1) }))}
                      onChange={(val) => patchAgentChatSession(projectKey, { maxAutonomousCalls: Number(val) })}
                    />
                  </div>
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

          <div
            ref={feedRef}
            className="agent-drawer__feed"
            role="log"
            aria-live="polite"
            onScroll={handleFeedScroll}
          >
            {activeConv && (activeConv.hasOlder || activeConv.totalMessages > WINDOW_PAGE_SIZE) && (
              <div className="agent-drawer__window-bar">
                <span className="agent-drawer__window-meta">
                  {t("agentDrawer.windowRange", {
                    start: activeConv.totalMessages === 0 ? 0 : activeConv.windowStart + 1,
                    end: activeConv.windowEnd,
                    total: activeConv.totalMessages,
                  })}
                </span>
                {activeConv.hasOlder && (
                  <Button
                    variant="text"
                    size="sm"
                    icon="expand_less"
                    disabled={loadingOlder}
                    onClick={triggerLoadOlder}
                  >
                    {loadingOlder
                      ? t("agentDrawer.loadingOlder")
                      : t("agentDrawer.loadOlder", { count: activeConv.windowStart })}
                  </Button>
                )}
              </div>
            )}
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
              const steps = msg.activitySteps ?? [];
              const thoughtsVisible =
                (showThoughtsLocal || Boolean(s.antigravityShowThoughts)) &&
                Boolean(msg.thinkingText?.trim());
              const hasActivity = steps.length > 0 || thoughtsVisible;
              const toolCount = steps.length;
              const summaryText = (() => {
                if (dur > 0 && toolCount > 0) {
                  return t("agentDrawer.workedForTools", {
                    sec: dur.toFixed(1),
                    count: toolCount,
                    unit: toolCount === 1 ? t("agentDrawer.toolOne") : t("agentDrawer.toolMany"),
                  });
                }
                if (toolCount > 0) {
                  return t("agentDrawer.usedTools", {
                    count: toolCount,
                    unit: toolCount === 1 ? t("agentDrawer.toolOne") : t("agentDrawer.toolMany"),
                  });
                }
                if (dur > 0) {
                  return t("agentDrawer.workedFor", { sec: dur.toFixed(1) });
                }
                return t("agentDrawer.thoughtsLabel");
              })();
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
                  {hasActivity && (
                    <details className="agent-drawer__activity">
                      <summary className="agent-drawer__activity-summary">
                        <Icon
                          name={toolCount > 0 ? "construction" : "psychology"}
                          size={14}
                        />
                        <span className="agent-drawer__activity-title">{summaryText}</span>
                        {thinkTok > 0 && (
                          <span className="agent-drawer__thoughts-tok">{`${thinkTok} tok`}</span>
                        )}
                        <Icon
                          name="expand_more"
                          size={15}
                          className="agent-drawer__activity-chev"
                        />
                      </summary>
                      <div className="agent-drawer__activity-body">
                        {steps.length > 0 && (
                          <ul className="agent-drawer__activity-list">
                            {steps.map((st, idx) => (
                              <li
                                key={`${msg.id}-act-${idx}`}
                                className={`agent-drawer__activity-item is-${st.state}`}
                              >
                                <Icon
                                  name={
                                    st.state === "failed"
                                      ? "error"
                                      : st.state === "completed"
                                        ? "check_circle"
                                        : "progress_activity"
                                  }
                                  size={13}
                                  className="agent-drawer__activity-icon"
                                />
                                <span className="agent-drawer__activity-label">{st.label}</span>
                                {st.senderAlias && st.senderAlias !== msg.senderAlias && (
                                  <span className="agent-drawer__activity-sender">
                                    {st.senderAlias}
                                  </span>
                                )}
                                {st.detail && (
                                  <code className="agent-drawer__activity-detail">{st.detail}</code>
                                )}
                              </li>
                            ))}
                          </ul>
                        )}
                        {thoughtsVisible && msg.thinkingText && (
                          <div className="agent-drawer__activity-thoughts">
                            <div className="agent-drawer__activity-thoughts-head">
                              <Icon name="psychology" size={13} />
                              <span>{t("agentDrawer.thoughtsLabel")}</span>
                            </div>
                            <AgentMarkdown text={msg.thinkingText} />
                          </div>
                        )}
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
                {(liveActivitySteps.length > 0 ||
                  ((showThoughtsLocal || Boolean(s.antigravityShowThoughts)) &&
                    streamingThinking)) && (
                  <details className="agent-drawer__activity" open>
                    <summary className="agent-drawer__activity-summary">
                      <Icon
                        name={liveActivitySteps.length > 0 ? "construction" : "psychology"}
                        size={14}
                      />
                      <span className="agent-drawer__activity-title">
                        {liveActivitySteps.length > 0
                          ? t("agentDrawer.usedToolsLive", {
                              count: liveActivitySteps.length,
                              unit:
                                liveActivitySteps.length === 1
                                  ? t("agentDrawer.toolOne")
                                  : t("agentDrawer.toolMany"),
                            })
                          : t("agentDrawer.thoughtsLiveLabel")}
                      </span>
                      <Icon
                        name="expand_more"
                        size={15}
                        className="agent-drawer__activity-chev"
                      />
                    </summary>
                    <div className="agent-drawer__activity-body">
                      {liveActivitySteps.length > 0 && (
                        <ul className="agent-drawer__activity-list">
                          {liveActivitySteps.map((st, idx) => (
                            <li
                              key={`live-act-${idx}`}
                              className={`agent-drawer__activity-item is-${st.state}`}
                            >
                              <Icon
                                name={
                                  st.state === "failed"
                                    ? "error"
                                    : st.state === "completed"
                                      ? "check_circle"
                                      : "progress_activity"
                                }
                                size={13}
                                className="agent-drawer__activity-icon"
                              />
                              <span className="agent-drawer__activity-label">{st.label}</span>
                              {st.senderAlias && (
                                <span className="agent-drawer__activity-sender">
                                  {st.senderAlias}
                                </span>
                              )}
                              {st.detail && (
                                <code className="agent-drawer__activity-detail">{st.detail}</code>
                              )}
                            </li>
                          ))}
                        </ul>
                      )}
                      {(showThoughtsLocal || Boolean(s.antigravityShowThoughts)) &&
                        streamingThinking && (
                          <div className="agent-drawer__activity-thoughts">
                            <div className="agent-drawer__activity-thoughts-head">
                              <Icon name="psychology" size={13} />
                              <span>{t("agentDrawer.thoughtsLiveLabel")}</span>
                            </div>
                            <AgentMarkdown text={streamingThinking} />
                          </div>
                        )}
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
            {activeConv?.hasNewer && (
              <div className="agent-drawer__window-bar">
                <span className="agent-drawer__window-meta">
                  {t("agentDrawer.windowRange", {
                    start: activeConv.windowStart + 1,
                    end: activeConv.windowEnd,
                    total: activeConv.totalMessages,
                  })}
                </span>
                <div className="agent-drawer__window-actions">
                  <Button
                    variant="text"
                    size="sm"
                    icon="expand_more"
                    disabled={loadingNewer}
                    onClick={() => void loadNewerBlock(projectKey)}
                  >
                    {loadingNewer
                      ? t("agentDrawer.loadingNewer")
                      : t("agentDrawer.loadNewer")}
                  </Button>
                  <Button
                    variant="tonal"
                    size="sm"
                    icon="vertical_align_bottom"
                    disabled={loadingNewer}
                    onClick={() => {
                      stickToBottomRef.current = true;
                      void jumpToLatest(projectKey);
                    }}
                  >
                    {t("agentDrawer.jumpToLatest")}
                  </Button>
                </div>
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
              {SLASH_COMMANDS.filter((item) => item.cmd !== "/agents-only-until-done" || tab === "haa2a").map((item) => (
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
                  {usesAntigravity && (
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
            {tab === "chat" && s.codexEnabled && (s.antigravityEnabled ? (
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

          <input
            type="file" hidden multiple ref={imageInput} accept="image/png,image/jpeg,image/webp"
            onChange={(e) => {
              void attachImages(Array.from(e.target.files ?? []));
              e.target.value = "";
            }}
          />
          {readingImages && <span role="status">{t("agentDrawer.loadingImages")}</span>}
          {images.length > 0 && (
            <div className="agent-drawer__composer-top">
              {images.map((image, i) => (
                <button
                  key={i} type="button" className="agent-drawer__attachment"
                  aria-label={`${t("common.remove")} ${image.name}`} title={image.name}
                  disabled={streaming || readingImages}
                  onClick={() => setImages((prev) => prev.filter((_, index) => index !== i))}
                >
                  <img src={image.url} alt={image.name} />
                  <Icon name="close" size={12} />
                </button>
              ))}
            </div>
          )}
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
            onPaste={(e) => {
              const files = Array.from(e.clipboardData.files).filter((file) => file.type.startsWith("image/"));
              if (files.length) {
                e.preventDefault();
                void attachImages(files);
              }
            }}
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
              if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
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

            <button
              type="button" className="agent-drawer__plus-btn"
              aria-label={t("agentDrawer.attachImages")} title={t("agentDrawer.attachImages")}
              disabled={streaming || readingImages || images.length >= 4}
              onClick={() => imageInput.current?.click()}
            >
              <Icon name="add_photo_alternate" size={17} />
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
                  onRefresh={() => void refreshListsAndModels(true)}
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
                    void cancelStoreTurn(projectKey);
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
                  disabled={readingImages || compacting || (!prompt.trim() && !images.length)}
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
          void refreshListsAndModels(true);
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
