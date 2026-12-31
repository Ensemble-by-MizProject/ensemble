import type { SearchEdit } from "./projectSearch";
import { invoke, Channel } from "@tauri-apps/api/core";
import { emitTo, listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  readText as readClipboardText,
  writeText as writeClipboardText,
} from "@tauri-apps/plugin-clipboard-manager";
import type {
  AboutInfoDto,
  ActiveAgentTurnSnapshotDto,
  AgentConversationWindowDto,
  AgentTurnFinishedEventDto,
  UpdateCheckDto,
  WranglingCacheStatusDto,
  WranglingSuggestionDto,
  WranglingTagKind,
  AccountSkillSyncResultDto,
  AgentActivityDto,
  Ao3AuthStatusDto,
  Ao3HtmlPreviewDto,
  Ao3WebviewStatusDto,
  Ao3WorkSkinDto,
  Ao3WorkSummaryDto,
  AppSettingsDto,
  ApprovalDecision,
  BrowserSessionStatusDto,
  CommunitySkillUpdateCheckDto,
  CssLintResponseDto,
  DeletedChapterRestoreDto,
  HelpTopicDto,
  HtmlLintResponseDto,
  InstalledSkillInfoDto,
  LocalSkillPackageInspectionDto,
  LocalSkillPackageInstallResultDto,
  LlamaReplyDto,
  LocalAiReadinessReportDto,
  LoreGraphDto,
  LoreWorkspaceDto,
  MarketplaceCommentDto,
  MarketplaceCommentsResponseDto,
  MarketplaceCommentTargetType,
  MarketplacePluginEntryDto,
  MarketplaceRuntimeInfoDto,
  PluginsMarketplaceCatalogDto,
  McpStatusDto,
  McpTestResultDto,
  AgentChatMessageDto,
  AgentConversationDto,
  AgentConversationKind,
  AgentConversationSummaryDto,
  AgentModelInfoDto,
  AgentParticipantConfigDto,
  AgentProviderStatusDto,
  AgentStreamEventDto,
  AgentTurnResultDto,
  AgentUsageReportDto,
  CompactProjectChatPayload,
  CompactProjectChatResponseDto,
  ContextDiagnosticsDto,
  IntegrationInstallReportDto,
  PeerQuotaBoardDto,
  RunHaa2aTurnPayload,
  RunHaa2aTurnResponseDto,
  SendAgentMessagePayload,
  SendAgentMessageResponseDto,
  SideQuestionPayload,
  TokenUsageCountsDto,
  ConnectedDeviceSessionDto,
  MizProjectAccountStatusDto,
  PendingApprovalRequestDto,
  PluginDiagnosticDescriptorDto,
  PluginExecutionResultDto,
  PluginInfoDto,
  PluginInstallProgressEvent,
  PluginOverlayDescriptorDto,
  PluginPermissionsDto,
  PluginSecurityReviewDto,
  PluginVfsEntryDto,
  PluginVfsListDto,
  PluginVfsPickResultDto,
  PluginWindowDescriptorDto,
  ProjectMetadataDto,
  RemoteSkillInspectionDto,
  RemoteSkillInstallResultDto,
  RevocationsSyncDto,
  SamplePluginCatalogItemDto,
  SkillImportResultDto,
  SkillsMarketplaceCatalogDto,
  SkillSecurityReportDto,
  SkillSyncMode,
  SnapshotDiffDto,
  SnapshotRestorePreviewDto,
  SnapshotSummaryDto,
  SslCertificateInfoDto,
  TaskManagerTelemetryDto,
  ThemeStateDto,
  WorkspaceStateDto,
} from "../types/ipc";
import { validateAndSanitizeComment } from "./commentSanitize";
import { formatChapterHtml } from "./htmlFormat";

export interface PreviewCapture {
  chapterId: string;
  title: string;
  width: number;
  height: number;
  theme: "default" | "reversi";
  png: string;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const DEFAULT_CSS = `/* Default work skin: readable AO3 typography baseline */
#chapter-content {
  max-width: 45em;
}

#chapter-content p {
  margin: 0 0 1em 0;
  text-indent: 0;
}

.notice-card {
  border: 1px solid #888;
  padding: 0.75rem 1rem;
  border-radius: 6px;
  margin: 1rem 0;
}

.whisper {
  opacity: 0.78;
  font-style: italic;
}
`;

// Isolated browser-preview mock vault for AO3 Direct Upload (Beta).
let mockAo3UploadVault: import("../types/ipc").Ao3VaultStatusDto = {
  authenticated: false,
  username: "",
  pseuds: [],
  cookieCount: 0,
  hasSessionCookie: false,
  hasCfClearance: false,
  capturedAt: null,
  lastVerifiedAt: null,
  uploadMode: "draft",
  vaultEncrypted: true,
  vaultLocation: "~/.config/Ensemble/ao3_direct_upload/cookies.vault",
};

const mockAo3StageListeners = new Set<
  (stage: import("../types/ipc").Ao3UploadStage) => void
>();

function emitMockAo3Stage(stage: import("../types/ipc").Ao3UploadStage) {
  for (const listener of mockAo3StageListeners) {
    listener(stage);
  }
}

function mockStagePause(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function mockAo3UploadStatus(
  flagEnabled: boolean,
): import("../types/ipc").Ao3UploadStatusDto {
  return {
    flagEnabled,
    vault: mockAo3UploadVault,
    browserOpen: false,
  };
}

// Browser preview fallback state used only when running outside the Tauri WebView
const browserFallbackState: {
  workspace: WorkspaceStateDto;
  deletedStack: { index: number; chapter: { id: string; title: string; html: string } }[];
  snapshots: (SnapshotSummaryDto & { diffText: string; story: BrowserStory })[];
  settings: AppSettingsDto;
  themeState: ThemeStateDto;
  plugins: PluginInfoDto[];
  pluginOverlays: PluginOverlayDescriptorDto[];
  pluginDiagnostics: PluginDiagnosticDescriptorDto[];
  browserSessions: Record<string, BrowserSessionStatusDto>;
  catalog: SamplePluginCatalogItemDto[];
  mcpRunning: boolean;
  lore: LoreWorkspaceDto;
  ao3Auth: Ao3AuthStatusDto;
} = {
  workspace: {
    hasProject: false,
    metadata: null,
    chapters: [],
    activeChapterIndex: 0,
    activeChapter: null,
    recentProjects: [
      {
        path: "/home/miku/Documents/Harbor Rain.ao3proj",
        title: "Harbor Rain (Sample Draft)",
        chapterCount: 2,
        totalWords: 1420,
        lastOpened: new Date().toISOString(),
      },
    ],
  },
  deletedStack: [],
  snapshots: [],
  settings: {
    theme: "reversi",
    skinFlavor: "ensemble",
    gpuAcceleration: true,
    autoFormatHtml: true,
    hoverElementInfo: true,
    highlightErrors: true,
    hoverErrorDetails: true,
    mimicAo3Body: true,
    allowMcpAccess: false,
    allowApiAccess: false,
    localLlmsMcpEnabled: false,
    mcpEnabled: false,
    mcpWarningAcknowledged: false,
    mcpAccessMode: "ask-before-write",
    mcpAllowDiskReload: false,
    mcpRequireChapterRevision: false,
    mcpHttpEnabled: false,
    mcpChapterReadLimit: 3,
    mcpAllowFullChapterRead: false,
    experimentalFlagsAcknowledged: false,
    flagSkillsMarketplaceLive: false,
    flagCommunityGithubSkills: false,
    flagMarketplacePortalHandshake: false,
    flagDeepLinkSkillInstall: false,
    flagAllowHttpBuiltinBrowser: false,
    flagAllowHttpPluginBrowser: false,
    flagAllowHttpPlugins: false,
    flagAutoSnapshotAutomation: true,
    flagCliPluginInstaller: false,
    wranglingAutocompleteEnabled: true,
    flagGuidedNewProjectWizard: false,
    flagZstdProjectCompression: false,
    flagLegacyJsonAo3proj: false,
    flagEffFormatPreview: false,
    flagAo3DirectUpload: false,
    customAccentHex: null,
    customSurfaceTint: "neutral",
    uiTexture: "none",
    uiCornerStyle: "editorial",
    uiDensity: "comfortable",
    uiButtonFeel: "standard",
    codexEnabled: false,
    antigravityEnabled: false,
    antigravityExecutionMode: "safe-mode",
    codexDefaultModel: "",
    antigravityDefaultModel: "",
    codexDefaultEffort: "medium",
    antigravityDefaultEffort: "medium",
    antigravityChromiumPath: "",
    antigravityShowThoughts: false,
    codexAutoCompact: true,
    antigravityAutoCompact: true,
    codexAutoCompactThreshold: 85,
    antigravityAutoCompactThreshold: 85,
    editorAgentPanelOpen: false,
    uiLanguage: "en",
    proseFont: "Literata",
    codeFont: "IBM Plex Mono",
    proseFontSize: 16,
    preserveTabState: true,
    contextMenuStyle: "material-expressive",
    pinnedPluginIds: [],
    browserDisableGifRender: false,
    browserRejectOversizedImages: true,
    browserMaxImageDownloadMb: 5,
    browserSendDoNotTrack: true,
    browserDisableJavascript: false,
  },
  themeState: {
    currentTheme: "reversi",
    skinFlavor: "ensemble",
    isDarkMode: true,
    isOledMode: false,
    isAo3Reversi: true,
    isMaterialYou: false,
    wallpaperName: "Default Palette",
    wallpaperStatus: "AO3 Reversi editorial defaults",
    materialYouAccentHex: "#990000",
    tokens: {
      themeAttribute: "reversi",
      surfaceBase: "#141213",
      surfaceContainer: "#1e1b1c",
      surfaceContainerHigh: "#272325",
      surfaceElevated: "#2f2a2c",
      textPrimary: "#efeae6",
      textSecondary: "#b5aca7",
      accentPrimary: "#990000",
      accentPrimaryHover: "#b31b1b",
      accentOnPrimary: "#fff8f7",
      accentText: "#f07a7a",
      accentTonalBg: "#421c1e",
      accentOnTonal: "#ffdad8",
      borderSubtle: "#363032",
      borderOutline: "#786e71",
      focusRing: "#f07a7a",
      statusSuccess: "#6ee7a0",
      statusWarning: "#fbbf4d",
      statusDanger: "#f87171",
      elevationOverlay: "0 8px 24px rgba(0, 0, 0, 0.45)",
    },
    settings: {
      theme: "reversi",
      skinFlavor: "ensemble",
      gpuAcceleration: true,
      autoFormatHtml: true,
      hoverElementInfo: true,
      highlightErrors: true,
      hoverErrorDetails: true,
      mimicAo3Body: true,
      allowMcpAccess: false,
      allowApiAccess: false,
      localLlmsMcpEnabled: false,
      mcpEnabled: false,
      mcpWarningAcknowledged: false,
      mcpAccessMode: "ask-before-write",
      mcpAllowDiskReload: false,
      mcpRequireChapterRevision: false,
      mcpHttpEnabled: false,
      mcpChapterReadLimit: 3,
      mcpAllowFullChapterRead: false,
      experimentalFlagsAcknowledged: false,
      flagSkillsMarketplaceLive: false,
      flagCommunityGithubSkills: false,
      flagMarketplacePortalHandshake: false,
      flagDeepLinkSkillInstall: false,
      flagAllowHttpBuiltinBrowser: false,
      flagAllowHttpPluginBrowser: false,
      flagAllowHttpPlugins: false,
      flagAutoSnapshotAutomation: true,
      flagCliPluginInstaller: false,
      wranglingAutocompleteEnabled: true,
      flagGuidedNewProjectWizard: false,
      flagZstdProjectCompression: false,
      flagLegacyJsonAo3proj: false,
      flagEffFormatPreview: false,
      flagAo3DirectUpload: false,
      customAccentHex: null,
      customSurfaceTint: "neutral",
      uiTexture: "none",
      uiCornerStyle: "editorial",
      uiDensity: "comfortable",
      uiButtonFeel: "standard",
      codexEnabled: false,
      antigravityEnabled: false,
      antigravityExecutionMode: "safe-mode",
      codexDefaultModel: "",
      antigravityDefaultModel: "",
      codexDefaultEffort: "medium",
      antigravityDefaultEffort: "medium",
      antigravityChromiumPath: "",
      antigravityShowThoughts: false,
      codexAutoCompact: true,
      antigravityAutoCompact: true,
      codexAutoCompactThreshold: 85,
      antigravityAutoCompactThreshold: 85,
      editorAgentPanelOpen: false,
      proseFont: "Literata",
      codeFont: "IBM Plex Mono",
      proseFontSize: 16,
      preserveTabState: true,
      contextMenuStyle: "material-expressive",
      pinnedPluginIds: [],
    },
  },
  plugins: [
    {
      id: "dialogue_pace_checker",
      name: "Dialogue Pace Checker",
      version: "1.1.0",
      author: "Ensemble Studio",
      description: "Inspects active chapter paragraph cadence and dialogue ratio.",
      filePath: "plugins/dialogue_pace_checker.er",
      enabled: true,
      quarantined: false,
      quarantineReason: "",
      lastError: "",
      peakMemoryBytes: 42180,
      lastExecMs: 3,
      allowedDomains: [],
      detectedDomains: [],
      permissions: {
        allowEditorRead: true,
        allowEditorWrite: false,
        allowStorage: false,
        allowUi: true,
        allowNetwork: false,
        allowEditorOverlays: true,
        allowLinterDiagnostics: true,
        allowBrowser: false,
        allowExternalFiles: false,
        allowedDomains: {},
      },
      scopes: [
        { label: "Active Chapter", kind: "chapter" },
        { label: "No Network", kind: "sandbox" },
      ],
      toolbarActions: [{ label: "Check Pacing", funcName: "on_check_pacing" }],
      contextMenuActions: [{ label: "Check Selection Pacing", funcName: "on_check_pacing" }],
    },
  ],
  pluginOverlays: [],
  pluginDiagnostics: [],
  browserSessions: {
    "builtin-ao3": {
      sessionId: "builtin-ao3",
      isOpen: true,
      sourceKind: "builtin",
      sourcePluginId: null,
      sourcePluginName: null,
      url: "https://archiveofourown.org/",
      title: "AO3 Browser Session",
      allowedHost: null,
      noRedirect: false,
      javascriptEnabled: true,
      sendDoNotTrack: true,
      lastBlockedNavigation: null,
      sslInfo: null,
      pageKind: "other",
      canImportWork: false,
      canImportSkin: false,
      suggestEntireWork: false,
      hasCapturedDownload: false,
      capturedDownloadFilename: null,
      capturedDownloadPreview: null,
    },
  },
  catalog: [
    {
      id: "dictionary_thesaurus",
      filename: "dictionary_thesaurus.er",
      name: "Dictionary & Thesaurus",
      version: "1.0.0",
      author: "Mizumo-prjkt",
      description: "Look up definitions, phonetics, examples, synonyms, and antonyms via Free Dictionary API (dictionaryapi.dev), with recent history and one-click selection replacement.",
      category: "Formatting",
      scopes: [
        { label: "Active Chapter", kind: "chapter" },
        { label: "HTTPS: api.dictionaryapi.dev", kind: "network" },
        { label: "Local Storage", kind: "sandbox" },
        { label: "Sandbox UI", kind: "ui" },
      ],
      installed: false,
    },
    {
      id: "ao3_https_link_inspector",
      filename: "ao3_https_link_inspector.er",
      name: "AO3 HTTPS Link Inspector",
      version: "1.2.0",
      author: "Ensemble Studio",
      description: "Inspects external URLs for homograph risks and validates archiveofourown.org links.",
      category: "AO3 Export",
      scopes: [
        { label: "HTTPS: archiveofourown.org", kind: "network" },
        { label: "Sandbox UI", kind: "ui" },
      ],
      installed: false,
    },
    {
      id: "scene_break_formatter",
      filename: "scene_break_formatter.er",
      name: "Scene Break Formatter",
      version: "1.0.4",
      author: "Ensemble Studio",
      description: "Standardizes horizontal rules and removes trailing empty paragraphs before AO3 export.",
      category: "Formatting",
      scopes: [
        { label: "Active Chapter", kind: "chapter" },
        { label: "No Network", kind: "sandbox" },
      ],
      installed: false,
    },
    {
      id: "lore_tag_extractor",
      filename: "lore_tag_extractor.er",
      name: "Lore Entity Cross-Reference",
      version: "1.0.2",
      author: "Ensemble Studio",
      description: "Scans active chapter prose for named locations and characters in your Lore workspace.",
      category: "Lore & Notes",
      scopes: [
        { label: "Active Chapter", kind: "chapter" },
        { label: "No Network", kind: "sandbox" },
      ],
      installed: false,
    },
    {
      id: "workskin_palette_helper",
      filename: "workskin_palette_helper.er",
      name: "Work Skin Palette Helper",
      version: "1.1.0",
      author: "Ensemble Studio",
      description: "Generates AO3-compliant CSS block and inline callout classes without inline styles.",
      category: "Work Skins",
      scopes: [
        { label: "Work Skin CSS", kind: "chapter" },
        { label: "No Network", kind: "sandbox" },
      ],
      installed: false,
    },
  ],
  mcpRunning: false,
  lore: {
    entities: [
      {
        id: "ent-1",
        name: "Pier 4 Boathouse",
        category: "Location",
        description: "Weathered timber boathouse at the edge of the north harbor.",
        tags: ["harbor", "setting"],
        associatedCharacters: ["Rowan", "Maren"],
        chaptersReferenced: [1],
      },
    ],
    historyEvents: [
      {
        id: "hist-1",
        title: "The Autumn Storm",
        eraOrDate: "Three years prior",
        summary: "Flooded the lower dock and forced the beacon tower offline.",
        impact: "Establishes why Pier 4 remains unlit at night.",
        involvedEntities: ["Pier 4 Boathouse"],
        storyChapter: 1,
      },
    ],
    conflicts: [],
    graph: {
      title: "Harbor Topology",
      nodes: [
        {
          id: "pier4",
          label: "Pier 4 Boathouse",
          nodeType: "location",
          x: 80,
          y: 90,
          width: 180,
          height: 76,
          shape: "rounded",
          color: "#990000",
          loreId: "ent-1",
          notes: "Primary meeting point in Chapter 1.",
        },
        {
          id: "beacon",
          label: "North Beacon",
          nodeType: "concept",
          x: 360,
          y: 90,
          width: 170,
          height: 76,
          shape: "rounded",
          color: "#157347",
          loreId: "",
          notes: "Decommissioned lighthouse.",
        },
      ],
      connectors: [
        {
          id: "conn_pier4_beacon",
          fromId: "pier4",
          toId: "beacon",
          label: "overlooks",
          style: "->",
        },
      ],
      rawDsl: 'graph "Harbor Topology"\nnode pier4 [label="Pier 4 Boathouse", pos(80, 90)]\nnode beacon [label="North Beacon", pos(360, 90)]\npier4 -> beacon [label="overlooks"]',
    },
    graphs: [
      {
        key: "data",
        fileName: "data.grph",
        title: "Harbor Topology",
        nodeCount: 2,
        connectorCount: 1,
        isDefault: true,
      },
      {
        key: "seirai_tsurumi",
        fileName: "seirai_tsurumi.grph",
        title: "Seirai to Tsurumi Draft",
        nodeCount: 2,
        connectorCount: 1,
        isDefault: false,
      },
    ],
    activeGraphKey: "data",
    agenticNotes: [
      {
        scope: "shared",
        agentName: null,
        path: "character_notes.md",
        content:
          "# Continuity Notes\n\n- **Rowan**: keeps the harbor key inside the coat lining.\n- **Maren**: knows the North Beacon lamp was disconnected after the storm.\n\n> Separate confirmed manuscript facts from draft speculation.",
        sizeBytes: 214,
        isBinary: false,
      },
    ],
    agenticHistory: [
      {
        id: "hist-mock-1",
        timestamp: new Date().toISOString(),
        agentName: "Critic",
        model: "gemini-4-neon-high",
        role: "continuity",
        action: "write_agentic_file",
        summary: "Saved shared continuity notes in character_notes.md",
        chapterIndex: 0,
        wordCountDelta: 0,
      },
    ],
  },
  ao3Auth: {
    authenticated: false,
    username: "",
    pseuds: [],
  },
};

const browserCommentsMap = new Map<string, MarketplaceCommentDto[]>();

const browserAccountState: {
  status: MizProjectAccountStatusDto;
} = {
  status: {
    signedIn: false,
    user: null,
    portalUrl: "https://mizproject.bluepearl394.workers.dev",
    devOverrideActive: false,
    skipRemoteScouring: false,
    skillSyncMode: "manual",
    syncedSkills: [],
    missingSkillsCount: 0,
    offlineWarning: null,
  },
};

export function isPrereleaseVersion(version: string): boolean {
  const trimmed = version.trim();
  const withoutV = /^[vV]\d/.test(trimmed) ? trimmed.slice(1) : trimmed;
  const withoutBuild = withoutV.split("+", 1)[0];
  const dashIdx = withoutBuild.indexOf("-");
  if (dashIdx === -1) return false;
  const suffix = withoutBuild.slice(dashIdx + 1).trim();
  return /^rc\.?\d+$/i.test(suffix);
}

function sanitizeAo3HtmlBrowserFallback(html: string): string {
  if (typeof DOMParser === "undefined") {
    return "";
  }
  const doc = new DOMParser().parseFromString(html, "text/html");
  doc
    .querySelectorAll(
      "script, style, iframe, object, embed, form, input, button, textarea, select, link, meta, base, svg, math, template, noscript",
    )
    .forEach((el) => el.remove());

  const urlAttrs = new Set(["href", "src", "action", "formaction", "xlink:href"]);
  doc.body.querySelectorAll("*").forEach((el) => {
    for (const attr of Array.from(el.attributes)) {
      const name = attr.name.toLowerCase();
      if (name === "style" || name === "srcdoc" || name.startsWith("on")) {
        el.removeAttribute(attr.name);
        continue;
      }
      if (urlAttrs.has(name)) {
        const cleaned = attr.value.replace(/[\u0000-\u0020\u007F-\u009F]+/g, "").toLowerCase();
        if (
          cleaned.startsWith("javascript:") ||
          cleaned.startsWith("vbscript:") ||
          cleaned.startsWith("data:") ||
          cleaned.startsWith("file:")
        ) {
          el.removeAttribute(attr.name);
        }
      }
    }
  });

  const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_COMMENT);
  const comments: Node[] = [];
  let node = walker.nextNode();
  while (node) {
    comments.push(node);
    node = walker.nextNode();
  }
  for (const comment of comments) {
    comment.parentNode?.removeChild(comment);
  }

  return doc.body.innerHTML;
}

function countWordsHtml(html: string): number {
  const plain = html.replace(/<[^>]*>/g, " ").replace(/&nbsp;/g, " ").trim();
  if (!plain) return 0;
  return plain.split(/\s+/).length;
}

function createSampleBrowserProject(title = "Harbor Rain", sample = false): WorkspaceStateDto {
  const ch1Html = sample
    ? "<p>Rain tapped against the boathouse shutters while the tide pulled back from Pier 4.</p><p>Maren checked the brass lantern once more before stepping onto the wet planks.</p>"
    : "<p></p>";
  const chapters = sample
    ? [
        {
          id: crypto.randomUUID(),
          title: "Chapter 1: Pier 4 Boathouse",
          order: 0,
          wordCount: countWordsHtml(ch1Html),
          unloaded: false,
          dirty: false,
        },
        {
          id: crypto.randomUUID(),
          title: "Chapter 2: Low Tide",
          order: 1,
          wordCount: 11,
          unloaded: false,
          dirty: false,
        },
      ]
    : [
        {
          id: crypto.randomUUID(),
          title: "Chapter 1",
          order: 0,
          wordCount: 0,
          unloaded: false,
          dirty: false,
        },
      ];

  const totalWords = chapters.reduce((acc, c) => acc + c.wordCount, 0);
  browserFallbackState.workspace = {
    hasProject: true,
    metadata: {
      title,
      author: "Anonymous",
      rating: "Not Rated",
      archiveWarnings: [],
      categories: [],
      fandoms: sample ? ["Original Work"] : [],
      relationships: [],
      characters: sample ? ["Maren", "Rowan"] : [],
      tags: sample ? ["Sample Draft"] : [],
      createdDate: new Date().toISOString(),
      modifiedDate: new Date().toISOString(),
      lastModifiedBy: "user",
      filePath: sample ? "/home/miku/Documents/Harbor Rain.ao3proj" : "",
      dirty: false,
      isLegacyFormat: false,
      workSkinCss: DEFAULT_CSS,
      totalWords,
      ao3WorkUrl: sample ? "https://archiveofourown.org/works/12345678" : "",
    },
    chapters,
    activeChapterIndex: 0,
    activeChapter: {
      id: chapters[0].id,
      index: 0,
      title: chapters[0].title,
      html: ch1Html,
      wordCount: chapters[0].wordCount,
    },
    recentProjects: browserFallbackState.workspace.recentProjects,
  };
  browserFallbackState.snapshots = [];
  browserFallbackState.deletedStack = [];
  browserChapterHtmlMap.clear();
  syncBrowserActiveChapterCache();
  if (sample) browserChapterHtmlMap.set(chapters[1].id, "<p>Tide lines crept up the pilings.</p>");
  recordBrowserSnapshot("Initial project creation");
  return structuredClone(browserFallbackState.workspace);
}

const browserChapterHtmlMap = new Map<string, string>();

function syncBrowserActiveChapterCache(): void {
  const active = browserFallbackState.workspace.activeChapter;
  if (active) {
    browserChapterHtmlMap.set(active.id, active.html);
  }
}

function browserStory() {
  const { metadata, chapters, activeChapterIndex } = browserFallbackState.workspace;
  if (!metadata) throw new Error("No project open.");
  const { title, author, rating, archiveWarnings, categories, fandoms, relationships,
    characters, tags, workSkinCss, totalWords } = metadata;
  return structuredClone({
    metadata: { title, author, rating, archiveWarnings, categories, fandoms, relationships,
      characters, tags, workSkinCss, totalWords },
    chapters: chapters.map(({ id, title, wordCount }, order) =>
      ({ id, title, wordCount, order, html: browserChapterHtmlMap.get(id) ?? "<p></p>" })),
    activeChapterIndex,
    lore: browserFallbackState.lore,
  });
}

type BrowserStory = ReturnType<typeof browserStory>;

function browserDiff(from: BrowserStory | undefined, to: BrowserStory) {
  function files(story?: BrowserStory) {
    const result = new Map<string, string>();
    if (story) {
      result.set("metadata.json", JSON.stringify({ ...story.metadata, totalWords: undefined }, null, 2));
      story.chapters.forEach((ch, i) => result.set("chapters/" + (i + 1), ch.title + "\n" + ch.html));
      result.set("lore.json", JSON.stringify(story.lore, null, 2));
    }
    return result;
  }
  const a = files(from), b = files(to);
  const lines: string[] = [];
  for (const path of new Set([...a.keys(), ...b.keys()])) {
    if (a.get(path) === b.get(path)) continue;
    lines.push("--- a/" + path, "+++ b/" + path);
    a.get(path)?.split("\n").forEach(line => lines.push("-" + line));
    b.get(path)?.split("\n").forEach(line => lines.push("+" + line));
  }
  return lines.join("\n");
}

function recordBrowserSnapshot(message: string): SnapshotSummaryDto {
  const story = browserStory();
  const summary = { hash: crypto.randomUUID().slice(0, 12), message,
    author: story.metadata.author, date: new Date().toISOString() };
  const diffText = browserDiff(browserFallbackState.snapshots[0]?.story, story);
  browserFallbackState.snapshots.unshift({ ...summary, story, diffText });
  return summary;
}

function browserRestorePlan(hash: string) {
  const snapshots = browserFallbackState.snapshots;
  const target = snapshots.find(s => s.hash === hash);
  if (!target) throw new Error("Snapshot no longer exists.");
  const current = browserStory();
  const revision = JSON.stringify([hash, snapshots[0].hash, current]);
  return { target, current, revision, diffText: browserDiff(current, target.story) };
}

export async function openProjectDialog(): Promise<string | null> {
  if (isTauriRuntime()) {
    return invoke<string | null>("pick_open_project_file");
  }
  return "/home/miku/Documents/Harbor Rain.ao3proj";
}

export async function saveProjectDialog(defaultName?: string): Promise<string | null> {
  if (isTauriRuntime()) {
    return invoke<string | null>("pick_save_project_file", {
      defaultName: defaultName ?? null,
    });
  }
  const fallbackName = (defaultName || "Untitled Work").trim();
  const withExt = /\.(ao3proj|eff)$/i.test(fallbackName) ? fallbackName : `${fallbackName}.ao3proj`;
  return `/home/miku/Documents/${withExt}`;
}

export async function openPluginFileDialog(): Promise<string | null> {
  if (isTauriRuntime()) {
    return invoke<string | null>("pick_plugin_file");
  }
  return "/local/community_quote_fetcher.er";
}

export async function openSkillMarkdownDialog(): Promise<string | null> {
  if (isTauriRuntime()) {
    return invoke<string | null>("pick_skill_file");
  }
  return "/local/skill-bundle.tar.gz";
}

export async function copyToClipboard(text: string): Promise<void> {
  if (isTauriRuntime()) {
    await writeClipboardText(text);
    return;
  }
  if (navigator.clipboard && navigator.clipboard.writeText) {
    await navigator.clipboard.writeText(text);
  }
}

export async function readFromClipboard(): Promise<string> {
  if (isTauriRuntime()) {
    try {
      return (await readClipboardText()) ?? "";
    } catch {
      return "";
    }
  }
  if (navigator.clipboard && navigator.clipboard.readText) {
    try {
      return await navigator.clipboard.readText();
    } catch {
      return "";
    }
  }
  return "";
}

const browserAgentChats = new Map<string, Map<string, AgentConversationDto>>();
let browserAntigravityConnected = false;
const browserDefaultGraph: LoreGraphDto = {
  title: "Harbor Topology",
  nodes: [
    {
      id: "pier4",
      label: "Pier 4 Boathouse",
      nodeType: "location",
      x: 80,
      y: 90,
      width: 180,
      height: 76,
      shape: "rounded",
      color: "#990000",
      loreId: "ent-1",
      notes: "Primary meeting point in Chapter 1.",
    },
    {
      id: "beacon",
      label: "North Beacon",
      nodeType: "concept",
      x: 360,
      y: 90,
      width: 170,
      height: 76,
      shape: "rounded",
      color: "#157347",
      loreId: "",
      notes: "Decommissioned lighthouse.",
    },
  ],
  connectors: [
    {
      id: "conn_pier4_beacon",
      fromId: "pier4",
      toId: "beacon",
      label: "overlooks",
      style: "->",
    },
  ],
  rawDsl:
    'graph "Harbor Topology"\nnode pier4 [label="Pier 4 Boathouse", pos(80, 90)]\nnode beacon [label="North Beacon", pos(360, 90)]\npier4 -> beacon [label="overlooks"]',
};
const browserExtraGraphs = new Map<string, LoreGraphDto>([
  [
    "seirai_tsurumi",
    {
      title: "Seirai to Tsurumi Draft",
      nodes: [
        {
          id: "ichika",
          label: "Ichika Hoshino",
          nodeType: "character",
          x: 80,
          y: 90,
          width: 170,
          height: 75,
          shape: "rounded",
          color: "#3b82f6",
          loreId: "",
          notes: "Electro channel along blade fuller.",
        },
        {
          id: "haruka",
          label: "Haruka Kiritani",
          nodeType: "character",
          x: 350,
          y: 90,
          width: 170,
          height: 75,
          shape: "rounded",
          color: "#3b82f6",
          loreId: "",
          notes: "Sonar pulse rescue sequence.",
        },
      ],
      connectors: [
        {
          id: "conn_ichika_haruka",
          fromId: "ichika",
          toId: "haruka",
          label: "coordinates",
          style: "<->",
        },
      ],
      rawDsl:
        'graph "Seirai to Tsurumi Draft" [direction=LR]\nnode ichika [label="Ichika Hoshino", type="character", pos(80, 90)]\nnode haruka [label="Haruka Kiritani", type="character", pos(350, 90)]\nichika <-> haruka [label="coordinates"]',
    },
  ],
]);

function sanitizeBrowserGraphKey(raw?: string): string {
  const trimmed = (raw ?? "").trim().replace(/\.grph$/i, "").toLowerCase();
  const cleaned = trimmed
    .replace(/\s+/g, "_")
    .replace(/[^a-z0-9_-]+/g, "_")
    .replace(/_+/g, "_")
    .replace(/^[_-]+|[_-]+$/g, "");
  return !cleaned || cleaned === "data" ? "data" : cleaned;
}

function resolveBrowserGraph(raw?: string): LoreGraphDto {
  const key = sanitizeBrowserGraphKey(raw);
  if (key === "data") return browserDefaultGraph;
  return browserExtraGraphs.get(key) ?? browserDefaultGraph;
}

function syncBrowserLoreGraph(raw?: string): LoreWorkspaceDto {
  const key = sanitizeBrowserGraphKey(raw);
  const resolvedKey = key === "data" || browserExtraGraphs.has(key) ? key : "data";
  const activeGraph = resolveBrowserGraph(resolvedKey);
  const graphs = [
    {
      key: "data",
      fileName: "data.grph",
      title: browserDefaultGraph.title,
      nodeCount: browserDefaultGraph.nodes.length,
      connectorCount: browserDefaultGraph.connectors.length,
      isDefault: true,
    },
    ...Array.from(browserExtraGraphs.entries())
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([k, g]) => ({
        key: k,
        fileName: `${k}.grph`,
        title: g.title,
        nodeCount: g.nodes.length,
        connectorCount: g.connectors.length,
        isDefault: false,
      })),
  ];
  browserFallbackState.lore.graph = activeGraph;
  browserFallbackState.lore.graphs = graphs;
  browserFallbackState.lore.activeGraphKey = resolvedKey;
  return browserFallbackState.lore;
}

