export type EditorMode = "rich" | "html" | "css";
export type ThemeMode = "reversi" | "paper-light" | "darker" | "dark";
export type SkinFlavorMode = "ensemble" | "materialyou" | "kde" | "custom";
export type ThemePreference = "system" | "paper-light" | "reversi" | "darker" | "material-you";
export type ContextMenuStyle = "material-expressive" | "material-compact" | "material-tonal";

export interface RecentProjectEntry {
  path: string;
  title: string;
  chapterCount: number;
  totalWords: number;
  lastOpened: string;
}

export interface ChapterSummaryDto {
  id: string;
  title: string;
  order: number;
  wordCount: number;
  unloaded: boolean;
  dirty: boolean;
}

export interface ChapterDetailDto {
  id: string;
  index: number;
  title: string;
  html: string;
  wordCount: number;
}

export interface ProjectMetadataDto {
  title: string;
  author: string;
  rating: string;
  archiveWarnings: string[];
  categories: string[];
  fandoms: string[];
  relationships: string[];
  characters: string[];
  tags: string[];
  createdDate: string;
  modifiedDate: string;
  lastModifiedBy: string;
  filePath: string;
  dirty: boolean;
  isLegacyFormat: boolean;
  workSkinCss: string;
  totalWords: number;
  ao3WorkUrl?: string;
}

export interface WorkspaceStateDto {
  hasProject: boolean;
  metadata: ProjectMetadataDto | null;
  chapters: ChapterSummaryDto[];
  activeChapterIndex: number;
  activeChapter: ChapterDetailDto | null;
  recentProjects: RecentProjectEntry[];
}

export interface DeletedChapterRestoreDto {
  restoredIndex: number;
  title: string;
  workspace: WorkspaceStateDto;
}

export interface DiagnosticItemDto {
  startPos: number;
  length: number;
  line: number;
  col: number;
  severity: "error" | "warning";
  message: string;
  fixHint: string;
}

export interface HtmlLintResponseDto {
  issues: DiagnosticItemDto[];
  errorCount: number;
  warningCount: number;
  summaryText: string;
  detailLines: string[];
}

export interface CssLintResponseDto {
  issues: DiagnosticItemDto[];
  classNames: string[];
  duplicates: string[];
  orphanedWarnings: string[];
  summaryText: string;
}

export interface ChromiumBrowserStatusDto {
  configured: boolean;
  detectedBinary: string | null;
  configuredSource: string | null;
  setupGuidance: string;
}

export interface AgentProviderStatusDto {
  providerId: string;
  displayName: string;
  cloudOnly: boolean;
  cliInstalled: boolean;
  cliPath: string | null;
  cliVersion: string | null;
  signedIn: boolean;
  signInCommand: string;
  integrationInstalled: boolean;
  mcpRegistered: boolean;
  pluginInstalled: boolean;
  syncedSkillCount: number;
  chromiumStatus: ChromiumBrowserStatusDto;
  notes: string[];
}

export interface AgentModelInfoDto {
  id: string;
  displayName: string;
  providerId: string;
  group: string | null;
  isOrchestrator: boolean;
}

export interface QuotaBucketDto {
  id: string;
  name: string;
  window: string;
  remainingFraction: number;
  remainingPercent: number;
  resetTime: string | null;
  description: string | null;
}

export interface QuotaGroupDto {
  name: string;
  description: string | null;
  buckets: QuotaBucketDto[];
}

export interface AgentUsageReportDto {
  providerId: string;
  displayName: string;
  available: boolean;
  fetchedAt: string;
  description: string | null;
  groups: QuotaGroupDto[];
  minRemainingPercent: number | null;
  rawSummary: string;
  error: string | null;
}

export interface PeerQuotaEntryDto {
  providerId: string;
  displayName: string;
  cliInstalled: boolean;
  signedIn: boolean;
  minRemainingPercent: number | null;
  groups: QuotaGroupDto[];
  statusSummary: string;
}

export interface PeerQuotaBoardDto {
  generatedAt: string;
  cloudOnlyNotice: string;
  entries: PeerQuotaEntryDto[];
}

export interface TokenUsageCountsDto {
  inputTokens: number;
  outputTokens: number;
  thinkingTokens: number;
  cacheReadTokens: number;
  totalTokens: number;
}

export type AgentConversationKind = "direct" | "orchestrate" | "haa2a";
export type ReviewVerdict = "approved" | "revise" | "needs-human-review";
export type Haa2aTurnOrder = "in-order" | "all-at-once";

export interface AgentParticipantConfigDto {
  alias: string;
  providerId: string;
  model?: string | null;
  role: string;
  enabled: boolean;
}

export interface AgentParticipantStatsDto {
  agentKey: string;
  alias: string;
  providerId: string;
  model: string;
  role: string;
  turnsCompleted: number;
  inputTokens: number;
  outputTokens: number;
  thinkingTokens: number;
  cacheReadTokens?: number;
  totalTokens: number;
  totalDurationSeconds: number;
  avgDurationSeconds: number;
  reviewsApproved: number;
  revisionsRequested: number;
  errorsCount: number;
  lastStatus: string;
  lastActiveAt: string;
}

export interface AgentActivityStepDto {
  kind: string;
  label: string;
  detail?: string | null;
  state: string;
  senderAlias?: string | null;
  timestamp?: string;
}

export interface AgentChatMessageDto {
  id: string;
  chatId?: string;
  role: "user" | "assistant" | "system" | "error";
  senderAlias?: string;
  providerId: string;
  model: string;
  turnKind?: string;
  reviewVerdict?: ReviewVerdict | null;
  text: string;
  thinkingText?: string | null;
  activitySteps?: AgentActivityStepDto[];
  durationSeconds?: number;
  usageTokens?: TokenUsageCountsDto;
  createdAt: string;
  orchestratorTrace?: string[] | null;
  browserWarning?: string | null;
}

export interface AgentConversationSummaryDto {
  chatId: string;
  projectKey: string;
  title: string;
  titleLockedByUser?: boolean;
  agentTitled?: boolean;
  forkedFrom?: string | null;
  kind: AgentConversationKind;
  createdAt: string;
  updatedAt: string;
  messageCount: number;
  participants: AgentParticipantConfigDto[];
  agentStats: AgentParticipantStatsDto[];
}

