// Links in the terminal's output (wiki: Terminal widget, "Links"): the log's detection
// (log/links.ts: the schemes, the loopback `http:` hosts, the path forms, 4,000 characters and 20
// links a line) run on the rows xterm draws. A program's line may wrap over several rows, so the
// rows of one logical line are read together, cell by cell, and each character keeps the cell it
// was drawn in (a wide character takes two). Pure: no xterm, no DOM; linkProvider.ts plugs it in.

import type { TerminalLinkEvent } from "@papote/plugin";
import { detectLinks, isAbsolutePath, LINK_LINE_MAX, logUrlOf, resolveLogPath, type LinkSpan } from "../log/links";
import { t } from "./strings";

/** A cell, as xterm's `IBufferCell` gives it. */
export interface LinkCell {
  getChars(): string;
  /** 1, 2 for a wide character, 0 for the cell a wide character's second half takes. */
  getWidth(): number;
}

/** A row, as xterm's `IBufferLine` gives it. */
export interface LinkRow {
  readonly isWrapped: boolean;
  readonly length: number;
  getCell(x: number): LinkCell | undefined;
}

/** The buffer, as xterm's `IBuffer` gives it: rows from 0. */
export interface LinkBuffer {
  getLine(y: number): LinkRow | undefined;
}

/** A cell position, from 1, as xterm's `IBufferRange` takes it. */
export interface CellAt {
  x: number;
  y: number;
}

/** A link found in the output: what it is and the cells it covers, both ends included. */
export interface TerminalLink {
  span: LinkSpan;
  start: CellAt;
  end: CellAt;
}

/** The text of one logical line and, for each UTF-16 unit of it, the cell it is drawn in. */
interface LogicalLine {
  text: string;
  cells: CellAt[];
  widths: number[];
}

/**
 * The logical line holding row `y` (from 0): the rows before it it continues and those that
 * continue it. Null once it passes {@link LINK_LINE_MAX} characters: such a line has no links.
 */
function logicalLine(buffer: LinkBuffer, y: number): LogicalLine | null {
  let first = y;
  let before = 0;
  for (let line = buffer.getLine(first); first > 0 && line?.isWrapped; line = buffer.getLine(first)) {
    first -= 1;
    before += buffer.getLine(first)?.length ?? 0;
    if (before > LINK_LINE_MAX) return null;
  }
  let text = "";
  const cells: CellAt[] = [];
  const widths: number[] = [];
  for (let row = first, line = buffer.getLine(row); line && (row === first || line.isWrapped); row += 1, line = buffer.getLine(row)) {
    for (let x = 0; x < line.length; x += 1) {
      const cell = line.getCell(x);
      const width = cell?.getWidth() ?? 1;
      if (width === 0) continue;
      const chars = cell?.getChars() || " ";
      for (let i = 0; i < chars.length; i += 1) {
        cells.push({ x: x + 1, y: row + 1 });
        widths.push(width);
      }
      text += chars;
    }
    // The last row may be padded with blanks; past one more row it is too long, whatever ends it.
    if (text.length > LINK_LINE_MAX + line.length) return null;
  }
  text = text.trimEnd();
  return text.length > LINK_LINE_MAX ? null : { text, cells, widths };
}

/**
 * The links of the logical line that row `row` (from 1, xterm's `provideLinks`) belongs to, those
 * that cover a cell of that row: a URL or a path wrapped over two rows is found from either.
 */
export function linksAtRow(buffer: LinkBuffer, row: number): TerminalLink[] {
  const line = logicalLine(buffer, row - 1);
  if (!line) return [];
  const out: TerminalLink[] = [];
  for (const span of detectLinks(line.text)) {
    const start = line.cells[span.from];
    const last = span.to - 1;
    const endCell = line.cells[last];
    if (!start || !endCell) continue;
    const end = { x: endCell.x + (line.widths[last] ?? 1) - 1, y: endCell.y };
    if (start.y <= row && end.y >= row) out.push({ span, start, end });
  }
  return out;
}

/**
 * The `link` event of `span`, found at buffer line `at` (from 1). `resolved` is the path against
 * `cwd`, absent for an absolute path, one that climbs above the root, or when there is no `cwd`.
 */
export function terminalLinkEvent(span: LinkSpan, at: number, cwd: string | undefined): TerminalLinkEvent {
  if (span.kind === "url") return { kind: "url", href: span.href, at };
  const event: TerminalLinkEvent = { kind: "path", path: span.path, at };
  if (cwd !== undefined && !isAbsolutePath(span.path)) {
    const resolved = resolveLogPath(span.path, cwd);
    if (resolved !== undefined) event.resolved = resolved;
  }
  if (span.line !== undefined) event.line = span.line;
  if (span.col !== undefined) event.col = span.col;
  return event;
}

/** The address an OSC 8 link may open, by the same rule as a URL in the text, or null. */
export function oscLinkUrl(uri: string): string | null {
  return logUrlOf(uri);
}

/** Whether a click activates a link: Ctrl, or Cmd on a Mac. A plain click selects. */
export function isLinkClick(e: { ctrlKey: boolean; metaKey: boolean; button?: number }): boolean {
  return (e.button === undefined || e.button === 0) && (e.ctrlKey || e.metaKey);
}

/** Whether the keyboard is a Mac's, whose link key is Cmd. */
export function macKeys(): boolean {
  return typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);
}

/** A hovered link's tooltip: where it goes, and the click that goes there. */
export function linkTooltip(event: TerminalLinkEvent, mac: boolean, locale?: string): string {
  const key = mac ? "Cmd" : "Ctrl";
  if (event.kind === "url") return t("term.link.url", { href: event.href, key });
  const target = event.resolved ?? event.path;
  if (event.line === undefined) return t("term.link.path", { path: target, key });
  if (event.col === undefined) return t("term.link.pathLine", { path: target, line: event.line, key }, locale);
  return t("term.link.pathLineCol", { path: target, line: event.line, col: event.col, key }, locale);
}
