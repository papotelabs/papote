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

// CSI and OSC sequences, then any other escape, any C0 control but tab and LF, DEL and the C1
// controls (\x9b is CSI on its own). One global pass leaves no ESC: an ESC outside a sequence is
// matched by the third part on its own.
const ESCAPE_PARTS = [
  String.raw`\x1b\[[0-?]*[ -/]*[@-~]`, // CSI
  String.raw`\x1b\][^\x07\x1b\n]*(?:\x07|\x1b\\)?`, // OSC, ended by BEL or ST (or by nothing, up to the line's end)
  String.raw`\x1b[@-_]?`, // any other escape
  String.raw`[\x00-\x08\x0b-\x1f\x7f-\x9f]`, // C0 controls but tab and LF, DEL, C1 controls
];
const ESCAPES = new RegExp(ESCAPE_PARTS.join("|"), "g");
const NBSP = new RegExp(String.fromCodePoint(0xa0), "g");

/** `line` without the spaces and tabs that end it. A loop, not a `$`-anchored regex: those are quadratic on a long run of blanks followed by a letter. */
function trimBlanksEnd(line: string): string {
  let end = line.length;
  while (end > 0 && (line[end - 1] === " " || line[end - 1] === "\t")) end -= 1;
  return line.slice(0, end);
}

/** One copied line: no escapes or controls, non-breaking spaces as spaces, no trailing blanks. */
export function cleanLine(line: string): string {
  return trimBlanksEnd(line.replace(ESCAPES, "").replace(NBSP, " "));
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

/**
 * The text a paste may send: newlines as LF, then every escape sequence, ESC and C0/C1 control but
 * tab and LF removed. No ESC is left, so no pasted bytes can close the bracket early (a marker
 * rebuilt from the pieces around a removed one included), and the question previews what is sent.
 */
function pasteText(text: string): string {
  return text.replace(/\r\n?/g, "\n").replace(ESCAPES, "");
}

/**
 * The plan for pasting `text`, cleaned by {@link pasteText}. Newlines go out as CR, as a typed
 * Enter (xterm does the same); with `bracketed` (the program set mode 2004) the text is wrapped in
 * the markers. Without it, a text holding a newline is asked about first when `warn`. Over
 * {@link PASTE_MAX_BYTES} it is refused.
 */
export function pastePlan(text: string, opts: { bracketed: boolean; warn: boolean; max?: number }): PastePlan {
  const max = opts.max ?? PASTE_MAX_BYTES;
  if (text === "") return { kind: "empty" };
  // A UTF-8 text has at least as many bytes as UTF-16 units: a huge one is refused unencoded.
  if (text.length > max) return { kind: "refuse", bytes: text.length };
  const size = textBytes(text).length;
  if (size > max) return { kind: "refuse", bytes: size };
  const clean = pasteText(text);
  if (clean === "") return { kind: "empty" };
  const body = clean.replaceAll("\n", "\r");
  if (opts.bracketed) return { kind: "send", data: textBytes(BRACKET_OPEN + body + BRACKET_CLOSE) };
  const data = textBytes(body);
  if (!opts.warn || !clean.includes("\n")) return { kind: "send", data };
  const all = clean.split("\n");
  if (all.length > 1 && all.at(-1) === "") all.pop();
  const preview = all.slice(0, PASTE_PREVIEW_LINES).map((line) =>
    line.length > PASTE_PREVIEW_CHARS ? `${line.slice(0, PASTE_PREVIEW_CHARS)}…` : line,
  );
  return { kind: "ask", lines: all.length, preview, data };
}