export interface AgentConversationDto {
  chatId: string;
  projectKey: string;
  title: string;
  titleLockedByUser?: boolean;
  agentTitled?: boolean;
  forkedFrom?: string | null;
  kind: AgentConversationKind;
  createdAt: string;
  updatedAt: string;
  participants: AgentParticipantConfigDto[];
  providerSessions: Record<string, string>;
  messages: AgentChatMessageDto[];
  agentStats: Record<string, AgentParticipantStatsDto>;
  compactedSummary?: string | null;
  compactedUpToCount?: number;
  compactionCount?: number;
  compactedTokensSaved?: number;
  lastCallInputTokens?: number;
  lastCallCacheReadTokens?: number;
  toolCallCounts?: Record<string, number>;
  toolEstimatedTokens?: Record<string, number>;
}

export interface AgentConversationWindowDto extends AgentConversationDto {
  totalMessages: number;
  windowStart: number;
  windowEnd: number;
  hasOlder: boolean;
  hasNewer: boolean;
}

export interface ActiveAgentTurnSnapshotDto {
  turnId: string;
  projectKey: string;
  chatId: string;
  providerId: string;
  turnKind: string;
  status: "running" | "completed" | "failed" | "cancelled" | string;
  activePhase: string | null;
  streamingText: string;
  streamingThinking: string;
  liveActivitySteps: AgentActivityStepDto[];
  liveSteps: AgentChatMessageDto[];
  browserWarning: string | null;
  error: string | null;
  startedAt: string;
  updatedAt: string;
}

export interface AgentTurnFinishedEventDto {
  turnId: string;
  projectKey: string;
  chatId: string;
  status: string;
  error: string | null;
  totalMessages: number;
}

export interface ContextToolBreakdownDto {
  name: string;
  calls: number;
  estimatedTokens: number;
}

export interface ContextDiagnosticsDto {
  chatId: string;
  modelId: string;
  modelDisplayName: string;
  contextLimitTokens: number;
  usedTokens: number;
  percentUsed: number;
  conversationMessagesTokens: number;
  agentRepliesTokens: number;
  toolCallsTokens: number;
  systemAndExtensionsTokens: number;
  lastCallInputTokens: number;
  lastCallCacheReadTokens: number;
  lastCallCacheHitPercent: number | null;
  compactionCount: number;
  compactedTokensSaved: number;
  compactedMessagesCount: number;
  activeMessagesCount: number;
  enabledSkillsCount: number;
  mcpToolsCount: number;
  toolBreakdown: ContextToolBreakdownDto[];
  totalInputTokens: number;
  totalUncachedInputTokens: number;
  totalCacheReadTokens: number;
  totalCacheHitPercent: number | null;
  totalOutputTokens: number;
  totalThinkingTokens: number;
  totalTokens: number;
  turnsCompleted: number;
  autoCompactEnabled: boolean;
  autoCompactThresholdPercent: number;
  nearAutoCompact: boolean;
}

export interface CompactProjectChatPayload {
  projectKey: string;
  chatId?: string;
  focusInstructions?: string;
  providerId?: string;
  model?: string;
}

export interface CompactProjectChatResponseDto {
  conversation: AgentConversationDto;
  summaryText: string;
  messagesCompacted: number;
  tokensSaved: number;
  compactionCount: number;
  diagnostics: ContextDiagnosticsDto;
}

export interface OrchestratorStepOutputDto {
  stage: string;
  senderAlias: string;
  providerId: string;
  model: string;
  text: string;
  thinkingText?: string | null;
  activitySteps?: AgentActivityStepDto[];
  durationSeconds: number;
  usageTokens: TokenUsageCountsDto;
  reviewVerdict?: ReviewVerdict | null;
  isError?: boolean;
}

export interface AgentTurnResultDto {
  conversationId: string;
  responseText: string;
  thinkingText: string;
  activitySteps?: AgentActivityStepDto[];
  model: string;
  providerId: string;
  durationSeconds: number;
  usageTokens: TokenUsageCountsDto;
  browserWarning: string | null;
  orchestratorTrace: string[] | null;
  reviewVerdict?: ReviewVerdict | null;
  stepMessages?: OrchestratorStepOutputDto[];
}

export interface SendAgentMessageResponseDto {
  conversation: AgentConversationDto;
  result: AgentTurnResultDto;
}

export interface Haa2aTurnResultDto {
  stepMessages: OrchestratorStepOutputDto[];
  totalUsage: TokenUsageCountsDto;
  totalDurationSeconds: number;
  reviewVerdict?: ReviewVerdict | null;
  orchestratorTrace: string[];
}

export interface RunHaa2aTurnResponseDto {
  conversation: AgentConversationDto;
  result: Haa2aTurnResultDto;
}

export type AgentStreamEventDto =
  | { kind: "init"; turn_id: string; provider_id: string; conversation_id: string; model: string }
  | { kind: "phase"; turn_id: string; phase: string; label: string }
  | { kind: "thinking-delta"; turn_id: string; text: string; sender_alias?: string | null }
  | { kind: "text-delta"; turn_id: string; text: string }
  | {
      kind: "tool-call";
      turn_id: string;
      tool_name: string;
      state: string;
      detail?: string | null;
      sender_alias?: string | null;
    }
  | { kind: "usage"; turn_id: string; counts: TokenUsageCountsDto }
  | {
      kind: "step-message";
      turn_id: string;
      sender_alias: string;
      provider_id: string;
      model: string;
      turn_kind: string;
      text: string;
      thinking_text?: string | null;
      activity_steps?: AgentActivityStepDto[];
      review_verdict: ReviewVerdict | null;
      duration_seconds: number;
      usage_tokens: TokenUsageCountsDto;
    }
  | { kind: "browser-setup-required"; turn_id: string; message: string }
  | { kind: "done"; turn_id: string; result: AgentTurnResultDto }
  | { kind: "error"; turn_id: string; message: string };

