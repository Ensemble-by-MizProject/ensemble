import type { ReactNode } from "react";

export interface AgentMarkdownProps {
  text: string;
  className?: string;
}

type TableAlignment = "left" | "center" | "right" | undefined;

function hasUnescapedPipe(line: string): boolean {
  let inCode = false;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (ch === "\\" && line[i + 1] !== undefined) {
      i += 1;
      continue;
    }
    if (ch === "`") {
      inCode = !inCode;
      continue;
    }
    if (ch === "|" && !inCode) return true;
  }
  return false;
}

function splitTableRow(line: string): string[] {
  const trimmed = line.trim();
  const cells: string[] = [];
  const pipePositions: number[] = [];
  let current = "";
  let inCode = false;

  for (let i = 0; i < trimmed.length; i += 1) {
    const ch = trimmed[i];
    if (ch === "\\" && trimmed[i + 1] !== undefined) {
      const next = trimmed[i + 1];
      if (next === "|") {
        current += "|";
        i += 1;
        continue;
      }
      if (next === "\\") {
        current += "\\\\";
        i += 1;
        continue;
      }
      current += ch;
      continue;
    }
    if (ch === "`") {
      inCode = !inCode;
      current += ch;
      continue;
    }
    if (ch === "|" && !inCode) {
      pipePositions.push(i);
      cells.push(current);
      current = "";
      continue;
    }
    current += ch;
  }
  cells.push(current);

  if (pipePositions[0] === 0) cells.shift();
  if (pipePositions[pipePositions.length - 1] === trimmed.length - 1) cells.pop();
  return cells.map((cell) => cell.trim());
}

function parseTableDelimiter(line: string): TableAlignment[] | null {
  if (!hasUnescapedPipe(line)) return null;
  const cells = splitTableRow(line);
  if (cells.length === 0) return null;
  const alignments: TableAlignment[] = [];
  for (const cell of cells) {
    if (!/^:?-{3,}:?$/.test(cell)) return null;
    const left = cell.startsWith(":");
    const right = cell.endsWith(":");
    alignments.push(left && right ? "center" : right ? "right" : left ? "left" : undefined);
  }
  return alignments;
}

interface ParsedTable {
  header: string[];
  alignments: TableAlignment[];
  rows: string[][];
  nextIndex: number;
}

function parseTable(lines: string[], startIndex: number): ParsedTable | null {
  const headerLine = lines[startIndex];
  const delimiterLine = lines[startIndex + 1];
  if (!headerLine || !delimiterLine) return null;
  if (!hasUnescapedPipe(headerLine)) return null;
  const alignments = parseTableDelimiter(delimiterLine);
  if (!alignments) return null;
  const header = splitTableRow(headerLine);
  if (header.length !== alignments.length) return null;

  const rows: string[][] = [];
  let index = startIndex + 2;
  while (index < lines.length) {
    const rowLine = lines[index].trim();
    if (!rowLine || !hasUnescapedPipe(rowLine)) break;
    const cells = splitTableRow(rowLine);
    rows.push(header.map((_, columnIndex) => cells[columnIndex] ?? ""));
    index += 1;
  }

  return { header, alignments, rows, nextIndex: index };
}

function isTableStart(lines: string[], index: number): boolean {
  const headerLine = lines[index];
  const delimiterLine = lines[index + 1];
  if (!headerLine || !delimiterLine) return false;
  if (!hasUnescapedPipe(headerLine)) return false;
  const alignments = parseTableDelimiter(delimiterLine);
  if (!alignments) return false;
  return splitTableRow(headerLine).length === alignments.length;
}

function alignmentClass(alignment: TableAlignment): string | undefined {
  return alignment ? `is-${alignment}` : undefined;
}

function isSafeWebUrl(raw: string): boolean {
  try {
    const parsed = new URL(raw.trim());
    return parsed.protocol === "https:" || parsed.protocol === "http:";
  } catch {
    return false;
  }
}

