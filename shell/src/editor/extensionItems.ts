// The editor's extension points, as data (wiki: Code editor widget, "Extension points"): reading
// what `<source>.extend` and `<source>.live` answer into marks placed in the buffer. No DOM and no
// CodeMirror view here. A result is placed against the text it was computed for: the buffer now
// (a live answer whose `rev` is the buffer's) or the saved text at `base` (an `.extend` answer),
// whose positions are then mapped through the edits made since (`mine`). Anything malformed is
// left out, never thrown: another plugin's data must not break the editor.

import type { ChangeSet, Text } from "@codemirror/state";
import {
  EDITOR_SLOT_NAMES,
  type ActionCardEntry,
  type DiagnosticSeverity,
  type EditorAction,
  type EditorSlotName,
  type Tone,
} from "@papote/plugin";
import { isRecord } from "../api/patch";

/** Who said it: one contribution of one plugin to one slot. */
export interface Contributor {
  /** `<slot>\u0000<plugin>\u0000<contribution>`: a newer answer of the same replaces its marks. */
  key: string;
  slot: EditorSlotName;
  plugin: string;
  priority: number;
  /** From a live answer (about the unsaved text). */
  live: boolean;
}

export interface GutterMark {
  /** The start of its line. */
  pos: number;
  icon: string;
  tone: Tone;
  title: string;
  action: EditorAction | null;
}

export interface DiagnosticMark {
  from: number;
  to: number;
  severity: DiagnosticSeverity;
  message: string;
  source: string | null;
  code: string | null;
}

export interface LensMark {
  pos: number;
  items: { title: string; icon: string | null; action: EditorAction | null }[];
}

/** One contributor's marks, placed in the buffer. */
export interface ContributionMarks {
  by: Contributor;
  gutter: GutterMark[];
  diagnostics: DiagnosticMark[];
  lens: LensMark[];
}

/** At most this many items of one contributor are kept (a runaway linter). */
export const MAX_ITEMS = 5000;
const MAX_TEXT = 4000;

const TONES: ReadonlySet<unknown> = new Set<Tone>(["neutral", "primary", "success", "warning", "danger"]);
const SEVERITIES: ReadonlySet<unknown> = new Set<DiagnosticSeverity>(["error", "warning", "info", "hint"]);

/** The editor slot a full id names (`files.editor.lens` → `lens`), or null. */
export function slotNameOf(id: string): EditorSlotName | null {
  const last = id.slice(id.lastIndexOf(".") + 1);
  // Slot ids are lower-case kebab (`files.editor.type-definition`); the editor's own name is camelCase.
  const name = last === "type-definition" ? "typeDefinition" : last;
  return id.includes(".") && (EDITOR_SLOT_NAMES as readonly string[]).includes(name) ? (name as EditorSlotName) : null;
}

const str = (v: unknown, max = MAX_TEXT): string | null => (typeof v === "string" && v !== "" ? v.slice(0, max) : null);
const whole = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v);

/** Where the text is placed: `doc` the text the result is about, `toBuffer` its map to the buffer (null: it is the buffer). */
export interface Frame {
  doc: Text;
  toBuffer: ChangeSet | null;
}

/** A line (1-based) and column (0-based, UTF-16) of `frame.doc` as a buffer position; null off the text. */
export function posOf(frame: Frame, at: unknown, assoc: -1 | 1 = 1): number | null {
  if (!isRecord(at) || !whole(at.line) || at.line < 1 || at.line > frame.doc.lines) return null;
  const line = frame.doc.line(at.line);
  const col = whole(at.col) ? Math.max(0, Math.min(at.col, line.length)) : 0;
  return mapped(frame, line.from + col, assoc);
}

/** The start of line `n` of `frame.doc`, in the buffer; null off the text. */
function lineStartOf(frame: Frame, n: unknown): number | null {
  if (!whole(n) || n < 1 || n > frame.doc.lines) return null;
  return mapped(frame, frame.doc.line(n).from, -1);
}

function mapped(frame: Frame, pos: number, assoc: -1 | 1): number {
  return frame.toBuffer ? frame.toBuffer.mapPos(pos, assoc) : pos;
}

