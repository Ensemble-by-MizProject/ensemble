// Client-side comment sanitization, 300-character enforcement, and pure-React tokenizer.
// Zero dangerouslySetInnerHTML is used when rendering tokenized comment nodes.

export const COMMENT_MIN_LENGTH = 3;
export const COMMENT_MAX_LENGTH = 300;
export const COMMENT_AUTHOR_MIN_LENGTH = 2;
export const COMMENT_AUTHOR_MAX_LENGTH = 40;
export const COMMENT_TAG_MAX_LENGTH = 60;

const CONTROL_AND_SMUGGLE_SINGLE_LINE_RE =
  /[\u0000-\u001F\u007F-\u009F\u00AD\u034F\u061C\u115F\u1160\u17B4\u17B5\u180E\u200B-\u200F\u202A-\u202E\u2060-\u2064\u2066-\u206F\u3164\uFDD0-\uFDEF\uFE00-\uFE0F\uFEFF\uFFA0\uFFFE\uFFFF\u{1FFFE}\u{1FFFF}\u{2FFFE}\u{2FFFF}\u{3FFFE}\u{3FFFF}\u{4FFFE}\u{4FFFF}\u{5FFFE}\u{5FFFF}\u{6FFFE}\u{6FFFF}\u{7FFFE}\u{7FFFF}\u{8FFFE}\u{8FFFF}\u{9FFFE}\u{9FFFF}\u{AFFFE}\u{AFFFF}\u{BFFFE}\u{BFFFF}\u{CFFFE}\u{CFFFF}\u{DFFFE}\u{DFFFF}\u{E0000}-\u{E007F}\u{E0100}-\u{E01EF}\u{EFFFE}\u{EFFFF}\u{FFFFE}\u{FFFFF}\u{10FFFE}\u{10FFFF}]+/gu;
const CONTROL_AND_SMUGGLE_MULTILINE_RE =
  /[\u0000-\u0008\u000B\u000C\u000E-\u001F\u007F-\u009F\u00AD\u034F\u061C\u115F\u1160\u17B4\u17B5\u180E\u200B-\u200F\u202A-\u202E\u2060-\u2064\u2066-\u206F\u3164\uFDD0-\uFDEF\uFE00-\uFE0F\uFEFF\uFFA0\uFFFE\uFFFF\u{1FFFE}\u{1FFFF}\u{2FFFE}\u{2FFFF}\u{3FFFE}\u{3FFFF}\u{4FFFE}\u{4FFFF}\u{5FFFE}\u{5FFFF}\u{6FFFE}\u{6FFFF}\u{7FFFE}\u{7FFFF}\u{8FFFE}\u{8FFFF}\u{9FFFE}\u{9FFFF}\u{AFFFE}\u{AFFFF}\u{BFFFE}\u{BFFFF}\u{CFFFE}\u{CFFFF}\u{DFFFE}\u{DFFFF}\u{E0000}-\u{E007F}\u{E0100}-\u{E01EF}\u{EFFFE}\u{EFFFF}\u{FFFFE}\u{FFFFF}\u{10FFFE}\u{10FFFF}]+/gu;

const DANGEROUS_CONTAINER_TAGS = new Set(["script", "style", "iframe", "object"]);
const UNSAFE_SCHEME_PREFIX_RE = /^\s*(?:javascript|vbscript|data|file):/i;

function isAsciiAlpha(code: number): boolean {
  return (code >= 65 && code <= 90) || (code >= 97 && code <= 122);
}

function isTagNameChar(code: number): boolean {
  return (
    isAsciiAlpha(code) ||
    (code >= 48 && code <= 57) ||
    code === 45 || // -
    code === 58 // :
  );
}

