import { useSyncExternalStore } from "react";
import { api } from "./tauri";
import type {
  ActiveAgentTurnSnapshotDto,
  AgentActivityStepDto,
  AgentChatMessageDto,
  AgentConversationDto,
  AgentConversationSummaryDto,
  AgentConversationWindowDto,
  AgentExecutionMode,
  AgentModelInfoDto,
  AgentParticipantConfigDto,
  AgentStreamEventDto,
  AgentTurnFinishedEventDto,
  ContextDiagnosticsDto,
  Haa2aTurnOrder,
  PeerQuotaBoardDto,
} from "../types/ipc";

export type DrawerView = "chat" | "history";
export type DrawerTab = "chat" | "orchestrate" | "haa2a";

export interface SideAnswerState {
  turnId: string;
  question: string;
  answer: string;
  loading: boolean;
  error: string | null;
}

export const WINDOW_PAGE_SIZE = 20;
export const MAX_WINDOW_MESSAGES = 48;
export const DRAFT_DEFAULT_KEY = "__default__";

export const DEFAULT_HAA2A_ROSTER: AgentParticipantConfigDto[] = [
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

export interface ProjectChatSessionState {
  projectKey: string;
  hydrated: boolean;
  view: DrawerView;
  tab: DrawerTab;
  chats: AgentConversationSummaryDto[];
  activeChatId: string | null;
  conversation: AgentConversationWindowDto | null;
  draftsByChat: Record<string, string>;
  providerId: string;
  model: string;
  plannerModel: string;
  workerModel: string;
  cheapExecutorModel: string;
  maxReviewRounds: number;
  requireReview: boolean;
  haa2aOrder: Haa2aTurnOrder;
  participants: AgentParticipantConfigDto[];
  referencedChatIds: string[];
  execMode: AgentExecutionMode;
  showThoughtsLocal: boolean;
  models: AgentModelInfoDto[];
  quotaBoard: PeerQuotaBoardDto | null;
  contextDiag: ContextDiagnosticsDto | null;
  contextLoading: boolean;
  compacting: boolean;
  activeTurnId: string | null;
  streaming: boolean;
  activePhase: string | null;
  streamingText: string;
  streamingThinking: string;
  liveActivitySteps: AgentActivityStepDto[];
  liveSteps: AgentChatMessageDto[];
  browserNotice: string | null;
  error: string | null;
  sideState: SideAnswerState | null;
  loadingOlder: boolean;
  loadingNewer: boolean;
}

const sessions = new Map<string, ProjectChatSessionState>();
const listeners = new Set<() => void>();
let listenersAttached = false;

function normalizeKey(projectKey: string): string {
  return projectKey.trim() || "default-project";
}

function createInitialSession(
  projectKey: string,
  defaults?: {
    providerId?: string;
    model?: string;
    execMode?: AgentExecutionMode;
  },
): ProjectChatSessionState {
  const providerId = defaults?.providerId ?? "antigravity";
  const codex = providerId === "codex";
  const defaultModel = defaults?.model ?? "";
  const workerModel = codex ? defaultModel : "gemini-helium-low";
  return {
    projectKey,
    hydrated: false,
    view: "chat",
    tab: "chat",
    chats: [],
    activeChatId: null,
    conversation: null,
    draftsByChat: {},
    providerId,
    model: defaultModel,
    plannerModel: defaultModel || (codex ? "" : "gemini-4-neon-high"),
    workerModel,
    cheapExecutorModel: workerModel,
    maxReviewRounds: 2,
    requireReview: true,
    haa2aOrder: "in-order",
    participants: codex
      ? DEFAULT_HAA2A_ROSTER.map((p) => ({ ...p, providerId, model: defaultModel }))
      : DEFAULT_HAA2A_ROSTER.map((p) => ({ ...p })),
    referencedChatIds: [],
    execMode: defaults?.execMode ?? "safe-mode",
    showThoughtsLocal: true,
    models: [],
    quotaBoard: null,
    contextDiag: null,
    contextLoading: false,
    compacting: false,
    activeTurnId: null,
    streaming: false,
    activePhase: null,
    streamingText: "",
    streamingThinking: "",
    liveActivitySteps: [],
    liveSteps: [],
    browserNotice: null,
    error: null,
    sideState: null,
    loadingOlder: false,
    loadingNewer: false,
  };
}

function getOrCreateSession(
  projectKey: string,
  defaults?: { providerId?: string; model?: string; execMode?: AgentExecutionMode },
): ProjectChatSessionState {
  const key = normalizeKey(projectKey);
  let existing = sessions.get(key);
  if (!existing) {
    existing = createInitialSession(key, defaults);
    sessions.set(key, existing);
  }
  return existing;
}

function emitChange() {
  for (const listener of listeners) {
    listener();
  }
}

function updateSession(
  projectKey: string,
  updater: (prev: ProjectChatSessionState) => ProjectChatSessionState,
) {
  const key = normalizeKey(projectKey);
  const prev = getOrCreateSession(key);
  const next = updater(prev);
  if (next !== prev) {
    sessions.set(key, next);
    emitChange();
  }
}

function fullConvToWindow(conv: AgentConversationDto): AgentConversationWindowDto {
  const total = conv.messages.length;
  const start = Math.max(0, total - WINDOW_PAGE_SIZE);
  return {
    ...conv,
    messages: conv.messages.slice(start, total),
    totalMessages: total,
    windowStart: start,
    windowEnd: total,
    hasOlder: start > 0,
    hasNewer: false,
  };
}

function findSessionByTurnId(turnId: string): string | null {
  for (const [key, sess] of sessions.entries()) {
    if (sess.activeTurnId === turnId) return key;
  }
  return null;
}

function findSessionBySideTurnId(turnId: string): string | null {
  for (const [key, sess] of sessions.entries()) {
    if (sess.sideState?.turnId === turnId) return key;
  }
  return null;
}

function applyToolCallEvent(
  prev: AgentActivityStepDto[],
  ev: Extract<AgentStreamEventDto, { kind: "tool-call" }>,
): AgentActivityStepDto[] {
  const rawState = (ev.state || "").toLowerCase();
  const normState =
    rawState.includes("fail") || rawState.includes("err") || rawState.includes("cancel")
      ? "failed"
      : rawState.includes("complet") || rawState.includes("done") || rawState.includes("success")
        ? "completed"
        : "running";
  const sender = ev.sender_alias ?? null;
  const next = [...prev];
  if (normState !== "running") {
    for (let i = next.length - 1; i >= 0; i--) {
      if (
        next[i].state === "running" &&
        next[i].label === ev.tool_name &&
        (next[i].senderAlias ?? null) === sender
      ) {
        next[i] = {
          ...next[i],
          state: normState,
          detail: ev.detail ?? next[i].detail,
        };
        return next;
      }
    }
  }
  next.push({
    kind: "tool",
    label: ev.tool_name,
    detail: ev.detail ?? null,
    state: normState,
    senderAlias: sender,
    timestamp: new Date().toISOString(),
  });
  return next.slice(-200);
}

function handleGlobalStreamEvent(ev: AgentStreamEventDto) {
  const key = findSessionByTurnId(ev.turn_id);
  if (!key) return;
  updateSession(key, (prev) => {
    if (ev.kind === "thinking-delta") {
      return { ...prev, streamingThinking: prev.streamingThinking + ev.text };
    }
    if (ev.kind === "text-delta") {
      return { ...prev, streamingText: prev.streamingText + ev.text };
    }
    if (ev.kind === "phase") {
      return { ...prev, activePhase: ev.label };
    }
    if (ev.kind === "tool-call") {
      return {
        ...prev,
        liveActivitySteps: applyToolCallEvent(prev.liveActivitySteps, ev),
      };
    }
    if (ev.kind === "step-message") {
      const stepActivity =
        ev.activity_steps && ev.activity_steps.length > 0
          ? ev.activity_steps
          : prev.liveActivitySteps;
      const stepMsg: AgentChatMessageDto = {
        id: `live-${Date.now()}-${prev.liveSteps.length}`,
        role: "assistant",
        senderAlias: ev.sender_alias,
        providerId: ev.provider_id,
        model: ev.model,
        turnKind: ev.turn_kind,
        reviewVerdict: ev.review_verdict,
        text: ev.text,
        thinkingText: ev.thinking_text ?? null,
        activitySteps: stepActivity,
        durationSeconds: ev.duration_seconds,
        usageTokens: ev.usage_tokens,
        createdAt: new Date().toISOString(),
      };
      return {
        ...prev,
        streamingText: "",
        streamingThinking: "",
        liveActivitySteps: [],
        liveSteps: [...prev.liveSteps, stepMsg],
      };
    }
    if (ev.kind === "browser-setup-required") {
      return { ...prev, browserNotice: ev.message };
    }
    if (ev.kind === "error") {
      return { ...prev, error: ev.message };
    }
    return prev;
  });
}

function handleGlobalTurnFinished(ev: AgentTurnFinishedEventDto) {
  let matchedKey = findSessionByTurnId(ev.turnId);
  if (!matchedKey) {
    for (const [key, sess] of sessions.entries()) {
      if (sess.conversation?.chatId === ev.chatId) {
        matchedKey = key;
        break;
      }
    }
  }
  if (!matchedKey) return;

  const snap = getOrCreateSession(matchedKey);
  const readingHistory = Boolean(snap.conversation?.hasNewer);
  const targetChatId = ev.chatId || snap.activeChatId || undefined;

  updateSession(matchedKey, (prev) => ({
    ...prev,
    activeTurnId: prev.activeTurnId === ev.turnId ? null : prev.activeTurnId,
    streaming: prev.activeTurnId === ev.turnId ? false : prev.streaming,
    streamingText: prev.activeTurnId === ev.turnId ? "" : prev.streamingText,
    streamingThinking: prev.activeTurnId === ev.turnId ? "" : prev.streamingThinking,
    liveActivitySteps: prev.activeTurnId === ev.turnId ? [] : prev.liveActivitySteps,
    liveSteps: prev.activeTurnId === ev.turnId ? [] : prev.liveSteps,
    activePhase: prev.activeTurnId === ev.turnId ? null : prev.activePhase,
    error: ev.status === "failed" && ev.error ? ev.error : prev.error,
  }));

  void refreshChats(matchedKey);
  if (!readingHistory && targetChatId) {
    void api
      .agentsLoadProjectChatWindow(matchedKey, targetChatId, undefined, undefined, WINDOW_PAGE_SIZE)
      .then((win) => {
        updateSession(matchedKey!, (prev) => {
          if (prev.activeChatId !== win.chatId && prev.activeChatId !== null) return prev;
          return {
            ...prev,
            hydrated: true,
            activeChatId: win.chatId,
            conversation: win,
          };
        });
        void refreshContextDiagnostics(matchedKey!, targetChatId);
      })
      .catch(() => {
        // Non-blocking sync after background turn completion
      });
  }
}

function handleGlobalSideEvent(ev: AgentStreamEventDto) {
  const key = findSessionBySideTurnId(ev.turn_id);
  if (!key) return;
  updateSession(key, (prev) => {
    if (!prev.sideState || prev.sideState.turnId !== ev.turn_id) return prev;
    if (ev.kind === "text-delta") {
      return { ...prev, sideState: { ...prev.sideState, answer: prev.sideState.answer + ev.text } };
    }
    if (ev.kind === "error") {
      return { ...prev, sideState: { ...prev.sideState, loading: false, error: ev.message } };
    }
    if (ev.kind === "done") {
      return {
        ...prev,
        sideState: {
          ...prev.sideState,
          loading: false,
          answer: prev.sideState.answer || ev.result.responseText,
        },
      };
    }
    return prev;
  });
}

function ensureListenersAttached() {
  if (listenersAttached) return;
  listenersAttached = true;
  void api.onAgentChatStream(handleGlobalStreamEvent);
  void api.onAgentChatTurnFinished(handleGlobalTurnFinished);
  void api.onAgentSideQuestionStream(handleGlobalSideEvent);
}

function applyActiveTurnSnapshot(
  prev: ProjectChatSessionState,
  snap: ActiveAgentTurnSnapshotDto | null,
): ProjectChatSessionState {
  if (!snap || snap.status !== "running") return prev;
  return {
    ...prev,
    activeTurnId: snap.turnId,
    streaming: true,
    activePhase: snap.activePhase,
    streamingText: snap.streamingText,
    streamingThinking: snap.streamingThinking,
    liveActivitySteps: snap.liveActivitySteps,
    liveSteps: snap.liveSteps,
    browserNotice: snap.browserWarning,
    error: snap.error,
  };
}

export function subscribeAgentChatStore(listener: () => void): () => void {
  ensureListenersAttached();
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function getAgentChatSessionSnapshot(projectKey: string): ProjectChatSessionState {
  return getOrCreateSession(projectKey);
}

export function useAgentChatSession(projectKey: string): ProjectChatSessionState {
  return useSyncExternalStore(
    subscribeAgentChatStore,
    () => getAgentChatSessionSnapshot(projectKey),
    () => getAgentChatSessionSnapshot(projectKey),
  );
}

export function patchAgentChatSession(
  projectKey: string,
  patch:
    | Partial<ProjectChatSessionState>
    | ((prev: ProjectChatSessionState) => Partial<ProjectChatSessionState>),
) {
  updateSession(projectKey, (prev) => ({
    ...prev,
    ...(typeof patch === "function" ? patch(prev) : patch),
  }));
}

export function setAgentChatDraft(projectKey: string, chatId: string | null, value: string) {
  const draftKey = chatId ?? DRAFT_DEFAULT_KEY;
  updateSession(projectKey, (prev) => ({
    ...prev,
    draftsByChat: { ...prev.draftsByChat, [draftKey]: value },
  }));
}

export function getAgentChatDraft(sess: ProjectChatSessionState): string {
  const primary = sess.activeChatId ? sess.draftsByChat[sess.activeChatId] : undefined;
  return primary ?? sess.draftsByChat[DRAFT_DEFAULT_KEY] ?? "";
}

export function switchSessionProvider(
  projectKey: string,
  id: string,
  defaults: { antigravityDefaultModel: string; codexDefaultModel: string },
) {
  const next = id === "codex" ? defaults.codexDefaultModel : defaults.antigravityDefaultModel;
  const worker = id === "codex" ? next : "gemini-helium-low";
  updateSession(projectKey, (prev) => ({
    ...prev,
    providerId: id,
    model: next,
    plannerModel: next || (id === "codex" ? "" : "gemini-4-neon-high"),
    workerModel: worker,
    cheapExecutorModel: worker,
    participants: prev.participants.map((p, index) => ({
      ...p,
      providerId: id,
      model: id === "codex" ? next : DEFAULT_HAA2A_ROSTER[index]?.model ?? worker,
    })),
    contextDiag: null,
  }));
}

export async function refreshChats(projectKey: string) {
  try {
    const list = await api.agentsListProjectChats(normalizeKey(projectKey));
    updateSession(projectKey, (prev) => ({ ...prev, chats: list }));
  } catch (err) {
    updateSession(projectKey, (prev) => ({
      ...prev,
      error: err instanceof Error ? err.message : String(err),
    }));
  }
}

export async function refreshListsAndModels(
  projectKey: string,
  flags: { antigravityEnabled: boolean; codexEnabled: boolean },
  force = false,
) {
  try {
    const ids = [flags.antigravityEnabled && "antigravity", flags.codexEnabled && "codex"].filter(
      (id): id is string => Boolean(id),
    );
    await Promise.all([
      refreshChats(projectKey),
      Promise.all(
        ids.map((id) => api.agentsListModels(id, force).catch(() => [])),
      ).then((lists) => {
        updateSession(projectKey, (prev) => ({ ...prev, models: lists.flat() }));
      }),
      api.agentsGetPeerQuotaBoard(force).then((quotaBoard) => {
        updateSession(projectKey, (prev) => ({ ...prev, quotaBoard }));
      }),
    ]);
  } catch {
    // Non-blocking refresh
  }
}

export async function refreshContextDiagnostics(
  projectKey: string,
  chatId?: string,
  modelOverride?: string,
) {
  const sess = getOrCreateSession(projectKey);
  updateSession(projectKey, (prev) => ({ ...prev, contextLoading: true }));
  try {
    const diag = await api.agentsGetContextDiagnostics(
      normalizeKey(projectKey),
      chatId,
      modelOverride ?? sess.model,
      sess.providerId,
    );
    updateSession(projectKey, (prev) => ({ ...prev, contextDiag: diag }));
  } catch {
    // Non-blocking diagnostics refresh
  } finally {
    updateSession(projectKey, (prev) => ({ ...prev, contextLoading: false }));
  }
}

export async function hydrateProjectSession(
  projectKey: string,
  flags: {
    antigravityEnabled: boolean;
    codexEnabled: boolean;
    antigravityDefaultModel: string;
    codexDefaultModel: string;
    execMode: AgentExecutionMode;
  },
  preferredChatId?: string,
  forceReload = false,
) {
  ensureListenersAttached();
  const key = normalizeKey(projectKey);
  const current = getOrCreateSession(key, {
    providerId: flags.antigravityEnabled ? "antigravity" : "codex",
    model: flags.antigravityEnabled ? flags.antigravityDefaultModel : flags.codexDefaultModel,
    execMode: flags.execMode,
  });

  if (current.hydrated && !forceReload && (!preferredChatId || preferredChatId === current.activeChatId)) {
    const activeTurn = await api
      .agentsGetActiveTurn(key, current.activeChatId ?? undefined)
      .catch(() => null);
    if (activeTurn && activeTurn.status === "running") {
      updateSession(key, (prev) => applyActiveTurnSnapshot(prev, activeTurn));
    } else if (current.streaming && !activeTurn) {
      await hydrateProjectSession(key, flags, current.activeChatId ?? undefined, true);
    }
    return;
  }

  try {
    const win = await api.agentsLoadProjectChatWindow(
      key,
      preferredChatId,
      undefined,
      undefined,
      WINDOW_PAGE_SIZE,
    );
    const activeTurn = await api.agentsGetActiveTurn(key, win.chatId).catch(() => null);

    updateSession(key, (prev) => {
      const prevDraft = prev.draftsByChat[DRAFT_DEFAULT_KEY];
      const nextDrafts =
        prevDraft && !prev.draftsByChat[win.chatId]
          ? { ...prev.draftsByChat, [win.chatId]: prevDraft, [DRAFT_DEFAULT_KEY]: "" }
          : prev.draftsByChat;
      const lastProvider =
        win.kind === "haa2a"
          ? win.participants.find((p) => p.enabled)?.providerId
          : [...win.messages].reverse().find((m) => m.role === "assistant")?.providerId;
      let nextProvider = prev.providerId;
      let nextModel = prev.model;
      let nextPlanner = prev.plannerModel;
      let nextWorker = prev.workerModel;
      let nextCheap = prev.cheapExecutorModel;
      let nextParticipants = prev.participants;

      if (
        (lastProvider === "codex" && flags.codexEnabled) ||
        (lastProvider === "antigravity" && flags.antigravityEnabled)
      ) {
        nextProvider = lastProvider;
        nextModel =
          lastProvider === "codex" ? flags.codexDefaultModel : flags.antigravityDefaultModel;
        nextWorker = lastProvider === "codex" ? nextModel : "gemini-helium-low";
        nextPlanner = nextModel || (lastProvider === "codex" ? "" : "gemini-4-neon-high");
        nextCheap = nextWorker;
      }

      const nextTab: DrawerTab =
        win.kind === "haa2a" ? "haa2a" : win.kind === "orchestrate" ? "orchestrate" : "chat";
      if (win.kind === "haa2a") {
        const available = win.participants.filter((p) =>
          p.providerId === "codex" ? flags.codexEnabled : flags.antigravityEnabled,
        );
        if (available.length) nextParticipants = available;
      }

      const base: ProjectChatSessionState = {
        ...prev,
        hydrated: true,
        activeChatId: win.chatId,
        conversation: win,
        draftsByChat: nextDrafts,
        tab: nextTab,
        providerId: nextProvider,
        model: nextModel,
        plannerModel: nextPlanner,
        workerModel: nextWorker,
        cheapExecutorModel: nextCheap,
        participants: nextParticipants,
        referencedChatIds: prev.referencedChatIds.filter((id) => id !== win.chatId),
      };
      if (activeTurn && activeTurn.status === "running") {
        return applyActiveTurnSnapshot(base, activeTurn);
      }
      if (prev.activeTurnId && !activeTurn) {
        return {
          ...base,
          activeTurnId: null,
          streaming: false,
          activePhase: null,
          streamingText: "",
          streamingThinking: "",
          liveActivitySteps: [],
          liveSteps: [],
        };
      }
      return base;
    });
  } catch (err) {
    updateSession(key, (prev) => ({
      ...prev,
      error: err instanceof Error ? err.message : String(err),
    }));
  }
}

export async function loadOlderBlock(projectKey: string): Promise<boolean> {
  const key = normalizeKey(projectKey);
  const sess = getOrCreateSession(key);
  const conv = sess.conversation;
  if (!conv || !conv.hasOlder || sess.loadingOlder) return false;
  updateSession(key, (prev) => ({ ...prev, loadingOlder: true }));
  try {
    const older = await api.agentsLoadProjectChatWindow(
      key,
      conv.chatId,
      conv.windowStart,
      undefined,
      WINDOW_PAGE_SIZE,
    );
    updateSession(key, (prev) => {
      if (!prev.conversation || prev.conversation.chatId !== conv.chatId) return prev;
      const seen = new Set(older.messages.map((m) => m.id));
      const combined = [
        ...older.messages,
        ...prev.conversation.messages.filter((m) => !seen.has(m.id)),
      ];
      let nextEnd = prev.conversation.windowEnd;
      let nextHasNewer = prev.conversation.hasNewer;
      let trimmed = combined;
      if (combined.length > MAX_WINDOW_MESSAGES) {
        const dropCount = combined.length - MAX_WINDOW_MESSAGES;
        trimmed = combined.slice(0, MAX_WINDOW_MESSAGES);
        nextEnd = Math.max(older.windowStart + trimmed.length, prev.conversation.windowEnd - dropCount);
        nextHasNewer = true;
      }
      return {
        ...prev,
        conversation: {
          ...prev.conversation,
          messages: trimmed,
          totalMessages: older.totalMessages,
          windowStart: older.windowStart,
          windowEnd: nextEnd,
          hasOlder: older.hasOlder,
          hasNewer: nextHasNewer,
        },
      };
    });
    return true;
  } catch {
    return false;
  } finally {
    updateSession(key, (prev) => ({ ...prev, loadingOlder: false }));
  }
}

export async function loadNewerBlock(projectKey: string): Promise<boolean> {
  const key = normalizeKey(projectKey);
  const sess = getOrCreateSession(key);
  const conv = sess.conversation;
  if (!conv || !conv.hasNewer || sess.loadingNewer) return false;
  updateSession(key, (prev) => ({ ...prev, loadingNewer: true }));
  try {
    const newer = await api.agentsLoadProjectChatWindow(
      key,
      conv.chatId,
      undefined,
      conv.windowEnd,
      WINDOW_PAGE_SIZE,
    );
    updateSession(key, (prev) => {
      if (!prev.conversation || prev.conversation.chatId !== conv.chatId) return prev;
      const seen = new Set(prev.conversation.messages.map((m) => m.id));
      const combined = [
        ...prev.conversation.messages,
        ...newer.messages.filter((m) => !seen.has(m.id)),
      ];
      let nextStart = prev.conversation.windowStart;
      let nextHasOlder = prev.conversation.hasOlder;
      let trimmed = combined;
      if (combined.length > MAX_WINDOW_MESSAGES) {
        const dropCount = combined.length - MAX_WINDOW_MESSAGES;
        trimmed = combined.slice(dropCount);
        nextStart = Math.min(newer.windowEnd - trimmed.length, prev.conversation.windowStart + dropCount);
        nextHasOlder = true;
      }
      return {
        ...prev,
        conversation: {
          ...prev.conversation,
          messages: trimmed,
          totalMessages: newer.totalMessages,
          windowStart: nextStart,
          windowEnd: newer.windowEnd,
          hasOlder: nextHasOlder,
          hasNewer: newer.hasNewer,
        },
      };
    });
    return true;
  } catch {
    return false;
  } finally {
    updateSession(key, (prev) => ({ ...prev, loadingNewer: false }));
  }
}

export async function jumpToLatest(projectKey: string) {
  const key = normalizeKey(projectKey);
  const sess = getOrCreateSession(key);
  const chatId = sess.activeChatId ?? undefined;
  updateSession(key, (prev) => ({ ...prev, loadingNewer: true }));
  try {
    const win = await api.agentsLoadProjectChatWindow(
      key,
      chatId,
      undefined,
      undefined,
      WINDOW_PAGE_SIZE,
    );
    updateSession(key, (prev) => ({
      ...prev,
      activeChatId: win.chatId,
      conversation: win,
    }));
  } finally {
    updateSession(key, (prev) => ({ ...prev, loadingNewer: false }));
  }
}

export async function compactProjectChat(projectKey: string, focusInstructions?: string) {
  const key = normalizeKey(projectKey);
  const sess = getOrCreateSession(key);
  if (sess.compacting || sess.streaming || !sess.conversation) return;
  updateSession(key, (prev) => ({ ...prev, compacting: true, error: null }));
  try {
    const resp = await api.agentsCompactProjectChat({
      projectKey: key,
      chatId: sess.conversation.chatId,
      focusInstructions: focusInstructions?.trim() || undefined,
      providerId: sess.providerId,
      model: sess.model || undefined,
    });
    updateSession(key, (prev) => ({
      ...prev,
      conversation: fullConvToWindow(resp.conversation),
      contextDiag: resp.diagnostics,
    }));
    void refreshChats(key);
  } catch (err) {
    updateSession(key, (prev) => ({
      ...prev,
      error: err instanceof Error ? err.message : String(err),
    }));
  } finally {
    updateSession(key, (prev) => ({ ...prev, compacting: false }));
  }
}

export async function sendStoreMessage(
  projectKey: string,
  args: {
    trimmed: string;
    youLabel: string;
    initialPhase: string;
    isPlanSlash: boolean;
    isFollowUpSlash: boolean;
    codex: boolean;
    providerFor: (modelId: string) => string;
  },
) {
  ensureListenersAttached();
  const key = normalizeKey(projectKey);
  const sess = getOrCreateSession(key);
  if (sess.streaming) return;

  if (sess.conversation?.hasNewer) {
    await jumpToLatest(key);
  }

  const fresh = getOrCreateSession(key);
  const turnId = `turn-${Date.now()}`;
  const draftKey = fresh.activeChatId ?? DRAFT_DEFAULT_KEY;
  const optimisticUser: AgentChatMessageDto = {
    id: `${turnId}-user`,
    chatId: fresh.conversation?.chatId,
    role: "user",
    senderAlias: args.youLabel,
    providerId: "human",
    model: "",
    turnKind: fresh.tab,
    text: args.trimmed,
    createdAt: new Date().toISOString(),
  };

  updateSession(key, (prev) => ({
    ...prev,
    draftsByChat: { ...prev.draftsByChat, [draftKey]: "" },
    activeTurnId: turnId,
    streaming: true,
    streamingText: "",
    streamingThinking: "",
    liveActivitySteps: [],
    liveSteps: [],
    activePhase: args.initialPhase,
    error: null,
    browserNotice: null,
    conversation: prev.conversation
      ? {
          ...prev.conversation,
          messages: [...prev.conversation.messages, optimisticUser],
          totalMessages: prev.conversation.totalMessages + 1,
          windowEnd: prev.conversation.windowEnd + 1,
        }
      : null,
  }));

  try {
    if (fresh.tab === "haa2a") {
      const lead =
        fresh.participants.find((p) => p.enabled) ??
        fresh.participants[0] ??
        DEFAULT_HAA2A_ROSTER[0];
      const execAlias =
        fresh.participants.find((p) => p.model === fresh.cheapExecutorModel)?.alias || "Drafter";
      const resp = await api.agentsRunHaa2aTurn({
        turnId,
        projectKey: key,
        chatId: fresh.conversation?.chatId,
        prompt: args.trimmed,
        order: fresh.haa2aOrder,
        executionMode: args.codex ? "safe-mode" : fresh.execMode,
        participants: fresh.participants,
        planAndExecute: args.isPlanSlash,
        leadAlias: lead.alias,
        leadProvider: lead.providerId,
        leadModel: lead.model || undefined,
        executorAlias: execAlias,
        executorProvider: args.providerFor(fresh.cheapExecutorModel),
        executorModel: fresh.cheapExecutorModel || undefined,
        maxReviewRounds: fresh.maxReviewRounds,
        referencedChatIds: fresh.referencedChatIds,
      });
      updateSession(key, (prev) => ({
        ...prev,
        activeChatId: resp.conversation.chatId,
        conversation: prev.conversation?.hasNewer
          ? prev.conversation
          : fullConvToWindow(resp.conversation),
      }));
    } else {
      const effectiveOrchestrate =
        args.isFollowUpSlash ? false : fresh.tab === "orchestrate" || args.isPlanSlash;
      const resp = await api.agentsSendMessage({
        turnId,
        projectKey: key,
        chatId: fresh.conversation?.chatId,
        providerId: fresh.providerId,
        prompt: args.trimmed,
        model: fresh.model,
        executionMode: args.codex ? "safe-mode" : fresh.execMode,
        orchestrate: effectiveOrchestrate,
        plannerProvider: args.providerFor(fresh.plannerModel),
        plannerModel: fresh.plannerModel || undefined,
        plannerAlias: "Agent A",
        workerProvider: args.providerFor(fresh.workerModel),
        workerModel: fresh.workerModel || undefined,
        workerAlias: "Agent B",
        maxReviewRounds: fresh.maxReviewRounds,
        requirePlannerReview: args.isFollowUpSlash ? false : fresh.requireReview || args.isPlanSlash,
        referencedChatIds: fresh.referencedChatIds,
      });
      updateSession(key, (prev) => ({
        ...prev,
        activeChatId: resp.conversation.chatId,
        browserNotice: resp.result.browserWarning ?? prev.browserNotice,
        conversation: prev.conversation?.hasNewer
          ? prev.conversation
          : fullConvToWindow(resp.conversation),
      }));
    }
    void refreshChats(key);
    void refreshContextDiagnostics(key, getOrCreateSession(key).activeChatId ?? undefined);
  } catch (err) {
    updateSession(key, (prev) => ({
      ...prev,
      error: err instanceof Error ? err.message : String(err),
    }));
  } finally {
    updateSession(key, (prev) =>
      prev.activeTurnId === turnId
        ? {
            ...prev,
            activeTurnId: null,
            streaming: false,
            streamingText: "",
            streamingThinking: "",
            liveActivitySteps: [],
            liveSteps: [],
            activePhase: null,
          }
        : prev,
    );
  }
}

export async function runStoreSideQuestion(projectKey: string, question: string) {
  ensureListenersAttached();
  const key = normalizeKey(projectKey);
  const sess = getOrCreateSession(key);
  const cleanQ = question.trim();
  if (!cleanQ) return;
  const sideTurnId = `side-${Date.now()}`;
  updateSession(key, (prev) => ({
    ...prev,
    sideState: { turnId: sideTurnId, question: cleanQ, answer: "", loading: true, error: null },
  }));
  try {
    const contextSummary = (sess.conversation?.messages ?? [])
      .slice(-4)
      .map((m) => `${m.senderAlias || m.role}: ${m.text.slice(0, 200)}`)
      .join("\n");
    const res = await api.agentsAskSideQuestion({
      turnId: sideTurnId,
      providerId: sess.providerId,
      question: cleanQ,
      model: sess.model || undefined,
      contextSummary: contextSummary || undefined,
    });
    updateSession(key, (prev) =>
      prev.sideState && prev.sideState.turnId === sideTurnId
        ? { ...prev, sideState: { ...prev.sideState, loading: false, answer: res.responseText } }
        : prev,
    );
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    updateSession(key, (prev) =>
      prev.sideState && prev.sideState.turnId === sideTurnId
        ? { ...prev, sideState: { ...prev.sideState, loading: false, error: message } }
        : prev,
    );
  }
}

export async function cancelStoreTurn(projectKey: string) {
  const key = normalizeKey(projectKey);
  const sess = getOrCreateSession(key);
  if (!sess.activeTurnId) return;
  await api.agentsCancelTurn(sess.providerId, sess.activeTurnId).catch(() => {});
}

export async function createStoreChat(
  projectKey: string,
  kind: DrawerTab,
  participants?: AgentParticipantConfigDto[],
) {
  const key = normalizeKey(projectKey);
  const conv = await api.agentsCreateProjectChat(
    key,
    kind === "chat" ? "direct" : kind,
    undefined,
    kind === "haa2a" ? participants : undefined,
  );
  updateSession(key, (prev) => ({
    ...prev,
    activeChatId: conv.chatId,
    conversation: fullConvToWindow(conv),
    tab: kind,
    view: "chat",
    error: null,
    streaming: false,
    activeTurnId: null,
    liveSteps: [],
    liveActivitySteps: [],
    streamingText: "",
    streamingThinking: "",
  }));
  void refreshChats(key);
}

export function setConversationFromFull(projectKey: string, conv: AgentConversationDto) {
  updateSession(projectKey, (prev) => ({
    ...prev,
    activeChatId: conv.chatId,
    conversation: fullConvToWindow(conv),
  }));
}