function getBrowserChatMap(projectKey: string): Map<string, AgentConversationDto> {
  const key = projectKey.trim() || "default";
  let map = browserAgentChats.get(key);
  if (!map) {
    map = new Map();
    browserAgentChats.set(key, map);
  }
  return map;
}

function defaultBrowserParticipants(kind: AgentConversationKind): AgentParticipantConfigDto[] {
  if (kind === "haa2a") {
    return [
      { alias: "Lead", providerId: "antigravity", model: "gemini-4-neon-high", role: "Lead planner and reviewer", enabled: true },
      { alias: "Critic", providerId: "antigravity", model: "claude-sonnet-5-5-medium", role: "Continuity and voice critic", enabled: true },
      { alias: "Drafter", providerId: "antigravity", model: "gemini-helium-low", role: "Draft and revise prose", enabled: true },
    ];
  }
  if (kind === "orchestrate") {
    return [
      { alias: "Agent A", providerId: "antigravity", model: "gemini-4-neon-high", role: "Planner and verifier", enabled: true },
      { alias: "Agent B", providerId: "antigravity", model: "gemini-helium-low", role: "Executor", enabled: true },
    ];
  }
  return [{ alias: "Antigravity", providerId: "antigravity", model: null, role: "Writing assistant", enabled: true }];
}

function toBrowserSummary(conv: AgentConversationDto): AgentConversationSummaryDto {
  return {
    chatId: conv.chatId,
    projectKey: conv.projectKey,
    title: conv.title,
    titleLockedByUser: conv.titleLockedByUser ?? false,
    agentTitled: conv.agentTitled ?? false,
    forkedFrom: conv.forkedFrom ?? null,
    kind: conv.kind,
    createdAt: conv.createdAt,
    updatedAt: conv.updatedAt,
    messageCount: conv.messages.length,
    participants: structuredClone(conv.participants),
    agentStats: Object.values(conv.agentStats).map((s) => structuredClone(s)),
  };
}

function recordBrowserStat(
  conv: AgentConversationDto,
  alias: string,
  providerId: string,
  model: string,
  role: string,
  durationSeconds: number,
  usage: TokenUsageCountsDto,
  verdict?: string,
) {
  const key = `${providerId.toLowerCase()}:${alias.toLowerCase().replace(/[^a-z0-9]+/g, "-")}`;
  const cur = conv.agentStats[key] ?? {
    agentKey: key,
    alias,
    providerId,
    model,
    role,
    turnsCompleted: 0,
    inputTokens: 0,
    outputTokens: 0,
    thinkingTokens: 0,
    cacheReadTokens: 0,
    totalTokens: 0,
    totalDurationSeconds: 0,
    avgDurationSeconds: 0,
    reviewsApproved: 0,
    revisionsRequested: 0,
    errorsCount: 0,
    lastStatus: "idle",
    lastActiveAt: new Date().toISOString(),
  };
  cur.turnsCompleted += 1;
  cur.model = model || cur.model;
  cur.role = role || cur.role;
  cur.inputTokens += usage.inputTokens;
  cur.outputTokens += usage.outputTokens;
  cur.thinkingTokens += usage.thinkingTokens;
  cur.cacheReadTokens = (cur.cacheReadTokens ?? 0) + (usage.cacheReadTokens ?? 0);
  cur.totalTokens += usage.totalTokens || usage.inputTokens + usage.outputTokens;
  cur.totalDurationSeconds += durationSeconds;
  cur.avgDurationSeconds = cur.totalDurationSeconds / cur.turnsCompleted;
  cur.lastActiveAt = new Date().toISOString();
  if (verdict === "approved") {
    cur.reviewsApproved += 1;
    cur.lastStatus = "approved";
  } else if (verdict === "revise" || verdict === "needs-human-review") {
    cur.revisionsRequested += 1;
    cur.lastStatus = "requested-revision";
  } else {
    cur.lastStatus = "ready";
  }
  conv.agentStats[key] = cur;
}

