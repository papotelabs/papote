// Loading and saving a document through the placing plugin's backend (wiki: Code editor widget,
// "The document: open, read, save"): `<source>.open`, then `.read` in parts for a file sent
// without its text; `.save` with the changes since `base`, never the text. A file `open` says
// is a `window` (over the editor's limit) is read a page at a time (window.ts moves the page). And the store of
// documents, by workspace, plugin and the view's `doc` id, which outlives the widget's node.

import type { EditorOpenResult, EditorReadOnlyReason, EditorReadResult, EditorSaveResult, TextChange } from "@papote/plugin";
import { isRecord } from "../api/patch";
import { callError } from "../plugins/runtime";
import { onPluginRemoved } from "../state/pluginRemoval";
import { EditorDocument, type Call, type DocFile, type PageText } from "./document";

/** Tries of a load whose file changed between two parts (`changed`), before it fails. */
const LOAD_TRIES = 3;
/** Changes whose JSON is over this go to `.save` in parts (wiki: 1 MiB). */
export const SAVE_PART_BYTES = 1024 * 1024;
/** Lines of a page in window mode (wiki: `windowLines`, a Files setting, default 2,000). */
export const WINDOW_LINES = 2000;
/**
 * A page stops after this much text, in UTF-16 units (two `.read`s; about 2 MiB of ASCII), however
 * few lines that is (a minified file).
 */
export const PAGE_UNITS = 2 * 1024 * 1024;
/** A line longer than this turns wrapping and syntax colours off for its page (wiki: 10,000). */
export const LONG_LINE = 10_000;

/** Clean documents no node shows that the store keeps; past this the least recently used go (wiki: Code editor widget, "The document store"). */
export const MAX_IDLE_DOCUMENTS = 32;

const documents = new Map<string, EditorDocument>();
/** When each document was last opened or left by a node: a counter, so the order is exact. */
const lastUsed = new Map<string, number>();
let clock = 0;

/** What keeps unsaved buffers past a reload (unsaved.ts): asked at a document's first load, told when one closes. */
export interface UnsavedKeeper {
  /**
   * The buffer an earlier page left unsaved for `doc`, as what puts it in once the file is read
   * (its text and `open`'s facts): that answers false when it does not apply. Null: none. Never rejects.
   */
  find(doc: EditorDocument): Promise<((text: string, file: DocFile) => boolean) | null>;
  /** The document `key` was closed: its kept buffer goes. */
  closed(key: string): void;
}

let keeper: UnsavedKeeper | null = null;

/** Sets (or, with null, drops) what keeps unsaved buffers. */
export function setUnsavedKeeper(next: UnsavedKeeper | null): void {
  keeper = next;
}

/** The store's key of a view's document. */
export function docKey(workspace: string, plugin: string, doc: string): string {
  return `${workspace}\u0000${plugin}\u0000${doc}`;
}

/**
 * The document `key`, made and loaded on first use; an existing one keeps its buffer and takes
 * the new path, source and call (a view reloaded after a failure finds its documents again).
 */
export function openDocument(key: string, path: string, source: string, call: Call, wantWindow = false): EditorDocument {
  lastUsed.set(key, ++clock);
  const known = documents.get(key);
  if (known) {
    known.path = path;
    known.source = source;
    known.call = call;
    return known;
  }
  const doc = new EditorDocument(key, path, source, call);
  doc.wantWindow = wantWindow;
  documents.set(key, doc);
  void loadDocument(doc);
  trimDocuments(key);
  return doc;
}

/**
 * Keeps at most {@link MAX_IDLE_DOCUMENTS} clean documents that no node shows, dropping the least
 * recently used first. Never drops one with unsaved edits or a save running, one a node shows
 * (`emit` set) or a `ui-diff` side follows (an observer), or `keep` (the one just opened). Checked when a document is opened and when a
 * node stops showing one. A dropped document is opened again from disk by the next node that
 * names it (the contract of `doc.close`).
 */
export function trimDocuments(keep?: string, max = MAX_IDLE_DOCUMENTS): void {
  const idle = [...documents.values()].filter((d) => d.emit === null && d.observers.size === 0 && !d.info.dirty && !d.info.saving);
  if (idle.length <= max) return;
  idle.sort((a, b) => (lastUsed.get(a.key) ?? 0) - (lastUsed.get(b.key) ?? 0));
  for (const d of idle.slice(0, idle.length - max)) if (d.key !== keep) closeDocument(d.key);
}

/** A node stopped showing `key`: it counts as used now, and the idle documents are trimmed. */
export function documentLeft(key: string): void {
  if (documents.has(key)) lastUsed.set(key, ++clock);
  trimDocuments();
}

