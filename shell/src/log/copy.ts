// Copying from a log (wiki: Log widget, "Selection and copy"): the rows on screen are a few of the
// lines held, so a selection's text is built from the model, between its two ends, never read
// from the DOM. What is copied is what is shown: no escapes, no line numbers, the time column when
// it is shown, lines joined by `\n`. The rows holding the two ends stay drawn (LogWidget pins them).

import { plainOf } from "./ansi";
import type { HeldLine, LogBuffer } from "./buffer";

/** An end of a selection: a line's number and an offset in its shown text. */
export interface LogPoint {
  line: number;
  offset: number;
}

/** The text a line shows (and copies): a divider's label, else its text without escapes. */
export function shownText(line: HeldLine, ansi: boolean): string {
  return line.divider ? line.text : plainOf(line.text, ansi);
}

/**
 * The text between `a` and `b` (either order), lines joined by `\n`; `prefix` adds a line's time
 * column; `shown` leaves out the lines a filter hides. Ends outside the held lines are brought to
 * the nearest one.
 */
export function textBetween(buffer: LogBuffer, a: LogPoint, b: LogPoint, ansi: boolean, prefix?: (line: HeldLine) => string, shown?: (n: number) => boolean): { text: string; lines: number } {
  if (buffer.held === 0) return { text: "", lines: 0 };
  const [start, end] = a.line < b.line || (a.line === b.line && a.offset <= b.offset) ? [a, b] : [b, a];
  const from = Math.max(buffer.first, start.line);
  const to = Math.min(buffer.total, end.line);
  const out: string[] = [];
  for (let n = from; n <= to; n += 1) {
    const line = buffer.line(n);
    if (!line || (shown && !shown(n))) continue;
    const text = shownText(line, ansi);
    const s = n === start.line ? start.offset : 0;
    const e = n === end.line ? end.offset : text.length;
    const part = text.slice(s, e);
    out.push(prefix && s === 0 ? prefix(line) + part : part);
  }
  return { text: out.join("\n"), lines: out.length };
}

/** Every held line's text, as {@link textBetween} from the first to the last. */
export function allText(buffer: LogBuffer, ansi: boolean, prefix?: (line: HeldLine) => string, shown?: (n: number) => boolean): { text: string; lines: number } {
  return textBetween(buffer, { line: buffer.first, offset: 0 }, { line: buffer.total, offset: Infinity }, ansi, prefix, shown);
}

/**
 * Where a DOM selection's end falls in the model: the row (`data-line`) holding it and the offset
 * in the row's shown text, counting only the text nodes of its `.log-x` outside `[data-skip]`
 * (the hidden level prefix, the cut note). An end in the gutter is the line's start; an end
 * outside any row is null.
 */
export function pointOf(node: Node | null, offset: number): LogPoint | null {
  if (!node) return null;
  const el = node instanceof Element ? node : node.parentElement;
  const row = el?.closest<HTMLElement>("[data-line]");
  const line = Number(row?.dataset.line);
  if (!row || !Number.isInteger(line)) return null;
  const text = row.querySelector(".log-x");
  if (!text?.contains(node)) {
    // In the gutter: the start; after the text (the row's end): its end.
    return { line, offset: node === row && offset >= row.childNodes.length ? Infinity : 0 };
  }
  // The text from the row's text start to the end, shown text nodes only.
  const range = document.createRange();
  range.setStart(text, 0);
  range.setEnd(node, offset);
  let count = 0;
  const walker = document.createTreeWalker(text, NodeFilter.SHOW_TEXT);
  for (let t = walker.nextNode(); t; t = walker.nextNode()) {
    if (!range.intersectsNode(t)) break;
    if (t.parentElement?.closest("[data-skip]")) continue;
    count += t === range.endContainer ? range.endOffset : (t.textContent?.length ?? 0);
  }
  return { line, offset: count };
}
