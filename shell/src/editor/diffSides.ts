// The two sides of a `ui-diff` (wiki: Diff widget): a live document of the
// editor's store, by the `doc` a `ui-code-editor` of the same view opened, or a read-only text the
// shell reads itself through the placing plugin's `<source>.open` and `.read` with `args` (Git:
// `{ path, ref }`). No DOM here: DiffView.tsx draws, diffEditors.ts builds the CodeMirror views.

import { Text } from "@codemirror/state";
import { isRecord } from "../api/patch";
import { textOf } from "../plugins/components";
import { formatSize } from "../ui/lib/fileBrowse";
import { CUT_LINE, readOpen, readPart } from "./session";

/** A handler prefix: the plugin's own handlers (the same rule as the editor's `source`). */
const SOURCE = /^[A-Za-z][A-Za-z0-9_-]*(\.[A-Za-z][A-Za-z0-9_-]*)*$/;
/** The largest pair drawn, both sides' text together (wiki: "Compare view size", 2 MB, *proposed*). */
export const DIFF_MAX_CHARS = 2 * 1024 * 1024;
/** Tries of a read whose file changed between two parts (`changed`), as the editor's load. */
const READ_TRIES = 3;

/** A side as the view gave it, checked. */
export type SideSpec =
  | { kind: "doc"; label: string; doc: string }
  | {
      kind: "source";
      label: string;
      source: string;
      args: Record<string, unknown>;
      /** The `files.editor.*` slots to ask about this side, and the working-tree file it shows (both, or neither). */
      extensions?: string[];
      file?: string | null;
    };

/** The most slot ids a side names (the editor's own bound). */
const MAX_EXTENSIONS = 16;
const MAX_ID = 256;

/** An error the diff tells the view (`error { code, message }`) and shows in its place. */
export class DiffError extends Error {
  constructor(readonly code: string, message: string) {
    super(message);
  }
}

/** A side prop, or null when it is neither shape (`bad-side`). */
export function sideOf(value: unknown): SideSpec | null {
  if (!isRecord(value)) return null;
  const label = textOf(value.label);
  if (typeof value.doc === "string" && value.doc !== "") return { kind: "doc", label, doc: value.doc };
  if (typeof value.source === "string" && SOURCE.test(value.source)) {
    const args = value.args === undefined ? {} : value.args;
    if (!isRecord(args)) return null;
    const ids = Array.isArray(value.extensions) ? value.extensions.filter((v): v is string => typeof v === "string" && v.length <= MAX_ID).slice(0, MAX_EXTENSIONS) : [];
    const file = typeof value.file === "string" && value.file !== "" && value.file.length <= 4096 ? value.file : null;
    const side = { kind: "source" as const, label, source: value.source, args };
    // Slots without a file to ask about (or the reverse) ask nothing.
    return file === null || ids.length === 0 ? side : { ...side, extensions: ids, file };
  }
  return null;
}

/** Calls a handler of the placing plugin's backend. */
export type DiffCall = (handler: string, args: Record<string, unknown>) => Promise<unknown>;

/**
 * The whole text of a `source` side: `.open` with `args`, then `.read` in parts when it sent none.
 * A binary file fails with `binary`, one over the editor's limit with `too-large` (a window cannot
 * be compared), one with a line `.read` cuts with `long-line` (a cut text is not the file's); a
 * file that changes while it is read is read again, up to 3 times.
 */
export async function readSide(call: DiffCall, side: Extract<SideSpec, { kind: "source" }>): Promise<Text> {
  for (let attempt = 1; ; attempt++) {
    try {
      return await readOnce(call, side);
    } catch (error) {
      const changed = isRecord(error) && error.code === "changed";
      if (!changed || attempt >= READ_TRIES) throw error;
    }
  }
}

async function readOnce(call: DiffCall, side: Extract<SideSpec, { kind: "source" }>): Promise<Text> {
  const opened = readOpen(await call(`${side.source}.open`, side.args));
  if ("binary" in opened) throw new DiffError("binary", `${side.label || "A side"} is not text.`);
  if (opened.mode === "window") throw overEditor(side.label);
  if (opened.size > DIFF_MAX_CHARS) throw tooLarge(opened.size, side.label);
  if (opened.readOnlyReason === CUT_LINE) throw cutSide(side.label);
  if (opened.text !== undefined) return textFrom(opened.text);
  const parts: string[] = [];
  let from = 1;
  while (from <= opened.lines) {
    const part = readPart(await call(`${side.source}.read`, { ...side.args, version: opened.version, from, to: opened.lines }));
    if (part.version !== opened.version) throw Object.assign(new Error("The file changed while it was read."), { code: "changed" });
    if (part.from !== from || part.to < from) throw new DiffError("bad-answer", `read answered lines ${part.from} to ${part.to} for ${from}.`);
    if (part.cut !== undefined) throw cutSide(side.label);
    parts.push(part.text);
    from = part.to + 1;
  }
  return textFrom(parts.join("\n"));
}

/**
 * A side with a line `.read` cuts is not compared: its text is less than the file's, and Use a
 * or Use b would put the shortened line into the other side as if it were the file's.
 */
function cutSide(label: string): DiffError {
  return new DiffError(CUT_LINE, `${label || "A side"} has a line too long for the editor to hold whole.`);
}

/**
 * A text as CodeMirror holds it, split as `EditorState` splits a document (`\r\n`, `\r` or `\n`):
 * no line keeps a `\r`, which the browser draws with no height on a line holding nothing else, and
 * a side read here compares with a side that is a document.
 */
export function textFrom(text: string): Text {
  return Text.of(text.split(/\r\n?|\n/));
}

/**
 * A diff over `DIFF_MAX_CHARS`: which limit, and the size that passed it (`size`, both sides' text
 * together, or one side's, `label`, read before its text), so the person knows why it is not drawn
 * (QA: "too large to compare here" alone, after **Load the diff**).
 */
export function tooLarge(size: number, label?: string): DiffError {
  const max = formatSize(DIFF_MAX_CHARS);
  const what = label === undefined ? `Its two sides are ${formatSize(size)} together` : `${label || "A side"} is ${formatSize(size)}`;
  return new DiffError("too-large", `${what}, and a diff is drawn for ${max} at most.`);
}

/** A side the editor itself opens only a window of (over its own limit): its text is never whole. */
export function overEditor(label: string): DiffError {
  return new DiffError("too-large", `${label || "A side"} is larger than the editor holds whole.`);
}

/** Whether the pair is over the limit (UTF-16 units, as CodeMirror counts; about bytes for code). */
export function overLimit(a: Text, b: Text): boolean {
  return a.length + b.length > DIFF_MAX_CHARS;
}

/**
 * What a side is in `mode`: in `resolve`, `b` must be a document (it is the buffer the person
 * resolves into), else `bad-side`.
 */
export function checkSides(a: SideSpec | null, b: SideSpec | null, resolve: boolean): DiffError | null {
  if (!a || !b) return new DiffError("bad-side", "a and b must each be { label, doc } or { label, source, args? }.");
  if (resolve && b.kind !== "doc") return new DiffError("bad-side", "In resolve mode, b must be a document ({ label, doc }).");
  return null;
}