export interface IntegrationInstallReportDto {
  providerId: string;
  success: boolean;
  pluginDir: string | null;
  mcpConfigUpdated: boolean;
  agyMcpRegistered: boolean;
  bundledSkillsSynced: number;
  communitySkillsSynced: number;
  validationOutput: string;
  warnings: string[];
  errors: string[];
}

export interface SendAgentMessagePayload {
  turnId: string;
  projectKey: string;
  chatId?: string;
  providerId: string;
  prompt: string;
  model?: string;
  effort?: AgentEffortLevel;
  executionMode?: AgentExecutionMode;
  chapterContext?: string;
  orchestrate?: boolean;
  plannerProvider?: string;
  plannerModel?: string;
  plannerAlias?: string;
  workerProvider?: string;
  workerModel?: string;
  workerAlias?: string;
  maxReviewRounds?: number;
  requirePlannerReview?: boolean;
  referencedChatIds?: string[];
}

export interface RunHaa2aTurnPayload {
  turnId: string;
  projectKey: string;
  chatId?: string;
  prompt: string;
  order?: Haa2aTurnOrder;
  executionMode?: AgentExecutionMode;
  participants: AgentParticipantConfigDto[];
  planAndExecute?: boolean;
  leadAlias?: string;
  leadProvider?: string;
  leadModel?: string;
  executorAlias?: string;
  executorProvider?: string;
  executorModel?: string;
  maxReviewRounds?: number;
  referencedChatIds?: string[];
}

export interface SideQuestionPayload {
  turnId: string;
  providerId: string;
  question: string;
  model?: string;
  effort?: AgentEffortLevel;
  contextSummary?: string;
}

export interface ThemeTokensDto {
  themeAttribute: "reversi" | "paper-light" | "darker";
  surfaceBase: string;
  surfaceContainer: string;
  surfaceContainerHigh: string;
  surfaceElevated: string;
  textPrimary: string;
  textSecondary: string;
  accentPrimary: string;
  accentPrimaryHover: string;
  accentOnPrimary: string;
  accentText: string;
  accentTonalBg: string;
  accentOnTonal: string;
  borderSubtle: string;
  borderOutline: string;
  focusRing: string;
  statusSuccess: string;
  statusWarning: string;
  statusDanger: string;
  elevationOverlay: string;
}

export type McpAccessMode = "ask-before-write" | "always-allow" | "read-only";
export type ApprovalDecision = "deny" | "allow-once" | "allow-tool-10m" | "allow-session";
export type ApprovalRiskLevel = "normal" | "destructive";

export type UiSurfaceTint = "neutral" | "warm-paper" | "slate-ink" | "sage-mist" | "midnight-plum";
export type UiTextureStyle = "none" | "paper-grain" | "linen-weave" | "soft-matte";
export type UiCornerStyle = "sharp" | "editorial" | "rounded";
export type UiDensityStyle = "compact" | "comfortable" | "spacious";
export type UiButtonFeel = "flat" | "standard" | "tactile";
export type AgentExecutionMode = "safe-mode" | "full-power";
export type AgentEffortLevel = "low" | "medium" | "high" | "xhigh";

export interface AppSettingsDto {
  theme: string;
  skinFlavor: string;
  gpuAcceleration: boolean;
  autoFormatHtml: boolean;
  hoverElementInfo: boolean;
  highlightErrors: boolean;
  hoverErrorDetails: boolean;
  mimicAo3Body: boolean;
  allowMcpAccess: boolean;
  allowApiAccess: boolean;
  localLlmsMcpEnabled: boolean;
  mcpEnabled: boolean;
  mcpWarningAcknowledged: boolean;
  mcpAccessMode: McpAccessMode;
  mcpAllowDiskReload: boolean;
  mcpRequireChapterRevision: boolean;
  mcpHttpEnabled: boolean;
  mcpChapterReadLimit?: number;
  mcpAllowFullChapterRead?: boolean;
  experimentalFlagsAcknowledged: boolean;
  flagSkillsMarketplaceLive: boolean;
  flagCommunityGithubSkills: boolean;
  flagMarketplacePortalHandshake: boolean;
  flagDeepLinkSkillInstall: boolean;
  flagAllowHttpBuiltinBrowser: boolean;
  flagAllowHttpPluginBrowser: boolean;
  flagAllowHttpPlugins: boolean;
  flagAutoSnapshotAutomation: boolean;
  flagCliPluginInstaller: boolean;
  wranglingAutocompleteEnabled: boolean;
  flagGuidedNewProjectWizard: boolean;
  flagZstdProjectCompression: boolean;
  flagLegacyJsonAo3proj: boolean;
  flagEffFormatPreview: boolean;
  flagAo3DirectUpload: boolean;
  customAccentHex?: string | null;
  customSurfaceTint: UiSurfaceTint;
  uiTexture: UiTextureStyle;
  uiCornerStyle: UiCornerStyle;
  uiDensity: UiDensityStyle;
  uiButtonFeel: UiButtonFeel;
  codexEnabled: boolean;
  antigravityEnabled: boolean;
  antigravityExecutionMode: AgentExecutionMode;
  codexDefaultModel: string;
  antigravityDefaultModel: string;
  codexDefaultEffort: AgentEffortLevel;
  antigravityDefaultEffort: AgentEffortLevel;
  antigravityChromiumPath: string;
  antigravityShowThoughts?: boolean;
  codexAutoCompact: boolean;
  codexAutoCompactThreshold: number;
  antigravityAutoCompact?: boolean;
  antigravityAutoCompactThreshold?: number;
  editorAgentPanelOpen: boolean;
  uiLanguage?: "en" | "fil-PH";
  proseFont: string;
  codeFont: string;
  proseFontSize: number;
  preserveTabState: boolean;
  contextMenuStyle: ContextMenuStyle;
  pinnedPluginIds: string[];
  browserDisableGifRender?: boolean;
  browserRejectOversizedImages?: boolean;
  browserMaxImageDownloadMb?: number;
  browserSendDoNotTrack?: boolean;
  browserDisableJavascript?: boolean;
}