/**
 * A plugin was removed from `workspace`: drops every document it opened, unsaved edits included
 * (nothing can save them now). A reload of the plugin does not call this: its documents stay,
 * dirty ones too, for the reloaded view to find by `doc`.
 */
export function closePluginDocuments(workspace: string, plugin: string): void {
  const prefix = `${workspace}\u0000${plugin}\u0000`;
  for (const key of documents.keys()) {
    if (key.startsWith(prefix)) closeDocument(key);
  }
}

onPluginRemoved(closePluginDocuments);

/** The document `key` when the store has it (a `ui-diff` side names one). */
export function findDocument(key: string): EditorDocument | undefined {
  return documents.get(key);
}

/** Drops a document, unsaved edits included (the command `doc.close`). */
export function closeDocument(key: string): void {
  documents.delete(key);
  lastUsed.delete(key);
  keeper?.closed(key);
}

/** The documents in the store whose key starts with `prefix` (a view's: unsavedList.ts). */
export function documentsOf(prefix: string): EditorDocument[] {
  return [...documents.values()].filter((d) => d.key.startsWith(prefix));
}

/** The documents in the store (tests, and the palette's count later). */
export function documentCount(): number {
  return documents.size;
}

/** Loads the text: `open`, then `read` in parts when `open` sent none. */
export async function loadDocument(doc: EditorDocument): Promise<void> {
  doc.setPhase({ kind: "loading", progress: null });
  for (let attempt = 1; ; attempt++) {
    try {
      await loadOnce(doc);
      return;
    } catch (error) {
      const { code, message } = errorOf(error);
      if (code === "changed" && attempt < LOAD_TRIES) continue;
      doc.setPhase({ kind: "failed", code, message });
      doc.emit?.("error", { code, message });
      return;
    }
  }
}

export class BadAnswer extends Error {
  readonly code = "bad-answer";
}

async function loadOnce(doc: EditorDocument): Promise<void> {
  // A document's first load looks, meanwhile, for the buffer an earlier page left unsaved.
  const kept = doc.generation === 0 ? keeper?.find(doc) : undefined;
  const opened = readOpen(await doc.call(`${doc.source}.open`, { path: doc.path }));
  if ("binary" in opened) {
    doc.setPhase({ kind: "binary" });
    doc.emit?.("error", { code: "binary", message: "The file is not text." });
    return;
  }
  if (opened.mode === "window" || doc.wantWindow) {
    const page = await readPage(doc, opened.version, 1, opened.lines);
    const file = { version: opened.version, eol: opened.eol, encoding: opened.encoding };
    doc.loadedWindow(page, file, opened.lines);
    doc.announceReady();
    return;
  }
  const read = await textOf(doc, opened, (progress) => { doc.setPhase({ kind: "loading", progress }); });
  // A cut line makes the document read-only whatever `open` said (an older backend says nothing).
  const reason = read.cut === null ? (opened.readOnlyReason ?? null) : CUT_LINE;
  const file = { version: opened.version, eol: opened.eol, encoding: opened.encoding };
  // A kept buffer goes only into a file that can be edited; `ready` then `dirty` tell the view.
  const restore = reason === null && opened.readOnly !== true ? await kept : null;
  if (restore?.(read.text, file) !== true) doc.loaded(read.text, file, opened.readOnly === true, reason);
  doc.announceReady();
}

type Opened = Exclude<EditorOpenResult, { binary: true }>;

/**
 * A text the editor cannot hold whole (a line over what one `.read` carries): `open`'s and
 * `ready`'s `readOnlyReason`, and the code {@link readWhole} fails with.
 */
export const CUT_LINE: EditorReadOnlyReason = "long-line";

const cutError = (): Error => Object.assign(new Error("The file has a line too long for the editor to hold whole."), { code: CUT_LINE });

/**
 * The text `open` answered, or read with `.read` in parts; `progress` hears how far. `cut`: the
 * first line a `.read` cut to its start, null for a whole text. A text with one is less than the
 * file and offsets in it are not the file's: it is shown read-only, never saved or merged.
 * `whole`: fails with `long-line` at the first cut line instead.
 */
async function textOf(doc: EditorDocument, opened: Opened, progress: (fraction: number) => void = () => undefined, whole = false): Promise<{ text: string; cut: number | null }> {
  if (opened.text !== undefined) return { text: opened.text, cut: null };
  const parts: string[] = [];
  let cut: number | null = null;
  let from = 1;
  while (from <= opened.lines) {
    progress((from - 1) / opened.lines);
    const part = readPart(await doc.call(`${doc.source}.read`, { path: doc.path, version: opened.version, from, to: opened.lines }));
    if (part.version !== opened.version) throw Object.assign(new Error("The file changed while it was read."), { code: "changed" });
    if (part.from !== from || part.to < from) throw new BadAnswer(`read answered lines ${part.from} to ${part.to} for ${from}.`);
    if (part.cut !== undefined) {
      if (whole) throw cutError();
      cut ??= part.cut;
    }
    parts.push(part.text);
    from = part.to + 1;
  }
  return { text: parts.join("\n"), cut };
}