/** A click's action, as written; anything else is none. */
export function actionOf(v: unknown): EditorAction | null {
  if (!isRecord(v)) return null;
  const link = str(v.link, 2048);
  if (link) return { link };
  const handler = str(v.handler, 128);
  if (handler) return isRecord(v.args) ? { handler, args: v.args } : { handler };
  const popover = str(v.popover, 128);
  if (popover) return { popover };
  return isRecord(v.card) ? cardActionOf(v.card) : null;
}

/** The most entries of a gutter card that are drawn. */
const MAX_CARD_ENTRIES = 8;

/** A gutter card as written: a title, and entries with a label and a link or a handler; anything else is none. */
function cardActionOf(card: Record<string, unknown>): EditorAction | null {
  const title = str(card.title, 200);
  if (!title) return null;
  const items = Array.isArray(card.items)
    ? card.items.slice(0, MAX_CARD_ENTRIES).flatMap((i: unknown): ActionCardEntry[] => {
        if (!isRecord(i)) return [];
        const label = str(i.label, 200);
        const link = str(i.link, 2048);
        const handler = str(i.handler, 128);
        if (!label || (!link && !handler)) return [];
        const entry: ActionCardEntry = { label };
        const icon = str(i.icon, 64);
        if (icon) entry.icon = icon;
        if (link) entry.link = link;
        else if (handler) {
          entry.handler = handler;
          if (isRecord(i.args)) entry.args = i.args;
        }
        return [entry];
      })
    : [];
  const text = str(card.text, 1000);
  return { card: { title, ...(text ? { text } : {}), ...(items.length ? { items } : {}) } };
}

function gutterOf(item: unknown, frame: Frame): GutterMark | null {
  if (!isRecord(item)) return null;
  const pos = lineStartOf(frame, item.line);
  const title = str(item.title, 500);
  if (pos === null || !title) return null;
  const tone = TONES.has(item.tone) ? (item.tone as Tone) : "neutral";
  return { pos, icon: str(item.icon, 64) ?? "", tone, title, action: actionOf(item.action) };
}

function diagnosticOf(item: unknown, frame: Frame): DiagnosticMark | null {
  if (!isRecord(item)) return null;
  const from = posOf(frame, item.from, 1);
  const to = posOf(frame, item.to ?? item.from, -1);
  const message = str(item.message);
  if (from === null || to === null || !message) return null;
  const severity = SEVERITIES.has(item.severity) ? (item.severity as DiagnosticSeverity) : "error";
  return { from, to: Math.max(from, to), severity, message, source: str(item.source, 200), code: str(item.code, 200) };
}

function lensOf(item: unknown, frame: Frame): LensMark | null {
  if (!isRecord(item) || !Array.isArray(item.items)) return null;
  const pos = lineStartOf(frame, item.line);
  if (pos === null) return null;
  const items = item.items.flatMap((i: unknown) => {
    if (!isRecord(i)) return [];
    const title = str(i.title, 200);
    return title ? [{ title, icon: str(i.icon, 64), action: actionOf(i.action) }] : [];
  });
  return items.length > 0 ? { pos, items } : null;
}

/** A result's contributor; null when it lacks `plugin`, or names a slot that is not an editor's. */
export function contributorOf(result: unknown, live: boolean): Contributor | null {
  if (!isRecord(result)) return null;
  const plugin = str(result.plugin, 64);
  const slotId = str(result.slot, 256);
  const slot = slotId ? slotNameOf(slotId) : null;
  if (!plugin || !slot) return null;
  const contribution = str(result.contribution, 128) ?? "";
  const priority = whole(result.priority) ? result.priority : 0;
  return { key: `${slot}\u0000${plugin}\u0000${contribution}`, slot, plugin, priority, live };
}

/** Places one result's items of a pushed slot (gutter, diagnostics, lens); others place nothing. */
export function marksOf(by: Contributor, items: unknown, frame: Frame): ContributionMarks {
  const list = Array.isArray(items) ? items.slice(0, MAX_ITEMS) : [];
  const keep = <T,>(read: (item: unknown, frame: Frame) => T | null): T[] => list.flatMap((i) => { const m = read(i, frame); return m ? [m] : []; });
  return {
    by,
    gutter: by.slot === "gutter" ? keep(gutterOf) : [],
    diagnostics: by.slot === "diagnostics" ? keep(diagnosticOf) : [],
    lens: by.slot === "lens" ? keep(lensOf) : [],
  };
}

