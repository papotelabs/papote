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
  type SymbolKind,
  type Tone,
  SYMBOL_KINDS,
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

/**
 * A symbol of the file, placed: `from`..`to` its whole extent, `selFrom`..`selTo` its name, and
 * the symbols inside it.
 */
export interface SymbolMark {
  name: string;
  kind: SymbolKind;
  detail: string | null;
  from: number;
  to: number;
  selFrom: number;
  selTo: number;
  children: SymbolMark[];
}

/** An inlay hint, placed: drawn at `pos`; `kind` decides which side of the cursor it keeps to. */
export interface HintMark {
  pos: number;
  label: string;
  kind: "type" | "parameter" | null;
  paddingLeft: boolean;
  paddingRight: boolean;
  tooltip: string | null;
}

/** A range that can be folded, placed: from the start of its first line (`from`) to the end of its last (`to`). */
export interface FoldMark {
  from: number;
  to: number;
  kind: "comment" | "imports" | "region" | null;
}

/** One contributor's marks, placed in the buffer. */
export interface ContributionMarks {
  by: Contributor;
  gutter: GutterMark[];
  diagnostics: DiagnosticMark[];
  lens: LensMark[];
  changes: ChangeMark[];
  symbols: SymbolMark[];
  hints: HintMark[];
  folds: FoldMark[];
}

/**
 * A change bar, placed. `added` and `modified` cover the lines starting at `from` through the one
 * starting at `to` (both line starts); `removed` sits at `from === to`, the start of the line the
 * wedge is drawn on: at its bottom edge (`below`), or at the top of line 1 for "before the first line".
 */
export interface ChangeMark {
  kind: "added" | "modified" | "removed";
  from: number;
  to: number;
  below: boolean;
  title: string | null;
}

/** At most this many items of one contributor are kept (a runaway linter). */
export const MAX_ITEMS = 5000;
export const MAX_TEXT = 4000;

const TONES: ReadonlySet<unknown> = new Set<Tone>(["neutral", "primary", "success", "warning", "danger"]);
const SEVERITIES: ReadonlySet<unknown> = new Set<DiagnosticSeverity>(["error", "warning", "info", "hint"]);

/** The editor slot a full id names (`files.editor.lens` → `lens`), or null. */
export function slotNameOf(id: string): EditorSlotName | null {
  const last = id.slice(id.lastIndexOf(".") + 1);
  // Slot ids are lower-case kebab (`files.editor.type-definition`); the editor's own name is camelCase.
  const name = last.replace(/-([a-z])/g, (_m, c: string) => c.toUpperCase());
  return id.includes(".") && (EDITOR_SLOT_NAMES as readonly string[]).includes(name) ? (name as EditorSlotName) : null;
}

/** A non-empty string, cut to `max`; else null. */
export const str = (v: unknown, max = MAX_TEXT): string | null => (typeof v === "string" && v !== "" ? v.slice(0, max) : null);
/** Whether `v` is a whole number. */
export const whole = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v);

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