export interface BrowserClearDataResultDto {
  clearedCache: boolean;
  clearedCookies: boolean;
  clearedWebviews: number;
  clearedCookiesCount: number;
  clearedTempFiles: number;
  message: string;
}

export type Ao3UploadMode = "draft" | "ask" | "publish";

export type Ao3UploadStage =
  | "idle"
  | "decrypting"
  | "encrypting"
  | "verifying"
  | "inspecting"
  | "uploading";

export type Ao3UploadErrorKind =
  | "cloudflare_challenge"
  | "cloudflare_blocked"
  | "rate_limited"
  | "ao3_maintenance"
  | "not_authenticated"
  | "session_expired"
  | "invalid_work_url"
  | "author_mismatch"
  | "work_mismatch"
  | "structure_conflict"
  | "submission_rejected"
  | "validation"
  | "storage"
  | "network";

export interface Ao3VaultStatusDto {
  authenticated: boolean;
  username: string;
  pseuds: string[];
  cookieCount: number;
  hasSessionCookie: boolean;
  hasCfClearance: boolean;
  capturedAt?: string | null;
  lastVerifiedAt?: string | null;
  uploadMode: Ao3UploadMode;
  vaultEncrypted: boolean;
  vaultLocation: string;
}

export interface Ao3UploadStatusDto {
  flagEnabled: boolean;
  vault: Ao3VaultStatusDto;
  browserOpen: boolean;
}

export interface Ao3SessionCheckDto {
  ok: boolean;
  username: string;
  errorKind?: Ao3UploadErrorKind | null;
  cfRay?: string | null;
  retryAfterSecs?: number | null;
  message: string;
  vault: Ao3VaultStatusDto;
}

export interface Ao3SafetyCheckDto {
  id: string;
  label: string;
  status: "pass" | "fail" | "warn";
  detail: string;
}

export interface Ao3ChapterDiffDto {
  position: number;
  localTitle?: string | null;
  remoteTitle?: string | null;
  remoteChapterId?: number | null;
  reason: string;
}

export type Ao3PlannedActionDto =
  | {
      kind: "append_new_chapter";
      position: number;
      chapterIndex: number;
      chapterTitle: string;
    }
  | {
      kind: "update_existing_chapter";
      chapterId: number;
      position: number;
      chapterIndex: number;
      chapterTitle: string;
    };

export interface Ao3VerificationReportDto {
  ok: boolean;
  workId: number;
  workUrl: string;
  signedInUser: string;
  remoteTitle: string;
  remoteAuthors: string[];
  remoteChapterCount: number;
  localChapterCount: number;
  unpostedDraftCount: number;
  checks: Ao3SafetyCheckDto[];
  conflicts: Ao3ChapterDiffDto[];
  plannedAction?: Ao3PlannedActionDto | null;
  verificationToken: string;
  blockingError?: string | null;
}

export interface Ao3InspectResultDto {
  ok: boolean;
  errorKind?: Ao3UploadErrorKind | null;
  cfRay?: string | null;
  retryAfterSecs?: number | null;
  message: string;
  report?: Ao3VerificationReportDto | null;
  uploadMode: Ao3UploadMode;
}

export interface Ao3UploadExecuteResultDto {
  ok: boolean;
  errorKind?: Ao3UploadErrorKind | null;
  cfRay?: string | null;
  retryAfterSecs?: number | null;
  chapterId?: number | null;
  resultUrl: string;
  isDraft: boolean;
  actionKind: string;
  message: string;
}

export interface ThemeStateDto {
  currentTheme: string;
  skinFlavor: string;
  isDarkMode: boolean;
  isOledMode: boolean;
  isAo3Reversi: boolean;
  isMaterialYou: boolean;
  wallpaperName: string;
  wallpaperStatus: string;
  materialYouAccentHex: string;
  tokens: ThemeTokensDto;
  settings: AppSettingsDto;
}

export interface SnapshotSummaryDto {
  hash: string;
  author: string;
  date: string;
  message: string;
}

export interface SnapshotRestorePreviewDto {
  revision: string;
  chaptersOnly: boolean;
  diffText: string;
}

export interface SnapshotDiffDto {
  hash: string;
  diffText: string;
}

export interface PluginPermissionScopeDto {
  label: string;
  kind: "chapter" | "network" | "sandbox" | "ui";
}

export interface PluginPermissionsDto {
  allowEditorRead: boolean;
  allowEditorWrite: boolean;
  allowStorage: boolean;
  allowUi: boolean;
  allowNetwork: boolean;
  allowEditorOverlays: boolean;
  allowLinterDiagnostics: boolean;
  allowBrowser: boolean;
  allowExternalFiles: boolean;
  allowedDomains: Record<string, boolean>;
}

export interface PluginOverlayDescriptorDto {
  id: string;
  pluginId: string;
  pluginName: string;
  kind: "highlight" | "badge" | "callout";
  tone: "info" | "warning" | "error" | "accent";
  matchText: string;
  paragraphIndex: number | null;
  label: string;
  detail: string;
}

export interface PluginDiagnosticDescriptorDto {
  id: string;
  pluginId: string;
  pluginName: string;
  target: "html" | "css" | "prose";
  severity: "error" | "warning";
  line: number;
  col: number;
  message: string;
  fixHint: string;
}

export interface SslCertificateInfoDto {
  host: string;
  port: number;
  verified: boolean;
  tlsVersion: string;
  cipherSuite: string;
  subjectCn: string;
  subjectOrg: string;
  issuerCn: string;
  issuerOrg: string;
  validFrom: string;
  validUntil: string;
  sanDnsNames: string[];
  sha256Fingerprint: string;
  chainLength: number;
  error: string | null;
}

export interface BrowserSessionStatusDto {
  sessionId: string;
  isOpen: boolean;
  sourceKind: "builtin" | "plugin";
  sourcePluginId: string | null;
  sourcePluginName: string | null;
  url: string;
  title: string;
  allowedHost: string | null;
  noRedirect: boolean;
  javascriptEnabled: boolean;
  sendDoNotTrack: boolean;
  lastBlockedNavigation: string | null;
  sslInfo: SslCertificateInfoDto | null;
  pageKind: "work" | "skin" | "works-list" | "login" | "other";
  canImportWork: boolean;
  canImportSkin: boolean;
  suggestEntireWork: boolean;
  hasCapturedDownload: boolean;
  capturedDownloadFilename: string | null;
  capturedDownloadPreview: Ao3HtmlPreviewDto | null;
}

