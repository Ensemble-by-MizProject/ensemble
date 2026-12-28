const BLOCK_TAGS =
  "div|blockquote|h[1-6]|ul|ol|dl|pre|table|center|details|figure";
const CONTAINER_TAGS = "div|blockquote|center|details|figure";
const CHILD_OPEN_TAGS = "p|div|blockquote|h[1-6]|ul|ol|dl|pre|table|hr";
const CHILD_CLOSE_TAGS = "p|div|blockquote|h[1-6]|ul|ol|dl|pre|table";

const PRE_BLOCK_RE = /<pre\b[^>]*>[\s\S]*?<\/pre>/gi;
const P_BETWEEN_RE = /<\/p>\s*<p(\s+[^>]*)?>/gi;
const DIV_CLOSE_OPEN_RE = new RegExp(
  `<\\/(${BLOCK_TAGS})>\\s*<(${BLOCK_TAGS}|p)(\\s+[^>]*)?>`,
  "gi",
);
const P_DIV_RE = new RegExp(`<\\/p>\\s*<(${BLOCK_TAGS})(\\s+[^>]*)?>`, "gi");
const DIV_P_RE = new RegExp(`<\\/(${BLOCK_TAGS})>\\s*<p(\\s+[^>]*)?>`, "gi");
const LI_RE = /<\/li>\s*<li(\s+[^>]*)?>/gi;
const UL_LI_RE = /<(ul|ol)(\s+[^>]*)?>\s*<li(\s+[^>]*)?>/gi;
const LI_UL_CLOSE_RE = /<\/li>\s*<\/(ul|ol)>/gi;
const HR_RE = /\s*<hr\s*\/?>\s*/gi;
const CONTAINER_OPEN_CHILD_RE = new RegExp(
  `<(${CONTAINER_TAGS})(\\s+[^>]*)?>\\s*<(${CHILD_OPEN_TAGS})(\\s+[^>]*)?>`,
  "gi",
);
const CHILD_CLOSE_CONTAINER_RE = new RegExp(
  `<\\/(${CHILD_CLOSE_TAGS})>\\s*<\\/(${CONTAINER_TAGS})>`,
  "gi",
);
const BR_NORMALIZE_RE = /<br\s*\/?>[ \t]*\n?/gi;
const BR_TRAILING_NL_BEFORE_CLOSE_RE = /<br \/>\n(<\/(?:p|div|li|blockquote|h[1-6]|td|th)>)/gi;
const MULTI_NEWLINE_RE = /\n{3,}/g;

/**
 * Formats chapter HTML into clean, readable multiline AO3 HTML while keeping
 * `<pre>` blocks untouched. Idempotent and mirrors `HtmlFormatter::format_html_source`.
 */
export function formatChapterHtml(rawHtml: string): string {
  if (!rawHtml || !rawHtml.trim()) {
    return rawHtml;
  }

  const preBlocks: string[] = [];
  let html = rawHtml
    .replace(/\r\n/g, "\n")
    .replace(/\r/g, "\n")
    .replace(PRE_BLOCK_RE, (match) => {
      const token = `__ENSEMBLE_PRE_${preBlocks.length}__`;
      preBlocks.push(match);
      return token;
    });

  html = html.replace(P_BETWEEN_RE, (_m, attrs?: string) => `</p>\n\n<p${attrs ?? ""}>`);
  html = html.replace(
    DIV_CLOSE_OPEN_RE,
    (_m, closeTag: string, openTag: string, attrs?: string) =>
      `</${closeTag}>\n\n<${openTag}${attrs ?? ""}>`,
  );
  html = html.replace(
    P_DIV_RE,
    (_m, openTag: string, attrs?: string) => `</p>\n\n<${openTag}${attrs ?? ""}>`,
  );
  html = html.replace(
    DIV_P_RE,
    (_m, closeTag: string, attrs?: string) => `</${closeTag}>\n\n<p${attrs ?? ""}>`,
  );

  html = html.replace(LI_RE, (_m, attrs?: string) => `</li>\n  <li${attrs ?? ""}>`);
  html = html.replace(
    UL_LI_RE,
    (_m, listTag: string, listAttrs?: string, liAttrs?: string) =>
      `<${listTag}${listAttrs ?? ""}>\n  <li${liAttrs ?? ""}>`,
  );
  html = html.replace(LI_UL_CLOSE_RE, (_m, listTag: string) => `</li>\n</${listTag}>`);

  html = html.replace(HR_RE, "\n\n<hr />\n\n");

  for (let i = 0; i < 8; i += 1) {
    const afterOpen = html.replace(
      CONTAINER_OPEN_CHILD_RE,
      (
        _m,
        outer: string,
        outerAttrs: string | undefined,
        child: string,
        childAttrs: string | undefined,
      ) => `<${outer}${outerAttrs ?? ""}>\n<${child}${childAttrs ?? ""}>`,
    );
    const afterClose = afterOpen.replace(
      CHILD_CLOSE_CONTAINER_RE,
      (_m, child: string, outer: string) => `</${child}>\n</${outer}>`,
    );
    if (afterClose === html) {
      break;
    }
    html = afterClose;
  }

  html = html.replace(BR_NORMALIZE_RE, "<br />\n");
  html = html.replace(BR_TRAILING_NL_BEFORE_CLOSE_RE, "<br />$1");
  html = html.replace(MULTI_NEWLINE_RE, "\n\n").trim();

  if (preBlocks.length > 0) {
    html = html.replace(/__ENSEMBLE_PRE_(\d+)__/g, (_m, idxStr: string) => {
      const idx = Number(idxStr);
      return preBlocks[idx] ?? "";
    });
  }

  return html;
}

/**
 * Strips pretty-print newlines right after `<br />` before feeding HTML into
 * ProseMirror/TipTap so soft line breaks never gain a phantom leading space.
 */
export function prepareHtmlForRichEditor(formattedHtml: string): string {
  const source = formattedHtml && formattedHtml.trim() ? formattedHtml : "<p></p>";
  const preBlocks: string[] = [];
  let html = source.replace(PRE_BLOCK_RE, (match) => {
    const token = `__ENSEMBLE_PRE_${preBlocks.length}__`;
    preBlocks.push(match);
    return token;
  });

  html = html.replace(/(<br\s*\/?>)[ \t]*\r?\n[ \t]*/gi, "$1");

  if (preBlocks.length > 0) {
    html = html.replace(/__ENSEMBLE_PRE_(\d+)__/g, (_m, idxStr: string) => {
      const idx = Number(idxStr);
      return preBlocks[idx] ?? "";
    });
  }

  return html;
}

export function isEquivalentChapterHtml(a: string, b: string): boolean {
  const normA = formatChapterHtml(a || "<p></p>");
  const normB = formatChapterHtml(b || "<p></p>");
  return normA === normB;
}
