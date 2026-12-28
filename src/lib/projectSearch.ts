import { parser } from "@lezer/html";
import { decodeHTML } from "entities";
import type { EditorMode } from "../types/ipc";

export type SearchScope = EditorMode | "all";
export interface SearchOptions {
  query: string;
  scope: SearchScope;
  matchCase: boolean;
  wholeWord: boolean;
}

export interface SearchHit {
  line: number;
  column: number;
  before: string;
  match: string;
  after: string;
}

export interface SearchTarget {
  chapterId: string | null;
  mode: EditorMode;
  hit: SearchHit;
}

export interface SearchPage {
  mode: EditorMode;
  count: number;
  offset: number;
  hits: SearchHit[];
}

export interface SearchDocument {
  body: string | ArrayBuffer;
  options: SearchOptions;
  offset: number;
}

export const PAGE_SIZE = 16;

const block = /^(?:address|article|aside|blockquote|br|center|dd|details|div|dl|dt|figure|figcaption|h[1-6]|hr|img|li|ol|p|pre|section|summary|table|tr|td|th|ul)$/;

export interface SearchEdit {
  chapterId: string | null;
  before: string;
  after: string;
}

export interface ReplaceRequest extends SearchDocument {
  chapterId: string | null;
  replacement: string;
  target?: SearchHit;
}

interface Patch {
  from: number;
  to: number;
  insert: string;
}

// Keep source offsets for visible text only. A match can cross inline tags,
// and a single decoded character can occupy a whole entity in the source.
function visitRichLines(html: string, visit: (text: string, starts: number[], ends: number[]) => void) {
  let text = "";
  const starts: number[] = [];
  const ends: number[] = [];
  let pre = false;
  let trailingSpace = false;
  const flush = () => {
    if (trailingSpace) text = text.slice(0, -1);
    if (text) visit(text, starts, ends);
    text = "";
    trailingSpace = false;
    starts.length = ends.length = 0;
  };
  parser.parse(html).iterate({
    enter(node) {
      switch (node.name) {
        case "OpenTag":
        case "CloseTag":
        case "SelfClosingTag": {
          const tag = node.node.getChild("TagName");
          if (!tag) return false;
          const name = html.slice(tag.from, tag.to).toLowerCase();
          if (block.test(name)) flush();
          if (name === "pre") pre = node.name === "OpenTag";
          return false;
        }
        case "Text":
        case "InvalidEntity":
        case "EntityReference":
        case "CharacterReference": {
          const raw = html.slice(node.from, node.to);
          const value = node.name.endsWith("Reference") ? decodeHTML(raw) : raw;
          for (let i = 0; i < value.length; i++) {
            const from = raw === value ? node.from + i : node.from;
            const to = raw === value ? from + 1 : node.to;
            const space = !pre && /[ \t\r\n\f]/.test(value[i]);
            if (space && (!text || trailingSpace)) {
              if (ends.length && ends[ends.length - 1] === from) ends[ends.length - 1] = to;
              continue;
            }
            starts.push(from);
            ends.push(to);
            trailingSpace = space;
            text += space ? " " : value[i];
          }
          return false;
        }
        case "Comment":
        case "ScriptText":
        case "StyleText":
          return false;
      }
    },
  });
  flush();
}

export function richLines(source: string): string[] {
  const lines: string[] = [];
  visitRichLines(source, line => lines.push(line));
  return lines;
}

function patternFor(options: SearchOptions) {
  const literal = options.query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const word = "[\\p{L}\\p{M}\\p{N}_]";
  const pattern = options.wholeWord ? `(?<!${word})${literal}(?!${word})` : literal;
  return new RegExp(pattern, options.matchCase ? "gu" : "giu");
}

function decodeBody(body: SearchDocument["body"]) {
  return typeof body === "string" ? body : new TextDecoder("utf-8", { ignoreBOM: true }).decode(body);
}

export function searchDocument({ body, options, offset }: SearchDocument): SearchPage[] {
  if (!options.query.trim()) return [];
  const source = decodeBody(body);
  const regex = patternFor(options);
  const modes: EditorMode[] = options.scope === "all" ? ["rich", "html"] : [options.scope];
  return modes.map(mode => {
    const hits: SearchHit[] = [];
    const lines = mode === "rich" ? richLines(source) : source.split(/\r\n?|\n/);
    let count = 0;
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      for (const result of line.matchAll(regex)) {
        const start = result.index;
        if (count++ < offset || hits.length === PAGE_SIZE) continue;
        const end = start + result[0].length;
        hits.push({
          line: i + 1,
          column: start + 1,
          before: line.slice(Math.max(0, start - 36), start),
          match: result[0],
          after: line.slice(end, end + 54),
        });
      }
    }
    return { mode, hits, count, offset };
  });
}

export function replaceDocument({ body, options, replacement, chapterId, target }: ReplaceRequest) {
  const before = decodeBody(body);
  if (!options.query.trim()) throw new Error("Empty query");
  const regex = patternFor(options);
  const patches: Patch[] = [];
  let count = 0;
  const wanted = (line: number, result: RegExpExecArray) => !target ||
    (target.line === line && target.column === result.index + 1 && target.match === result[0]);

  if (options.scope === "rich" || options.scope === "all") {
    const escaped = replacement.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
    let line = 0;
    visitRichLines(before, (text, starts, ends) => {
      line++;
      for (const result of text.matchAll(regex)) {
        if (!wanted(line, result) || (!target && result[0] === replacement)) continue;
        const start = result.index;
        const end = start + result[0].length;
        if (starts[start - 1] === starts[start] || starts[end - 1] === starts[end]) {
          throw new Error("Partial character entity");
        }
        count++;
        // Insert at the first character's mark and remove the other text runs
        // separately so that intervening tags and attributes are untouched.
        let run = start;
        for (let i = start + 1; i <= end; i++) {
          if (i !== end && starts[i] <= ends[i - 1]) continue;
          patches.push({ from: starts[run], to: ends[i - 1], insert: run === start ? escaped : "" });
          run = i;
        }
      }
    });
  }
  if (options.scope !== "rich") {
    const richCount = patches.length;
    let cursor = 0;
    let line = 0;
    for (const row of before.matchAll(/[^\r\n]*(?:\r\n?|\n|$)/g)) {
      line++;
      for (const result of row[0].matchAll(regex)) {
        if (!wanted(line, result) || (!target && result[0] === replacement)) continue;
        const from = row.index + result.index;
        const to = from + result[0].length;
        // All includes markup and visible text. Prefer the escaped prose edit
        // where the same source bytes also occur in the HTML results.
        while (cursor < richCount && patches[cursor].to <= from) cursor++;
        if (cursor < richCount && patches[cursor].from < to) continue;
        patches.push({ from, to, insert: replacement });
        count++;
      }
    }
    if (richCount) patches.sort((a, b) => a.from - b.from);
  }
  const parts: string[] = [];
  let pos = 0;
  let length = before.length;
  for (const patch of patches) {
    length += patch.insert.length - (patch.to - patch.from);
    if (patch.from < pos || length > 32 * 1024 * 1024) throw new Error("Invalid replacement range or size");
    parts.push(before.slice(pos, patch.from), patch.insert);
    pos = patch.to;
  }
  parts.push(before.slice(pos));
  const after = parts.join("");
  if (target && count !== 1) throw new Error("Stale result");
  return { edit: { chapterId, before, after }, count };
}