export interface PluginUrlFindingDto {
  rawUrl: string;
  scheme: string;
  isHttps: boolean;
  host: string;
  hasHomographOrNonAscii: boolean;
  isPunycodeIdn: boolean;
  characterIdRepresentation: string;
  violationSummary: string | null;
}

export interface PluginCapabilityItemDto {
  id: string;
  title: string;
  detail: string;
  icon: string;
  severity: "standard" | "elevated" | "alert";
  permissionKey:
    | "allowEditorRead"
    | "allowEditorWrite"
    | "allowStorage"
    | "allowUi"
    | "allowNetwork"
    | "allowEditorOverlays"
    | "allowLinterDiagnostics"
    | "allowBrowser"
    | "allowExternalFiles"
    | null;
  apis: string[];
}

export interface PluginSecurityReviewDto {
  pluginId: string;
  name: string;
  version: string;
  author: string;
  description: string;
  sourceKind: "local" | "sample" | "installed";
  sourceLabel: string;
  sourcePath: string;
  alreadyInstalled: boolean;
  existingVersion: string | null;
  sha256Hex: string;
  trustStatus: "bundled_verified" | "user_trusted" | "unverified";
  trustSourceLabel: string;
  byteSize: number;
  lineCount: number;
  syntaxValid: boolean;
  syntaxError: string | null;
  riskLevel: "standard" | "elevated" | "alert";
  riskReasons: string[];
  capabilities: PluginCapabilityItemDto[];
  unusedCapabilities: string[];
  hooks: string[];
  usesNetwork: boolean;
  usesHttpGet: boolean;
  usesHttpPost: boolean;
  usesHttpInspect: boolean;
  usesDynamicUrls: boolean;
  usesEditorOverlays: boolean;
  usesLinterDiagnostics: boolean;
  usesBrowser: boolean;
  usesClipboardRead: boolean;
  usesExternalFiles: boolean;
  usesVfs: boolean;
  detectedDomains: string[];
  urlFindings: PluginUrlFindingDto[];
  recommendedPermissions: PluginPermissionsDto;
  currentPermissions: PluginPermissionsDto | null;
  sourcePreview: string;
}

export interface PluginInfoDto {
  id: string;
  name: string;
  version: string;
  author: string;
  description: string;
  filePath: string;
  enabled: boolean;
  quarantined: boolean;
  quarantineReason: string;
  lastError: string;
  peakMemoryBytes: number;
  lastExecMs: number;
  allowedDomains: string[];
  detectedDomains: string[];
  permissions: PluginPermissionsDto;
  scopes: PluginPermissionScopeDto[];
  toolbarActions: { label: string; funcName: string }[];
  contextMenuActions: { label: string; funcName: string }[];
}

export interface SamplePluginCatalogItemDto {
  id: string;
  filename: string;
  name: string;
  version: string;
  author: string;
  description: string;
  category: "Formatting" | "AO3 Export" | "Lore & Notes" | "Work Skins";
  scopes: PluginPermissionScopeDto[];
  installed: boolean;
}

export interface PluginWidgetDescriptorDto {
  id: string;
  kind: "label" | "input" | "textarea" | "button" | "file_picker";
  text: string;
  value: string;
  callback: string | null;
  accept?: string | null;
  variant?: "primary" | "tonal" | "outlined" | "text" | "chip" | null;
  readOnly?: boolean | null;
}

export interface PluginVfsEntryDto {
  virtualPath: string;
  mount: "picked" | "storage" | "project";
  name: string;
  sizeBytes: number;
  mimeType: string;
  sha256: string;
  modifiedAt: string;
}

export interface PluginVfsListDto {
  entries: PluginVfsEntryDto[];
  allowExternalFiles: boolean;
  hasActiveProject: boolean;
  totalDiskBytes: number;
  maxDiskBytes: number;
}

export interface PluginVfsPickResultDto {
  entry: PluginVfsEntryDto;
  execution: PluginExecutionResultDto | null;
}

export interface PluginWindowDescriptorDto {
  pluginId: string;
  title: string;
  visible: boolean;
  widgets: PluginWidgetDescriptorDto[];
}

export interface PluginExecutionResultDto {
  workspaceModified: boolean;
  statusMessage: string | null;
  toastMessage: string | null;
  logs: string[];
  openWindow: PluginWindowDescriptorDto | null;
  overlaysUpdated: boolean;
  diagnosticsUpdated: boolean;
  browserSessionOpened: string | null;
  pendingSelectionReplacement?: string | null;
  pendingCursorInsertHtml?: string | null;
  quarantines: { pluginId: string; pluginName: string; reason: string; targetUrl: string }[];
  errors: string[];
}

export type PluginInstallProgressEvent =
  | { event: "started"; data: { pluginId: string; name: string } }
  | { event: "progress"; data: { pluginId: string; percent: number; stage: string } }
  | { event: "completed"; data: { pluginId: string; success: boolean; message: string } };

export interface McpAgentSessionDto {
  id: string;
  name: string;
  model: string;
  role: string;
  status: string;
  transport: string;
  connectedAt: string;
  lastActiveAt: string;
  toolCallCount: number;
}

export interface ActiveGrantInfoDto {
  id: string;
  sessionId: string;
  agentName: string;
  scopeKind: string;
  toolName: string | null;
  plainLabel: string;
  remainingSeconds: number | null;
}

export interface PendingApprovalRequestDto {
  requestId: string;
  sessionId: string;
  agentName: string;
  agentModel: string;
  transport: string;
  toolName: string;
  plainActionSummary: string;
  targetLabel: string;
  impactSummary: string;
  hasUnsavedEdits: boolean;
  riskLevel: ApprovalRiskLevel;
  diffPreview: string;
  rawParamsJson: string;
  createdAt: string;
  expiresAt: string;
}