/** The `rev` a result was computed for: its own, else the one the request carried. */
export function revOf(result: unknown, sent: number): number {
  return isRecord(result) && whole(result.rev) ? result.rev : sent;
}

/** The results of an answer, or null when it is not `{ results: [...] }`. */
export function resultsOf(answer: unknown): { results: unknown[]; resync: boolean } | null {
  if (!isRecord(answer)) return null;
  if (answer.resync === true) return { results: [], resync: true };
  return Array.isArray(answer.results) ? { results: answer.results, resync: false } : null;
}

/** A hover's sections, from the `hover` slot's results at the buffer now. */
export interface HoverSection {
  plugin: string;
  priority: number;
  markdown: string;
  from: number | null;
  to: number | null;
}

export function hoversOf(results: readonly unknown[], frame: Frame): HoverSection[] {
  return results.flatMap((r) => {
    const by = contributorOf(r, true);
    if (by?.slot !== "hover" || !isRecord(r) || !Array.isArray(r.items)) return [];
    return r.items.flatMap((item: unknown) => {
      if (!isRecord(item)) return [];
      const markdown = str(item.markdown, 20_000);
      if (!markdown) return [];
      const range = isRecord(item.range) ? item.range : null;
      return [{ plugin: by.plugin, priority: by.priority, markdown, from: range ? posOf(frame, range.from) : null, to: range ? posOf(frame, range.to, -1) : null }];
    });
  }).sort((a, b) => b.priority - a.priority);
}

/** A definition found, as the `navigate` event carries it. */
export interface Definition {
  plugin: string;
  path: string;
  line: number;
  col: number | null;
  title: string | null;
}

/** The slots whose items name one place each (`navigate` goes to it). */
export type PlaceSlot = "definition" | "typeDefinition" | "implementation";

/** The places `slot`'s results name, best contributor first, a place named twice once. */
export function definitionsOf(results: readonly unknown[], slot: PlaceSlot = "definition"): Definition[] {
  const found = results.flatMap((r) => {
    const by = contributorOf(r, true);
    if (by?.slot !== slot || !isRecord(r) || !Array.isArray(r.items)) return [];
    return r.items.flatMap((item: unknown) => {
      if (!isRecord(item)) return [];
      const path = str(item.path, 4096);
      if (!path || !whole(item.line) || item.line < 1) return [];
      return [{ priority: by.priority, plugin: by.plugin, path, line: item.line, col: whole(item.col) && item.col >= 0 ? item.col : null, title: str(item.title, 200) }];
    });
  });
  found.sort((a, b) => b.priority - a.priority);
  // The same place named by two contributors is one choice.
  const seen = new Set<string>();
  return found.flatMap((d) => {
    const key = `${d.path}\u0000${d.line}\u0000${d.col ?? ""}`;
    if (seen.has(key)) return [];
    seen.add(key);
    return [{ plugin: d.plugin, path: d.path, line: d.line, col: d.col, title: d.title }];
  });
}

/** A use of a symbol, as the `references` event carries it. */
export interface Reference {
  plugin: string;
  path: string;
  line: number;
  col: number | null;
  text: string | null;
}

/** The `references` slot's results: best contributor first, a place named twice once. */
export function referencesOf(results: readonly unknown[]): Reference[] {
  const found = results.flatMap((r) => {
    const by = contributorOf(r, true);
    if (by?.slot !== "references" || !isRecord(r) || !Array.isArray(r.items)) return [];
    return r.items.flatMap((item: unknown) => {
      if (!isRecord(item)) return [];
      const path = str(item.path, 4096);
      if (!path || !whole(item.line) || item.line < 1) return [];
      return [{ priority: by.priority, plugin: by.plugin, path, line: item.line, col: whole(item.col) && item.col >= 0 ? item.col : null, text: str(item.text, 200) }];
    });
  });
  found.sort((a, b) => b.priority - a.priority);
  const seen = new Set<string>();
  return found.flatMap((d) => {
    const key = `${d.path}\u0000${d.line}\u0000${d.col ?? ""}`;
    if (seen.has(key)) return [];
    seen.add(key);
    return [{ plugin: d.plugin, path: d.path, line: d.line, col: d.col, text: d.text }];
  });
}

