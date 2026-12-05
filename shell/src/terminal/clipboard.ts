// Copy and paste in a terminal (wiki: Terminal widget, "Input" and "Selection and copy"), the pure
// part: the text a selection copies, and what a paste sends. Tested alone; clipboardControl.ts
// wires them to xterm, the browser's clipboard and the widget's dialog.

import { textBytes } from "./input";

/** A paste over this many bytes (UTF-8) is refused with a note. */
export const PASTE_MAX_BYTES = 1024 * 1024;
/** The lines the multi-line paste question shows. */
export const PASTE_PREVIEW_LINES = 5;
/** A previewed line longer than this is cut with an ellipsis. */
export const PASTE_PREVIEW_CHARS = 160;

const BRACKET_OPEN = "\x1b[200~";
const BRACKET_CLOSE = "\x1b[201~";

/** The part of a buffer line `selectionText` reads (xterm's `IBufferLine`). */
export interface SelectionLine {
  readonly isWrapped: boolean;
  translateToString(trimRight?: boolean, startColumn?: number, endColumn?: number): string;
}

/**
 * A selection as xterm holds it: `x` a column from 0, `y` an absolute buffer row from 0, the end
 * column exclusive (what `getSelectionPosition` gives, whatever its doc comment says).
 */
export interface SelectionRange {
  start: { x: number; y: number };
  end: { x: number; y: number };
}

// CSI and OSC sequences, then any other C0 control but tab, and DEL.
// eslint-disable-next-line no-control-regex -- control characters are what it removes
const ESCAPES = /\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)?|\x1b[@-_]?|[\x00-\x08\x0b-\x1f\x7f]/g;
const NBSP = new RegExp(String.fromCharCode(0xa0), "g");
const TRAILING = /[ \t]+$/;

/** One copied line: no escapes or controls, non-breaking spaces as spaces, no trailing blanks. */
export function cleanLine(line: string): string {
  return line.replace(ESCAPES, "").replace(NBSP, " ").replace(TRAILING, "");
}

/**
 * The text of a selection: rows xterm marks as wrapped joined to the row before into one line
 * (their own trailing blanks kept, as they are part of the line), then each line cleaned.
 */
export function selectionText(getLine: (y: number) => SelectionLine | undefined, range: SelectionRange): string {
  const { start, end } = range;
  const lines: string[] = [];
  for (let y = start.y; y <= end.y; y += 1) {
    const line = getLine(y);
    if (!line) continue;
    const text = line.translateToString(false, y === start.y ? start.x : 0, y === end.y ? end.x : undefined);
    const last = lines.length - 1;
    if (y > start.y && line.isWrapped && last >= 0) lines[last] = `${lines[last] ?? ""}${text}`;
    else lines.push(text);
  }
  return lines.map(cleanLine).join("\n");
}

/** What a paste does: nothing, refuse it, ask first, or send these bytes. */
export type PastePlan =
  | { kind: "empty" }
  | { kind: "refuse"; bytes: number }
  | { kind: "ask"; lines: number; preview: string[]; data: Uint8Array }
  | { kind: "send"; data: Uint8Array };

const NEWLINE = /\r\n|\r|\n/;

/**
 * The plan for pasting `text`. Newlines go out as CR, as a typed Enter (xterm does the same);
 * with `bracketed` (the program set mode 2004) the text is wrapped in the markers, any marker
 * inside it removed so a paste cannot close the bracket early. Without it, a text holding a
 * newline is asked about first when `warn`. Over {@link PASTE_MAX_BYTES} it is refused.
 */
export function pastePlan(text: string, opts: { bracketed: boolean; warn: boolean; max?: number }): PastePlan {
  const max = opts.max ?? PASTE_MAX_BYTES;
  if (text === "") return { kind: "empty" };
  // A UTF-8 text has at least as many bytes as UTF-16 units: a huge one is refused unencoded.
  if (text.length > max) return { kind: "refuse", bytes: text.length };
  const size = textBytes(text).length;
  if (size > max) return { kind: "refuse", bytes: size };
  const body = text.replace(/\r?\n/g, "\r");
  if (opts.bracketed) {
    const inner = body.split(BRACKET_OPEN).join("").split(BRACKET_CLOSE).join("");
    return { kind: "send", data: textBytes(BRACKET_OPEN + inner + BRACKET_CLOSE) };
  }
  const data = textBytes(body);
  if (!opts.warn || !NEWLINE.test(text)) return { kind: "send", data };
  const all = text.split(NEWLINE);
  if (all.length > 1 && all[all.length - 1] === "") all.pop();
  const preview = all.slice(0, PASTE_PREVIEW_LINES).map((line) => {
    const shown = line.replace(ESCAPES, "");
    return shown.length > PASTE_PREVIEW_CHARS ? `${shown.slice(0, PASTE_PREVIEW_CHARS)}…` : shown;
  });
  return { kind: "ask", lines: all.length, preview, data };
}