export interface LlamaReplyDto {
  model: string;
  text: string;
}

export interface McpTestResultDto {
  success: boolean;
  serverRunning: boolean;
  ipcReachable: boolean;
  loopbackReachable: boolean;
  httpEnabled: boolean;
  httpAuthEnforced: boolean;
  discoveryFileExists: boolean;
  ipcPath: string;
  port: number;
  url: string;
  discoveryPath: string;
  latencyMs: number;
  statusMessage: string;
  errorDetails: string;
}

export interface McpStatusDto {
  running: boolean;
  allowMcpAccess: boolean;
  warningAcknowledged: boolean;
  accessMode: McpAccessMode;
  allowDiskReload: boolean;
  requireChapterRevision: boolean;
  chapterReadLimit?: number;
  allowFullChapterRead?: boolean;
  httpEnabled: boolean;
  port: number;
  endpoint: string;
  ipcPath: string;
  connectedClients: number;
  connectedAgents: McpAgentSessionDto[];
  activeGrants: ActiveGrantInfoDto[];
  pendingApprovals: PendingApprovalRequestDto[];
  discoveryFilePath: string;
}

export interface AgentActivityDto {
  id: string;
  agentName: string;
  action: string;
  summary: string;
  timestamp: string;
}

export type SkillFindingSeverity = "block" | "warning";

export interface SkillSecurityFindingDto {
  code: string;
  severity: SkillFindingSeverity;
  line: number | null;
  message: string;
  excerpt: string;
}

export interface SkillSecurityReportDto {
  allowed: boolean;
  fileName: string;
  byteSize: number;
  lineCount: number;
  sha256Hex: string;
  summary: string;
  findings: SkillSecurityFindingDto[];
}

export interface SkillImportResultDto {
  imported: boolean;
  author: string;
  slug: string;
  uri: string;
  installedPath: string | null;
  report: SkillSecurityReportDto;
}

export interface InstalledSkillInfoDto {
  slug: string;
  uri: string;
  author: string;
  title: string;
  description: string;
  source: "bundled" | "community" | "local";
  enabled: boolean;
  installedPath: string | null;
  byteSize: number;
  lineCount: number;
  securityPassed: boolean;
  securityFindingsCount: number;
  markdownPreview: string;
  version?: string | null;
  category?: string | null;
  subcategory?: string | null;
  tags?: string[];
  fandom?: string | null;
  repo?: string | null;
  commitSha?: string | null;
  sha256Hex?: string;
  revoked?: boolean;
  revocationAdvisoryId?: string | null;
  revocationReason?: string | null;
}

export interface MarketplaceRuntimeInfoDto {
  catalogPrimaryUrl: string;
  revocationsPrimaryUrl: string;
  webPortalUrl: string;
  devOverrideActive: boolean;
  skipRemoteScouring: boolean;
  catalogOverridden: boolean;
  revocationsOverridden: boolean;
  webOverridden: boolean;
}

export interface PortalHealthDto {
  reachable: boolean;
  status: string;
  timestamp: string | null;
  url: string;
  error: string | null;
}

export interface RevocationAffectedDto {
  sha256?: string;
  repo?: string;
  ownerId?: number;
  commitSha?: string;
  slug?: string;
}

export interface RevocationAdvisoryDto {
  advisoryId: string;
  severity: "critical" | "high" | "medium" | "low" | string;
  scope: "sha256" | "commit" | "repo" | "owner_id" | string;
  reason: string;
  reportedAt: string;
  affected: RevocationAffectedDto;
}

export interface EnrichedCatalogPackDto {
  repo: string;
  owner: string;
  ownerId: number;
  branch: string;
  releaseTag?: string | null;
  contentSha256?: string | null;
  ciVerdict?: string | null;
  commitSha: string;
  skillCount: number;
  skillIds: string[];
  fetchedAt: string;
  revoked: boolean;
  revocationAdvisoryId: string | null;
  revocationReason: string | null;
  blockedSkillCount: number;
}

export interface EnrichedCatalogSkillDto {
  id: string;
  slug: string;
  author: string;
  ownerId: number;
  repo: string;
  branch: string;
  releaseTag?: string | null;
  contentSha256?: string | null;
  ciVerdict?: string | null;
  commitSha: string;
  title: string;
  description: string;
  version: string;
  category?: string | null;
  subcategory?: string | null;
  tags: string[];
  fandom: string | null;
  byteSize: number;
  sha256: string;
  rawUrl: string;
  installSpec: string;
  deepLink: string;
  revoked: boolean;
  revocationAdvisoryId: string | null;
  revocationReason: string | null;
  revocationSeverity: string | null;
  installed: boolean;
  installedVersion: string | null;
}

export interface MarketplacePluginEntryDto {
  repo: string;
  repoUrl: string;
  description: string;
  repoOwnerId?: number | null;
  submitterLogin: string;
  submitterGithubId?: number | null;
  category: string;
  tags: string[];
  releaseTag: string;
  releaseUrl: string;
  ciWorkflow: string;
  ciRunUrl: string;
  auditVerdict: string;
  assets: string[];
  submittedAt: string;
  notes: string;
  revoked: boolean;
  revocationAdvisoryId?: string | null;
  revocationReason?: string | null;
}

export interface PluginsMarketplaceCatalogDto {
  generatedAt: string;
  plugins: MarketplacePluginEntryDto[];
  source: string;
  error: string | null;
  webPortalUrl: string;
}

export interface SkillsMarketplaceCatalogDto {
  generatedAt: string;
  packs: EnrichedCatalogPackDto[];
  skills: EnrichedCatalogSkillDto[];
  advisories: RevocationAdvisoryDto[];
  catalogSource: string;
  revocationsSource: string;
  catalogError: string | null;
  revocationsError: string | null;
  devOverrideActive: boolean;
  skipRemoteScouring: boolean;
  webPortalUrl: string;
  portalHealth: PortalHealthDto | null;
}

export interface RevocationsSyncDto {
  source: string;
  advisoryCount: number;
  updatedAt: string;
  error: string | null;
  devOverrideActive: boolean;
}