function findTagEnd(input: string, start: number): number {
  let quote: string | null = null;
  for (let i = start; i < input.length; i++) {
    const ch = input[i];
    if (quote) {
      if (ch === quote) quote = null;
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (ch === ">") {
      return i;
    }
  }
  return -1;
}

function findClosingTagEnd(input: string, lower: string, from: number, tagName: string): number {
  let cursor = from;
  const openPrefix = `</${tagName}`;
  while (cursor < lower.length) {
    const closeIdx = lower.indexOf(openPrefix, cursor);
    if (closeIdx === -1) return input.length;
    const afterName = closeIdx + openPrefix.length;
    if (afterName < lower.length && isTagNameChar(lower.charCodeAt(afterName))) {
      cursor = afterName;
      continue;
    }
    const endGt = input.indexOf(">", afterName);
    return endGt === -1 ? input.length : endGt + 1;
  }
  return input.length;
}

function stripHtmlAndCommentsOnce(input: string, replacement: string): string {
  const lower = input.toLowerCase();
  let out = "";
  let i = 0;

  while (i < input.length) {
    if (input[i] !== "<") {
      out += input[i];
      i++;
      continue;
    }

    if (input.startsWith("<!--", i)) {
      const end = input.indexOf("-->", i + 4);
      out += replacement;
      i = end === -1 ? input.length : end + 3;
      continue;
    }

    const next = input[i + 1] ?? "";
    if (next === "!" || next === "?") {
      const end = findTagEnd(input, i + 2);
      out += replacement;
      i = end === -1 ? input.length : end + 1;
      continue;
    }

    const isClosing = next === "/";
    const nameStart = isClosing ? i + 2 : i + 1;
    if (nameStart >= input.length || !isAsciiAlpha(input.charCodeAt(nameStart))) {
      out += input[i];
      i++;
      continue;
    }

    let nameEnd = nameStart;
    while (nameEnd < input.length && isTagNameChar(input.charCodeAt(nameEnd))) {
      nameEnd++;
    }
    const tagName = lower.slice(nameStart, nameEnd);
    const afterName = input[nameEnd];
    const validBoundary =
      nameEnd >= input.length ||
      afterName === ">" ||
      afterName === "/" ||
      /\s/.test(afterName);

    if (!validBoundary) {
      out += input[i];
      i++;
      continue;
    }

    const tagEnd = findTagEnd(input, nameEnd);
    out += replacement;
    if (tagEnd === -1) {
      // Unclosed tag fragment (e.g. `<script` or `<img src=x`): drop through end.
      i = input.length;
      continue;
    }

    const selfClosing =
      !isClosing && input.slice(nameEnd, tagEnd).trimEnd().endsWith("/");
    if (!isClosing && !selfClosing && DANGEROUS_CONTAINER_TAGS.has(tagName)) {
      i = findClosingTagEnd(input, lower, tagEnd + 1, tagName);
    } else {
      i = tagEnd + 1;
    }
  }

  return out;
}

// Iterative character scanner avoids single-pass regex reassembly (`<scr<script>ipt>`).
function stripHtmlAndComments(input: string, replacement = ""): string {
  let current = input;
  for (let pass = 0; pass < 64; pass++) {
    const next = stripHtmlAndCommentsOnce(current, replacement);
    if (next === current || next.length >= current.length) break;
    current = next;
  }
  return current;
}

export type CommentValidationResult =
  | {
      ok: true;
      author: string;
      tag: string;
      markdown: string;
    }
  | {
      ok: false;
      error: string;
    };

export type SafeInlineToken =
  | { kind: "text"; value: string }
  | { kind: "bold"; value: string }
  | { kind: "italic"; value: string }
  | { kind: "code"; value: string };

export interface SafeCommentParagraph {
  lines: SafeInlineToken[][];
}

function neutralizeUnsafeMarkdownLinks(raw: string): string {
  let out = "";
  let i = 0;

  while (i < raw.length) {
    const openBracket = raw.indexOf("[", i);
    if (openBracket === -1) {
      out += raw.slice(i);
      break;
    }

    const closeBracket = raw.indexOf("](", openBracket + 1);
    if (closeBracket === -1) {
      out += raw.slice(i);
      break;
    }

    const label = raw.slice(openBracket + 1, closeBracket);
    if (label.includes("\n") || label.includes("]")) {
      out += raw.slice(i, openBracket + 1);
      i = openBracket + 1;
      continue;
    }

    let depth = 1;
    let cursor = closeBracket + 2;
    while (cursor < raw.length && depth > 0) {
      const ch = raw[cursor];
      if (ch === "(") depth++;
      else if (ch === ")") depth--;
      cursor++;
    }

    if (depth === 0) {
      const href = raw.slice(closeBracket + 2, cursor - 1);
      if (UNSAFE_SCHEME_PREFIX_RE.test(href)) {
        out += raw.slice(i, openBracket) + label;
        i = cursor;
        continue;
      }
    }

    out += raw.slice(i, closeBracket + 2);
    i = closeBracket + 2;
  }

  return out;
}

export function sanitizeSingleLineText(raw: string, maxLen: number): string {
  if (typeof raw !== "string") return "";
  const normalized = raw.normalize("NFC").replace(CONTROL_AND_SMUGGLE_SINGLE_LINE_RE, "");
  return stripHtmlAndComments(normalized, " ")
    .replace(/[<>]/g, "")
    .replace(/[\r\n\t]+/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, maxLen);
}

export function sanitizeCommentMarkdown(raw: string): string {
  if (typeof raw !== "string") return "";
  const normalized = raw
    .normalize("NFC")
    .replace(/\r\n|\r/g, "\n")
    .replace(/\t/g, "  ")
    .replace(CONTROL_AND_SMUGGLE_MULTILINE_RE, "");
  const firstPass = stripHtmlAndComments(normalized, "");
  const linkNeutralized = neutralizeUnsafeMarkdownLinks(firstPass);
  return stripHtmlAndComments(linkNeutralized, "")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

export function validateAndSanitizeComment(input: {
  author: string;
  tag?: string;
  markdown: string;
  maxLength?: number;
}): CommentValidationResult {
  const maxLength =
    typeof input.maxLength === "number" && Number.isFinite(input.maxLength) && input.maxLength > 0
      ? Math.floor(input.maxLength)
      : COMMENT_MAX_LENGTH;

  const rawMarkdownNormalized = input.markdown.normalize("NFC").replace(/\r\n|\r/g, "\n").trim();
  if (rawMarkdownNormalized.length > maxLength) {
    return {
      ok: false,
      error: `Comment body must be ${maxLength} characters or fewer.`,
    };
  }

  const author = sanitizeSingleLineText(input.author, COMMENT_AUTHOR_MAX_LENGTH);
  const tag = sanitizeSingleLineText(input.tag ?? "", COMMENT_TAG_MAX_LENGTH);
  const markdown = sanitizeCommentMarkdown(rawMarkdownNormalized);

  if (author.length < COMMENT_AUTHOR_MIN_LENGTH || author.length > COMMENT_AUTHOR_MAX_LENGTH) {
    return {
      ok: false,
      error: `Display name or handle must be between ${COMMENT_AUTHOR_MIN_LENGTH} and ${COMMENT_AUTHOR_MAX_LENGTH} characters.`,
    };
  }

  if (markdown.length < COMMENT_MIN_LENGTH || markdown.length > maxLength) {
    return {
      ok: false,
      error: `Comment body must contain between ${COMMENT_MIN_LENGTH} and ${maxLength} characters of valid text after sanitization.`,
    };
  }

  return { ok: true, author, tag, markdown };
}

// Inline Markdown tokenizer producing plain React nodes (no raw HTML, no clickable untrusted URLs).
function tokenizeInlineLine(line: string): SafeInlineToken[] {
  const tokens: SafeInlineToken[] = [];
  const pattern = /(`[^`]+`|\*\*[^*]+\*\*|\*[^*]+\*)/g;
  let lastIndex = 0;

  for (const match of line.matchAll(pattern)) {
    const start = match.index ?? 0;
    if (start > lastIndex) {
      tokens.push({ kind: "text", value: line.slice(lastIndex, start) });
    }
    const raw = match[0];
    if (raw.startsWith("`") && raw.endsWith("`") && raw.length >= 2) {
      tokens.push({ kind: "code", value: raw.slice(1, -1) });
    } else if (raw.startsWith("**") && raw.endsWith("**") && raw.length >= 4) {
      tokens.push({ kind: "bold", value: raw.slice(2, -2) });
    } else if (raw.startsWith("*") && raw.endsWith("*") && raw.length >= 2) {
      tokens.push({ kind: "italic", value: raw.slice(1, -1) });
    } else {
      tokens.push({ kind: "text", value: raw });
    }
    lastIndex = start + raw.length;
  }

  if (lastIndex < line.length) {
    tokens.push({ kind: "text", value: line.slice(lastIndex) });
  }

  return tokens.length > 0 ? tokens : [{ kind: "text", value: line }];
}

export function tokenizeSafeCommentLines(markdown: string): SafeCommentParagraph[] {
  const sanitized = sanitizeCommentMarkdown(markdown);
  if (!sanitized) return [];

  return sanitized
    .split(/\n{2,}/)
    .map((block) => block.trim())
    .filter(Boolean)
    .map((block) => ({
      lines: block.split("\n").map((line) => tokenizeInlineLine(line)),
    }));
}