function renderInline(line: string, keyPrefix: string): ReactNode[] {
  const nodes: ReactNode[] = [];
  const tokenRe =
    /(`[^`\n]+`|\*\*[^*\n]+\*\*|~~[^~\n]+~~|\*[^*\n]+\*|\[[^\]\n]+\]\([^)\s]+\))/g;
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  let partIdx = 0;

  while ((match = tokenRe.exec(line)) !== null) {
    if (match.index > lastIndex) {
      nodes.push(line.slice(lastIndex, match.index));
    }
    const token = match[0];
    const key = `${keyPrefix}-${partIdx++}`;

    if (token.startsWith("`") && token.endsWith("`")) {
      nodes.push(
        <code key={key} className="agent-md__code">
          {token.slice(1, -1)}
        </code>,
      );
    } else if (token.startsWith("**") && token.endsWith("**")) {
      nodes.push(
        <strong key={key}>{renderInline(token.slice(2, -2), `${key}-b`)}</strong>,
      );
    } else if (token.startsWith("~~") && token.endsWith("~~")) {
      nodes.push(<del key={key}>{renderInline(token.slice(2, -2), `${key}-s`)}</del>);
    } else if (token.startsWith("*") && token.endsWith("*")) {
      nodes.push(<em key={key}>{renderInline(token.slice(1, -1), `${key}-i`)}</em>);
    } else if (token.startsWith("[")) {
      const linkMatch = /^\[([^\]\n]+)\]\(([^)\s]+)\)$/.exec(token);
      if (linkMatch) {
        const label = linkMatch[1];
        const href = linkMatch[2];
        if (isSafeWebUrl(href)) {
          nodes.push(
            <a
              key={key}
              href={href}
              target="_blank"
              rel="noopener noreferrer"
              className="agent-md__link"
            >
              {label}
            </a>,
          );
        } else {
          // Non-http(s) references (for example file://) render as inert code refs for safety.
          nodes.push(
            <code key={key} className="agent-md__file-ref" title={href}>
              {label}
            </code>,
          );
        }
      } else {
        nodes.push(token);
      }
    } else {
      nodes.push(token);
    }
    lastIndex = match.index + token.length;
  }

  if (lastIndex < line.length) {
    nodes.push(line.slice(lastIndex));
  }
  return nodes;
}

export function AgentMarkdown({ text, className }: AgentMarkdownProps) {
  const normalized = text.replace(/\r\n/g, "\n");
  const lines = normalized.split("\n");
  const blocks: ReactNode[] = [];
  let i = 0;

  while (i < lines.length) {
    const rawLine = lines[i];
    const trimmed = rawLine.trim();

    if (!trimmed) {
      i += 1;
      continue;
    }

    // Fenced code block
    if (trimmed.startsWith("```")) {
      const lang = trimmed.slice(3).trim();
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i].trim().startsWith("```")) {
        codeLines.push(lines[i]);
        i += 1;
      }
      if (i < lines.length) i += 1;
      blocks.push(
        <div key={`code-${i}`} className="agent-md__pre-wrap">
          {lang && <span className="agent-md__lang">{lang}</span>}
          <pre className="agent-md__pre">
            <code>{codeLines.join("\n")}</code>
          </pre>
        </div>,
      );
      continue;
    }

    // GFM pipe table
    const table = parseTable(lines, i);
    if (table) {
      blocks.push(
        <div key={`table-${i}`} className="agent-md__table-wrap">
          <table className="agent-md__table">
            <thead>
              <tr>
                {table.header.map((cell, columnIndex) => (
                  <th
                    key={columnIndex}
                    className={alignmentClass(table.alignments[columnIndex])}
                  >
                    {renderInline(cell, `th-${i}-${columnIndex}`)}
                  </th>
                ))}
              </tr>
            </thead>
            {table.rows.length > 0 && (
              <tbody>
                {table.rows.map((row, rowIndex) => (
                  <tr key={rowIndex}>
                    {row.map((cell, columnIndex) => (
                      <td
                        key={columnIndex}
                        className={alignmentClass(table.alignments[columnIndex])}
                      >
                        {renderInline(cell, `td-${i}-${rowIndex}-${columnIndex}`)}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            )}
          </table>
        </div>,
      );
      i = table.nextIndex;
      continue;
    }

    // Horizontal rule
    if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) {
      blocks.push(<hr key={`hr-${i}`} className="agent-md__hr" />);
      i += 1;
      continue;
    }

    // Heading (h1..h4 mapped cleanly to compact drawer levels)
    const headingMatch = /^(#{1,4})\s+(.*)$/.exec(trimmed);
    if (headingMatch) {
      const level = headingMatch[1].length;
      const content = renderInline(headingMatch[2], `h-${i}`);
      const cls = `agent-md__heading agent-md__h${level}`;
      if (level === 1) blocks.push(<h3 key={`h-${i}`} className={cls}>{content}</h3>);
      else if (level === 2) blocks.push(<h4 key={`h-${i}`} className={cls}>{content}</h4>);
      else blocks.push(<h5 key={`h-${i}`} className={cls}>{content}</h5>);
      i += 1;
      continue;
    }

    // Blockquote
    if (trimmed.startsWith(">")) {
      const quoteLines: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith(">")) {
        quoteLines.push(lines[i].trim().replace(/^>\s?/, ""));
        i += 1;
      }
      blocks.push(
        <blockquote key={`bq-${i}`} className="agent-md__quote">
          {quoteLines.map((ql, idx) => (
            <p key={idx}>{renderInline(ql, `bq-${i}-${idx}`)}</p>
          ))}
        </blockquote>,
      );
      continue;
    }

    // Unordered list
    if (/^[-*]\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^[-*]\s+/.test(lines[i].trim())) {
        items.push(lines[i].trim().replace(/^[-*]\s+/, ""));
        i += 1;
      }
      blocks.push(
        <ul key={`ul-${i}`} className="agent-md__list">
          {items.map((item, idx) => (
            <li key={idx}>{renderInline(item, `ul-${i}-${idx}`)}</li>
          ))}
        </ul>,
      );
      continue;
    }

    // Ordered list
    if (/^\d+\.\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
        items.push(lines[i].trim().replace(/^\d+\.\s+/, ""));
        i += 1;
      }
      blocks.push(
        <ol key={`ol-${i}`} className="agent-md__list is-ordered">
          {items.map((item, idx) => (
            <li key={idx}>{renderInline(item, `ol-${i}-${idx}`)}</li>
          ))}
        </ol>,
      );
      continue;
    }

    // Paragraph (coalesce contiguous plain lines)
    const paraLines: string[] = [];
    while (i < lines.length) {
      const t = lines[i].trim();
      if (
        !t ||
        t.startsWith("```") ||
        t.startsWith(">") ||
        /^#{1,4}\s+/.test(t) ||
        /^[-*]\s+/.test(t) ||
        /^\d+\.\s+/.test(t) ||
        /^(-{3,}|\*{3,}|_{3,})$/.test(t) ||
        isTableStart(lines, i)
      ) {
        break;
      }
      paraLines.push(lines[i]);
      i += 1;
    }
    blocks.push(
      <p key={`p-${i}`} className="agent-md__p">
        {paraLines.map((pl, idx) => (
          <span key={idx}>
            {idx > 0 && <br />}
            {renderInline(pl, `p-${i}-${idx}`)}
          </span>
        ))}
      </p>,
    );
  }

  return <div className={className ? `agent-md ${className}` : "agent-md"}>{blocks}</div>;
}