export interface RemoteSkillCandidateDto {
  slug: string;
  author: string;
  title: string;
  description: string;
  version: string | null;
  category?: string | null;
  subcategory?: string | null;
  tags: string[];
  fandom: string | null;
  byteSize: number;
  sha256Hex: string;
  selectable: boolean;
  passedSecurity: boolean;
  revoked: boolean;
  revocationAdvisoryId: string | null;
  revocationReason: string | null;
  versionError: string | null;
  shaMismatch: boolean;
  collisionMessage: string | null;
  extraNonMdFiles: string[];
  contentChangedWithoutVersionBump: boolean;
  previousVersion: string | null;
  report: SkillSecurityReportDto;
}

export interface RemoteSkillInspectionDto {
  inspectionId: string;
  repo: string;
  owner: string;
  branch: string;
  releaseTag?: string | null;
  ciVerdict?: string | null;
  commitSha: string;
  installMode: string;
  skills: RemoteSkillCandidateDto[];
}

export interface RemoteSkillInstallResultDto {
  installedSlugs: string[];
  skippedMessages: string[];
  skills: InstalledSkillInfoDto[];
}

export interface LocalSkillPackageCandidateDto {
  slug: string;
  author: string;
  uri: string;
  title: string;
  description: string;
  version: string | null;
  category: string | null;
  subcategory: string | null;
  tags: string[];
  fandom: string | null;
  byteSize: number;
  sha256Hex: string;
  selectable: boolean;
  passedSecurity: boolean;
  metadataValid: boolean;
  metadataErrors: string[];
  metadataWarnings: string[];
  revoked: boolean;
  revocationAdvisoryId: string | null;
  revocationReason: string | null;
  shaMismatch: boolean;
  collisionMessage: string | null;
  report: SkillSecurityReportDto;
}

export interface LocalSkillPackageInspectionDto {
  inspectionId: string;
  sourceName: string;
  packageFormat: string;
  archiveVerifiedCi: boolean;
  archiveVersionId: string | null;
  archiveRepository: string | null;
  archiveVerdict: string | null;
  archiveErrors: string[];
  candidates: LocalSkillPackageCandidateDto[];
}

export interface LocalSkillPackageInstallResultDto {
  installedSlugs: string[];
  installedUris: string[];
  skippedMessages: string[];
  skills: InstalledSkillInfoDto[];
}

export interface CommunitySkillUpdateItemDto {
  key: string;
  repo: string;
  slug: string;
  installedVersion: string;
  latestVersion: string | null;
  installedCommitSha: string;
  latestCommitSha: string;
  updateAvailable: boolean;
  contentChangedWithoutVersionBump: boolean;
  status: string;
}

export interface CommunitySkillUpdateCheckDto {
  items: CommunitySkillUpdateItemDto[];
  stagedInspection: RemoteSkillInspectionDto | null;
  revocationsSource: string;
  errors: string[];
}

export type MarketplaceCommentTargetType = "skill" | "pack" | "plugin" | "kernel";

export interface MarketplaceCommentDto {
  id: string;
  author: string;
  tag: string;
  markdown: string;
  createdAt: string;
  updatedAt?: string | null;
  isEdited?: boolean;
  canEdit?: boolean;
  canDelete?: boolean;
}

export interface MarketplaceCommentsResponseDto {
  comments: MarketplaceCommentDto[];
  portalUrl: string;
  targetType: MarketplaceCommentTargetType;
  targetId: string;
  locked: boolean;
  lockReason?: string | null;
  targetExists: boolean;
}

export type SkillSyncMode = "manual" | "auto";

export interface MizProjectUserDto {
  userKey: string;
  uidCode: string;
  username: string;
  handle: string;
  displayName: string;
  ao3Username: string;
  emailVerified: boolean;
  isDevSimulated: boolean;
}

export interface SyncedSkillRecordDto {
  skillKey: string;
  slug: string;
  author: string;
  ownerId: number | null;
  repo: string;
  branch: string;
  releaseTag?: string | null;
  contentSha256?: string | null;
  ciVerdict?: string | null;
  commitSha: string;
  version: string;
  sha256: string;
  installSpec: string;
  title: string;
  deviceLabel: string;
  downloadedAt: string;
  updatedAt: string;
}

export interface ConnectedDeviceSessionDto {
  familyId: string;
  deviceLabel: string;
  scope: string;
  createdAt: string;
  lastSeenAt?: string | null;
  isCurrent: boolean;
}

export interface MizProjectAccountStatusDto {
  signedIn: boolean;
  user: MizProjectUserDto | null;
  portalUrl: string;
  devOverrideActive: boolean;
  skipRemoteScouring: boolean;
  skillSyncMode: SkillSyncMode;
  syncedSkills: SyncedSkillRecordDto[];
  missingSkillsCount: number;
  offlineWarning: string | null;
  revocationConfirmed?: boolean | null;
  revocationWarning?: string | null;
  remoteSignOutNotice?: string | null;
  currentFamilyId?: string | null;
  lastDeviceCheckAt?: string | null;
}

export interface AccountSkillSyncResultDto {
  mode: SkillSyncMode;
  autoInstalledSlugs: string[];
  skippedMessages: string[];
  stagedInspection: RemoteSkillInspectionDto | null;
  status: MizProjectAccountStatusDto;
}

export interface LoreEntityDto {
  id: string;
  name: string;
  category: string;
  description: string;
  tags: string[];
  associatedCharacters: string[];
  chaptersReferenced: number[];
}

export interface LoreHistoryEventDto {
  id: string;
  title: string;
  eraOrDate: string;
  summary: string;
  impact: string;
  involvedEntities: string[];
  storyChapter: number;
}

export interface LoreConflictDto {
  id: string;
  title: string;
  description: string;
  severity: string;
  status: string;
  chapterA: number;
  chapterB: number;
}

export interface LoreGraphNodeDto {
  id: string;
  label: string;
  nodeType: string;
  x: number;
  y: number;
  width: number;
  height: number;
  shape: string;
  color: string;
  loreId: string;
  notes: string;
}

export interface LoreGraphConnectorDto {
  id: string;
  fromId: string;
  toId: string;
  label: string;
  style: string;
}