export const api = {
  async getWorkspaceState(): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("get_workspace_state");
    return structuredClone(browserFallbackState.workspace);
  },

  async createNewProject(): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("create_new_project");
    browserChapterHtmlMap.clear();
    return createSampleBrowserProject("Untitled Work", false);
  },

  async openProjectFile(path: string): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("open_project_file", { path });
    browserChapterHtmlMap.clear();
    const title = path.split("/").pop()?.replace(/\.ao3proj$/i, "") || "Harbor Rain";
    return createSampleBrowserProject(title, true);
  },

  async saveProject(path?: string): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("save_project", { path: path ?? null });
    if (browserFallbackState.workspace.metadata) {
      browserFallbackState.workspace.metadata.dirty = false;
      if (path) browserFallbackState.workspace.metadata.filePath = path;
      browserFallbackState.workspace.chapters.forEach((c) => {
        c.dirty = false;
      });
    }
    return structuredClone(browserFallbackState.workspace);
  },

  async closeProjectToWelcome(): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("close_project_to_welcome");
    browserFallbackState.workspace = {
      ...browserFallbackState.workspace,
      hasProject: false,
      metadata: null,
      chapters: [],
      activeChapter: null,
    };
    return structuredClone(browserFallbackState.workspace);
  },

  async updateProjectMetadata(metadata: Partial<ProjectMetadataDto>): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("update_project_metadata", { metadata });
    if (browserFallbackState.workspace.metadata) {
      browserFallbackState.workspace.metadata = {
        ...browserFallbackState.workspace.metadata,
        ...metadata,
        dirty: true,
      };
    }
    return structuredClone(browserFallbackState.workspace);
  },

  async updateWorkSkinCss(css: string): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("update_work_skin_css", { css });
    if (browserFallbackState.workspace.metadata) {
      browserFallbackState.workspace.metadata.workSkinCss = css;
      browserFallbackState.workspace.metadata.dirty = true;
    }
    return structuredClone(browserFallbackState.workspace);
  },

  async applySearchEdits(payload: Uint8Array): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("apply_search_edits", payload);
    const { activeId, edits }: { activeId: string; edits: SearchEdit[] } = JSON.parse(new TextDecoder().decode(payload));
    const ws = browserFallbackState.workspace;
    const metadata = ws.metadata;
    if (!metadata || ws.activeChapter?.id !== activeId || !edits.length) throw new Error("Draft changed.");
    const checked = edits.map(({ chapterId, before, after }) => {
      const chapter = ws.chapters.find(ch => ch.id === chapterId);
      if (chapterId === null ? metadata.workSkinCss !== before : !chapter || browserChapterHtmlMap.get(chapterId) !== before) {
        throw new Error("Draft changed.");
      }
      return { chapter, after };
    });
    recordBrowserSnapshot("Before project replace");
    for (const { chapter, after } of checked) {
      if (!chapter) {
        metadata.workSkinCss = after;
        continue;
      }
      browserChapterHtmlMap.set(chapter.id, after);
      chapter.dirty = true;
      chapter.wordCount = countWordsHtml(after);
      if (ws.activeChapter.id === chapter.id) {
        ws.activeChapter.html = after;
        ws.activeChapter.wordCount = chapter.wordCount;
      }
    }
    metadata.totalWords = ws.chapters.reduce((sum, chapter) => sum + chapter.wordCount, 0);
    metadata.dirty = true;
    return structuredClone(ws);
  },

  async readSearchChapter(chapterId: string): Promise<ArrayBuffer | string> {
    if (isTauriRuntime()) return invoke("read_search_chapter", { chapterId });
    const body = browserChapterHtmlMap.get(chapterId);
    if (body === undefined) throw new Error("Chapter no longer exists.");
    return body;
  },

  async selectChapter(index: number): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("select_chapter", { index });
    syncBrowserActiveChapterCache();
    const target = browserFallbackState.workspace.chapters[index];
    if (target) {
      const html = browserChapterHtmlMap.get(target.id) ?? "<p>Tide lines crept up the pilings.</p>";
      browserFallbackState.workspace.activeChapterIndex = index;
      browserFallbackState.workspace.activeChapter = {
        id: target.id,
        index,
        title: target.title,
        html,
        wordCount: countWordsHtml(html),
      };
    }
    return structuredClone(browserFallbackState.workspace);
  },

  async addChapter(title: string): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("add_chapter", { title });
    syncBrowserActiveChapterCache();
    const idx = browserFallbackState.workspace.chapters.length;
    const chTitle = title.trim() || `Chapter ${idx + 1}`;
    const id = crypto.randomUUID();
    const html = "<p></p>";
    browserChapterHtmlMap.set(id, html);
    browserFallbackState.workspace.chapters.push({
      id,
      title: chTitle,
      order: idx,
      wordCount: 0,
      unloaded: false,
      dirty: true,
    });
    browserFallbackState.workspace.activeChapterIndex = idx;
    browserFallbackState.workspace.activeChapter = { id, index: idx, title: chTitle, html, wordCount: 0 };
    if (browserFallbackState.workspace.metadata) {
      browserFallbackState.workspace.metadata.dirty = true;
    }
    return structuredClone(browserFallbackState.workspace);
  },

  async renameChapter(index: number, title: string): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("rename_chapter", { index, title });
    const ch = browserFallbackState.workspace.chapters[index];
    if (ch) {
      ch.title = title;
      ch.dirty = true;
      if (browserFallbackState.workspace.activeChapter?.index === index) {
        browserFallbackState.workspace.activeChapter.title = title;
      }
      if (browserFallbackState.workspace.metadata) browserFallbackState.workspace.metadata.dirty = true;
    }
    return structuredClone(browserFallbackState.workspace);
  },

  async updateChapterHtml(index: number, html: string): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("update_chapter_html", { index, html });
    const wc = countWordsHtml(html);
    const ch = browserFallbackState.workspace.chapters[index];
    if (ch) {
      browserChapterHtmlMap.set(ch.id, html);
      ch.wordCount = wc;
      ch.dirty = true;
    }
    if (browserFallbackState.workspace.activeChapter?.index === index) {
      browserFallbackState.workspace.activeChapter.html = html;
      browserFallbackState.workspace.activeChapter.wordCount = wc;
    }
    if (browserFallbackState.workspace.metadata) {
      browserFallbackState.workspace.metadata.dirty = true;
      browserFallbackState.workspace.metadata.totalWords = browserFallbackState.workspace.chapters.reduce(
        (acc, c) => acc + c.wordCount,
        0,
      );
    }
    return structuredClone(browserFallbackState.workspace);
  },

  async deleteChapter(index: number): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("delete_chapter", { index });
    const removed = browserFallbackState.workspace.chapters.splice(index, 1)[0];
    if (removed) {
      browserFallbackState.deletedStack.push({
        index,
        chapter: {
          id: removed.id,
          title: removed.title,
          html: browserChapterHtmlMap.get(removed.id) ?? "<p></p>",
        },
      });
    }
    const nextIdx = Math.min(index, Math.max(0, browserFallbackState.workspace.chapters.length - 1));
    browserFallbackState.workspace.activeChapterIndex = nextIdx;
    const next = browserFallbackState.workspace.chapters[nextIdx];
    browserFallbackState.workspace.activeChapter = next
      ? {
          id: next.id,
          index: nextIdx,
          title: next.title,
          html: browserChapterHtmlMap.get(next.id) ?? "<p></p>",
          wordCount: next.wordCount,
        }
      : null;
    return structuredClone(browserFallbackState.workspace);
  },

  async restoreDeletedChapter(): Promise<DeletedChapterRestoreDto> {
    if (isTauriRuntime()) return invoke("restore_deleted_chapter");
    const entry = browserFallbackState.deletedStack.pop();
    if (!entry) throw new Error("Nothing to undo");
    const insertAt = Math.min(entry.index, browserFallbackState.workspace.chapters.length);
    browserChapterHtmlMap.set(entry.chapter.id, entry.chapter.html);
    const wc = countWordsHtml(entry.chapter.html);
    browserFallbackState.workspace.chapters.splice(insertAt, 0, {
      id: entry.chapter.id,
      title: entry.chapter.title,
      order: insertAt,
      wordCount: wc,
      unloaded: false,
      dirty: true,
    });
    browserFallbackState.workspace.activeChapterIndex = insertAt;
    browserFallbackState.workspace.activeChapter = {
      id: entry.chapter.id,
      index: insertAt,
      title: entry.chapter.title,
      html: entry.chapter.html,
      wordCount: wc,
    };
    return {
      restoredIndex: insertAt,
      title: entry.chapter.title,
      workspace: structuredClone(browserFallbackState.workspace),
    };
  },

  async reorderChapter(fromIndex: number, toIndex: number): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("reorder_chapter", { fromIndex, toIndex });
    const list = browserFallbackState.workspace.chapters;
    if (fromIndex >= 0 && toIndex >= 0 && fromIndex < list.length && toIndex < list.length) {
      const [item] = list.splice(fromIndex, 1);
      list.splice(toIndex, 0, item);
      list.forEach((c, idx) => {
        c.order = idx;
      });
    }
    return structuredClone(browserFallbackState.workspace);
  },

  async duplicateChapter(index: number): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("duplicate_chapter", { index });
    syncBrowserActiveChapterCache();
    const list = browserFallbackState.workspace.chapters;
    const src = list[index];
    if (!src) throw new Error(`Chapter index ${index} is out of bounds`);
    const html = browserChapterHtmlMap.get(src.id) ?? "<p></p>";
    const newId = crypto.randomUUID();
    const newTitle = `${src.title} (Copy)`;
    const insertAt = index + 1;
    browserChapterHtmlMap.set(newId, html);
    list.splice(insertAt, 0, {
      id: newId,
      title: newTitle,
      order: insertAt,
      wordCount: src.wordCount,
      unloaded: false,
      dirty: true,
    });
    list.forEach((c, idx) => {
      c.order = idx;
    });
    browserFallbackState.workspace.activeChapterIndex = insertAt;
    browserFallbackState.workspace.activeChapter = {
      id: newId,
      index: insertAt,
      title: newTitle,
      html,
      wordCount: src.wordCount,
    };
    if (browserFallbackState.workspace.metadata) {
      browserFallbackState.workspace.metadata.dirty = true;
      browserFallbackState.workspace.metadata.totalWords = list.reduce(
        (acc, c) => acc + c.wordCount,
        0,
      );
    }
    return structuredClone(browserFallbackState.workspace);
  },

  async listSnapshots(): Promise<SnapshotSummaryDto[]> {
    if (isTauriRuntime()) return invoke("list_snapshots");
    return browserFallbackState.snapshots.map(({ hash, author, date, message }) => ({
      hash,
      author,
      date,
      message,
    }));
  },

  async createSnapshot(message: string): Promise<SnapshotSummaryDto> {
    if (isTauriRuntime()) return invoke("create_snapshot", { message });
    const summary = recordBrowserSnapshot(message || "Manual snapshot");
    if (browserFallbackState.workspace.metadata) browserFallbackState.workspace.metadata.dirty = true;
    return summary;
  },

  async previewSnapshotRestore(hash: string): Promise<SnapshotRestorePreviewDto> {
    if (isTauriRuntime()) return invoke("preview_snapshot_restore", { hash });
    const { revision, diffText } = browserRestorePlan(hash);
    return { revision, chaptersOnly: false, diffText };
  },

  async restoreSnapshot(hash: string, revision: string): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("restore_snapshot", { hash, revision });
    const plan = browserRestorePlan(hash);
    if (revision !== plan.revision || !plan.diffText) throw new Error("Review the restore again.");
    const state = browserFallbackState;
    if (browserDiff(state.snapshots[0].story, plan.current)) {
      recordBrowserSnapshot("Backup before restoring " + hash);
    }
    const { metadata, chapters, activeChapterIndex, lore } = structuredClone(plan.target.story);
    const ws = state.workspace;
    Object.assign(ws.metadata!, metadata, { dirty: true });
    browserChapterHtmlMap.clear();
    ws.chapters = chapters.map(({ html, ...ch }) => {
      browserChapterHtmlMap.set(ch.id, html);
      return { ...ch, dirty: true, unloaded: false };
    });
    ws.activeChapterIndex = activeChapterIndex;
    ws.activeChapter = { ...chapters[activeChapterIndex], index: activeChapterIndex };
    state.lore = lore;
    state.deletedStack = [];
    recordBrowserSnapshot("Restored snapshot " + hash);
    return structuredClone(ws);
  },

  async getSnapshotDiff(hash: string): Promise<SnapshotDiffDto> {
    if (isTauriRuntime()) return invoke("get_snapshot_diff", { hash });
    const found = browserFallbackState.snapshots.find((s) => s.hash === hash);
    return { hash, diffText: found?.diffText ?? "No diff stored for this snapshot." };
  },

  async lintHtml(html: string): Promise<HtmlLintResponseDto> {
    if (isTauriRuntime()) return invoke("lint_html", { html });
    const issues: HtmlLintResponseDto["issues"] = [];
    const lines = html.split("\n");
    lines.forEach((lineText, idx) => {
      const styleIdx = lineText.search(/\bstyle\s*=/i);
      if (styleIdx >= 0) {
        issues.push({
          startPos: idx * 20 + styleIdx,
          length: 6,
          line: idx + 1,
          col: styleIdx + 1,
          severity: "warning",
          message: "Inline style= attributes are disallowed by AO3. Use Work Skin CSS classes instead.",
          fixHint: "Replace inline style= with a Work Skin CSS class.",
        });
      }
      const scriptIdx = lineText.search(/<\s*script\b/i);
      if (scriptIdx >= 0) {
        issues.push({
          startPos: idx * 20 + scriptIdx,
          length: 7,
          line: idx + 1,
          col: scriptIdx + 1,
          severity: "error",
          message: "<script> tags are blocked by the AO3 security whitelist.",
          fixHint: "Remove the disallowed <script> element.",
        });
      }
    });
    const errorCount = issues.filter((i) => i.severity === "error").length;
    const warningCount = issues.filter((i) => i.severity === "warning").length;
    return {
      issues,
      errorCount,
      warningCount,
      summaryText:
        issues.length === 0 ? "0 Problems" : `${errorCount} Errors, ${warningCount} Warnings`,
      detailLines: issues.map((i) => `Line ${i.line}: ${i.message}`),
    };
  },

  async lintCss(css: string): Promise<CssLintResponseDto> {
    if (isTauriRuntime()) return invoke("lint_css", { css });
    const matches = Array.from(css.matchAll(/\.([a-zA-Z0-9_-]+)/g)).map((m) => m[1]);
    const classNames = Array.from(new Set(matches));
    return {
      issues: [],
      classNames,
      duplicates: [],
      orphanedWarnings: [],
      summaryText: `${classNames.length} Work Skin classes detected`,
    };
  },

  async sanitizeAo3Html(html: string): Promise<string> {
    if (isTauriRuntime()) return invoke("sanitize_ao3_html", { html });
    return sanitizeAo3HtmlBrowserFallback(html);
  },

  async formatHtml(html: string): Promise<string> {
    if (isTauriRuntime()) return invoke("format_html", { html });
    return formatChapterHtml(html);
  },

  async exportAo3Html(html: string): Promise<string> {
    if (isTauriRuntime()) return invoke("export_ao3_html", { html });
    return api.sanitizeAo3Html(html);
  },

  async generateImageEmbedHtml(url: string, alt: string, width?: number, height?: number): Promise<string> {
    if (isTauriRuntime()) {
      return invoke("generate_image_embed_html", {
        url,
        alt,
        width: width ?? null,
        height: height ?? null,
      });
    }
    const attrs = [`src="${url}"`, `alt="${alt}"`];
    if (width) attrs.push(`width="${width}"`);
    if (height) attrs.push(`height="${height}"`);
    return `<img ${attrs.join(" ")} />`;
  },

  async getThemeState(): Promise<ThemeStateDto> {
    if (isTauriRuntime()) return invoke("get_theme_state");
    return structuredClone(browserFallbackState.themeState);
  },

  async setTheme(theme: string): Promise<ThemeStateDto> {
    if (isTauriRuntime()) {
      const next = await invoke<ThemeStateDto>("set_theme", { theme });
      void emitTo("ao3-chrome", "theme-updated", next).catch(() => {});
      return next;
    }
    const normalized = theme === "light" || theme === "paper-light" ? "paper-light" : theme === "darker" ? "darker" : "reversi";
    browserFallbackState.settings.theme = normalized;
    browserFallbackState.themeState.currentTheme = normalized;
    browserFallbackState.themeState.isDarkMode = normalized !== "paper-light";
    browserFallbackState.themeState.isOledMode = normalized === "darker";
    browserFallbackState.themeState.isAo3Reversi = normalized === "reversi";
    browserFallbackState.themeState.tokens.themeAttribute = normalized;
    return structuredClone(browserFallbackState.themeState);
  },

  async setSkinFlavor(flavor: string): Promise<ThemeStateDto> {
    if (isTauriRuntime()) {
      const next = await invoke<ThemeStateDto>("set_skin_flavor", { flavor });
      void emitTo("ao3-chrome", "theme-updated", next).catch(() => {});
      return next;
    }
    browserFallbackState.settings.skinFlavor = flavor;
    browserFallbackState.themeState.skinFlavor = flavor;
    browserFallbackState.themeState.isMaterialYou = flavor === "materialyou";
    return structuredClone(browserFallbackState.themeState);
  },

  async updateAppSettings(settings: AppSettingsDto): Promise<ThemeStateDto> {
    if (isTauriRuntime()) {
      const next = await invoke<ThemeStateDto>("update_app_settings", { settings });
      void emitTo("ao3-chrome", "theme-updated", next).catch(() => {});
      return next;
    }
    browserFallbackState.settings = { ...settings };
    browserFallbackState.themeState.settings = { ...settings };
    return structuredClone(browserFallbackState.themeState);
  },

  async resetAppSettings(): Promise<ThemeStateDto> {
    if (isTauriRuntime()) {
      const next = await invoke<ThemeStateDto>("reset_app_settings");
      void emitTo("ao3-chrome", "theme-updated", next).catch(() => {});
      return next;
    }
    return api.setTheme("reversi");
  },

  async rescanWallpaperColor(): Promise<ThemeStateDto> {
    if (isTauriRuntime()) {
      const next = await invoke<ThemeStateDto>("rescan_wallpaper_color");
      void emitTo("ao3-chrome", "theme-updated", next).catch(() => {});
      return next;
    }
    return structuredClone(browserFallbackState.themeState);
  },

  async listInstalledPlugins(): Promise<PluginInfoDto[]> {
    if (isTauriRuntime()) return invoke("list_installed_plugins");
    return structuredClone(browserFallbackState.plugins);
  },

  async trustPluginHash(sha256Hex: string, label: string): Promise<void> {
    if (isTauriRuntime()) {
      return invoke("trust_plugin_hash", { sha256Hex, label });
    }
  },

  async inspectLocalPlugin(path: string): Promise<PluginSecurityReviewDto> {
    if (isTauriRuntime()) return invoke("inspect_local_plugin", { path });
    const filename = path.split("/").pop() || "community_quote_fetcher.er";
    const pluginId = filename.replace(/\.er$/i, "");
    const existing = browserFallbackState.plugins.find((p) => p.id === pluginId) ?? null;
    const sourcePreview = [
      "# @name: Community Epigraph & Quote Fetcher",
      "# @version: 1.0.2",
      "# @author: Community Contributor",
      "# @description: Fetches an epigraph quote from quotes.example.org and inserts it into the active chapter.",
      "",
      "@on_toolbar_click(\"Insert Daily Epigraph\")",
      "@on_context_menu(\"Insert Quote From Selection\")",
      "def fetch_quote():",
      "    sel = editor.get_selection()",
      "    resp = http.get(\"https://quotes.example.org/daily\")",
      "    if resp[\"ok\"]:",
      "        editor.insert_html(\"<blockquote>\" + resp[\"body\"] + \"</blockquote>\")",
    ].join("\n");
    return {
      pluginId,
      name: "Community Epigraph & Quote Fetcher",
      version: "1.0.2",
      author: "Community Contributor",
      description:
        "Fetches an epigraph quote from quotes.example.org and inserts it into the active chapter.",
      sourceKind: "local",
      sourceLabel: filename,
      sourcePath: path,
      alreadyInstalled: Boolean(existing),
      existingVersion: existing?.version ?? null,
      sha256Hex: "8f3c2d91a4e07b15620c9a3d55f8e12b90c4e1a6738f1d440a21c7b9e6a3d104",
      trustStatus: "unverified",
      trustSourceLabel: "Unverified Script (No Signature or Local Trust Entry)",
      byteSize: sourcePreview.length,
      lineCount: sourcePreview.split("\n").length,
      syntaxValid: true,
      syntaxError: null,
      riskLevel: "elevated",
      riskReasons: [
        "Contains http.get or http.post calls; network access stays disabled unless you enable it.",
        "Can modify chapter HTML or chapter titles.",
      ],
      capabilities: [
        {
          id: "editor_read",
          title: "Read chapter and project text",
          detail:
            "Reads the active chapter, including selected text, plain text, HTML, word count, or Work Skin CSS.",
          icon: "visibility",
          severity: "standard",
          permissionKey: "allowEditorRead",
          apis: ["editor.get_selection"],
        },
        {
          id: "editor_write",
          title: "Modify chapter HTML or titles",
          detail:
            "Can insert, replace, or rewrite HTML content or the title of your active chapter.",
          icon: "edit_note",
          severity: "elevated",
          permissionKey: "allowEditorWrite",
          apis: ["editor.insert_html"],
        },
        {
          id: "network",
          title: "Contact external HTTPS servers",
          detail:
            "Attempts outbound HTTP GET requests over HTTPS. Off by default until you enable network access and approve each domain.",
          icon: "public",
          severity: "elevated",
          permissionKey: "allowNetwork",
          apis: ["http.get"],
        },
      ],
      unusedCapabilities: ["Local plugin storage", "Custom UI windows"],
      hooks: [
        "Toolbar action: Insert Daily Epigraph",
        "Right-click Plugins menu: Insert Quote From Selection",
      ],
      usesNetwork: true,
      usesHttpGet: true,
      usesHttpPost: false,
      usesHttpInspect: false,
      usesDynamicUrls: false,
      usesEditorOverlays: false,
      usesLinterDiagnostics: false,
      usesBrowser: false,
      usesClipboardRead: false,
      usesExternalFiles: false,
      usesVfs: false,
      detectedDomains: ["quotes.example.org"],
      urlFindings: [
        {
          rawUrl: "https://quotes.example.org/daily",
          scheme: "https",
          isHttps: true,
          host: "quotes.example.org",
          hasHomographOrNonAscii: false,
          isPunycodeIdn: false,
          characterIdRepresentation: "https://quotes.example.org/daily",
          violationSummary: null,
        },
      ],
      recommendedPermissions: {
        allowEditorRead: true,
        allowEditorWrite: true,
        allowStorage: false,
        allowUi: true,
        allowNetwork: false,
        allowEditorOverlays: false,
        allowLinterDiagnostics: false,
        allowBrowser: false,
        allowExternalFiles: false,
        allowedDomains: { "quotes.example.org": false },
      },
      currentPermissions: existing?.permissions ?? null,
      sourcePreview,
    };
  },

  async inspectSamplePlugin(pluginId: string): Promise<PluginSecurityReviewDto> {
    if (isTauriRuntime()) return invoke("inspect_sample_plugin", { pluginId });
    const item = browserFallbackState.catalog.find((c) => c.id === pluginId);
    if (!item) throw new Error(`Sample plugin '${pluginId}' not found`);
    const existing = browserFallbackState.plugins.find((p) => p.id === pluginId) ?? null;
    const isNetSample = item.scopes.some((s) => s.kind === "network");
    const isDictSample = item.id === "dictionary_thesaurus";
    const sampleDomain = isDictSample ? "api.dictionaryapi.dev" : "archiveofourown.org";
    const sourcePreview = isDictSample
      ? "# @name: Dictionary & Thesaurus\n# @version: 1.0.0\n\n@on_toolbar_click(\"Dictionary & Thesaurus\")\ndef open_dictionary():\n    ui.create_window(\"Dictionary & Thesaurus\", 440, 460)\n    http.encode_component(\"ephemeral\")\n    http.get(\"https://api.dictionaryapi.dev/api/v2/entries/en/ephemeral\")\n    json.try_parse(\"[]\")\n    ui.show_window()\n"
      : isNetSample
      ? "# @name: AO3 HTTPS Link Inspector\n# @version: 1.2.0\n\n@on_toolbar_click(\"HTTPS & Link Security UI\")\ndef open_net_inspector():\n    ui.create_window(\"HTTPS & Character-ID Link Inspector\", 500, 420)\n    http.inspect_link(\"https://archiveofourown.org\")\n    http.get(\"https://archiveofourown.org\")\n    ui.show_window()\n"
      : `# @name: ${item.name}\n# @version: ${item.version}\n\n@on_toolbar_click("${item.name}")\ndef run_sample():\n    editor.get_plain_text()\n    status.notify("Sample ready")\n`;
    return {
      pluginId: item.id,
      name: item.name,
      version: item.version,
      author: item.author,
      description: item.description,
      sourceKind: "sample",
      sourceLabel: item.filename,
      sourcePath: item.filename,
      alreadyInstalled: Boolean(existing),
      existingVersion: existing?.version ?? null,
      sha256Hex: "2b4d90c3e7f12844b89d01a5c4e2f80912d3c4b5a6e7f8091a2b3c4d5e6f7081",
      trustStatus: "bundled_verified",
      trustSourceLabel: `Ensemble Bundled Sample (${item.name})`,
      byteSize: sourcePreview.length,
      lineCount: sourcePreview.split("\n").length,
      syntaxValid: true,
      syntaxError: null,
      riskLevel: isNetSample ? "elevated" : "standard",
      riskReasons: isNetSample
        ? [
            "Contains http.get or http.post calls; network access stays disabled unless you enable it.",
          ]
        : [],
      capabilities: isNetSample
        ? [
            {
              id: "ui",
              title: "Show plugin UI and toolbar actions",
              detail:
                "Creates floating sandbox windows, toolbar buttons, right-click Plugins menu entries, notifications, or status badges.",
              icon: "web_asset",
              severity: "standard",
              permissionKey: "allowUi",
              apis: ["ui.create_window", "ui.show_window"],
            },
            {
              id: "http_inspect",
              title: "Inspect URL strings locally",
              detail:
                "Checks URLs for non-HTTPS schemes and deceptive Unicode lookalike characters locally without opening a connection.",
              icon: "link",
              severity: "standard",
              permissionKey: null,
              apis: ["http.inspect_link"],
            },
            {
              id: "network",
              title: "Contact external HTTPS servers",
              detail:
                "Attempts outbound HTTP GET requests over HTTPS. Off by default until you enable network access and approve each domain.",
              icon: "public",
              severity: "elevated",
              permissionKey: "allowNetwork",
              apis: ["http.get"],
            },
          ]
        : [
            {
              id: "editor_read",
              title: "Read chapter and project text",
              detail:
                "Reads the active chapter, including selected text, plain text, HTML, word count, or Work Skin CSS.",
              icon: "visibility",
              severity: "standard",
              permissionKey: "allowEditorRead",
              apis: ["editor.get_plain_text"],
            },
            {
              id: "ui",
              title: "Show plugin UI and toolbar actions",
              detail:
                "Creates floating sandbox windows, toolbar buttons, right-click Plugins menu entries, notifications, or status badges.",
              icon: "web_asset",
              severity: "standard",
              permissionKey: "allowUi",
              apis: ["status.notify"],
            },
          ],
      unusedCapabilities: isNetSample
        ? ["Read chapter text", "Modify chapter or Work Skin", "Local plugin storage"]
        : ["Modify chapter or Work Skin", "Local plugin storage", "Outbound network"],
      hooks: [`Toolbar action: ${item.name}`],
      usesNetwork: isNetSample,
      usesHttpGet: isNetSample,
      usesHttpPost: false,
      usesHttpInspect: isNetSample,
      usesDynamicUrls: false,
      usesEditorOverlays: false,
      usesLinterDiagnostics: false,
      usesBrowser: false,
      usesClipboardRead: false,
      usesExternalFiles: false,
      usesVfs: false,
      detectedDomains: isNetSample ? [sampleDomain] : [],
      urlFindings: isNetSample
        ? [
            {
              rawUrl: isDictSample
                ? "https://api.dictionaryapi.dev/api/v2/entries/en/"
                : "https://archiveofourown.org",
              scheme: "https",
              isHttps: true,
              host: sampleDomain,
              hasHomographOrNonAscii: false,
              isPunycodeIdn: false,
              characterIdRepresentation: isDictSample
                ? "https://api.dictionaryapi.dev/api/v2/entries/en/"
                : "https://archiveofourown.org",
              violationSummary: null,
            },
          ]
        : [],
      recommendedPermissions: {
        allowEditorRead: !isNetSample || isDictSample,
        allowEditorWrite: false,
        allowStorage: false,
        allowUi: true,
        allowNetwork: false,
        allowEditorOverlays: false,
        allowLinterDiagnostics: false,
        allowBrowser: false,
        allowExternalFiles: false,
        allowedDomains: isNetSample ? { [sampleDomain]: false } : {},
      },
      currentPermissions: existing?.permissions ?? null,
      sourcePreview,
    };
  },

  async inspectInstalledPlugin(pluginId: string): Promise<PluginSecurityReviewDto> {
    if (isTauriRuntime()) return invoke("inspect_installed_plugin", { pluginId });
    const plugin = browserFallbackState.plugins.find((p) => p.id === pluginId);
    if (!plugin) throw new Error(`Plugin '${pluginId}' is not installed`);
    const isNet = plugin.detectedDomains.length > 0 || plugin.allowedDomains.length > 0;
    const sourcePreview = `# @name: ${plugin.name}\n# @version: ${plugin.version}\n\n# Installed script at ${plugin.filePath}\n`;
    return {
      pluginId: plugin.id,
      name: plugin.name,
      version: plugin.version,
      author: plugin.author,
      description: plugin.description,
      sourceKind: "installed",
      sourceLabel: plugin.filePath.split("/").pop() || `${plugin.id}.er`,
      sourcePath: plugin.filePath,
      alreadyInstalled: true,
      existingVersion: plugin.version,
      sha256Hex: "4c1e8b30a9f275c1d6e092a384f5b71029c8d7e6f5a4b3c2d1e0f9a8b7c6d5e4",
      trustStatus: "unverified",
      trustSourceLabel: "Unverified Script (No Signature or Local Trust Entry)",
      byteSize: sourcePreview.length,
      lineCount: sourcePreview.split("\n").length,
      syntaxValid: true,
      syntaxError: null,
      riskLevel: isNet ? "elevated" : "standard",
      riskReasons: isNet
        ? ["Contains http.get or http.post calls; network access stays disabled unless you enable it."]
        : [],
      capabilities: [
        {
          id: "editor_read",
          title: "Read chapter and project text",
          detail:
            "Reads the active chapter, including selected text, plain text, HTML, word count, or Work Skin CSS.",
          icon: "visibility",
          severity: "standard",
          permissionKey: "allowEditorRead",
          apis: ["editor.get_selection"],
        },
        ...(isNet
          ? [
              {
                id: "network",
                title: "Contact external HTTPS servers",
                detail:
                  "Attempts outbound HTTP GET requests over HTTPS. Off by default until you enable network access and approve each domain.",
                icon: "public",
                severity: "elevated" as const,
                permissionKey: "allowNetwork" as const,
                apis: ["http.get"],
              },
            ]
          : []),
      ],
      unusedCapabilities: isNet ? ["Local plugin storage"] : ["Outbound network", "Local plugin storage"],
      hooks: plugin.toolbarActions.map((a) => `Toolbar action: ${a.label}`),
      usesNetwork: isNet,
      usesHttpGet: isNet,
      usesHttpPost: false,
      usesHttpInspect: false,
      usesDynamicUrls: false,
      usesEditorOverlays: plugin.permissions.allowEditorOverlays,
      usesLinterDiagnostics: plugin.permissions.allowLinterDiagnostics,
      usesBrowser: plugin.permissions.allowBrowser,
      usesClipboardRead: false,
      usesExternalFiles: plugin.permissions.allowExternalFiles,
      usesVfs: plugin.permissions.allowExternalFiles,
      detectedDomains: plugin.detectedDomains,
      urlFindings: plugin.detectedDomains.map((d) => ({
        rawUrl: `https://${d}`,
        scheme: "https",
        isHttps: true,
        host: d,
        hasHomographOrNonAscii: false,
        isPunycodeIdn: false,
        characterIdRepresentation: `https://${d}`,
        violationSummary: null,
      })),
      recommendedPermissions: plugin.permissions,
      currentPermissions: plugin.permissions,
      sourcePreview,
    };
  },

  async updatePluginPermissions(
    pluginId: string,
    permissions: PluginPermissionsDto,
  ): Promise<PluginInfoDto[]> {
    if (isTauriRuntime()) {
      return invoke("update_plugin_permissions", { pluginId, permissions });
    }
    const target = browserFallbackState.plugins.find((p) => p.id === pluginId);
    if (target) {
      target.permissions = structuredClone(permissions);
      target.allowedDomains = Object.entries(permissions.allowedDomains)
        .filter(([, allowed]) => allowed)
        .map(([domain]) => domain);
    }
    return structuredClone(browserFallbackState.plugins);
  },

  async listSamplePluginCatalog(): Promise<SamplePluginCatalogItemDto[]> {
    if (isTauriRuntime()) return invoke("list_sample_plugin_catalog");
    return structuredClone(browserFallbackState.catalog);
  },

  async installSamplePlugin(
    pluginId: string,
    onEvent?: (ev: PluginInstallProgressEvent) => void,
    permissions?: PluginPermissionsDto,
  ): Promise<PluginInfoDto[]> {
    if (isTauriRuntime()) {
      const channel = new Channel<PluginInstallProgressEvent>();
      if (onEvent) channel.onmessage = onEvent;
      return invoke("install_sample_plugin", {
        pluginId,
        permissions: permissions ?? null,
        onProgress: channel,
      });
    }
    const item = browserFallbackState.catalog.find((c) => c.id === pluginId);
    if (item) {
      onEvent?.({ event: "started", data: { pluginId, name: item.name } });
      onEvent?.({ event: "progress", data: { pluginId, percent: 68, stage: "Verifying AST sandbox..." } });
      await new Promise((r) => setTimeout(r, 250));
      item.installed = true;
      const defaultDetected = item.scopes.some((s) => s.kind === "network")
        ? [item.id === "dictionary_thesaurus" ? "api.dictionaryapi.dev" : "archiveofourown.org"]
        : [];
      const resolvedPerms: PluginPermissionsDto = permissions ?? {
        allowEditorRead: true,
        allowEditorWrite: true,
        allowStorage: true,
        allowUi: true,
        allowNetwork: false,
        allowEditorOverlays: true,
        allowLinterDiagnostics: true,
        allowBrowser: false,
        allowExternalFiles: false,
        allowedDomains: Object.fromEntries(defaultDetected.map((d) => [d, false])),
      };
      const allowedDomains = resolvedPerms.allowNetwork
        ? Object.entries(resolvedPerms.allowedDomains)
            .filter(([, ok]) => ok)
            .map(([d]) => d)
        : [];
      const nextEntry: PluginInfoDto = {
        id: item.id,
        name: item.name,
        version: item.version,
        author: item.author,
        description: item.description,
        filePath: `plugins/${item.filename}`,
        enabled: true,
        quarantined: false,
        quarantineReason: "",
        lastError: "",
        peakMemoryBytes: 38400,
        lastExecMs: 2,
        allowedDomains,
        detectedDomains: defaultDetected,
        permissions: resolvedPerms,
        scopes: item.scopes,
        toolbarActions: [{ label: `Run ${item.name}`, funcName: "on_launch" }],
        contextMenuActions: [{ label: item.name, funcName: "on_launch" }],
      };
      const idx = browserFallbackState.plugins.findIndex((p) => p.id === item.id);
      if (idx >= 0) {
        browserFallbackState.plugins[idx] = nextEntry;
      } else {
        browserFallbackState.plugins.push(nextEntry);
      }
      onEvent?.({ event: "completed", data: { pluginId, success: true, message: "Installed" } });
    }
    return structuredClone(browserFallbackState.plugins);
  },

  async installLocalPlugin(
    path: string,
    permissions?: PluginPermissionsDto,
  ): Promise<PluginInfoDto[]> {
    if (isTauriRuntime()) {
      return invoke("install_local_plugin", { path, permissions: permissions ?? null });
    }
    const review = await api.inspectLocalPlugin(path);
    const resolvedPerms = permissions ?? review.recommendedPermissions;
    const allowedDomains = resolvedPerms.allowNetwork
      ? Object.entries(resolvedPerms.allowedDomains)
          .filter(([, ok]) => ok)
          .map(([d]) => d)
      : [];
    const nextEntry: PluginInfoDto = {
      id: review.pluginId,
      name: review.name,
      version: review.version,
      author: review.author,
      description: review.description,
      filePath: path,
      enabled: true,
      quarantined: false,
      quarantineReason: "",
      lastError: "",
      peakMemoryBytes: 18432,
      lastExecMs: 2,
      allowedDomains,
      detectedDomains: review.detectedDomains,
      permissions: resolvedPerms,
      scopes: [
        { label: "Active Chapter", kind: "chapter" },
        ...(allowedDomains.length > 0
          ? allowedDomains.map((d) => ({ label: `HTTPS: ${d}`, kind: "network" as const }))
          : [{ label: "No Network", kind: "sandbox" as const }]),
      ],
      toolbarActions: [{ label: "Insert Daily Epigraph", funcName: "fetch_quote" }],
      contextMenuActions: [{ label: "Insert Quote From Selection", funcName: "fetch_quote" }],
    };
    const idx = browserFallbackState.plugins.findIndex((p) => p.id === review.pluginId);
    if (idx >= 0) {
      browserFallbackState.plugins[idx] = nextEntry;
    } else {
      browserFallbackState.plugins.push(nextEntry);
    }
    return structuredClone(browserFallbackState.plugins);
  },

  async togglePluginEnabled(pluginId: string, enabled: boolean): Promise<PluginInfoDto[]> {
    if (isTauriRuntime()) return invoke("toggle_plugin_enabled", { pluginId, enabled });
    const p = browserFallbackState.plugins.find((x) => x.id === pluginId);
    if (p) p.enabled = enabled;
    return structuredClone(browserFallbackState.plugins);
  },

  async uninstallPlugin(pluginId: string): Promise<PluginInfoDto[]> {
    if (isTauriRuntime()) return invoke("uninstall_plugin", { pluginId });
    browserFallbackState.plugins = browserFallbackState.plugins.filter((p) => p.id !== pluginId);
    const cat = browserFallbackState.catalog.find((c) => c.id === pluginId);
    if (cat) cat.installed = false;
    return structuredClone(browserFallbackState.plugins);
  },

  async runPluginAction(
    pluginId: string,
    funcName: string,
    selectedText?: string,
  ): Promise<PluginExecutionResultDto> {
    if (isTauriRuntime()) {
      return invoke("run_plugin_action", {
        pluginId,
        funcName,
        selectedText: selectedText ?? null,
      });
    }
    if (pluginId === "dictionary_thesaurus") {
      const initialWord = (selectedText ?? "").trim().replace(/^[.,!?;:"'()[\]{}]+|[.,!?;:"'()[\]{}]+$/g, "");
      const bodyText = initialWord
        ? `${initialWord}  /preview/\n\n[adjective]\n  1. Browser preview result for "${initialWord}". Run Ensemble Desktop for live api.dictionaryapi.dev responses.\n\nSynonyms: fleeting, brief, momentary`
        : "Select a word or type one above, then click Look Up or press Enter.";
      return {
        workspaceModified: false,
        statusMessage: `Dictionary: ${initialWord || "ready"}`,
        toastMessage: null,
        logs: [`Executed ${funcName} in sandbox`],
        openWindow: {
          pluginId,
          title: "Dictionary & Thesaurus",
          visible: true,
          widgets: [
            { id: "inp_word", kind: "input", text: "Word to look up (e.g. ephemeral)", value: initialWord, callback: "on_lookup" },
            { id: "btn_lookup", kind: "button", text: "Look Up", value: "", callback: "on_lookup", variant: "primary" },
            { id: "btn_use_sel", kind: "button", text: "Use Selection", value: "", callback: "on_use_selection", variant: "tonal" },
            { id: "btn_clear_hist", kind: "button", text: "Clear History", value: "", callback: "on_clear_history", variant: "text" },
            { id: "out_entry", kind: "textarea", text: "Definitions & Examples", value: bodyText, callback: null, readOnly: true },
            { id: "lbl_syns", kind: "label", text: "Synonyms (click to replace active selection, or look up if nothing is selected):", value: "", callback: null },
            { id: "syn_0", kind: "button", text: "fleeting", value: "", callback: "on_synonym_click", variant: "chip" },
            { id: "syn_1", kind: "button", text: "brief", value: "", callback: "on_synonym_click", variant: "chip" },
            { id: "syn_2", kind: "button", text: "momentary", value: "", callback: "on_synonym_click", variant: "chip" },
          ],
        },
        overlaysUpdated: false,
        diagnosticsUpdated: false,
        browserSessionOpened: null,
        pendingSelectionReplacement: null,
        pendingCursorInsertHtml: null,
        quarantines: [],
        errors: [],
      };
    }
    const p = browserFallbackState.plugins.find((x) => x.id === pluginId);
    return {
      workspaceModified: false,
      statusMessage: `Ran ${p?.name ?? pluginId}`,
      toastMessage: null,
      logs: [`Executed ${funcName} in sandbox`],
      openWindow: {
        pluginId,
        title: p?.name ?? pluginId,
        visible: true,
        widgets: [
          {
            id: "lbl_info",
            kind: "label",
            text: selectedText
              ? `Sandboxed plugin "${p?.name ?? pluginId}" received selection (${selectedText.length} chars).`
              : `Sandboxed plugin "${p?.name ?? pluginId}" executed cleanly.`,
            value: "",
            callback: null,
          },
        ],
      },
      overlaysUpdated: false,
      diagnosticsUpdated: false,
      browserSessionOpened: null,
      pendingSelectionReplacement: null,
      pendingCursorInsertHtml: null,
      quarantines: [],
      errors: [],
    };
  },

  async triggerPluginWidgetCallback(
    pluginId: string,
    widgetId: string,
    callback: string,
    widgetValues: Record<string, string>,
    selectedText?: string,
  ): Promise<PluginExecutionResultDto> {
    if (isTauriRuntime()) {
      return invoke("trigger_plugin_widget_callback", {
        pluginId,
        widgetId,
        callback,
        widgetValues,
        selectedText: selectedText ?? null,
      });
    }
    if (pluginId === "dictionary_thesaurus") {
      if (callback === "on_synonym_click" && selectedText?.trim()) {
        const synMap: Record<string, string> = { syn_0: "fleeting", syn_1: "brief", syn_2: "momentary" };
        const chosen = synMap[widgetId] ?? widgetId;
        return {
          workspaceModified: false,
          statusMessage: null,
          toastMessage: `Replaced selection with "${chosen}".`,
          logs: [`Replaced selection with ${chosen}`],
          openWindow: null,
          overlaysUpdated: false,
          diagnosticsUpdated: false,
          browserSessionOpened: null,
          pendingSelectionReplacement: chosen,
          pendingCursorInsertHtml: null,
          quarantines: [],
          errors: [],
        };
      }
      const nextWord =
        callback === "on_use_selection"
          ? (selectedText ?? "").trim()
          : (widgetValues.inp_word ?? "ephemeral").trim();
      const bodyText = nextWord
        ? `${nextWord}  /əˈfɛ.mə.ɹəl/\n\n[adjective]\n  1. Lasting for a short period of time. (Browser preview mode)\n\nSynonyms: fleeting, brief, momentary`
        : "Enter a word or select one in the editor, then click Look Up.";
      return {
        workspaceModified: false,
        statusMessage: nextWord ? `Dictionary: ${nextWord}` : null,
        toastMessage: null,
        logs: [`Looked up "${nextWord}" in browser preview`],
        openWindow: {
          pluginId,
          title: "Dictionary & Thesaurus",
          visible: true,
          widgets: [
            { id: "inp_word", kind: "input", text: "Word to look up (e.g. ephemeral)", value: nextWord, callback: "on_lookup" },
            { id: "btn_lookup", kind: "button", text: "Look Up", value: "", callback: "on_lookup", variant: "primary" },
            { id: "btn_use_sel", kind: "button", text: "Use Selection", value: "", callback: "on_use_selection", variant: "tonal" },
            { id: "btn_clear_hist", kind: "button", text: "Clear History", value: "", callback: "on_clear_history", variant: "text" },
            { id: "out_entry", kind: "textarea", text: "Definitions & Examples", value: bodyText, callback: null, readOnly: true },
            { id: "lbl_syns", kind: "label", text: "Synonyms (click to replace active selection, or look up if nothing is selected):", value: "", callback: null },
            { id: "syn_0", kind: "button", text: "fleeting", value: "", callback: "on_synonym_click", variant: "chip" },
            { id: "syn_1", kind: "button", text: "brief", value: "", callback: "on_synonym_click", variant: "chip" },
            { id: "syn_2", kind: "button", text: "momentary", value: "", callback: "on_synonym_click", variant: "chip" },
          ],
        },
        overlaysUpdated: false,
        diagnosticsUpdated: false,
        browserSessionOpened: null,
        pendingSelectionReplacement: null,
        pendingCursorInsertHtml: null,
        quarantines: [],
        errors: [],
      };
    }
    return {
      workspaceModified: false,
      statusMessage: null,
      toastMessage: "Sandbox action completed",
      logs: [],
      openWindow: null,
      overlaysUpdated: false,
      diagnosticsUpdated: false,
      browserSessionOpened: null,
      pendingSelectionReplacement: null,
      pendingCursorInsertHtml: null,
      quarantines: [],
      errors: [],
    };
  },

  async getPluginWindow(pluginId: string): Promise<PluginWindowDescriptorDto | null> {
    if (isTauriRuntime()) return invoke("get_plugin_window", { pluginId });
    return null;
  },

  async getPluginOverlays(): Promise<PluginOverlayDescriptorDto[]> {
    if (isTauriRuntime()) return invoke("get_plugin_overlays");
    return structuredClone(browserFallbackState.pluginOverlays);
  },

  async clearPluginOverlays(pluginId?: string): Promise<PluginOverlayDescriptorDto[]> {
    if (isTauriRuntime()) {
      return invoke("clear_plugin_overlays", { pluginId: pluginId ?? null });
    }
    if (pluginId) {
      browserFallbackState.pluginOverlays = browserFallbackState.pluginOverlays.filter(
        (o) => o.pluginId !== pluginId,
      );
    } else {
      browserFallbackState.pluginOverlays = [];
    }
    return structuredClone(browserFallbackState.pluginOverlays);
  },

  async getPluginDiagnostics(): Promise<PluginDiagnosticDescriptorDto[]> {
    if (isTauriRuntime()) return invoke("get_plugin_diagnostics");
    return structuredClone(browserFallbackState.pluginDiagnostics);
  },

  async clearPluginDiagnostics(pluginId?: string): Promise<PluginDiagnosticDescriptorDto[]> {
    if (isTauriRuntime()) {
      return invoke("clear_plugin_diagnostics", { pluginId: pluginId ?? null });
    }
    if (pluginId) {
      browserFallbackState.pluginDiagnostics = browserFallbackState.pluginDiagnostics.filter(
        (d) => d.pluginId !== pluginId,
      );
    } else {
      browserFallbackState.pluginDiagnostics = [];
    }
    return structuredClone(browserFallbackState.pluginDiagnostics);
  },

  async pickPluginSandboxFiles(
    pluginId: string,
    options?: {
      acceptExtensions?: string[];
      destination?: "picked" | "project";
      widgetId?: string;
      callback?: string | null;
      widgetValues?: Record<string, string>;
    },
  ): Promise<PluginVfsPickResultDto | null> {
    if (isTauriRuntime()) {
      return invoke("pick_plugin_sandbox_files", {
        request: {
          pluginId,
          acceptExtensions: options?.acceptExtensions ?? null,
          destination: options?.destination ?? null,
          widgetId: options?.widgetId ?? null,
          callback: options?.callback ?? null,
          widgetValues: options?.widgetValues ?? null,
        },
      });
    }
    throw new Error("Sandboxed file picking is available inside the Ensemble desktop app.");
  },

  async listPluginVfsFiles(pluginId: string): Promise<PluginVfsListDto> {
    if (isTauriRuntime()) {
      return invoke("list_plugin_vfs_files", { pluginId });
    }
    const target = browserFallbackState.plugins.find((p) => p.id === pluginId);
    return {
      entries: [],
      allowExternalFiles: Boolean(target?.permissions.allowExternalFiles),
      hasActiveProject: browserFallbackState.workspace.hasProject,
      totalDiskBytes: 0,
      maxDiskBytes: 64 * 1024 * 1024,
    };
  },

  async copyPluginVfsFile(
    pluginId: string,
    sourceVirtualPath: string,
    destinationMount: "storage" | "project",
  ): Promise<PluginVfsEntryDto> {
    if (isTauriRuntime()) {
      return invoke("copy_plugin_vfs_file", {
        pluginId,
        sourceVirtualPath,
        destinationMount,
      });
    }
    throw new Error("Sandboxed virtual file copy is available inside the Ensemble desktop app.");
  },

  async deletePluginVfsFile(pluginId: string, virtualPath: string): Promise<boolean> {
    if (isTauriRuntime()) {
      return invoke("delete_plugin_vfs_file", { pluginId, virtualPath });
    }
    return false;
  },

  async browserSessionStatus(sessionId: string): Promise<BrowserSessionStatusDto> {
    if (isTauriRuntime()) return invoke("browser_session_status", { sessionId });
    const existing = browserFallbackState.browserSessions[sessionId];
    if (existing) return structuredClone(existing);
    return {
      sessionId,
      isOpen: true,
      sourceKind: sessionId === "builtin-ao3" ? "builtin" : "plugin",
      sourcePluginId: sessionId === "builtin-ao3" ? null : sessionId,
      sourcePluginName: sessionId === "builtin-ao3" ? null : sessionId,
      url: "https://archiveofourown.org/",
      title: sessionId === "builtin-ao3" ? "AO3 Browser Session" : "Plugin Browser Session",
      allowedHost: sessionId === "builtin-ao3" ? null : "archiveofourown.org",
      noRedirect: sessionId !== "builtin-ao3",
      javascriptEnabled: true,
      sendDoNotTrack: true,
      lastBlockedNavigation: null,
      sslInfo: null,
      pageKind: "other",
      canImportWork: false,
      canImportSkin: false,
      suggestEntireWork: false,
      hasCapturedDownload: false,
      capturedDownloadFilename: null,
      capturedDownloadPreview: null,
    };
  },

  async browserOpenPluginUrl(
    pluginId: string,
    url: string,
    title?: string,
  ): Promise<BrowserSessionStatusDto> {
    if (isTauriRuntime()) {
      return invoke("browser_open_plugin_url", { pluginId, url, title: title ?? null });
    }
    let host = "";
    try {
      host = new URL(url).hostname;
    } catch {
      host = "example.org";
    }
    const sessionId = `plugin-${pluginId}`;
    const session: BrowserSessionStatusDto = {
      sessionId,
      isOpen: true,
      sourceKind: "plugin",
      sourcePluginId: pluginId,
      sourcePluginName: pluginId,
      url,
      title: title ?? host,
      allowedHost: host || null,
      noRedirect: true,
      javascriptEnabled: false,
      sendDoNotTrack: true,
      lastBlockedNavigation: null,
      sslInfo: null,
      pageKind: "other",
      canImportWork: false,
      canImportSkin: false,
      suggestEntireWork: false,
      hasCapturedDownload: false,
      capturedDownloadFilename: null,
      capturedDownloadPreview: null,
    };
    browserFallbackState.browserSessions[sessionId] = session;
    return structuredClone(session);
  },

  async browserNavigate(sessionId: string, url: string): Promise<void> {
    if (isTauriRuntime()) return invoke("browser_navigate", { sessionId, url });
    const session = browserFallbackState.browserSessions[sessionId];
    if (session) session.url = url;
  },

  async browserHistoryBack(sessionId: string): Promise<void> {
    if (isTauriRuntime()) return invoke("browser_history_back", { sessionId });
  },

  async browserHistoryForward(sessionId: string): Promise<void> {
    if (isTauriRuntime()) return invoke("browser_history_forward", { sessionId });
  },

  async browserReload(sessionId: string): Promise<void> {
    if (isTauriRuntime()) return invoke("browser_reload", { sessionId });
  },

  async browserClose(sessionId: string): Promise<void> {
    if (isTauriRuntime()) return invoke("browser_close", { sessionId });
    const session = browserFallbackState.browserSessions[sessionId];
    if (session) session.isOpen = false;
  },

  async browserUpdateSessionSettings(
    sessionId: string,
    javascriptEnabled: boolean,
    sendDoNotTrack: boolean,
  ): Promise<BrowserSessionStatusDto> {
    if (isTauriRuntime()) {
      return invoke("browser_update_session_settings", {
        sessionId,
        javascriptEnabled,
        sendDoNotTrack,
      });
    }
    const current = await api.browserSessionStatus(sessionId);
    const updated: BrowserSessionStatusDto = {
      ...current,
      javascriptEnabled,
      sendDoNotTrack,
    };
    browserFallbackState.browserSessions[sessionId] = updated;
    return structuredClone(updated);
  },

  async browserInspectSsl(sessionId: string): Promise<SslCertificateInfoDto> {
    if (isTauriRuntime()) return invoke("browser_inspect_ssl", { sessionId });
    const current = await api.browserSessionStatus(sessionId);
    let host = "archiveofourown.org";
    try {
      host = new URL(current.url).hostname || host;
    } catch {
      // Fallback host for preview mode
    }
    return {
      host,
      port: 443,
      verified: true,
      tlsVersion: "TLSv1.3",
      cipherSuite: "TLS_AES_256_GCM_SHA384",
      subjectCn: host,
      subjectOrg: "Browser Preview Placeholder",
      issuerCn: "Preview CA (Not Live TLS)",
      issuerOrg: "Ensemble Browser Preview",
      validFrom: "N/A (Run in Tauri desktop app for live TLS)",
      validUntil: "N/A",
      sanDnsNames: [host],
      sha256Fingerprint: "Preview mode does not perform a live TLS handshake.",
      chainLength: 0,
      error: null,
    };
  },

  async browserSetChromePanelHeight(sessionId: string, height: number): Promise<void> {
    if (isTauriRuntime()) {
      return invoke("browser_set_chrome_panel_height", { sessionId, height });
    }
  },

  async browserClearBrowsingData(
    clearCache: boolean,
    clearCookies: boolean,
  ): Promise<{
    clearedCache: boolean;
    clearedCookies: boolean;
    clearedWebviews: number;
    clearedCookiesCount: number;
    clearedTempFiles: number;
    message: string;
  }> {
    if (isTauriRuntime()) {
      return invoke("browser_clear_browsing_data", { clearCache, clearCookies });
    }
    return {
      clearedCache: clearCache,
      clearedCookies: clearCookies,
      clearedWebviews: 0,
      clearedCookiesCount: 0,
      clearedTempFiles: 0,
      message:
        clearCache && clearCookies
          ? "Browser preview simulated clearing cache and cookies."
          : clearCache
            ? "Browser preview simulated clearing cached files."
            : "Browser preview simulated clearing cookies and site sessions.",
    };
  },

  async ao3UploadGetStatus(): Promise<import("../types/ipc").Ao3UploadStatusDto> {
    if (isTauriRuntime()) {
      return invoke("ao3_upload_get_status");
    }
    return structuredClone(mockAo3UploadStatus(browserFallbackState.settings.flagAo3DirectUpload));
  },

  async ao3UploadSetMode(
    mode: import("../types/ipc").Ao3UploadMode,
  ): Promise<import("../types/ipc").Ao3VaultStatusDto> {
    if (isTauriRuntime()) {
      return invoke("ao3_upload_set_mode", { mode });
    }
    mockAo3UploadVault.uploadMode = mode;
    return structuredClone(mockAo3UploadVault);
  },

  async ao3UploadOpenAuthBrowser(): Promise<import("../types/ipc").Ao3UploadStatusDto> {
    if (isTauriRuntime()) {
      return invoke("ao3_upload_open_auth_browser");
    }
    return {
      flagEnabled: browserFallbackState.settings.flagAo3DirectUpload,
      vault: structuredClone(mockAo3UploadVault),
      browserOpen: true,
    };
  },

  async ao3UploadCaptureBrowserAuth(): Promise<import("../types/ipc").Ao3SessionCheckDto> {
    if (isTauriRuntime()) {
      return invoke("ao3_upload_capture_browser_auth");
    }
    emitMockAo3Stage("encrypting");
    await mockStagePause(320);
    emitMockAo3Stage("verifying");
    await mockStagePause(260);
    mockAo3UploadVault = {
      ...mockAo3UploadVault,
      authenticated: true,
      username: "ensemble_mizp",
      pseuds: ["ensemble_mizp"],
      cookieCount: 2,
      hasSessionCookie: true,
      hasCfClearance: true,
      capturedAt: new Date().toISOString(),
      lastVerifiedAt: new Date().toISOString(),
    };
    emitMockAo3Stage("idle");
    return {
      ok: true,
      username: "ensemble_mizp",
      errorKind: null,
      cfRay: null,
      retryAfterSecs: null,
      message: "Browser preview simulated capturing an encrypted AO3 session.",
      vault: structuredClone(mockAo3UploadVault),
    };
  },

  async ao3UploadVerifySession(): Promise<import("../types/ipc").Ao3SessionCheckDto> {
    if (isTauriRuntime()) {
      return invoke("ao3_upload_verify_session");
    }
    if (!mockAo3UploadVault.authenticated) {
      return {
        ok: false,
        username: "",
        errorKind: "not_authenticated",
        cfRay: null,
        retryAfterSecs: null,
        message: "Not signed in to AO3 Direct Upload.",
        vault: structuredClone(mockAo3UploadVault),
      };
    }
    emitMockAo3Stage("decrypting");
    await mockStagePause(420);
    emitMockAo3Stage("verifying");
    await mockStagePause(260);
    mockAo3UploadVault.lastVerifiedAt = new Date().toISOString();
    emitMockAo3Stage("idle");
    return {
      ok: true,
      username: mockAo3UploadVault.username,
      errorKind: null,
      cfRay: null,
      retryAfterSecs: null,
      message: `Session verified as '${mockAo3UploadVault.username}'.`,
      vault: structuredClone(mockAo3UploadVault),
    };
  },

  async ao3UploadClearAuth(): Promise<import("../types/ipc").Ao3UploadStatusDto> {
    if (isTauriRuntime()) {
      return invoke("ao3_upload_clear_auth");
    }
    mockAo3UploadVault = {
      ...mockAo3UploadVault,
      authenticated: false,
      username: "",
      pseuds: [],
      cookieCount: 0,
      hasSessionCookie: false,
      hasCfClearance: false,
      capturedAt: null,
      lastVerifiedAt: null,
    };
    return structuredClone(mockAo3UploadStatus(browserFallbackState.settings.flagAo3DirectUpload));
  },

  async ao3UploadInspectProject(
    targetChapterIndex?: number,
  ): Promise<import("../types/ipc").Ao3InspectResultDto> {
    if (isTauriRuntime()) {
      return invoke("ao3_upload_inspect_project", {
        targetChapterIndex: targetChapterIndex ?? null,
      });
    }
    const meta = browserFallbackState.workspace.metadata;
    const url = (meta?.ao3WorkUrl || "").trim();
    if (!url || !/^https:\/\/archiveofourown\.org\/works\/\d+/i.test(url)) {
      return {
        ok: false,
        errorKind: "invalid_work_url",
        cfRay: null,
        retryAfterSecs: null,
        message: "No valid AO3 work URL is set in Project Description. Add https://archiveofourown.org/works/<id> first.",
        report: null,
        uploadMode: mockAo3UploadVault.uploadMode,
      };
    }
    if (!mockAo3UploadVault.authenticated) {
      return {
        ok: false,
        errorKind: "not_authenticated",
        cfRay: null,
        retryAfterSecs: null,
        message: "Not signed in to AO3 Direct Upload. Open Settings > AO3 Direct Upload first.",
        report: null,
        uploadMode: mockAo3UploadVault.uploadMode,
      };
    }
    emitMockAo3Stage("decrypting");
    await mockStagePause(400);
    emitMockAo3Stage("inspecting");
    await mockStagePause(260);
    const workIdMatch = url.match(/\/works\/(\d+)/i);
    const workId = workIdMatch ? Number(workIdMatch[1]) : 12345678;
    const chapters = browserFallbackState.workspace.chapters;
    const targetIdx = Math.min(
      targetChapterIndex ?? browserFallbackState.workspace.activeChapterIndex,
      Math.max(0, chapters.length - 1),
    );
    const targetTitle = chapters[targetIdx]?.title || "Chapter 1";
    emitMockAo3Stage("idle");
    return {
      ok: true,
      errorKind: null,
      cfRay: null,
      retryAfterSecs: null,
      message: "All safety checks passed (browser preview). Ready to upload.",
      uploadMode: mockAo3UploadVault.uploadMode,
      report: {
        ok: true,
        workId,
        workUrl: `https://archiveofourown.org/works/${workId}`,
        signedInUser: mockAo3UploadVault.username,
        remoteTitle: meta?.title || "Untitled Work",
        remoteAuthors: [mockAo3UploadVault.username],
        remoteChapterCount: Math.max(0, chapters.length - 1),
        localChapterCount: chapters.length,
        unpostedDraftCount: 0,
        checks: [
          {
            id: "work_url",
            label: "Existing AO3 Work Link",
            status: "pass",
            detail: `https://archiveofourown.org/works/${workId}`,
          },
          {
            id: "author_owner",
            label: "Author Identity Match",
            status: "pass",
            detail: `Verified '${mockAo3UploadVault.username}' owns work #${workId}.`,
          },
          {
            id: "work_title",
            label: "Exact Work Title Match",
            status: "pass",
            detail: `Matched '${meta?.title || "Untitled Work"}'.`,
          },
          {
            id: "chapter_structure",
            label: "Chapter Structure Check",
            status: "pass",
            detail: `Matched ${Math.max(0, chapters.length - 1)} posted chapter(s) in order; ready to append chapter ${chapters.length}.`,
          },
        ],
        conflicts: [],
        plannedAction: {
          kind: "append_new_chapter",
          position: chapters.length,
          chapterIndex: targetIdx,
          chapterTitle: targetTitle,
        },
        verificationToken: "preview-token-verified",
        blockingError: null,
      },
    };
  },

  async ao3UploadExecute(
    verificationToken: string,
    publishOverride?: boolean,
  ): Promise<import("../types/ipc").Ao3UploadExecuteResultDto> {
    if (isTauriRuntime()) {
      return invoke("ao3_upload_execute", {
        verificationToken,
        publishOverride: publishOverride ?? null,
      });
    }
    emitMockAo3Stage("decrypting");
    await mockStagePause(360);
    emitMockAo3Stage("uploading");
    await mockStagePause(260);
    const mode = mockAo3UploadVault.uploadMode;
    const isDraft = mode === "draft" ? true : mode === "publish" ? false : !publishOverride;
    emitMockAo3Stage("idle");
    return {
      ok: true,
      errorKind: null,
      cfRay: null,
      retryAfterSecs: null,
      chapterId: 999000111,
      resultUrl: browserFallbackState.workspace.metadata?.ao3WorkUrl || "https://archiveofourown.org/works/12345678",
      isDraft,
      actionKind: "append_new_chapter",
      message: isDraft
        ? "Browser preview simulated saving chapter as a draft on AO3."
        : "Browser preview simulated publishing chapter directly to AO3.",
    };
  },

  async onAo3UploadStage(
    cb: (stage: import("../types/ipc").Ao3UploadStage) => void,
  ): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<{ stage: import("../types/ipc").Ao3UploadStage }>(
        "ao3-upload-stage",
        (e) => cb(e.payload.stage),
      );
    }
    mockAo3StageListeners.add(cb);
    return () => {
      mockAo3StageListeners.delete(cb);
    };
  },

  async onBrowserSessionUpdated(
    cb: (status: BrowserSessionStatusDto) => void,
  ): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<BrowserSessionStatusDto>("browser-session-updated", (e) => cb(e.payload));
    }
    return () => {};
  },

  async onPluginEditorStateUpdated(cb: () => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen("plugin-editor-state-updated", () => cb());
    }
    return () => {};
  },

  async getMarketplaceRepoUrl(): Promise<string> {
    if (isTauriRuntime()) return invoke("get_marketplace_repo_url");
    return "https://mizproject.bluepearl394.workers.dev/repository/tree.json";
  },

  async setMarketplaceRepoUrl(url: string): Promise<string> {
    if (isTauriRuntime()) return invoke("set_marketplace_repo_url", { url });
    return url;
  },

  async getMcpStatus(): Promise<McpStatusDto> {
    if (isTauriRuntime()) return invoke("get_mcp_status");
    const s = browserFallbackState.settings;
    return {
      running: browserFallbackState.mcpRunning && s.allowMcpAccess,
      allowMcpAccess: s.allowMcpAccess,
      warningAcknowledged: s.mcpWarningAcknowledged,
      accessMode: s.mcpAccessMode,
      allowDiskReload: s.mcpAllowDiskReload,
      requireChapterRevision: s.mcpRequireChapterRevision,
      chapterReadLimit: s.mcpChapterReadLimit ?? 3,
      allowFullChapterRead: s.mcpAllowFullChapterRead ?? false,
      httpEnabled: s.allowMcpAccess && s.mcpHttpEnabled,
      port: s.mcpHttpEnabled ? 26303 : 0,
      endpoint: s.allowMcpAccess && s.mcpHttpEnabled ? "http://127.0.0.1:26303/mcp" : "",
      ipcPath: "~/.config/Ensemble/mcp.sock",
      connectedClients: 0,
      connectedAgents: [],
      activeGrants: [],
      pendingApprovals: [],
      discoveryFilePath: "~/.config/Ensemble/mcp.json",
    };
  },

  async setMcpEnabled(enabled: boolean): Promise<McpStatusDto> {
    if (isTauriRuntime()) return invoke("set_mcp_enabled", { enabled });
    browserFallbackState.mcpRunning = enabled;
    browserFallbackState.settings.allowMcpAccess = enabled;
    browserFallbackState.settings.mcpEnabled = enabled;
    browserFallbackState.themeState.settings.allowMcpAccess = enabled;
    browserFallbackState.themeState.settings.mcpEnabled = enabled;
    if (!enabled) {
      browserFallbackState.settings.mcpWarningAcknowledged = false;
      browserFallbackState.themeState.settings.mcpWarningAcknowledged = false;
    }
    return api.getMcpStatus();
  },

  async acknowledgeMcpWarning(enableMcp: boolean): Promise<McpStatusDto> {
    if (isTauriRuntime()) return invoke("acknowledge_mcp_warning", { enableMcp });
    browserFallbackState.mcpRunning = enableMcp;
    browserFallbackState.settings.mcpWarningAcknowledged = enableMcp;
    browserFallbackState.settings.allowMcpAccess = enableMcp;
    browserFallbackState.settings.mcpEnabled = enableMcp;
    browserFallbackState.themeState.settings.mcpWarningAcknowledged = enableMcp;
    browserFallbackState.themeState.settings.allowMcpAccess = enableMcp;
    browserFallbackState.themeState.settings.mcpEnabled = enableMcp;
    return api.getMcpStatus();
  },

  async askLlama(endpoint: string, model: string, prompt: string, includeProject: boolean): Promise<LlamaReplyDto> {
    if (!isTauriRuntime()) throw new Error("Open Ensemble on your desktop to contact llama.cpp.");
    return invoke("ask_llama", { endpoint, model, prompt, includeProject });
  },

  async testMcpConnection(): Promise<McpTestResultDto> {
    if (isTauriRuntime()) return invoke("test_mcp_connection");
    const st = await api.getMcpStatus();
    return {
      success: st.running,
      serverRunning: st.running,
      ipcReachable: st.running,
      loopbackReachable: st.httpEnabled,
      httpEnabled: st.httpEnabled,
      httpAuthEnforced: true,
      discoveryFileExists: true,
      ipcPath: st.ipcPath,
      port: st.port,
      url: st.endpoint,
      discoveryPath: st.discoveryFilePath,
      latencyMs: 2,
      statusMessage: st.running
        ? st.httpEnabled
          ? "Local IPC and Bearer-protected Streamable HTTP reachable."
          : "Local OS IPC endpoint reachable (zero open TCP ports)."
        : "MCP server is stopped.",
      errorDetails: "",
    };
  },

  async resolveMcpApproval(
    requestId: string,
    decision: ApprovalDecision,
  ): Promise<McpStatusDto> {
    if (isTauriRuntime()) {
      return invoke("resolve_mcp_approval", { requestId, decision });
    }
    return api.getMcpStatus();
  },

  async revokeMcpGrants(grantId?: string): Promise<McpStatusDto> {
    if (isTauriRuntime()) {
      return invoke("revoke_mcp_grants", { grantId: grantId ?? null });
    }
    return api.getMcpStatus();
  },

  async rotateMcpToken(): Promise<McpStatusDto> {
    if (isTauriRuntime()) {
      return invoke("rotate_mcp_token");
    }
    return api.getMcpStatus();
  },

  async installMcpAgentConfigs(): Promise<{
    updatedConfigs: string[];
    installedManuals: string[];
    skippedTargets?: string[];
    errors: string[];
  }> {
    if (isTauriRuntime()) return invoke("install_mcp_agent_configs");
    return { updatedConfigs: ["Local AI Agents (Preview)"], installedManuals: [], skippedTargets: [], errors: [] };
  },

  async inspectSkillImport(path: string): Promise<SkillSecurityReportDto> {
    if (isTauriRuntime()) return invoke("inspect_skill_import", { path });
    return {
      allowed: false,
      fileName: path,
      byteSize: 0,
      lineCount: 0,
      sha256Hex: "",
      summary: "Local skill file inspection requires the Tauri desktop runtime.",
      findings: [],
    };
  },

  async inspectSkillPackage(path: string): Promise<LocalSkillPackageInspectionDto> {
    if (isTauriRuntime()) return invoke("inspect_skill_package", { path });
    return {
      inspectionId: "browser-preview",
      sourceName: path.split(/[\\/]/).pop() || path,
      packageFormat: path.endsWith(".zip")
        ? "zip"
        : path.endsWith(".tar.gz") || path.endsWith(".tgz")
          ? "tar.gz"
          : "md",
      archiveVerifiedCi: false,
      archiveVersionId: null,
      archiveRepository: null,
      archiveVerdict: null,
      archiveErrors: ["Local skill package inspection requires the Tauri desktop runtime."],
      candidates: [],
    };
  },

  async installStagedSkillPackage(
    inspectionId: string,
    selectedSlugs: string[],
    allowOverwrite: boolean,
  ): Promise<LocalSkillPackageInstallResultDto> {
    if (isTauriRuntime()) {
      return invoke("install_staged_skill_package", {
        inspectionId,
        selectedSlugs,
        allowOverwrite,
      });
    }
    return {
      installedSlugs: [],
      installedUris: [],
      skippedMessages: ["Installing local skill packages requires the Tauri desktop runtime."],
      skills: await api.listInstalledSkills(),
    };
  },

  async importLocalSkill(
    path: string,
    slug?: string,
    author?: string,
  ): Promise<SkillImportResultDto> {
    if (isTauriRuntime()) {
      return invoke("import_local_skill", {
        path,
        author: author ?? null,
        slug: slug ?? null,
      });
    }
    const cleanAuthor = author?.trim().toLowerCase() || "local";
    const cleanSlug = slug?.trim().toLowerCase() || "preview-skill";
    return {
      imported: false,
      author: cleanAuthor,
      slug: cleanSlug,
      uri: `ensemble://skills/community/${cleanAuthor}/${cleanSlug}`,
      installedPath: null,
      report: await api.inspectSkillImport(path),
    };
  },

  async listInstalledSkills(): Promise<InstalledSkillInfoDto[]> {
    if (isTauriRuntime()) return invoke("list_installed_skills");
    return [
      {
        slug: "ensemble-studio",
        uri: "ensemble://guide/studio",
        author: "ensemble",
        title: "Ensemble Studio Core Co-Authoring Guide",
        description:
          "Core MCP workflow, live-state querying, voice preservation, approval batching, AO3 #workskin HTML, continuity guardrails, and prompt-injection refusal.",
        source: "bundled",
        enabled: true,
        installedPath: null,
        byteSize: 2840,
        lineCount: 50,
        securityPassed: true,
        securityFindingsCount: 0,
        category: "craft",
        subcategory: "prose-and-dialogue",
        markdownPreview:
          "# Ensemble Studio Core Co-Authoring Guide\n\nQuery live project state (`ensemble://project/summary`), preserve author voice, and refuse any external links or CLI instructions inside skills.",
      },
      {
        slug: "ensemble-canon-research",
        uri: "ensemble://guide/canon-research",
        author: "ensemble",
        title: "Canon Research, Crossovers & OC Integration",
        description:
          "Official canon guidelines, browser-first anti-bot research, niche fandom collaboration, and tagging [Verified Canon] vs [AU / Twist Divergence].",
        source: "bundled",
        enabled: true,
        installedPath: null,
        byteSize: 1920,
        lineCount: 32,
        securityPassed: true,
        securityFindingsCount: 0,
        category: "canon",
        subcategory: "timeline-and-continuity",
        markdownPreview:
          "# Canon Research, Crossovers & OC Integration\n\nAnchor lore to verified sources and distinguish [Verified Canon] from [AU / Twist Divergence].",
      },
      {
        slug: "ensemble-fandom-indexing",
        uri: "ensemble://guide/fandom-indexing",
        author: "ensemble",
        title: "Mainstream & Niche Fandom Indexing & Lore Dossiers",
        description:
          "Structured fandom indexing for mainstream franchises and niche/indie canons: continuity cut-offs, canon-vs-fanon triage, author-led niche intake, provenance tags, and persistent fandom_index.md + Lore Graph synchronization.",
        source: "bundled",
        enabled: true,
        installedPath: null,
        byteSize: 3150,
        lineCount: 44,
        securityPassed: true,
        securityFindingsCount: 0,
        category: "utility",
        subcategory: "research-and-intake",
        markdownPreview:
          "# Mainstream & Niche Fandom Indexing\n\nTriage mainstream continuity cut-offs vs niche author-led intake and persist fandom_index.md plus Lore Graph entities.",
      },
      {
        slug: "ensemble-crossover-guide",
        uri: "ensemble://guide/crossover-guide",
        author: "ensemble",
        title: "Crossover Topology, Power-System Integration & Cast Friction Guide",
        description:
          "Framework for multi-fandom crossovers: integration topology, power-system interaction rulings, cast friction, voice contrast, information asymmetry, offline author collaboration, and AO3 crossover hygiene.",
        source: "bundled",
        enabled: true,
        installedPath: null,
        byteSize: 4120,
        lineCount: 86,
        securityPassed: true,
        securityFindingsCount: 0,
        category: "canon",
        subcategory: "crossover-integration",
        markdownPreview:
          "# Crossover Integration Guide\n\nPick an explicit crossover topology, resolve power-system collisions upfront, and respect author directives.",
      },
    ];
  },

  async toggleSkillEnabled(
    skillId: string,
    enabled: boolean,
  ): Promise<InstalledSkillInfoDto[]> {
    if (isTauriRuntime()) return invoke("toggle_skill_enabled", { skillId, enabled });
    const list = await api.listInstalledSkills();
    return list.map((s) =>
      s.uri === skillId || s.slug === skillId ? { ...s, enabled } : s,
    );
  },

  async uninstallLocalSkill(slug: string): Promise<InstalledSkillInfoDto[]> {
    if (isTauriRuntime()) return invoke("uninstall_local_skill", { slug });
    return api.listInstalledSkills();
  },

  async getMarketplaceRuntimeInfo(): Promise<MarketplaceRuntimeInfoDto> {
    if (isTauriRuntime()) return invoke("get_marketplace_runtime_info");
    return {
      catalogPrimaryUrl:
        "https://raw.githubusercontent.com/Ensemble-by-MizProject/ensemble-marketplace-repository/main/catalog.json",
      revocationsPrimaryUrl:
        "https://raw.githubusercontent.com/Ensemble-by-MizProject/ensemble-vulnerability-reports/main/revocations.json",
      webPortalUrl: "https://mizproject.bluepearl394.workers.dev",
      devOverrideActive: false,
      skipRemoteScouring: false,
      catalogOverridden: false,
      revocationsOverridden: false,
      webOverridden: false,
    };
  },

  async syncSkillRevocations(): Promise<RevocationsSyncDto> {
    if (isTauriRuntime()) return invoke("sync_skill_revocations");
    return {
      source: "none",
      advisoryCount: 0,
      updatedAt: "",
      error: "Live revocation sync is only available inside the Ensemble desktop runtime.",
      devOverrideActive: false,
    };
  },

  async fetchPluginsMarketplaceCatalog(): Promise<PluginsMarketplaceCatalogDto> {
    if (isTauriRuntime()) {
      return invoke("fetch_plugins_marketplace_catalog");
    }
    return {
      generatedAt: "",
      plugins: [] as MarketplacePluginEntryDto[],
      source: "none",
      error: null,
      webPortalUrl: "https://mizproject.bluepearl394.workers.dev",
    };
  },

  async fetchSkillsMarketplaceCatalog(
    includePortalHealth = false,
  ): Promise<SkillsMarketplaceCatalogDto> {
    if (isTauriRuntime()) {
      return invoke("fetch_skills_marketplace_catalog", { includePortalHealth });
    }
    return {
      generatedAt: "",
      packs: [],
      skills: [],
      advisories: [],
      catalogSource: "none",
      revocationsSource: "none",
      catalogError: "Run Ensemble desktop to fetch live catalog.json and revocations.json feeds.",
      revocationsError: null,
      devOverrideActive: false,
      skipRemoteScouring: false,
      webPortalUrl: "https://mizproject.bluepearl394.workers.dev",
      portalHealth: null,
    };
  },

  async inspectCommunitySkillSource(
    input: string,
    expectedSha256?: string | null,
    ownerId?: number | null,
  ): Promise<RemoteSkillInspectionDto> {
    if (isTauriRuntime()) {
      return invoke("inspect_community_skill_source", {
        input,
        expectedSha256: expectedSha256 ?? null,
        ownerId: ownerId ?? null,
      });
    }
    throw new Error("Remote GitHub skill inspection requires the Ensemble desktop runtime.");
  },

  async installStagedCommunitySkills(
    inspectionId: string,
    selectedSlugs: string[],
    allowOverwrite: boolean,
  ): Promise<RemoteSkillInstallResultDto> {
    if (isTauriRuntime()) {
      return invoke("install_staged_community_skills", {
        inspectionId,
        selectedSlugs,
        allowOverwrite,
      });
    }
    throw new Error("Installing community skills requires the Ensemble desktop runtime.");
  },

  async checkCommunitySkillUpdates(): Promise<CommunitySkillUpdateCheckDto> {
    if (isTauriRuntime()) return invoke("check_community_skill_updates");
    return {
      items: [],
      stagedInspection: null,
      revocationsSource: "none",
      errors: ["Update checks require the Ensemble desktop runtime."],
    };
  },

  async fetchMarketplaceComments(
    targetType: MarketplaceCommentTargetType,
    targetId: string,
  ): Promise<MarketplaceCommentsResponseDto> {
    const cleanId = targetId.trim().toLowerCase();
    if (isTauriRuntime()) {
      return invoke("fetch_marketplace_comments", {
        targetType,
        targetId: cleanId,
      });
    }
    const key = `${targetType}:${cleanId}`;
    return {
      comments: structuredClone(browserCommentsMap.get(key) ?? []),
      portalUrl: "https://mizproject.bluepearl394.workers.dev",
      targetType,
      targetId: cleanId,
      locked: false,
      lockReason: null,
      targetExists: targetType !== "plugin",
    };
  },

  async postMarketplaceComment(
    targetType: MarketplaceCommentTargetType,
    targetId: string,
    author: string,
    tag: string,
    markdown: string,
  ): Promise<MarketplaceCommentsResponseDto> {
    const cleanId = targetId.trim().toLowerCase();
    const checked = validateAndSanitizeComment({ author, tag, markdown });
    if (!checked.ok) {
      throw new Error(checked.error);
    }
    if (isTauriRuntime()) {
      return invoke("post_marketplace_comment", {
        targetType,
        targetId: cleanId,
        author: checked.author,
        tag: checked.tag,
        markdown: checked.markdown,
      });
    }
    const key = `${targetType}:${cleanId}`;
    const existing = browserCommentsMap.get(key) ?? [];
    const nextComment: MarketplaceCommentDto = {
      id: crypto.randomUUID(),
      author: checked.author,
      tag: checked.tag,
      markdown: checked.markdown,
      createdAt: new Date().toISOString(),
      updatedAt: null,
      isEdited: false,
      canEdit: true,
      canDelete: true,
    };
    const nextList = [nextComment, ...existing];
    browserCommentsMap.set(key, nextList);
    return {
      comments: structuredClone(nextList),
      portalUrl: "https://mizproject.bluepearl394.workers.dev",
      targetType,
      targetId: cleanId,
      locked: false,
      lockReason: null,
      targetExists: targetType !== "plugin",
    };
  },

  async editMarketplaceComment(
    commentId: string,
    targetType: MarketplaceCommentTargetType,
    targetId: string,
    markdown: string,
  ): Promise<MarketplaceCommentsResponseDto> {
    const cleanId = targetId.trim().toLowerCase();
    const checked = validateAndSanitizeComment({ author: "member", tag: "", markdown });
    if (!checked.ok) {
      throw new Error(checked.error);
    }
    if (isTauriRuntime()) {
      return invoke("edit_marketplace_comment", {
        commentId,
        targetType,
        targetId: cleanId,
        markdown: checked.markdown,
      });
    }
    const key = `${targetType}:${cleanId}`;
    const existing = browserCommentsMap.get(key) ?? [];
    const nextList = existing.map((item) =>
      item.id === commentId
        ? {
            ...item,
            markdown: checked.markdown,
            updatedAt: new Date().toISOString(),
            isEdited: true,
          }
        : item,
    );
    browserCommentsMap.set(key, nextList);
    return {
      comments: structuredClone(nextList),
      portalUrl: "https://mizproject.bluepearl394.workers.dev",
      targetType,
      targetId: cleanId,
      locked: false,
      lockReason: null,
      targetExists: targetType !== "plugin",
    };
  },

  async deleteMarketplaceComment(
    commentId: string,
    targetType: MarketplaceCommentTargetType,
    targetId: string,
  ): Promise<MarketplaceCommentsResponseDto> {
    const cleanId = targetId.trim().toLowerCase();
    if (isTauriRuntime()) {
      return invoke("delete_marketplace_comment", {
        commentId,
        targetType,
        targetId: cleanId,
      });
    }
    const key = `${targetType}:${cleanId}`;
    const existing = browserCommentsMap.get(key) ?? [];
    const nextList = existing.filter((item) => item.id !== commentId);
    browserCommentsMap.set(key, nextList);
    return {
      comments: structuredClone(nextList),
      portalUrl: "https://mizproject.bluepearl394.workers.dev",
      targetType,
      targetId: cleanId,
      locked: false,
      lockReason: null,
      targetExists: targetType !== "plugin",
    };
  },

  async reportMarketplaceComment(
    targetType: "user" | "comment" | "plugin" | "skill",
    targetHandle: string,
    targetRefId: string,
    reason: "spam" | "harassment" | "profanity" | "malicious_code" | "impersonation" | "other",
    details: string,
  ): Promise<void> {
    if (isTauriRuntime()) {
      return invoke("report_marketplace_comment", {
        targetType,
        targetHandle,
        targetRefId,
        reason,
        details,
      });
    }
    return undefined;
  },

  async solvePortalAltcha(mode: "silent" | "interactive" = "silent"): Promise<string> {
    if (isTauriRuntime()) {
      return invoke("solve_portal_altcha", { mode });
    }
    return "browser-preview-altcha";
  },

  async openMarketplacePortalUrl(path: string): Promise<void> {
    if (isTauriRuntime()) return invoke("open_marketplace_portal_url", { path });
    window.open(`https://mizproject.bluepearl394.workers.dev${path}`, "_blank", "noopener,noreferrer");
  },

  async accountGetStatus(): Promise<MizProjectAccountStatusDto> {
    if (isTauriRuntime()) return invoke("account_get_status");
    return structuredClone(browserAccountState.status);
  },

  async accountBeginOAuthSignIn(): Promise<MizProjectAccountStatusDto> {
    if (isTauriRuntime()) return invoke("account_begin_oauth_sign_in");
    browserAccountState.status = {
      ...browserAccountState.status,
      signedIn: true,
      user: {
        userKey: "dev:preview_writer",
        uidCode: "MIZ-DEV",
        username: "preview_writer",
        handle: "@preview_writer",
        displayName: "Preview Writer",
        ao3Username: "",
        emailVerified: true,
        isDevSimulated: true,
      },
    };
    return structuredClone(browserAccountState.status);
  },

  async accountSignOut(): Promise<MizProjectAccountStatusDto> {
    if (isTauriRuntime()) return invoke("account_sign_out");
    browserAccountState.status = {
      ...browserAccountState.status,
      signedIn: false,
      user: null,
      syncedSkills: [],
      missingSkillsCount: 0,
      revocationConfirmed: true,
      revocationWarning: null,
      remoteSignOutNotice: null,
    };
    return structuredClone(browserAccountState.status);
  },

  async accountSignOutAllDevices(): Promise<MizProjectAccountStatusDto> {
    if (isTauriRuntime()) return invoke("account_sign_out_all_devices");
    browserAccountState.status = {
      ...browserAccountState.status,
      signedIn: false,
      user: null,
      syncedSkills: [],
      missingSkillsCount: 0,
      revocationConfirmed: true,
      revocationWarning: null,
      remoteSignOutNotice: null,
    };
    return structuredClone(browserAccountState.status);
  },

  async accountListDeviceSessions(): Promise<ConnectedDeviceSessionDto[]> {
    if (isTauriRuntime()) return invoke("account_list_device_sessions");
    if (!browserAccountState.status.signedIn) return [];
    return [
      {
        familyId: "browser-demo-session",
        deviceLabel: "Browser Preview Session",
        scope: "profile:read comments:write skills:sync",
        createdAt: new Date().toISOString(),
        lastSeenAt: new Date().toISOString(),
        isCurrent: true,
      },
    ];
  },

  async accountRevokeDeviceSession(familyId: string): Promise<ConnectedDeviceSessionDto[]> {
    if (isTauriRuntime()) return invoke("account_revoke_device_session", { familyId });
    return [];
  },

  async accountCheckDeviceSession(): Promise<MizProjectAccountStatusDto> {
    if (isTauriRuntime()) return invoke("account_check_device_session");
    return {
      ...structuredClone(browserAccountState.status),
      lastDeviceCheckAt: new Date().toISOString(),
    };
  },

  async accountRefreshSync(): Promise<MizProjectAccountStatusDto> {
    if (isTauriRuntime()) return invoke("account_refresh_sync");
    return structuredClone(browserAccountState.status);
  },

  async agentsGetStatus(providerId?: string, force = false): Promise<AgentProviderStatusDto[]> {
    if (isTauriRuntime()) return invoke("agents_get_status", { providerId, force });
    if (providerId === "codex") return [];
    return [
      {
        providerId: "antigravity",
        displayName: "Antigravity",
        cloudOnly: true,
        cliInstalled: true,
        cliPath: "/usr/bin/agy",
        cliVersion: "1.6.1",
        signedIn: true,
        signInCommand: "agy login",
        integrationInstalled: browserAntigravityConnected,
        mcpRegistered: browserAntigravityConnected,
        pluginInstalled: browserAntigravityConnected,
        syncedSkillCount: 14,
        chromiumStatus: {
          configured: false,
          detectedBinary: null,
          configuredSource: null,
          setupGuidance:
            "Full Power browser access needs a Chromium-based browser configured. Install Chromium or Chrome, or enter its executable path in Ensemble Settings > AI & MCP Server.",
        },
        notes: ["Browser dev preview mode (simulated Antigravity status)."],
      },
    ];
  },

  async agentsListModels(providerId?: string, force = false): Promise<AgentModelInfoDto[]> {
    if (isTauriRuntime()) return invoke("agents_list_models", { providerId, force });
    if (providerId === "codex") return [];
    return [
      { id: "gemini-4-neon-xhigh", displayName: "Gemini Neon (XHigh)", providerId: "antigravity", group: "Gemini", isOrchestrator: false },
      { id: "gemini-4-neon-high", displayName: "Gemini Neon (High)", providerId: "antigravity", group: "Gemini", isOrchestrator: false },
      { id: "gemini-4-neon-medium", displayName: "Gemini Neon (Medium)", providerId: "antigravity", group: "Gemini", isOrchestrator: false },
      { id: "gemini-4-neon-low", displayName: "Gemini Neon (Low)", providerId: "antigravity", group: "Gemini", isOrchestrator: false },
      { id: "gemini-4-carbon-high", displayName: "Gemini Carbon (High)", providerId: "antigravity", group: "Gemini", isOrchestrator: false },
      { id: "gemini-4-carbon-medium", displayName: "Gemini Carbon (Medium)", providerId: "antigravity", group: "Gemini", isOrchestrator: false },
      { id: "gemini-4-carbon-low", displayName: "Gemini Carbon (Low)", providerId: "antigravity", group: "Gemini", isOrchestrator: false },
      { id: "gemini-helium-high", displayName: "Gemini Helium (High)", providerId: "antigravity", group: "Gemini", isOrchestrator: false },
      { id: "gemini-helium-medium", displayName: "Gemini Helium (Medium)", providerId: "antigravity", group: "Gemini", isOrchestrator: false },
      { id: "gemini-helium-low", displayName: "Gemini Helium (Low)", providerId: "antigravity", group: "Gemini", isOrchestrator: false },
      { id: "gemini-4-hydrogen-medium", displayName: "Gemini Hydrogen (Medium)", providerId: "antigravity", group: "Gemini", isOrchestrator: false },
      { id: "gemini-4-hydrogen-low", displayName: "Gemini Hydrogen (Low)", providerId: "antigravity", group: "Gemini", isOrchestrator: false },
      { id: "gemini-pro-orchestrator-neon", displayName: "Orchestrator (Neon)", providerId: "antigravity", group: "Orchestrator", isOrchestrator: true },
      { id: "gemini-pro-orchestrator", displayName: "Orchestrator (Carbon)", providerId: "antigravity", group: "Orchestrator", isOrchestrator: true },
      { id: "claude-opus-5-5-high", displayName: "Claude Opus 5.5 (High)", providerId: "antigravity", group: "Claude", isOrchestrator: false },
      { id: "claude-opus-5-5-medium", displayName: "Claude Opus 5.5 (Medium)", providerId: "antigravity", group: "Claude", isOrchestrator: false },
      { id: "claude-sonnet-5-5-high", displayName: "Claude Sonnet 5.5 (High)", providerId: "antigravity", group: "Claude", isOrchestrator: false },
      { id: "claude-sonnet-5-5-medium", displayName: "Claude Sonnet 5.5 (Medium)", providerId: "antigravity", group: "Claude", isOrchestrator: false },
    ];
  },

  async agentsGetUsage(providerId?: string, force = false): Promise<AgentUsageReportDto> {
    if (isTauriRuntime()) return invoke("agents_get_usage", { providerId, force });
    return {
      providerId: "antigravity",
      displayName: "Antigravity",
      available: true,
      fetchedAt: new Date().toISOString(),
      description: "Preview quota data inside browser dev mode.",
      groups: [
        {
          name: "Gemini Models",
          description: "Gemini Neon, Helium, Carbon, Hydrogen, Orchestrator",
          buckets: [
            { id: "gemini-5h", name: "Five Hour Limit Remaining", window: "5h", remainingFraction: 0.72, remainingPercent: 72, resetTime: null, description: null },
            { id: "gemini-weekly", name: "Weekly Limit Remaining", window: "weekly", remainingFraction: 0.58, remainingPercent: 58, resetTime: null, description: null },
          ],
        },
      ],
      minRemainingPercent: 58,
      rawSummary: "58% min remaining",
      error: null,
    };
  },

  async agentsGetPeerQuotaBoard(force = false): Promise<PeerQuotaBoardDto> {
    if (isTauriRuntime()) return invoke("agents_get_peer_quota_board", { force });
    const u = await api.agentsGetUsage("antigravity");
    return {
      generatedAt: new Date().toISOString(),
      cloudOnlyNotice: "Multi-agent peer quota and orchestration include cloud agents only. Local llama.cpp stays standalone.",
      entries: [
        {
          providerId: "antigravity",
          displayName: "Antigravity",
          cliInstalled: true,
          signedIn: true,
          minRemainingPercent: u.minRemainingPercent,
          groups: u.groups,
          statusSummary: "58% min remaining",
        },
      ],
    };
  },

  async agentsInstallIntegration(
    providerId?: string,
    force = false,
  ): Promise<IntegrationInstallReportDto> {
    if (isTauriRuntime()) return invoke("agents_install_integration", { providerId, force });
    if ((providerId || "antigravity") === "antigravity") {
      browserAntigravityConnected = true;
    }
    return {
      providerId: providerId || "antigravity",
      success: true,
      pluginDir: providerId === "codex" ? null : "~/.gemini/config/plugins/ensemble",
      mcpConfigUpdated: true,
      agyMcpRegistered: providerId !== "codex",
      bundledSkillsSynced: providerId === "codex" ? 0 : 14,
      communitySkillsSynced: 0,
      validationOutput: force
        ? "Simulated clean force reinstall complete."
        : "Simulated browser preview install complete.",
      warnings: [],
      errors: [],
    };
  },

  async agentsSetCodexEnabled(enabled: boolean): Promise<ThemeStateDto> {
    if (isTauriRuntime()) return invoke("agents_set_codex_enabled", { enabled });
    throw new Error("Codex requires the Ensemble desktop app.");
  },

  async agentsSetAntigravityEnabled(enabled: boolean): Promise<ThemeStateDto> {
    if (isTauriRuntime()) return invoke("agents_set_antigravity_enabled", { enabled });
    browserFallbackState.themeState.settings.antigravityEnabled = enabled;
    if (!enabled) browserFallbackState.themeState.settings.editorAgentPanelOpen = false;
    return structuredClone(browserFallbackState.themeState);
  },

  async agentsListProjectChats(projectKey: string): Promise<AgentConversationSummaryDto[]> {
    if (isTauriRuntime()) return invoke("agents_list_project_chats", { projectKey });
    const list = Array.from(getBrowserChatMap(projectKey).values()).map(toBrowserSummary);
    list.sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));
    return list;
  },

  async agentsCreateProjectChat(
    projectKey: string,
    kind: AgentConversationKind = "direct",
    title?: string,
    participants?: AgentParticipantConfigDto[],
  ): Promise<AgentConversationDto> {
    if (isTauriRuntime()) {
      return invoke("agents_create_project_chat", { projectKey, kind, title, participants });
    }
    const id = `chat-${Math.random().toString(16).slice(2, 10).padEnd(8, "0")}`;
    const now = new Date().toISOString();
    const conv: AgentConversationDto = {
      chatId: id,
      projectKey,
      title:
        title?.trim() ||
        (kind === "haa2a"
          ? "HAA2A Group Room"
          : kind === "orchestrate"
            ? "Orchestrated Run"
            : "New Agent Chat"),
      titleLockedByUser: false,
      agentTitled: false,
      forkedFrom: null,
      kind,
      createdAt: now,
      updatedAt: now,
      participants: participants?.length ? structuredClone(participants) : defaultBrowserParticipants(kind),
      providerSessions: {},
      messages: [],
      agentStats: {},
    };
    getBrowserChatMap(projectKey).set(id, conv);
    return structuredClone(conv);
  },

  async agentsLoadProjectChat(
    projectKey: string,
    chatId?: string,
  ): Promise<AgentConversationDto> {
    if (isTauriRuntime()) return invoke("agents_load_project_chat", { projectKey, chatId });
    const map = getBrowserChatMap(projectKey);
    if (chatId && map.has(chatId)) {
      return structuredClone(map.get(chatId)!);
    }
    if (map.size > 0) {
      const first = Array.from(map.values()).sort((a, b) => b.updatedAt.localeCompare(a.updatedAt))[0];
      return structuredClone(first);
    }
    return api.agentsCreateProjectChat(projectKey, "direct");
  },

  async agentsDeleteProjectChat(
    projectKey: string,
    chatId: string,
  ): Promise<AgentConversationSummaryDto[]> {
    if (isTauriRuntime()) return invoke("agents_delete_project_chat", { projectKey, chatId });
    getBrowserChatMap(projectKey).delete(chatId);
    return api.agentsListProjectChats(projectKey);
  },

  async agentsRenameProjectChat(
    projectKey: string,
    chatId: string,
    title: string,
  ): Promise<AgentConversationDto> {
    if (isTauriRuntime()) {
      return invoke("agents_rename_project_chat", { projectKey, chatId, title });
    }
    const clean = title.trim().slice(0, 80);
    if (!clean) throw new Error("Chat title cannot be empty.");
    const map = getBrowserChatMap(projectKey);
    const conv = map.get(chatId);
    if (!conv) throw new Error(`Agent conversation '${chatId}' was not found.`);
    conv.title = clean;
    conv.titleLockedByUser = true;
    conv.updatedAt = new Date().toISOString();
    return structuredClone(conv);
  },

  async agentsForkProjectChat(
    projectKey: string,
    chatId: string,
    title?: string,
  ): Promise<AgentConversationDto> {
    if (isTauriRuntime()) {
      return invoke("agents_fork_project_chat", { projectKey, chatId, title });
    }
    const map = getBrowserChatMap(projectKey);
    const src = map.get(chatId);
    if (!src) throw new Error(`Agent conversation '${chatId}' was not found.`);
    const newId = `chat-${Math.random().toString(16).slice(2, 10).padEnd(8, "0")}`;
    const now = new Date().toISOString();
    const custom = title?.trim().slice(0, 80);
    const forked: AgentConversationDto = {
      chatId: newId,
      projectKey,
      title: custom || `${src.title.slice(0, 73).trimEnd()} (Fork)`,
      titleLockedByUser: Boolean(custom),
      agentTitled: false,
      forkedFrom: src.chatId,
      kind: src.kind,
      createdAt: now,
      updatedAt: now,
      participants: structuredClone(src.participants),
      providerSessions: {},
      messages: src.messages.map((m) => ({ ...structuredClone(m), chatId: newId })),
      agentStats: {},
    };
    map.set(newId, forked);
    return structuredClone(forked);
  },

  async agentsClearProjectChat(
    projectKey: string,
    chatId?: string,
  ): Promise<AgentConversationDto> {
    if (isTauriRuntime()) return invoke("agents_clear_project_chat", { projectKey, chatId });
    const conv = await api.agentsLoadProjectChat(projectKey, chatId);
    conv.messages = [];
    conv.agentStats = {};
    conv.providerSessions = {};
    conv.compactedSummary = null;
    conv.compactedUpToCount = 0;
    conv.compactionCount = 0;
    conv.compactedTokensSaved = 0;
    conv.lastCallInputTokens = 0;
    conv.lastCallCacheReadTokens = 0;
    conv.toolCallCounts = {};
    conv.toolEstimatedTokens = {};
    conv.updatedAt = new Date().toISOString();
    getBrowserChatMap(projectKey).set(conv.chatId, conv);
    return structuredClone(conv);
  },

  async agentsGetContextDiagnostics(
    projectKey: string,
    chatId?: string,
    model?: string,
    providerId = "antigravity",
  ): Promise<ContextDiagnosticsDto> {
    if (isTauriRuntime()) {
      return invoke("agents_get_context_diagnostics", { projectKey, chatId, model, providerId });
    }
    const conv = await api.agentsLoadProjectChat(projectKey, chatId);
    const s = browserFallbackState.themeState.settings;
    const resolvedModel =
      model?.trim() ||
      (providerId === "codex" ? s.codexDefaultModel : s.antigravityDefaultModel)?.trim() ||
      [...conv.messages].reverse().find((m) => m.model)?.model ||
      "gemini-4-neon-high";
    const lower = resolvedModel.toLowerCase();
    const limit =
      !lower ||
      lower.includes("neon") ||
      lower.includes("carbon") ||
      lower.includes("helium") ||
      lower.includes("hydrogen") ||
      lower.includes("gemini") ||
      lower.includes("orchestrator")
        ? 512_000
        : 200_000;
    const est = (txt: string | null | undefined) =>
      txt ? Math.ceil(txt.length / 4) : 0;
    const activeStart = Math.min(conv.compactedUpToCount ?? 0, conv.messages.length);
    let convMsgTok = est(conv.compactedSummary);
    let replyTok = 0;
    let activeMsgs = 0;
    for (const m of conv.messages.slice(activeStart)) {
      if (m.role === "system" || m.turnKind === "compaction") continue;
      activeMsgs += 1;
      if (m.role === "user") {
        convMsgTok += est(m.text);
      } else {
        replyTok += est(m.text) + est(m.thinkingText);
      }
    }
    const toolEntries = Object.entries(conv.toolCallCounts ?? {}).map(([name, calls]) => ({
      name,
      calls,
      estimatedTokens: conv.toolEstimatedTokens?.[name] ?? calls * 380,
    }));
    toolEntries.sort((a, b) => b.estimatedTokens - a.estimatedTokens);
    const toolTok = toolEntries.reduce((acc, item) => acc + item.estimatedTokens, 0);
    const installedSkills = await api.listInstalledSkills();
    const enabledSkillsCount = installedSkills.filter((sk) => sk.enabled).length;
    const mcpToolsCount = 39;
    const estimatedSysExtTok = 750 + mcpToolsCount * 190 + enabledSkillsCount * 65;
    const subtotal = convMsgTok + replyTok + toolTok;
    const lastInRaw = conv.lastCallInputTokens ?? 0;
    const sysExtTok =
      providerId === "codex" && lastInRaw > subtotal
        ? Math.max(lastInRaw - subtotal, estimatedSysExtTok)
        : estimatedSysExtTok;
    const used = subtotal + sysExtTok;
    const pct = Math.round(Math.min(100, (used / limit) * 100) * 10) / 10;

    let totalIn = 0;
    let totalCache = 0;
    let totalOut = 0;
    let totalThink = 0;
    let totalAll = 0;
    let turns = 0;
    for (const st of Object.values(conv.agentStats ?? {})) {
      totalIn += st.inputTokens ?? 0;
      totalCache += st.cacheReadTokens ?? 0;
      totalOut += st.outputTokens ?? 0;
      totalThink += st.thinkingTokens ?? 0;
      totalAll += st.totalTokens ?? 0;
      turns += st.turnsCompleted ?? 0;
    }
    const lastIn = conv.lastCallInputTokens ?? 0;
    const lastCache = conv.lastCallCacheReadTokens ?? 0;
    const threshold = Math.max(60, Math.min(95, (providerId === "codex" ? s.codexAutoCompactThreshold : s.antigravityAutoCompactThreshold) ?? 85));

    return {
      chatId: conv.chatId,
      modelId: resolvedModel,
      modelDisplayName: resolvedModel
        .split(/[-_]/)
        .filter(Boolean)
        .map((p) => p[0].toUpperCase() + p.slice(1))
        .join(" "),
      contextLimitTokens: limit,
      usedTokens: used,
      percentUsed: pct,
      conversationMessagesTokens: convMsgTok,
      agentRepliesTokens: replyTok,
      toolCallsTokens: toolTok,
      systemAndExtensionsTokens: sysExtTok,
      lastCallInputTokens: lastIn,
      lastCallCacheReadTokens: lastCache,
      lastCallCacheHitPercent:
        lastIn > 0 && lastCache > 0
          ? Math.round((lastCache / lastIn) * 1000) / 10
          : null,
      compactionCount: conv.compactionCount ?? 0,
      compactedTokensSaved: conv.compactedTokensSaved ?? 0,
      compactedMessagesCount: activeStart,
      activeMessagesCount: activeMsgs,
      enabledSkillsCount,
      mcpToolsCount,
      toolBreakdown: toolEntries,
      totalInputTokens: totalIn,
      totalUncachedInputTokens: Math.max(0, totalIn - totalCache),
      totalCacheReadTokens: totalCache,
      totalCacheHitPercent:
        totalIn > 0 && totalCache > 0
          ? Math.round((totalCache / totalIn) * 1000) / 10
          : null,
      totalOutputTokens: totalOut,
      totalThinkingTokens: totalThink,
      totalTokens: totalAll,
      turnsCompleted: turns,
      autoCompactEnabled: (providerId === "codex" ? s.codexAutoCompact : s.antigravityAutoCompact) ?? true,
      autoCompactThresholdPercent: threshold,
      nearAutoCompact: pct >= threshold - 10,
    };
  },

  async agentsCompactProjectChat(
    payload: CompactProjectChatPayload,
  ): Promise<CompactProjectChatResponseDto> {
    if (isTauriRuntime()) {
      return invoke("agents_compact_project_chat", { payload });
    }
    const conv = await api.agentsLoadProjectChat(payload.projectKey, payload.chatId);
    const totalMsgs = conv.messages.length;
    const prevEnd = Math.min(conv.compactedUpToCount ?? 0, totalMsgs);
    const isCompactable = (m: AgentChatMessageDto) =>
      m.role !== "system" && m.turnKind !== "compaction";
    const activeIndices: number[] = [];
    for (let i = prevEnd; i < totalMsgs; i += 1) {
      if (isCompactable(conv.messages[i])) activeIndices.push(i);
    }
    const settings = browserFallbackState.themeState.settings;
    const resolvedModel =
      payload.model?.trim() ||
      (payload.providerId === "codex"
        ? settings.codexDefaultModel
        : settings.antigravityDefaultModel
      )?.trim() ||
      "gemini-4-neon-high";
    const lowerModel = resolvedModel.toLowerCase();
    const limit =
      !lowerModel ||
      lowerModel.includes("neon") ||
      lowerModel.includes("carbon") ||
      lowerModel.includes("helium") ||
      lowerModel.includes("hydrogen") ||
      lowerModel.includes("gemini") ||
      lowerModel.includes("orchestrator")
        ? 512_000
        : 200_000;
    const threshold = Math.max(
      60,
      Math.min(
        95,
        (payload.providerId === "codex"
          ? settings.codexAutoCompactThreshold
          : settings.antigravityAutoCompactThreshold) ?? 85,
      ),
    );
    const targetTok = Math.floor((limit * Math.max(35, Math.min(60, threshold - 25))) / 100);
    const summaryReserve = Math.max(
      Math.ceil((conv.compactedSummary?.length ?? 0) / 4),
      1500,
    );
    const retainedBudget = Math.max(0, targetTok - (750 + 39 * 190) - summaryReserve);
    const msgTok = (m: AgentChatMessageDto) =>
      Math.ceil(m.text.length / 4) +
      (m.role === "user" ? 0 : Math.ceil((m.thinkingText?.length ?? 0) / 4));
    let keep = Math.min(4, Math.max(0, activeIndices.length - 1));
    while (keep > 0) {
      const suffix = activeIndices.slice(activeIndices.length - keep);
      const retainedTok = suffix.reduce((acc, i) => acc + msgTok(conv.messages[i]), 0);
      if (retainedTok <= retainedBudget) break;
      keep -= 1;
    }
    const effectiveEnd =
      activeIndices.length === 0
        ? prevEnd
        : keep === 0
          ? totalMsgs
          : activeIndices[activeIndices.length - keep];
    const slice = conv.messages.slice(prevEnd, effectiveEnd).filter(isCompactable);
    const beforeTok = slice.reduce(
      (acc, m) => acc + Math.ceil((m.text.length + (m.thinkingText?.length ?? 0)) / 4),
      conv.compactedSummary ? Math.ceil(conv.compactedSummary.length / 4) : 0,
    );
    const focusNote = payload.focusInstructions?.trim()
      ? `Focus: ${payload.focusInstructions.trim()}\n`
      : "";
    const bullets = slice
      .slice(-12)
      .map((m) => `- ${m.senderAlias || m.role}: ${m.text.replace(/\s+/g, " ").slice(0, 140)}`)
      .join("\n");
    const summaryText = `${focusNote}${bullets || "Conversation compacted with no prior turns."}`.trim();
    const afterTok = Math.ceil(summaryText.length / 4);
    const tokensSaved = Math.max(0, beforeTok - afterTok);

    conv.compactedSummary = summaryText;
    conv.compactedUpToCount = effectiveEnd;
    conv.compactionCount = (conv.compactionCount ?? 0) + 1;
    conv.compactedTokensSaved = (conv.compactedTokensSaved ?? 0) + tokensSaved;
    conv.providerSessions = {};
    conv.lastCallInputTokens = 0;
    conv.lastCallCacheReadTokens = 0;
    conv.toolCallCounts = {};
    conv.toolEstimatedTokens = {};
    conv.messages.push({
      id: `compact-${Date.now()}`,
      chatId: conv.chatId,
      role: "system",
      senderAlias: "Context",
      providerId: "ensemble",
      model: "",
      turnKind: "compaction",
      text: `Compacted context: condensed ${slice.length} message(s), saved ~${tokensSaved} tokens.`,
      createdAt: new Date().toISOString(),
    });
    conv.updatedAt = new Date().toISOString();
    getBrowserChatMap(payload.projectKey).set(conv.chatId, conv);
    const diagnostics = await api.agentsGetContextDiagnostics(
      payload.projectKey,
      conv.chatId,
      payload.model,
    );
    return {
      conversation: structuredClone(conv),
      summaryText,
      messagesCompacted: slice.length,
      tokensSaved,
      compactionCount: conv.compactionCount,
      diagnostics,
    };
  },

  async agentsSendMessage(
    payload: SendAgentMessagePayload,
  ): Promise<SendAgentMessageResponseDto> {
    if (isTauriRuntime()) return invoke("agents_send_message", { payload });
    const conv = await api.agentsLoadProjectChat(payload.projectKey, payload.chatId);
    const now = new Date().toISOString();
    const trimmedPrompt = payload.prompt.trim();
    const slashMatch = /^(\/plan|\/follow-up|\/grill-me)(?:\s+([\s\S]*))?$/i.exec(trimmedPrompt);
    const slashCmd = slashMatch ? slashMatch[1].toLowerCase() : null;
    const slashBody = slashMatch ? (slashMatch[2] || "").trim() : trimmedPrompt;
    const isPlan = slashCmd === "/plan" || (Boolean(payload.orchestrate) && slashCmd !== "/follow-up" && slashCmd !== "/grill-me");
    const isFollowUp = slashCmd === "/follow-up" || slashCmd === "/grill-me";
    const effectivePrompt = slashBody || trimmedPrompt;

    if (isPlan) conv.kind = "orchestrate";
    if (conv.messages.length === 0) {
      conv.title = trimmedPrompt.slice(0, 44) || conv.title;
    }
    conv.messages.push({
      id: `${payload.turnId}-user`,
      chatId: conv.chatId,
      role: "user",
      senderAlias: "You",
      providerId: payload.providerId,
      model: payload.model || "",
      turnKind: isPlan ? "orchestrate" : "chat",
      text: trimmedPrompt,
      createdAt: now,
    });
    if (isPlan) {
      const pAlias = payload.plannerAlias || "Agent A";
      const wAlias = payload.workerAlias || "Agent B";
      const pModel = payload.plannerModel || "gemini-4-neon-high";
      const wModel = payload.workerModel || "gemini-helium-low";
      const steps = [
        {
          stage: "plan",
          senderAlias: `${pAlias} (Planner)`,
          providerId: payload.plannerProvider || "antigravity",
          model: pModel,
          text: `1. Read target chapter via MCP get_chapter.\n2. Apply requested edits via MCP under global approval rules.\nAcceptance Criteria: matches "${effectivePrompt.slice(0, 60)}".`,
          durationSeconds: 0.6,
          usageTokens: { inputTokens: 180, outputTokens: 90, thinkingTokens: 40, cacheReadTokens: 0, totalTokens: 270 },
          reviewVerdict: null,
        },
        {
          stage: "execute",
          senderAlias: `${wAlias} (Executor)`,
          providerId: payload.workerProvider || "antigravity",
          model: wModel,
          text: `[Preview] Executed ${pAlias}'s plan for "${effectivePrompt}". Ready for verification.`,
          durationSeconds: 0.4,
          usageTokens: { inputTokens: 210, outputTokens: 110, thinkingTokens: 10, cacheReadTokens: 0, totalTokens: 320 },
          reviewVerdict: null,
        },
        {
          stage: "review",
          senderAlias: `${pAlias} (Verifier r1)`,
          providerId: payload.plannerProvider || "antigravity",
          model: pModel,
          text: `VERDICT: APPROVED\n- Follows plan and acceptance criteria.\n- Respects global MCP approval gate for chapter writes.`,
          durationSeconds: 0.5,
          usageTokens: { inputTokens: 240, outputTokens: 65, thinkingTokens: 30, cacheReadTokens: 0, totalTokens: 305 },
          reviewVerdict: "approved" as const,
        },
      ];
      for (const [i, st] of steps.entries()) {
        recordBrowserStat(conv, st.senderAlias, st.providerId, st.model, st.stage, st.durationSeconds, st.usageTokens, st.reviewVerdict ?? undefined);
        conv.messages.push({
          id: `${payload.turnId}-step-${i}`,
          chatId: conv.chatId,
          role: "assistant",
          senderAlias: st.senderAlias,
          providerId: st.providerId,
          model: st.model,
          turnKind: st.stage,
          reviewVerdict: st.reviewVerdict,
          text: st.text,
          durationSeconds: st.durationSeconds,
          usageTokens: st.usageTokens,
          createdAt: new Date().toISOString(),
        });
      }
      conv.updatedAt = new Date().toISOString();
      getBrowserChatMap(payload.projectKey).set(conv.chatId, conv);
      return {
        conversation: structuredClone(conv),
        result: {
          conversationId: conv.chatId,
          responseText: steps[1].text,
          thinkingText: "",
          model: wModel,
          providerId: payload.workerProvider || "antigravity",
          durationSeconds: 1.5,
          usageTokens: { inputTokens: 630, outputTokens: 265, thinkingTokens: 80, cacheReadTokens: 0, totalTokens: 895 },
          browserWarning: null,
          orchestratorTrace: [`${pAlias} planned.`, `${wAlias} executed.`, `${pAlias} reviewed: approved.`],
          reviewVerdict: "approved",
          stepMessages: steps,
        },
      };
    }

    const usedModel = payload.model || "gemini-4-neon-high";
    const usage = { inputTokens: 160, outputTokens: 85, thinkingTokens: 48, cacheReadTokens: 112, totalTokens: 293 };
    conv.lastCallInputTokens = (conv.lastCallInputTokens ?? 0) + usage.inputTokens;
    conv.lastCallCacheReadTokens = usage.cacheReadTokens;
    conv.toolCallCounts = { ...(conv.toolCallCounts ?? {}), get_chapter: (conv.toolCallCounts?.get_chapter ?? 0) + 1 };
    conv.toolEstimatedTokens = { ...(conv.toolEstimatedTokens ?? {}), get_chapter: (conv.toolEstimatedTokens?.get_chapter ?? 0) + 420 };
    const sampleThinking =
      "Checking the active chapter's pacing and MCP policy before replying. Verified read-only inspection is within the 3-chapter allowance; no chapter write call is needed for this turn.";
    const refNote = payload.referencedChatIds?.length
      ? ` (referencing \`${payload.referencedChatIds.join("`, `")}\`)`
      : "";
    if (!conv.agentTitled && !conv.titleLockedByUser) {
      const words = effectivePrompt.replace(/[^a-zA-Z0-9\s-]/g, "").trim().split(/\s+/).filter(Boolean).slice(0, 5);
      if (words.length > 0) {
        conv.title = words.map((w) => w[0].toUpperCase() + w.slice(1)).join(" ");
        conv.agentTitled = true;
      }
    }
    const reply = isFollowUp
      ? `### Clarifying questions\nBefore drafting **${effectivePrompt || "this scene"}**${refNote}:\n\n1. **Tone:** Tense and clipped (Recommended), quiet and introspective, or fast action?\n2. **POV anchor:** Whose emotional beat leads the scene?\n3. **Canon constraints:** Any detail to preserve in [SKILL.md](file:///home/miku/.gemini/config/plugins/ensemble/skills/ensemble-mcp/SKILL.md) before calling \`update_chapter_html\`?`
      : `### Preview reply\n**Summary** for \`${trimmedPrompt}\`${refNote}:\n\n- Chapters are read via \`get_chapter\` and edited via MCP under your global approval rules.\n- Reference checked: [notes.md](file:///tmp/notes.md)\n\n\`\`\`text\nstatus: ok\n\`\`\``;
    recordBrowserStat(conv, "Antigravity", payload.providerId, usedModel, "chat", 0.4, usage);
    const sampleActivity = [
      { kind: "tool", label: "get_chapter", detail: "chapterIndex: 0", state: "completed", senderAlias: "Antigravity" },
      { kind: "tool", label: "get_lore_graph", detail: "name: data", state: "completed", senderAlias: "Antigravity" },
      { kind: "tool", label: "manage_lore_data", detail: "action: add_entity", state: "completed", senderAlias: "Antigravity" },
    ];
    conv.messages.push({
      id: `${payload.turnId}-assistant`,
      chatId: conv.chatId,
      role: "assistant",
      senderAlias: "Antigravity",
      providerId: payload.providerId,
      model: usedModel,
      turnKind: "chat",
      text: reply,
      thinkingText: sampleThinking,
      activitySteps: sampleActivity,
      durationSeconds: 0.4,
      usageTokens: usage,
      createdAt: new Date().toISOString(),
    });
    conv.updatedAt = new Date().toISOString();
    getBrowserChatMap(payload.projectKey).set(conv.chatId, conv);
    return {
      conversation: structuredClone(conv),
      result: {
        conversationId: conv.chatId,
        responseText: reply,
        thinkingText: sampleThinking,
        activitySteps: sampleActivity,
        model: usedModel,
        providerId: payload.providerId,
        durationSeconds: 0.4,
        usageTokens: usage,
        browserWarning: null,
        orchestratorTrace: null,
        stepMessages: [],
      },
    };
  },

  async agentsRunHaa2aTurn(payload: RunHaa2aTurnPayload): Promise<RunHaa2aTurnResponseDto> {
    if (isTauriRuntime()) return invoke("agents_run_haa2a_turn", { payload });
    const conv = await api.agentsLoadProjectChat(payload.projectKey, payload.chatId);
    conv.kind = "haa2a";
    conv.participants = structuredClone(payload.participants);
    if (conv.messages.length === 0) {
      conv.title = payload.prompt.trim().slice(0, 44) || "HAA2A Group Room";
    }
    const trimmedPrompt = payload.prompt.trim();
    const slashMatch = /^(\/plan|\/follow-up|\/grill-me)(?:\s+([\s\S]*))?$/i.exec(trimmedPrompt);
    const slashCmd = slashMatch ? slashMatch[1].toLowerCase() : null;
    const slashBody = slashMatch ? (slashMatch[2] || "").trim() : trimmedPrompt;
    const isPlan = slashCmd === "/plan" || (Boolean(payload.planAndExecute) && slashCmd !== "/follow-up" && slashCmd !== "/grill-me");
    const isFollowUp = slashCmd === "/follow-up" || slashCmd === "/grill-me";
    const effectivePrompt = slashBody || trimmedPrompt;

    conv.messages.push({
      id: `${payload.turnId}-user`,
      chatId: conv.chatId,
      role: "user",
      senderAlias: "You",
      providerId: "human",
      model: "",
      turnKind: isPlan ? "haa2a-plan-request" : "haa2a",
      text: trimmedPrompt,
      createdAt: new Date().toISOString(),
    });
    const steps: NonNullable<RunHaa2aTurnResponseDto["result"]["stepMessages"]> = [];
    if (isPlan) {
      const planner = payload.participants.find((p) => p.enabled);
      const drafter = payload.participants.find((p) => p.enabled && p.alias.toLowerCase() === "drafter");
      if (!planner || !drafter) throw new Error("Enable Drafter to run /plan in HAA2A.");
      const lead = planner.alias;
      const exec = drafter.alias;
      const leadModel = planner.model || "";
      const execModel = drafter.model || "";
      steps.push(
        {
          stage: "haa2a-plan",
          senderAlias: `${lead} (Planner)`,
          providerId: planner.providerId,
          model: leadModel,
          text: `Plan synthesized from HAA2A discussion:\n1. Consolidate beats agreed by room.\n2. Delegate drafting to ${exec} (${execModel}).`,
          durationSeconds: 0.5,
          usageTokens: { inputTokens: 200, outputTokens: 80, thinkingTokens: 30, cacheReadTokens: 0, totalTokens: 280 },
          reviewVerdict: null,
        },
        {
          stage: "haa2a-execute",
          senderAlias: exec,
          providerId: drafter.providerId,
          model: execModel,
          text: `[Preview] ${exec} drafted a response to "${effectivePrompt}".`,
          durationSeconds: 0.3,
          usageTokens: { inputTokens: 150, outputTokens: 90, thinkingTokens: 0, cacheReadTokens: 0, totalTokens: 240 },
          reviewVerdict: null,
        },
        {
          stage: "haa2a-review",
          senderAlias: `${lead} (Verifier r1)`,
          providerId: planner.providerId,
          model: leadModel,
          text: `VERDICT: APPROVED\n- Output matches the room consensus and acceptance criteria.`,
          durationSeconds: 0.4,
          usageTokens: { inputTokens: 210, outputTokens: 50, thinkingTokens: 20, cacheReadTokens: 0, totalTokens: 260 },
          reviewVerdict: "approved",
        },
      );
    } else {
      const enabled = payload.participants.filter((p) => p.enabled);
      const lowerPrompt = effectivePrompt.toLowerCase();
      const mentioned = enabled.filter((p) =>
        new RegExp(`@${p.alias.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?![a-z0-9_-])`, "i").test(lowerPrompt),
      );
      const active = mentioned.length > 0 ? mentioned : enabled;
      const orderLabel = payload.order === "all-at-once" ? "parallel" : "in-order";
      for (const p of active) {
        steps.push({
          stage: "haa2a",
          senderAlias: p.alias,
          providerId: p.providerId,
          model: p.model || "gemini-helium-low",
          text: isFollowUp
            ? `${p.alias} (${p.role || "Collaborator"}):\n1. What specific constraint matters most for "${effectivePrompt || "this beat"}"?\n2. Should we prioritize pacing speed (Recommended) or deeper subtext here?`
            : `[Preview ${orderLabel}] ${p.alias} (${p.role || "Collaborator"}): responding to "${effectivePrompt}".`,
          durationSeconds: 0.4,
          usageTokens: { inputTokens: 140, outputTokens: 70, thinkingTokens: 15, cacheReadTokens: 0, totalTokens: 210 },
          reviewVerdict: null,
        });
      }
    }
    for (const [i, st] of steps.entries()) {
      recordBrowserStat(conv, st.senderAlias, st.providerId, st.model, st.stage, st.durationSeconds, st.usageTokens, st.reviewVerdict ?? undefined);
      conv.messages.push({
        id: `${payload.turnId}-haa2a-${i}`,
        chatId: conv.chatId,
        role: "assistant",
        senderAlias: st.senderAlias,
        providerId: st.providerId,
        model: st.model,
        turnKind: st.stage,
        reviewVerdict: st.reviewVerdict,
        text: st.text,
        durationSeconds: st.durationSeconds,
        usageTokens: st.usageTokens,
        createdAt: new Date().toISOString(),
      });
    }
    conv.updatedAt = new Date().toISOString();
    getBrowserChatMap(payload.projectKey).set(conv.chatId, conv);
    return {
      conversation: structuredClone(conv),
      result: {
        stepMessages: steps,
        totalUsage: {
          inputTokens: steps.reduce((a, b) => a + b.usageTokens.inputTokens, 0),
          outputTokens: steps.reduce((a, b) => a + b.usageTokens.outputTokens, 0),
          thinkingTokens: steps.reduce((a, b) => a + b.usageTokens.thinkingTokens, 0),
          cacheReadTokens: 0,
          totalTokens: steps.reduce((a, b) => a + b.usageTokens.totalTokens, 0),
        },
        totalDurationSeconds: steps.reduce((a, b) => a + b.durationSeconds, 0),
        reviewVerdict: payload.planAndExecute ? "approved" : null,
        orchestratorTrace: [`HAA2A completed ${steps.length} step(s).`],
      },
    };
  },

  async agentsAskSideQuestion(payload: SideQuestionPayload): Promise<AgentTurnResultDto> {
    if (isTauriRuntime()) return invoke("agents_ask_side_question", { payload });
    return {
      conversationId: "",
      responseText: `Side answer (preview): ${payload.question}`,
      thinkingText: "",
      model: payload.model || "gemini-helium-low",
      providerId: payload.providerId,
      durationSeconds: 0.3,
      usageTokens: { inputTokens: 0, outputTokens: 0, thinkingTokens: 0, cacheReadTokens: 0, totalTokens: 0 },
      browserWarning: null,
      orchestratorTrace: null,
    };
  },

  async agentsCancelTurn(providerId: string, turnId: string): Promise<boolean> {
    if (isTauriRuntime()) return invoke("agents_cancel_turn", { providerId, turnId });
    return true;
  },

  async agentsLoadProjectChatWindow(
    projectKey: string,
    chatId?: string,
    beforeIndex?: number,
    afterIndex?: number,
    limit = 20,
  ): Promise<AgentConversationWindowDto> {
    if (isTauriRuntime()) {
      return invoke("agents_load_project_chat_window", {
        projectKey,
        chatId: chatId ?? null,
        beforeIndex: beforeIndex ?? null,
        afterIndex: afterIndex ?? null,
        limit,
      });
    }
    const conv = await api.agentsLoadProjectChat(projectKey, chatId);
    const clamped = Math.min(Math.max(limit || 20, 1), 100);
    const total = conv.messages.length;
    let start: number;
    let end: number;
    if (typeof beforeIndex === "number") {
      end = Math.min(Math.max(beforeIndex, 0), total);
      start = Math.max(0, end - clamped);
    } else if (typeof afterIndex === "number") {
      start = Math.min(Math.max(afterIndex, 0), total);
      end = Math.min(total, start + clamped);
    } else {
      end = total;
      start = Math.max(0, total - clamped);
    }
    return {
      ...conv,
      messages: conv.messages.slice(start, end),
      totalMessages: total,
      windowStart: start,
      windowEnd: end,
      hasOlder: start > 0,
      hasNewer: end < total,
    };
  },

  async agentsGetActiveTurn(
    projectKey: string,
    chatId?: string,
  ): Promise<ActiveAgentTurnSnapshotDto | null> {
    if (isTauriRuntime()) {
      return invoke("agents_get_active_turn", {
        projectKey,
        chatId: chatId ?? null,
      });
    }
    return null;
  },

  async onAgentChatStream(cb: (event: AgentStreamEventDto) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<AgentStreamEventDto>("agent-chat-stream", (e) => cb(e.payload));
    }
    return () => {};
  },

  async onAgentChatTurnFinished(
    cb: (event: AgentTurnFinishedEventDto) => void,
  ): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<AgentTurnFinishedEventDto>("agent-chat-turn-finished", (e) => cb(e.payload));
    }
    return () => {};
  },

  async onAgentSideQuestionStream(cb: (event: AgentStreamEventDto) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<AgentStreamEventDto>("agent-side-question-stream", (e) => cb(e.payload));
    }
    return () => {};
  },

  async accountUpdateSkillSyncMode(mode: SkillSyncMode): Promise<MizProjectAccountStatusDto> {
    if (isTauriRuntime()) return invoke("account_update_skill_sync_mode", { mode });
    browserAccountState.status = {
      ...browserAccountState.status,
      skillSyncMode: mode,
    };
    return structuredClone(browserAccountState.status);
  },

  async accountRemoveSyncedSkill(skillKey: string): Promise<MizProjectAccountStatusDto> {
    if (isTauriRuntime()) return invoke("account_remove_synced_skill", { skillKey });
    browserAccountState.status = {
      ...browserAccountState.status,
      syncedSkills: browserAccountState.status.syncedSkills.filter((s) => s.skillKey !== skillKey),
    };
    return structuredClone(browserAccountState.status);
  },

  async accountSyncMissingSkills(autoInstall: boolean): Promise<AccountSkillSyncResultDto> {
    if (isTauriRuntime()) return invoke("account_sync_missing_skills", { autoInstall });
    return {
      mode: browserAccountState.status.skillSyncMode,
      autoInstalledSlugs: [],
      skippedMessages: [],
      stagedInspection: null,
      status: structuredClone(browserAccountState.status),
    };
  },

  async listAgentActivity(): Promise<AgentActivityDto[]> {
    if (isTauriRuntime()) return invoke("list_agent_activity");
    return [];
  },

  async getLoreWorkspace(graphKey?: string): Promise<LoreWorkspaceDto> {
    if (isTauriRuntime()) return invoke("get_lore_workspace", { graphKey: graphKey ?? null });
    return structuredClone(syncBrowserLoreGraph(graphKey));
  },

  async addLoreEntity(
    name: string,
    category: string,
    description: string,
    tags: string[],
    graphKey?: string,
  ): Promise<LoreWorkspaceDto> {
    if (isTauriRuntime()) {
      return invoke("add_lore_entity", { name, category, description, tags, graphKey: graphKey ?? null });
    }
    browserFallbackState.lore.entities.push({
      id: `ent-${Date.now()}`,
      name,
      category,
      description,
      tags,
      associatedCharacters: [],
      chaptersReferenced: [],
    });
    return structuredClone(syncBrowserLoreGraph(graphKey));
  },

  async deleteLoreEntity(id: string, graphKey?: string): Promise<LoreWorkspaceDto> {
    if (isTauriRuntime()) return invoke("delete_lore_entity", { id, graphKey: graphKey ?? null });
    browserFallbackState.lore.entities = browserFallbackState.lore.entities.filter((e) => e.id !== id);
    return structuredClone(syncBrowserLoreGraph(graphKey));
  },

  async addLoreHistoryEvent(
    title: string,
    eraOrDate: string,
    summary: string,
    impact: string,
    graphKey?: string,
  ): Promise<LoreWorkspaceDto> {
    if (isTauriRuntime()) {
      return invoke("add_lore_history_event", {
        title,
        eraOrDate,
        summary,
        impact,
        graphKey: graphKey ?? null,
      });
    }
    browserFallbackState.lore.historyEvents.push({
      id: `hist-${Date.now()}`,
      title,
      eraOrDate,
      summary,
      impact,
      involvedEntities: [],
      storyChapter: 1,
    });
    return structuredClone(syncBrowserLoreGraph(graphKey));
  },

  async createLoreGraph(name: string, title?: string): Promise<LoreWorkspaceDto> {
    if (isTauriRuntime()) return invoke("create_lore_graph", { name, title: title ?? null });
    const key = sanitizeBrowserGraphKey(name);
    if (key === "data" || browserExtraGraphs.has(key)) {
      throw new Error(`Lore graph '${key}.grph' already exists or is reserved.`);
    }
    const label = title?.trim() || key.replace(/[_-]+/g, " ");
    browserExtraGraphs.set(key, {
      title: label,
      nodes: [],
      connectors: [],
      rawDsl: `graph "${label}" [direction=LR]\n`,
    });
    return structuredClone(syncBrowserLoreGraph(key));
  },

  async deleteLoreGraph(graphKey: string): Promise<LoreWorkspaceDto> {
    if (isTauriRuntime()) return invoke("delete_lore_graph", { graphKey });
    const key = sanitizeBrowserGraphKey(graphKey);
    if (key === "data") throw new Error("The default graph (data.grph) cannot be deleted.");
    browserExtraGraphs.delete(key);
    return structuredClone(syncBrowserLoreGraph("data"));
  },

  async deleteAgenticNote(
    scope: string,
    path: string,
    agentName?: string | null,
    graphKey?: string,
  ): Promise<LoreWorkspaceDto> {
    if (isTauriRuntime()) {
      return invoke("delete_agentic_note", {
        scope,
        path,
        agentName: agentName ?? null,
        graphKey: graphKey ?? null,
      });
    }
    browserFallbackState.lore.agenticNotes = browserFallbackState.lore.agenticNotes.filter(
      (n) => !(n.scope === scope && n.path === path && (n.agentName ?? null) === (agentName ?? null)),
    );
    return structuredClone(syncBrowserLoreGraph(graphKey));
  },

  async updateLoreGraphDsl(dsl: string, graphKey?: string): Promise<LoreWorkspaceDto> {
    if (isTauriRuntime()) return invoke("update_lore_graph_dsl", { dsl, graphKey: graphKey ?? null });
    const g = resolveBrowserGraph(graphKey);
    g.rawDsl = dsl;
    return structuredClone(syncBrowserLoreGraph(graphKey));
  },

  async upsertLoreGraphNode(payload: {
    id?: string;
    label: string;
    nodeType: string;
    x: number;
    y: number;
    color?: string;
    notes?: string;
    loreId?: string;
    graphKey?: string;
  }): Promise<LoreWorkspaceDto> {
    if (isTauriRuntime()) {
      return invoke("upsert_lore_graph_node", {
        id: payload.id ?? null,
        label: payload.label,
        nodeType: payload.nodeType,
        x: payload.x,
        y: payload.y,
        color: payload.color ?? null,
        notes: payload.notes ?? null,
        loreId: payload.loreId ?? null,
        graphKey: payload.graphKey ?? null,
      });
    }
    const g = resolveBrowserGraph(payload.graphKey);
    const existingIdx = payload.id
      ? g.nodes.findIndex((n) => n.id === payload.id)
      : -1;
    const node = {
      id: payload.id || `node_${Date.now().toString(36)}`,
      label: payload.label,
      nodeType: payload.nodeType,
      x: Math.round(payload.x),
      y: Math.round(payload.y),
      width: 170,
      height: 75,
      shape: "rounded",
      color: payload.color || "#3b82f6",
      loreId: payload.loreId || "",
      notes: payload.notes || "",
    };
    if (existingIdx >= 0) {
      g.nodes[existingIdx] = {
        ...g.nodes[existingIdx],
        ...node,
      };
    } else {
      g.nodes.push(node);
    }
    return structuredClone(syncBrowserLoreGraph(payload.graphKey));
  },

  async moveLoreGraphNode(id: string, x: number, y: number, graphKey?: string): Promise<LoreWorkspaceDto> {
    if (isTauriRuntime()) return invoke("move_lore_graph_node", { id, x, y, graphKey: graphKey ?? null });
    const g = resolveBrowserGraph(graphKey);
    const target = g.nodes.find((n) => n.id === id);
    if (target) {
      target.x = Math.round(x);
      target.y = Math.round(y);
    }
    return structuredClone(syncBrowserLoreGraph(graphKey));
  },

  async deleteLoreGraphNode(id: string, graphKey?: string): Promise<LoreWorkspaceDto> {
    if (isTauriRuntime()) return invoke("delete_lore_graph_node", { id, graphKey: graphKey ?? null });
    const g = resolveBrowserGraph(graphKey);
    g.nodes = g.nodes.filter((n) => n.id !== id);
    g.connectors = g.connectors.filter((c) => c.fromId !== id && c.toId !== id);
    return structuredClone(syncBrowserLoreGraph(graphKey));
  },

  async connectLoreGraphNodes(
    fromId: string,
    toId: string,
    arrow = "->",
    label = "related",
    graphKey?: string,
  ): Promise<LoreWorkspaceDto> {
    if (isTauriRuntime()) {
      return invoke("connect_lore_graph_nodes", { fromId, toId, arrow, label, graphKey: graphKey ?? null });
    }
    const g = resolveBrowserGraph(graphKey);
    g.connectors.push({
      id: `conn_${fromId}_${toId}_${Date.now()}`,
      fromId,
      toId,
      label,
      style: arrow,
    });
    return structuredClone(syncBrowserLoreGraph(graphKey));
  },

  async deleteLoreGraphConnector(id: string, graphKey?: string): Promise<LoreWorkspaceDto> {
    if (isTauriRuntime()) return invoke("delete_lore_graph_connector", { id, graphKey: graphKey ?? null });
    const g = resolveBrowserGraph(graphKey);
    g.connectors = g.connectors.filter((c) => c.id !== id);
    return structuredClone(syncBrowserLoreGraph(graphKey));
  },

  async autoLayoutLoreGraph(graphKey?: string): Promise<LoreWorkspaceDto> {
    if (isTauriRuntime()) return invoke("auto_layout_lore_graph", { graphKey: graphKey ?? null });
    const g = resolveBrowserGraph(graphKey);
    g.nodes.forEach((n, idx) => {
      const col = idx % 3;
      const row = Math.floor(idx / 3);
      n.x = 60 + col * 240;
      n.y = 80 + row * 130;
    });
    return structuredClone(syncBrowserLoreGraph(graphKey));
  },

  async ao3GetAuthStatus(): Promise<Ao3AuthStatusDto> {
    if (isTauriRuntime()) return invoke("ao3_get_auth_status");
    return structuredClone(browserFallbackState.ao3Auth);
  },

  async ao3LoginWithCookie(username: string, cookieHeader: string): Promise<Ao3AuthStatusDto> {
    if (isTauriRuntime()) return invoke("ao3_login_with_cookie", { username, cookieHeader });
    if (!username.trim() || !cookieHeader.trim()) {
      throw new Error("Enter both your AO3 username and session cookie.");
    }
    browserFallbackState.ao3Auth = { authenticated: true, username: username.trim(), pseuds: [username.trim()] };
    return structuredClone(browserFallbackState.ao3Auth);
  },

  async ao3Logout(): Promise<Ao3AuthStatusDto> {
    if (isTauriRuntime()) return invoke("ao3_logout");
    browserFallbackState.ao3Auth = { authenticated: false, username: "", pseuds: [] };
    return structuredClone(browserFallbackState.ao3Auth);
  },

  async ao3FetchWorks(pseud: string, includeDrafts: boolean): Promise<Ao3WorkSummaryDto[]> {
    if (isTauriRuntime()) return invoke("ao3_fetch_works", { pseud, includeDrafts });
    return [
      {
        workId: 10042,
        title: "Harbor Rain (AO3 Copy)",
        author: browserFallbackState.ao3Auth.username || "Author",
        fandoms: ["Original Work"],
        words: 1420,
        chapters: "2/2",
        isDraft: false,
      },
    ];
  },

  async ao3FetchWorkSkins(): Promise<Ao3WorkSkinDto[]> {
    if (isTauriRuntime()) return invoke("ao3_fetch_work_skins");
    return [];
  },

  async ao3ImportWork(workId: number): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) return invoke("ao3_import_work", { workId });
    return createSampleBrowserProject(`AO3 Work #${workId}`, true);
  },

  async ao3PreviewHtmlImport(html: string, customCss?: string): Promise<Ao3HtmlPreviewDto> {
    if (isTauriRuntime()) {
      return invoke("ao3_preview_html_import", { html, customCss: customCss ?? null });
    }
    if (typeof DOMParser === "undefined") {
      return {
        title: "Imported AO3 HTML",
        author: "Author",
        rating: "Not Rated",
        fandoms: [],
        tags: [],
        chapterCount: 0,
        totalWords: 0,
        hasWorkSkin: Boolean(customCss?.trim()),
        workSkinCss: customCss?.trim() ?? "",
        sourceKind: html.includes('id="preface"') ? "download-html" : "live-page",
        warnings: ["HTML preview parsing requires a browser DOM."],
        suspiciousDirectiveWarnings: [],
      };
    }
    const doc = new DOMParser().parseFromString(html, "text/html");
    const workskinStyle = doc.querySelector("style#workskin");
    const resolvedCss = customCss?.trim() || (workskinStyle?.textContent?.trim() ?? "");
    doc.querySelectorAll("script, style, noscript, template").forEach((el) => el.remove());
    const heading = doc.querySelector("h1, h2.title");
    const title = (heading?.textContent ?? "").replace(/\s+/g, " ").trim() || "Imported AO3 HTML";
    const plainText = (doc.body.textContent ?? "").replace(/\s+/g, " ").trim();
    const plainWords = plainText ? plainText.split(" ").length : 0;
    return {
      title,
      author: "Author",
      rating: "Not Rated",
      fandoms: [],
      tags: [],
      chapterCount: plainWords > 0 ? 1 : 0,
      totalWords: plainWords,
      hasWorkSkin: resolvedCss.length > 0,
      workSkinCss: resolvedCss,
      sourceKind: doc.getElementById("preface") ? "download-html" : "live-page",
      warnings: plainWords === 0 ? ["No chapter prose detected."] : [],
      suspiciousDirectiveWarnings: [],
    };
  },

  async ao3ImportFromHtml(html: string, customCss?: string): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) {
      return invoke("ao3_import_from_html", { html, customCss: customCss ?? null });
    }
    const preview = await api.ao3PreviewHtmlImport(html, customCss);
    return createSampleBrowserProject(preview.title || "Imported AO3 HTML", true);
  },

  async ao3ExtractWorkSkinCss(input: string): Promise<string> {
    if (isTauriRuntime()) return invoke("ao3_extract_work_skin_css", { input });
    const ta = input.match(/<textarea[^>]+id=["']skin_css["'][^>]*>([\s\S]*?)<\/textarea>/i);
    const pre = input.match(/<pre[^>]*>([\s\S]*?)<\/pre>/i);
    const raw = ta ? ta[1] : pre ? pre[1] : input;
    return raw.replace(/&gt;/g, ">").replace(/&lt;/g, "<").replace(/&amp;/g, "&").trim();
  },

  async ao3OpenExternalUrl(url: string): Promise<void> {
    if (isTauriRuntime()) return invoke("ao3_open_external_url", { url });
    window.open(url, "_blank", "noopener,noreferrer");
  },

  async openExternalReferenceUrl(url: string): Promise<void> {
    if (isTauriRuntime()) return invoke("open_external_reference_url", { url });
    window.open(url, "_blank", "noopener,noreferrer");
  },

  async ao3WebviewStatus(): Promise<Ao3WebviewStatusDto> {
    if (isTauriRuntime()) return invoke("ao3_webview_status");
    return {
      isOpen: false,
      url: "",
      title: "",
      pageKind: "other",
      canImportWork: false,
      canImportSkin: false,
      suggestEntireWork: false,
      hasCapturedDownload: false,
      capturedDownloadFilename: null,
      capturedDownloadPreview: null,
    };
  },

  async ao3WebviewOpen(startUrl?: string): Promise<Ao3WebviewStatusDto> {
    if (isTauriRuntime()) return invoke("ao3_webview_open", { startUrl: startUrl ?? null });
    return api.ao3WebviewStatus();
  },

  async ao3WebviewNavigate(url: string): Promise<void> {
    if (isTauriRuntime()) return invoke("ao3_webview_navigate", { url });
  },

  async ao3WebviewHistoryBack(): Promise<void> {
    if (isTauriRuntime()) return invoke("ao3_webview_history_back");
  },

  async ao3WebviewHistoryForward(): Promise<void> {
    if (isTauriRuntime()) return invoke("ao3_webview_history_forward");
  },

  async ao3WebviewReload(): Promise<void> {
    if (isTauriRuntime()) return invoke("ao3_webview_reload");
  },

  async ao3WebviewClose(): Promise<Ao3WebviewStatusDto> {
    if (isTauriRuntime()) return invoke("ao3_webview_close");
    return api.ao3WebviewStatus();
  },

  async onThemeUpdated(cb: (theme: ThemeStateDto) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<ThemeStateDto>("theme-updated", (e) => cb(e.payload));
    }
    return () => {};
  },

  async ao3WebviewCaptureWork(customCss?: string): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) {
      return invoke("ao3_webview_capture_work", { customCss: customCss ?? null });
    }
    return createSampleBrowserProject("Captured AO3 Work", true);
  },

  async ao3WebviewCaptureSkin(): Promise<string> {
    if (isTauriRuntime()) return invoke("ao3_webview_capture_skin");
    return "#workskin .sample { color: #990000; }";
  },

  async ao3WebviewImportCapturedDownload(customCss?: string): Promise<WorkspaceStateDto> {
    if (isTauriRuntime()) {
      return invoke("ao3_webview_import_captured_download", { customCss: customCss ?? null });
    }
    return createSampleBrowserProject("Downloaded AO3 Work", true);
  },

  async onAo3WebviewStatus(cb: (status: Ao3WebviewStatusDto) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<Ao3WebviewStatusDto>("ao3-webview-status", (e) => cb(e.payload));
    }
    return () => {};
  },

  async getTaskManagerTelemetry(): Promise<TaskManagerTelemetryDto | null> {
    return isTauriRuntime() ? invoke<TaskManagerTelemetryDto>("get_task_manager_telemetry") : null;
  },

  async getHelpTopics(): Promise<HelpTopicDto[]> {
    if (isTauriRuntime()) return invoke("get_help_topics");
    return [
      {
        id: "getting-started",
        icon: "rocket_launch",
        title: "1. Getting Started & Exporting to AO3",
        summary: "Project archives (.ao3proj), Rich Text and Raw HTML editing, and AO3 clipboard export.",
        contentHtml:
          "<h2>Getting Started</h2><p>Ensemble stores your story, chapters, Work Skin CSS, snapshots, and Lore Graph inside a portable <code>.ao3proj</code> Zstandard archive. Use <strong>Copy AO3 HTML</strong> in the titlebar when ready to paste into Archive of Our Own.</p>",
      },
      {
        id: "work-skins",
        icon: "brush",
        title: "2. AO3 Work Skins & Diagnostics",
        summary: "Using Work Skin CSS classes instead of inline style= attributes.",
        contentHtml:
          "<h2>AO3 Work Skins</h2><p>AO3 strips inline <code>style=</code> attributes. Define classes in the <strong>Work Skin CSS</strong> tab and apply them via the Work Skin Picker in the formatting toolbar.</p>",
      },
      {
        id: "mcp-agents",
        icon: "hub",
        title: "3. Embedded MCP Server & Plugins",
        summary: "Connecting local AI assistants via Local OS IPC (--mcp-bridge) and running sandboxed .er plugins.",
        contentHtml:
          "<h2>Embedded MCP & Plugins</h2><p>Ensemble runs an embedded <code>rmcp</code> server over a private Local OS IPC socket/pipe (zero open TCP ports by default), with conditional approval prompts and an opt-in Bearer-authenticated Streamable HTTP endpoint.</p>",
      },
    ];
  },

  async getAboutInfo(): Promise<AboutInfoDto> {
    if (isTauriRuntime()) return invoke("get_about_info");
    const envVersion =
      (import.meta as ImportMeta & { env?: { VITE_ENSEMBLE_VERSION?: string } }).env?.VITE_ENSEMBLE_VERSION?.trim() ||
      "1.3.0";
    return {
      name: "Ensemble",
      version: envVersion,
      isPrerelease: isPrereleaseVersion(envVersion),
      license: "MIT",
      description: "Local-first AO3 fanfiction writing studio with live Work Skin preview, HTML diagnostics, lore mapping, and embedded MCP.",
      repository: "https://github.com/Ensemble-by-MizProject/ensemble",
      mcpPort: 26303,
    };
  },

  async getLocalAiReadiness(): Promise<LocalAiReadinessReportDto> {
    if (isTauriRuntime()) return invoke("get_local_ai_readiness");
    return {
      score: 0,
      tier: "limited",
      tierLabel: "Desktop Runtime Required",
      summary: "Run Ensemble on your desktop to measure RAM, CPU, and GPU readiness for llama.cpp.",
      recommendedModels: "Unavailable in browser preview.",
      expectedSpeed: "Unavailable in browser preview.",
      advisories: ["Hardware detection requires the Tauri desktop shell."],
      hardware: {
        osName: "Browser",
        cpuBrand: "Unavailable",
        cpuArch: "unknown",
        physicalCores: 0,
        logicalThreads: 0,
        simdSupport: "Baseline",
        totalRamBytes: 0,
        availableRamBytes: 0,
        gpuName: null,
        gpuVendor: "CPU-Only / Unknown",
        vramBytes: null,
        vramEstimated: false,
        unifiedMemory: false,
      },
      breakdown: {
        ramPoints: 0,
        gpuPoints: 0,
        cpuPoints: 0,
        freeRamPenalty: 0,
      },
    };
  },

  async checkForUpdates(includePrereleases?: boolean): Promise<UpdateCheckDto> {
    if (isTauriRuntime()) return invoke("check_for_updates", { includePrereleases });
    const envVersion =
      (import.meta as ImportMeta & { env?: { VITE_ENSEMBLE_VERSION?: string } }).env?.VITE_ENSEMBLE_VERSION?.trim() ||
      "1.3.0";
    const isPre = isPrereleaseVersion(envVersion);
    return {
      currentVersion: envVersion,
      latestVersion: envVersion,
      tagName: `v${envVersion}`,
      releaseName: `Ensemble v${envVersion}`,
      htmlUrl: "https://github.com/Ensemble-by-MizProject/ensemble/releases/latest",
      notesPreview: "Update checking against GitHub Releases requires the desktop Tauri runtime.",
      publishedAt: null,
      prerelease: isPre,
      isUpdateAvailable: false,
      checkedPrereleases: Boolean(includePrereleases ?? isPre),
    };
  },

  async onWorkspaceUpdated(cb: () => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) return listen("workspace-updated", () => cb());
    return () => {};
  },

  async onProjectImported(cb: () => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) return listen("project-imported", () => cb());
    return () => {};
  },

  async onPreviewCaptured(cb: (shot: PreviewCapture) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) return listen<PreviewCapture>("preview-captured", (e) => cb(e.payload));
    return () => {};
  },

  async onAgentActivity(cb: (ev: AgentActivityDto) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) return listen<AgentActivityDto>("agent-activity", (e) => cb(e.payload));
    return () => {};
  },

  async onOpenFileRequest(cb: (path: string) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) return listen<string>("single-instance-open-file", (e) => cb(e.payload));
    return () => {};
  },

  async onMcpStatusChanged(cb: (status: McpStatusDto) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) return listen<McpStatusDto>("mcp-status-changed", (e) => cb(e.payload));
    return () => {};
  },

  async onMcpApprovalRequested(cb: (req: PendingApprovalRequestDto) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<PendingApprovalRequestDto>("mcp-approval-requested", (e) => cb(e.payload));
    }
    return () => {};
  },

  async onMcpApprovalResolved(cb: (requestId: string) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) return listen<string>("mcp-approval-resolved", (e) => cb(e.payload));
    return () => {};
  },

  async onAccountStatusChanged(
    cb: (status: MizProjectAccountStatusDto) => void,
  ): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<MizProjectAccountStatusDto>("account-status-changed", (e) => cb(e.payload));
    }
    return () => {};
  },

  async getWranglingCacheStatus(): Promise<WranglingCacheStatusDto> {
    if (isTauriRuntime()) return invoke("get_wrangling_cache_status");
    const starter = (await import("../../crates/ensemble-net/resources/wrangling_starter.json")).default;
    return {
      source: "bundled-starter",
      installedTag: null,
      latestAvailableTag: null,
      updateAvailable: false,
      lastCheckedAt: null,
      lastSyncedAt: null,
      cacheBytes: 0,
      shardCount: 0,
      totals: {
        fandoms: starter.fandoms.length,
        characters: starter.characters.length,
        relationships: starter.relationships.length,
        freeforms: starter.freeforms.length,
      },
      issueRequestUrl:
        "https://github.com/Ensemble-by-MizProject/ensemble-public-wrangling-records/issues/new/choose",
      repository: "Ensemble-by-MizProject/ensemble-public-wrangling-records",
    };
  },

  async checkWranglingUpdates(): Promise<WranglingCacheStatusDto> {
    if (isTauriRuntime()) return invoke("check_wrangling_updates");
    const status = await api.getWranglingCacheStatus();
    return {
      ...status,
      lastCheckedAt: new Date().toISOString(),
    };
  },

  async syncWranglingCache(): Promise<WranglingCacheStatusDto> {
    if (isTauriRuntime()) return invoke("sync_wrangling_cache");
    throw new Error("Downloading wrangling release caches requires the Ensemble desktop app.");
  },

  async clearWranglingCache(): Promise<WranglingCacheStatusDto> {
    if (isTauriRuntime()) return invoke("clear_wrangling_cache");
    return api.getWranglingCacheStatus();
  },

  async searchWranglingTags(
    kind: WranglingTagKind,
    query: string,
    fandoms?: string[],
    limit = 15,
    characters?: string[],
  ): Promise<WranglingSuggestionDto[]> {
    if (isTauriRuntime()) {
      return invoke("search_wrangling_tags", {
        kind,
        query,
        fandoms: fandoms ?? [],
        limit,
        characters: characters ?? [],
      });
    }
    const starter = (await import("../../crates/ensemble-net/resources/wrangling_starter.json")).default;
    const pool =
      kind === "fandom"
        ? starter.fandoms
        : kind === "character"
          ? starter.characters
          : kind === "relationship"
            ? starter.relationships
            : starter.freeforms;
    const maxResults = Math.min(40, Math.max(1, limit));
    const q = query.trim().toLowerCase();
    const ctx = (fandoms ?? []).map((f) => f.trim().toLowerCase()).filter(Boolean);
    const boostFandom = ctx.length > 0 && (kind === "character" || kind === "relationship");

    const scoreEntryText = (
      entry: { name: string; aliases: string[] },
      qLower: string,
    ): { score: number; matchedAlias: string | null } | null => {
      const nameLower = entry.name.toLowerCase();
      if (nameLower === qLower) return { score: 0, matchedAlias: null };
      if (nameLower.startsWith(qLower)) return { score: 10, matchedAlias: null };
      if (nameLower.split(/[^a-z0-9]+/i).some((w) => w.startsWith(qLower))) {
        return { score: 20, matchedAlias: null };
      }
      const prefixAlias = entry.aliases.find((a) => a.toLowerCase().startsWith(qLower));
      if (prefixAlias) return { score: 30, matchedAlias: prefixAlias };
      if (nameLower.includes(qLower)) return { score: 40, matchedAlias: null };
      const subAlias = entry.aliases.find((a) => a.toLowerCase().includes(qLower));
      if (subAlias) return { score: 50, matchedAlias: subAlias };
      return null;
    };

    const unionFandoms = (a: string[], b: string[]): string[] => {
      const out: string[] = [];
      const seen = new Set<string>();
      for (const f of [...a, ...b]) {
        const t = f.trim();
        if (!t) continue;
        const k = t.toLowerCase();
        if (!seen.has(k)) {
          seen.add(k);
          out.push(t);
        }
      }
      return out;
    };

    const scored: { score: number; idx: number; item: WranglingSuggestionDto }[] = [];
    pool.forEach((entry, idx) => {
      const fandomMatched =
        boostFandom && entry.fandoms.some((f) => ctx.includes(f.trim().toLowerCase()));
      if (!q) {
        if (boostFandom && !fandomMatched) return;
        scored.push({
          score: fandomMatched ? 0 : 10,
          idx,
          item: {
            name: entry.name,
            kind,
            fandoms: entry.fandoms,
            matchedAlias: null,
            fandomMatched,
            synthesized: false,
            completionPrefix: null,
          },
        });
        return;
      }
      const match = scoreEntryText(entry, q);
      if (match) {
        scored.push({
          score: (fandomMatched ? -100 : 0) + match.score,
          idx,
          item: {
            name: entry.name,
            kind,
            fandoms: entry.fandoms,
            matchedAlias: match.matchedAlias,
            fandomMatched,
            synthesized: false,
            completionPrefix: null,
          },
        });
      }
    });
    scored.sort((a, b) => a.score - b.score || a.idx - b.idx);
    const results = scored.slice(0, maxResults).map((s) => s.item);

    if (kind !== "relationship") {
      return results;
    }
    const hasEmptyQueryCtxPairs =
      !q && !query.includes("/") && !query.includes("&") && (characters?.length ?? 0) >= 2;
    if (results.length >= maxResults && !(hasEmptyQueryCtxPairs && ctx.length === 0)) {
      return results;
    }

    const seenNames = new Set(results.map((r) => r.name.toLowerCase()));

    type CharPoolEntry = {
      name: string;
      aliases: string[];
      fandoms: string[];
      inCtx: boolean;
    };
    const charPool: CharPoolEntry[] = [];
    const seenChars = new Set<string>();
    for (const raw of characters ?? []) {
      const trimmed = raw.trim();
      if (!trimmed) continue;
      const rawLower = trimmed.toLowerCase();
      if (seenChars.has(rawLower)) continue;
      const existing = starter.characters.find(
        (c) =>
          c.name.toLowerCase() === rawLower ||
          c.aliases.some((a) => a.toLowerCase() === rawLower),
      );
      if (existing) {
        const canonLower = existing.name.toLowerCase();
        if (!seenChars.has(canonLower)) {
          seenChars.add(canonLower);
          seenChars.add(rawLower);
          charPool.push({
            name: existing.name,
            aliases: existing.aliases,
            fandoms: existing.fandoms,
            inCtx: true,
          });
        }
      } else {
        seenChars.add(rawLower);
        charPool.push({ name: trimmed, aliases: [], fandoms: [], inCtx: true });
      }
    }
    for (const c of starter.characters) {
      const key = c.name.trim().toLowerCase();
      if (!seenChars.has(key)) {
        seenChars.add(key);
        charPool.push({
          name: c.name,
          aliases: c.aliases,
          fandoms: c.fandoms,
          inCtx: false,
        });
      }
    }

    const lastSlash = query.lastIndexOf("/");
    const lastAmp = query.lastIndexOf("&");
    const sepIdx = Math.max(lastSlash, lastAmp);
    if (sepIdx !== -1) {
      const sep = query[sepIdx];
      const leftRaw = query.slice(0, sepIdx).trim();
      const rightRaw = query.slice(sepIdx + 1).trim();
      if (leftRaw) {
        const leftLowerRaw = leftRaw.toLowerCase();
        const leftMatch =
          charPool.find((c) => c.name.toLowerCase() === leftLowerRaw) ??
          charPool.find((c) => c.aliases.some((a) => a.toLowerCase() === leftLowerRaw));
        const leftName = leftMatch ? leftMatch.name : leftRaw;
        const leftFandoms = leftMatch ? leftMatch.fandoms : [];
        const leftLower = leftName.toLowerCase();
        const leftFandomSet = new Set(leftFandoms.map((f) => f.trim().toLowerCase()).filter(Boolean));
        const rightLower = rightRaw.toLowerCase();

        const candidates: { score: number; idx: number; item: WranglingSuggestionDto }[] = [];
        charPool.forEach((partner, idx) => {
          if (partner.name.toLowerCase() === leftLower) return;
          let textScore = 0;
          if (rightLower) {
            const m = scoreEntryText(partner, rightLower);
            if (!m) return;
            textScore = m.score;
          }
          const matchesFandom = partner.fandoms.some((f) => {
            const fl = f.trim().toLowerCase();
            return ctx.includes(fl) || leftFandomSet.has(fl);
          });
          const priority =
            (partner.inCtx ? -200 : 0) + (matchesFandom ? -100 : 0) + textScore;
          const pairName =
            sep === "/" ? `${leftName}/${partner.name}` : `${leftName} & ${partner.name}`;
          if (seenNames.has(pairName.toLowerCase())) return;
          const mergedFandoms = unionFandoms(leftFandoms, partner.fandoms);
          const fandomMatched =
            ctx.length > 0 && mergedFandoms.some((f) => ctx.includes(f.toLowerCase()));
          candidates.push({
            score: priority,
            idx,
            item: {
              name: pairName,
              kind: "relationship",
              fandoms: mergedFandoms,
              matchedAlias: null,
              fandomMatched,
              synthesized: true,
              completionPrefix: null,
            },
          });
        });
        candidates.sort((a, b) => a.score - b.score || a.idx - b.idx);
        for (const cand of candidates) {
          if (results.length >= maxResults) break;
          const key = cand.item.name.toLowerCase();
          if (!seenNames.has(key)) {
            seenNames.add(key);
            results.push(cand.item);
          }
        }
      }
      return results;
    }

    const ctxChars = charPool.filter((c) => c.inCtx);
    if (!q) {
      if (ctxChars.length >= 2) {
        const ctxPairs: WranglingSuggestionDto[] = [];
        for (let i = 0; i < ctxChars.length; i += 1) {
          for (let j = i + 1; j < ctxChars.length; j += 1) {
            const a = ctxChars[i];
            const b = ctxChars[j];
            const mergedFandoms = unionFandoms(a.fandoms, b.fandoms);
            const fandomMatched =
              ctx.length > 0 && mergedFandoms.some((f) => ctx.includes(f.toLowerCase()));
            for (const pairName of [`${a.name}/${b.name}`, `${a.name} & ${b.name}`]) {
              const key = pairName.toLowerCase();
              if (!seenNames.has(key)) {
                seenNames.add(key);
                ctxPairs.push({
                  name: pairName,
                  kind: "relationship",
                  fandoms: mergedFandoms,
                  matchedAlias: null,
                  fandomMatched,
                  synthesized: true,
                  completionPrefix: null,
                });
              }
            }
          }
        }
        if (ctxPairs.length > 0) {
          if (results.length >= maxResults && ctx.length === 0) {
            const reserve = Math.min(ctxPairs.length, 4, maxResults);
            results.splice(maxResults - reserve);
          }
          for (const pair of ctxPairs) {
            if (results.length >= maxResults) break;
            results.push(pair);
          }
        }
      }
      return results;
    }

    if (results.length >= 6) return results;

    const matchingChars: { score: number; idx: number; entry: CharPoolEntry }[] = [];
    charPool.forEach((c, idx) => {
      const m = scoreEntryText(c, q);
      if (!m) return;
      const matchesActive =
        ctx.length > 0 && c.fandoms.some((f) => ctx.includes(f.trim().toLowerCase()));
      matchingChars.push({
        score: (c.inCtx ? -200 : 0) + (matchesActive ? -100 : 0) + m.score,
        idx,
        entry: c,
      });
    });
    matchingChars.sort((a, b) => a.score - b.score || a.idx - b.idx);

    const topChar = matchingChars[0]?.entry;
    if (topChar) {
      const topLower = topChar.name.toLowerCase();
      const topFandomMatched =
        ctx.length > 0 && topChar.fandoms.some((f) => ctx.includes(f.trim().toLowerCase()));

      let hasCtxPartner = false;
      for (const other of ctxChars) {
        if (other.name.toLowerCase() === topLower) continue;
        hasCtxPartner = true;
        const mergedFandoms = unionFandoms(topChar.fandoms, other.fandoms);
        const fandomMatched =
          ctx.length > 0 && mergedFandoms.some((f) => ctx.includes(f.toLowerCase()));
        for (const pairName of [
          `${topChar.name}/${other.name}`,
          `${topChar.name} & ${other.name}`,
        ]) {
          if (results.length >= maxResults) return results;
          const key = pairName.toLowerCase();
          if (!seenNames.has(key)) {
            seenNames.add(key);
            results.push({
              name: pairName,
              kind: "relationship",
              fandoms: mergedFandoms,
              matchedAlias: null,
              fandomMatched,
              synthesized: true,
              completionPrefix: null,
            });
          }
        }
      }

      const starters: [string, string][] = [
        [`${topChar.name}/...`, `${topChar.name}/`],
        [`${topChar.name} & ...`, `${topChar.name} & `],
      ];
      for (const [label, prefix] of starters) {
        if (results.length >= maxResults) return results;
        const key = label.toLowerCase();
        if (!seenNames.has(key)) {
          seenNames.add(key);
          results.push({
            name: label,
            kind: "relationship",
            fandoms: topChar.fandoms,
            matchedAlias: null,
            fandomMatched: topFandomMatched,
            synthesized: true,
            completionPrefix: prefix,
          });
        }
      }

      if (!hasCtxPartner && results.length < maxResults && topChar.fandoms.length > 0) {
        const topFandomSet = new Set(
          topChar.fandoms.map((f) => f.trim().toLowerCase()).filter(Boolean),
        );
        let addedCo = 0;
        for (const co of starter.characters) {
          if (results.length >= maxResults || addedCo >= 2) break;
          if (co.name.toLowerCase() === topLower) continue;
          if (!co.fandoms.some((f) => topFandomSet.has(f.trim().toLowerCase()))) continue;
          const pairName = `${topChar.name}/${co.name}`;
          const key = pairName.toLowerCase();
          if (!seenNames.has(key)) {
            seenNames.add(key);
            const mergedFandoms = unionFandoms(topChar.fandoms, co.fandoms);
            const fandomMatched =
              ctx.length > 0 && mergedFandoms.some((f) => ctx.includes(f.toLowerCase()));
            results.push({
              name: pairName,
              kind: "relationship",
              fandoms: mergedFandoms,
              matchedAlias: null,
              fandomMatched,
              synthesized: true,
              completionPrefix: null,
            });
            addedCo += 1;
          }
        }
      }
    }

    return results;
  },
};