/** A change bar as written (`ChangeItem`): a known kind and whole line numbers inside the text; else none. */
export function changeOf(item: unknown, frame: Frame): ChangeMark | null {
  if (!isRecord(item) || !whole(item.from)) return null;
  const kind = item.kind;
  if (kind !== "added" && kind !== "modified" && kind !== "removed") return null;
  const title = str(item.title, 500);
  if (kind === "removed") {
    if (item.from < 0 || item.from > frame.doc.lines) return null;
    const pos = lineStartOf(frame, Math.max(1, item.from));
    return pos === null ? null : { kind, from: pos, to: pos, below: item.from >= 1, title };
  }
  const to = whole(item.to) ? item.to : item.from;
  if (item.from < 1 || to < item.from || item.from > frame.doc.lines) return null;
  const a = lineStartOf(frame, item.from);
  const b = lineStartOf(frame, Math.min(to, frame.doc.lines));
  return a === null || b === null ? null : { kind, from: a, to: Math.max(a, b), below: false, title };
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

/** The deepest a symbol tree is read: a runaway nesting is cut. */
const MAX_SYMBOL_DEPTH = 24;

/** A symbol as written (`SymbolItem`) with its children; `budget` bounds the symbols read in all. */
function symbolOf(item: unknown, frame: Frame, budget: { left: number }, depth: number): SymbolMark | null {
  if (!isRecord(item) || budget.left <= 0 || depth > MAX_SYMBOL_DEPTH) return null;
  const name = str(item.name, 500);
  const range = isRecord(item.range) ? item.range : null;
  const from = range ? posOf(frame, range.from, 1) : null;
  if (!name || !range || from === null) return null;
  const to = Math.max(from, posOf(frame, range.to, -1) ?? from);
  const selection = isRecord(item.selection) ? item.selection : range;
  const selFrom = posOf(frame, selection.from, 1) ?? from;
  const selTo = Math.max(selFrom, posOf(frame, selection.to, -1) ?? selFrom);
  const kind = (SYMBOL_KINDS as readonly unknown[]).includes(item.kind) ? (item.kind as SymbolKind) : "variable";
  budget.left -= 1;
  const children = Array.isArray(item.children) ? item.children.flatMap((c: unknown) => { const s = symbolOf(c, frame, budget, depth + 1); return s ? [s] : []; }) : [];
  return { name, kind, detail: str(item.detail, 500), from, to, selFrom, selTo, children };
}

/** An inlay hint as written (`InlayHintItem`): a label and a place inside the text; else none. */
function hintOf(item: unknown, frame: Frame): HintMark | null {
  if (!isRecord(item)) return null;
  const label = str(item.label, 200);
  const kind = item.kind === "type" || item.kind === "parameter" ? item.kind : null;
  // A type hint follows the text typed at its place; a parameter hint stays before it.
  const pos = posOf(frame, item.at, kind === "parameter" ? -1 : 1);
  if (!label || pos === null) return null;
  return { pos, label, kind, paddingLeft: item.paddingLeft === true, paddingRight: item.paddingRight === true, tooltip: str(item.tooltip, 1000) };
}

/** A foldable range as written (`FoldItem`): two lines, the second after the first, the first inside the text; else none. */
function foldOf(item: unknown, frame: Frame): FoldMark | null {
  if (!isRecord(item) || !whole(item.from) || !whole(item.to)) return null;
  const last = Math.min(item.to, frame.doc.lines);
  if (item.from < 1 || last <= item.from) return null;
  const from = lineStartOf(frame, item.from);
  if (from === null) return null;
  const to = mapped(frame, frame.doc.line(last).to, -1);
  const kind = item.kind === "comment" || item.kind === "imports" || item.kind === "region" ? item.kind : null;
  return { from, to: Math.max(from, to), kind };
}

/** One edit of a formatter, placed: `from`..`to` of the buffer is replaced by `insert`. */
export interface FormatEdit {
  from: number;
  to: number;
  insert: string;
}

/**
 * What the `format` slot answered: the best contributor's edits (sorted, none that change nothing),
 * how many contributors answered at all (none: no formatter), and `bad` when its edits overlap or
 * leave the text, so none was applied.
 */
export interface FormatAnswer {
  edits: FormatEdit[];
  formatters: number;
  bad: boolean;
}

/** The `format` slot's results, placed in the buffer `frame`: the highest-priority contributor with edits wins. */
export function formatOf(results: readonly unknown[], frame: Frame): FormatAnswer {
  const ranked = results.flatMap((r) => { const by = contributorOf(r, true); return by?.slot === "format" ? [{ r, priority: by.priority }] : []; });
  ranked.sort((a, b) => b.priority - a.priority);
  for (const { r } of ranked) {
    if (!isRecord(r) || !Array.isArray(r.items) || r.items.length === 0) continue;
    const edits: FormatEdit[] = [];
    for (const item of r.items.slice(0, MAX_ITEMS)) {
      const from = isRecord(item) ? posOf(frame, item.from, 1) : null;
      const to = isRecord(item) ? posOf(frame, item.to, -1) : null;
      if (!isRecord(item) || from === null || to === null || to < from || typeof item.insert !== "string") return { edits: [], formatters: ranked.length, bad: true };
      if (frame.doc.sliceString(from, to) !== item.insert) edits.push({ from, to, insert: item.insert });
    }
    edits.sort((a, b) => a.from - b.from || a.to - b.to);
    if (edits.some((e, i) => i > 0 && e.from < (edits[i - 1]?.to ?? 0))) return { edits: [], formatters: ranked.length, bad: true };
    return { edits, formatters: ranked.length, bad: false };
  }
  return { edits: [], formatters: ranked.length, bad: false };
}

/** One highlight of a symbol's other occurrences, placed: `read`, `write` or a plain `text` match. */
export interface HighlightMark {
  from: number;
  to: number;
  kind: "text" | "read" | "write";
}

/**
 * The `highlights` slot's ranges: the best contributor that has any (priority order), at most
 * {@link MAX_ITEMS}, sorted, an empty or malformed one left out.
 */
export function highlightsOf(results: readonly unknown[], frame: Frame): HighlightMark[] {
  const ranked = results.flatMap((r) => { const by = contributorOf(r, true); return by?.slot === "highlights" ? [{ r, priority: by.priority }] : []; });
  for (const { r } of ranked.sort((a, b) => b.priority - a.priority)) {
    if (!isRecord(r) || !Array.isArray(r.items)) continue;
    const marks = r.items.slice(0, MAX_ITEMS).flatMap((item: unknown): HighlightMark[] => {
      if (!isRecord(item)) return [];
      const from = posOf(frame, item.from, 1);
      const to = posOf(frame, item.to, -1);
      if (from === null || to === null || to <= from) return [];
      return [{ from, to, kind: item.kind === "read" || item.kind === "write" ? item.kind : "text" }];
    });
    if (marks.length) return marks.sort((a, b) => a.from - b.from);
  }
  return [];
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

/** Places one result's items of a pushed slot (gutter, diagnostics, lens, changes, symbols, inlay hints, folding); others place nothing. */
export function marksOf(by: Contributor, items: unknown, frame: Frame): ContributionMarks {
  const list = Array.isArray(items) ? items.slice(0, MAX_ITEMS) : [];
  const keep = <T,>(read: (item: unknown, frame: Frame) => T | null): T[] => list.flatMap((i) => { const m = read(i, frame); return m ? [m] : []; });
  return {
    by,
    gutter: by.slot === "gutter" ? keep(gutterOf) : [],
    diagnostics: by.slot === "diagnostics" ? keep(diagnosticOf) : [],
    lens: by.slot === "lens" ? keep(lensOf) : [],
    changes: by.slot === "changes" ? keep(changeOf) : [],
    symbols: by.slot === "symbols" ? (() => { const budget = { left: MAX_ITEMS }; return keep((i, f) => symbolOf(i, f, budget, 0)); })() : [],
    hints: by.slot === "inlayHints" ? keep(hintOf) : [],
    folds: by.slot === "folding" ? keep(foldOf) : [],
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

/** A place an item names, and who named it. */
interface NamedPlace {
  plugin: string;
  path: string;
  line: number;
  col: number | null;
}

/**
 * The places `slot`'s results name, each with what `extra` reads of its item: best contributor
 * first, a place named by two contributors once (one choice).
 */
function placesOf<T extends object>(results: readonly unknown[], slot: string, extra: (item: Record<string, unknown>) => T): (NamedPlace & T)[] {
  const found = results.flatMap((r) => {
    const by = contributorOf(r, true);
    if (by?.slot !== slot || !isRecord(r) || !Array.isArray(r.items)) return [];
    return r.items.flatMap((item: unknown) => {
      if (!isRecord(item)) return [];
      const path = str(item.path, 4096);
      if (!path || !whole(item.line) || item.line < 1) return [];
      const col = whole(item.col) && item.col >= 0 ? item.col : null;
      return [{ priority: by.priority, place: { plugin: by.plugin, path, line: item.line, col, ...extra(item) } }];
    });
  });
  found.sort((a, b) => b.priority - a.priority);
  const seen = new Set<string>();
  return found.flatMap(({ place }) => {
    const key = `${place.path}\u0000${place.line}\u0000${place.col ?? ""}`;
    if (seen.has(key)) return [];
    seen.add(key);
    return [place];
  });
}

/** The places `slot`'s results name, best contributor first, a place named twice once. */
export function definitionsOf(results: readonly unknown[], slot: PlaceSlot = "definition"): Definition[] {
  return placesOf(results, slot, (item) => ({ title: str(item.title, 200) }));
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
  return placesOf(results, "references", (item) => ({ text: str(item.text, 200) }));
}