export interface LoreGraphDto {
  title: string;
  nodes: LoreGraphNodeDto[];
  connectors: LoreGraphConnectorDto[];
  rawDsl: string;
}

export interface LoreGraphEntryDto {
  key: string;
  fileName: string;
  title: string;
  nodeCount: number;
  connectorCount: number;
  isDefault: boolean;
}

export interface AgenticNoteFileDto {
  scope: "shared" | "agent" | string;
  agentName: string | null;
  path: string;
  content: string;
  sizeBytes: number;
  isBinary: boolean;
}

export interface AgenticHistoryItemDto {
  id: string;
  timestamp: string;
  agentName: string;
  model: string;
  role: string;
  action: string;
  summary: string;
  chapterIndex: number;
  wordCountDelta: number;
}

export interface LoreWorkspaceDto {
  entities: LoreEntityDto[];
  historyEvents: LoreHistoryEventDto[];
  conflicts: LoreConflictDto[];
  graph: LoreGraphDto;
  graphs: LoreGraphEntryDto[];
  activeGraphKey: string;
  agenticNotes: AgenticNoteFileDto[];
  agenticHistory: AgenticHistoryItemDto[];
}

export interface Ao3AuthStatusDto {
  authenticated: boolean;
  username: string;
  pseuds: string[];
}

export interface Ao3WorkSummaryDto {
  workId: number;
  title: string;
  author: string;
  fandoms: string[];
  words: number;
  chapters: string;
  isDraft: boolean;
}

export interface Ao3WorkSkinDto {
  skinId: number;
  title: string;
  cssPreview: string;
}

export interface Ao3HtmlPreviewDto {
  title: string;
  author: string;
  rating: string;
  fandoms: string[];
  tags: string[];
  chapterCount: number;
  totalWords: number;
  hasWorkSkin: boolean;
  workSkinCss: string;
  sourceKind: string;
  warnings: string[];
  suspiciousDirectiveWarnings?: string[];
}

export interface Ao3WebviewStatusDto {
  isOpen: boolean;
  url: string;
  title: string;
  pageKind: "work" | "skin" | "works-list" | "login" | "other";
  canImportWork: boolean;
  canImportSkin: boolean;
  suggestEntireWork: boolean;
  hasCapturedDownload: boolean;
  capturedDownloadFilename: string | null;
  capturedDownloadPreview: Ao3HtmlPreviewDto | null;
}

export interface OsProcessTelemetryDto {
  pid: number;
  name: string;
  startId: string;
  cpuTimeMs: number;
  residentBytes: number;
}

export interface PluginTelemetryDto {
  id: string;
  name: string;
  enabled: boolean;
  quarantined: boolean;
  hasError: boolean;
  successfulRuns: number;
  peakMemoryBytes: number;
  lastExecMs: number;
}

export interface TaskManagerTelemetryDto {
  sampledAtMs: number;
  mainPid: number;
  totalMemoryBytes: number;
  usedMemoryBytes: number;
  processes: OsProcessTelemetryDto[];
  plugins: PluginTelemetryDto[] | null;
  mcpRunning: boolean;
  mcpClients: number;
  ao3BrowserOpen: boolean;
  pluginBrowsers: number;
  pluginWindows: number;
  project: {
    loadedChapters: number;
    offloadedChapters: number;
    dirtyChapters: number;
    chapterBufferBytes: number;
    offloadedDiskBytes: number;
    workSkinCssBytes: number;
    metadataAndSnapshotsBytes: number;
    loreAndAgenticBytes: number;
  } | null;
}

export interface HelpTopicDto {
  id: string;
  icon: string;
  title: string;
  summary: string;
  contentHtml: string;
}

export interface AboutInfoDto {
  name: string;
  version: string;
  isPrerelease?: boolean;
  license: string;
  description: string;
  repository: string;
  mcpPort: number;
}

export type LocalAiReadinessTier =
  | "not_recommended"
  | "limited"
  | "moderate"
  | "strong"
  | "enthusiast";

export interface LocalAiHardwareSnapshotDto {
  osName: string;
  cpuBrand: string;
  cpuArch: string;
  physicalCores: number;
  logicalThreads: number;
  simdSupport: string;
  totalRamBytes: number;
  availableRamBytes: number;
  gpuName: string | null;
  gpuVendor: string;
  vramBytes: number | null;
  vramEstimated: boolean;
  unifiedMemory: boolean;
}

export interface LocalAiScoreBreakdownDto {
  ramPoints: number;
  gpuPoints: number;
  cpuPoints: number;
  freeRamPenalty: number;
}

export interface LocalAiReadinessReportDto {
  score: number;
  tier: LocalAiReadinessTier;
  tierLabel: string;
  summary: string;
  recommendedModels: string;
  expectedSpeed: string;
  advisories: string[];
  hardware: LocalAiHardwareSnapshotDto;
  breakdown: LocalAiScoreBreakdownDto;
}

export interface UpdateCheckDto {
  currentVersion: string;
  latestVersion: string;
  tagName: string;
  releaseName: string;
  htmlUrl: string;
  notesPreview: string;
  publishedAt: string | null;
  prerelease: boolean;
  isUpdateAvailable: boolean;
  checkedPrereleases: boolean;
}

export type WranglingTagKind = "fandom" | "character" | "relationship" | "freeform";

export interface WranglingTotalsDto {
  fandoms: number;
  characters: number;
  relationships: number;
  freeforms: number;
}

export interface WranglingCacheStatusDto {
  source: "release-cache" | "bundled-starter" | string;
  installedTag: string | null;
  latestAvailableTag: string | null;
  updateAvailable: boolean;
  lastCheckedAt: string | null;
  lastSyncedAt: string | null;
  cacheBytes: number;
  shardCount: number;
  totals: WranglingTotalsDto;
  issueRequestUrl: string;
  repository: string;
}

export interface WranglingSuggestionDto {
  name: string;
  kind: WranglingTagKind;
  fandoms: string[];
  matchedAlias: string | null;
  fandomMatched: boolean;
  synthesized?: boolean;
  completionPrefix?: string | null;
}