/**
 * The file's whole text on disk now, for a document already open (`rebase`'s reload, Keep mine,
 * Take theirs): a binary file, one over the editor's limit or one with a line `.read` cuts fails
 * (`binary`, `too-large`, `long-line`), so a cut text is never handed as the whole; a file that
 * changes while it is read is read again, up to 3 times.
 */
export async function readWhole(doc: EditorDocument): Promise<{ version: string; text: string }> {
  for (let attempt = 1; ; attempt++) {
    try {
      const opened = readOpen(await doc.call(`${doc.source}.open`, { path: doc.path }));
      if ("binary" in opened) throw Object.assign(new Error("The file is no longer text."), { code: "binary" });
      if (opened.mode === "window") throw Object.assign(new Error("The file is now over the editor's limit."), { code: "too-large" });
      if (opened.readOnlyReason === CUT_LINE) throw cutError();
      return { version: opened.version, text: (await textOf(doc, opened, undefined, true)).text };
    } catch (error) {
      if (errorOf(error).code !== "changed" || attempt >= LOAD_TRIES) throw error;
    }
  }
}

/** The first page around file line `line`: centred on it, kept inside the file. */
export function pageStart(line: number, lines: number): number {
  return Math.max(1, Math.min(Math.floor(line) - WINDOW_LINES / 2, lines - WINDOW_LINES + 1));
}

/**
 * Window mode: lines `from` to at most `from + WINDOW_LINES - 1` of the file at `version`, in
 * `.read`s of at most 1 MiB, stopping after {@link PAGE_UNITS} UTF-16 units. Fails with `changed` when the
 * file is no longer `version`.
 */
export async function readPage(doc: EditorDocument, version: string, from: number, lines: number): Promise<PageText> {
  const last = Math.min(lines, from + WINDOW_LINES - 1);
  const parts: string[] = [];
  let at = from;
  let units = 0;
  while (at <= last && units < PAGE_UNITS) {
    const part = readPart(await doc.call(`${doc.source}.read`, { path: doc.path, version, from: at, to: last }));
    if (part.version !== version) throw Object.assign(new Error("The file changed while it was read."), { code: "changed" });
    if (part.from !== at || part.to < at) throw new BadAnswer(`read answered lines ${part.from} to ${part.to} for ${at}.`);
    parts.push(part.text);
    units += part.text.length;
    at = part.to + 1;
  }
  const text = parts.join("\n");
  return { text, from, to: at - 1, long: hasLongLine(text) };
}

/** Whether a line of `text` is over {@link LONG_LINE} characters. */
export function hasLongLine(text: string): boolean {
  let start = 0;
  for (;;) {
    const end = text.indexOf("\n", start);
    if ((end < 0 ? text.length : end) - start > LONG_LINE) return true;
    if (end < 0) return false;
    start = end + 1;
  }
}

/**
 * Saves the buffer: the changes since `base` go to `.save` (in parts when large). A save asked
 * while one runs runs once after it. Tells the view `saved` or `error`; a conflict (the disk
 * changed since `base`) goes to `onConflict` with the disk's version: sync.ts merges there, and
 * without one the view is told `conflict`.
 */
export async function saveDocument(doc: EditorDocument, onConflict?: (theirs: string) => Promise<void>): Promise<void> {
  if (doc.info.readOnly || doc.info.phase.kind !== "ready") return;
  const job = doc.beginSave();
  if (!job) {
    doc.saveAgain = true;
    return;
  }
  let answer: EditorSaveResult;
  try {
    answer = readSave(await sendSave(doc, job));
  } catch (error) {
    doc.saveFailed();
    // A save asked meanwhile is not run after a failure: the next save is the person's.
    doc.saveAgain = false;
    doc.emit?.("error", errorOf(error));
    return;
  }
  await settleSave(doc, answer, onConflict);
  if (doc.saveAgain) {
    doc.saveAgain = false;
    if (doc.info.dirty) await saveDocument(doc, onConflict);
  }
}

/** What the save's answer says, told to the document and its view. */
async function settleSave(doc: EditorDocument, answer: EditorSaveResult, onConflict?: (theirs: string) => Promise<void>): Promise<void> {
  if ("version" in answer) {
    const done = doc.saved(answer.version, answer.transform);
    if (done) doc.emit?.("saved", { version: answer.version, rev: done.rev });
    if (done?.badTransform) doc.emit?.("error", { code: "bad-answer", message: "The save's transform did not fit the saved text." });
    return;
  }
  doc.saveFailed();
  if ("conflict" in answer) {
    if (onConflict) await onConflict(answer.conflict.version);
    else doc.emit?.("conflict", { theirs: answer.conflict.version });
    return;
  }
  const e = answer.error;
  doc.emit?.("error", typeof e === "string" ? { code: "save-failed", message: e } : { code: e.code ?? "save-failed", message: e.message });
}

async function sendSave(doc: EditorDocument, job: { base: string; rev: number; changes: TextChange[] }): Promise<unknown> {
  const handler = `${doc.source}.save`;
  const head = { path: doc.path, base: job.base, rev: job.rev };
  const json = JSON.stringify(job.changes);
  if (new TextEncoder().encode(json).length <= SAVE_PART_BYTES) return doc.call(handler, { ...head, changes: job.changes });
  const pieces = splitText(json, SAVE_PART_BYTES / 4);
  let last: unknown = null;
  for (const [part, text] of pieces.entries()) last = await doc.call(handler, { ...head, part, of: pieces.length, text });
  return last;
}

/** `text` in pieces of at most `size` UTF-16 units (at most 4 bytes each), never splitting a pair. */
export function splitText(text: string, size: number): string[] {
  const out: string[] = [];
  // At least 2 units: a pair is never split, so a piece of 1 could not move on. NaN reads as the least.
  const room = Number.isNaN(size) ? 2 : Math.max(2, Math.floor(size));
  for (let at = 0; at < text.length; ) {
    let end = Math.min(text.length, at + room);
    // A code point that starts at the cut and runs past it (a surrogate pair) is kept whole.
    if (end < text.length && (text.codePointAt(end - 1) ?? 0) > 0xffff) end -= 1;
    out.push(text.slice(at, end));
    at = end;
  }
  return out;
}

/** A failure as the view's `error` event carries it: the handler's own code when it gave one. */
export function errorOf(error: unknown): { code: string; message: string } {
  if (error instanceof BadAnswer) return { code: error.code, message: error.message };
  if (error instanceof Error && "code" in error && typeof error.code === "string" && !("data" in error)) return { code: error.code, message: error.message };
  const { code, message } = callError(error);
  return { code: String(code), message };
}

const str = (v: unknown): v is string => typeof v === "string";
const count = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0;

export function readOpen(value: unknown): EditorOpenResult {
  if (!isRecord(value)) throw new BadAnswer("open answered no object.");
  if (value.binary === true) return { binary: true };
  const { version, size, lines, eol, encoding, mode, readOnly, readOnlyReason, text } = value;
  if (!str(version) || !count(lines) || (mode !== "buffer" && mode !== "window") || (text !== undefined && !str(text))) {
    throw new BadAnswer("open's answer lacks version, lines or mode.");
  }
  const out: EditorOpenResult = { version, size: count(size) ? size : 0, lines, eol: str(eol) ? eol : "\n", encoding: str(encoding) ? encoding : "utf-8", mode };
  if (readOnly === true) out.readOnly = true;
  // A known reason makes it read-only even sent alone; any other value is not a reason to tell.
  if (readOnlyReason === CUT_LINE) {
    out.readOnly = true;
    out.readOnlyReason = CUT_LINE;
  }
  if (str(text)) out.text = text;
  return out;
}

/**
 * A `.read`'s answer. Its `cut` is kept: a value that is not a line of the part is refused
 * rather than dropped, since the text may then be less than the file's (null reads as none).
 */
export function readPart(value: unknown): EditorReadResult {
  if (!isRecord(value)) throw new BadAnswer("read answered no object.");
  const { version, from, to, text, cut } = value;
  if (!str(version) || !count(from) || !count(to) || !str(text)) throw new BadAnswer("read's answer lacks version, from, to or text.");
  if (cut === undefined || cut === null) return { version, from, to, text };
  if (!count(cut) || cut < from || cut > to) throw new BadAnswer("read's cut is not a line of the part.");
  return { version, from, to, text, cut };
}

function readSave(value: unknown): EditorSaveResult {
  if (!isRecord(value)) throw new BadAnswer("save answered no object.");
  if (str(value.version)) {
    const transform = Array.isArray(value.transform) ? value.transform.filter(isChange) : [];
    return transform.length > 0 ? { version: value.version, transform } : { version: value.version };
  }
  if (isRecord(value.conflict) && str(value.conflict.version)) return { conflict: { version: value.conflict.version } };
  const e = value.error;
  if (str(e)) return { error: e };
  if (isRecord(e) && str(e.message)) return { error: str(e.code) ? { code: e.code, message: e.message } : { message: e.message } };
  throw new BadAnswer("save's answer has no version, conflict or error.");
}

function isChange(v: unknown): v is TextChange {
  return isRecord(v) && count(v.from) && count(v.to) && v.to >= v.from && str(v.insert);
}
