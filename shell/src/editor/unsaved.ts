// Unsaved buffers kept past a reload or a restart (wiki: Code editor widget). The documents live
// in the shell's memory (session.ts): a tab switch keeps them, a reload used to reopen the file
// from disk and the edits were gone. Here each dirty buffer is written to IndexedDB (unsavedIdb.ts),
// keyed by server, workspace, plugin and document id, 1 s after the last change and when the page
// goes; with the text its edits started from (`base`) and that text's disk version, so the file
// on disk is never overwritten silently:
// - At a document's first load, a kept buffer whose base is the disk's text now goes in as one
//   edit (one undo step): the buffer is dirty, and `ready` then `dirty` tell the view.
// - When the disk changed meanwhile, the document is loaded at the kept base and version, the
//   edits on it, and a `rebase` follows: the disk's changes merge in, or the view is told
//   `conflict` (Keep mine, Take theirs), as for a file that changes under unsaved edits.
// - A buffer saved, taken back to the disk's text or closed (`doc.close`, the plugin removed)
//   goes at once. One over {@link UNSAVED_MAX_CHARS} is not kept, nor more than
//   {@link UNSAVED_MAX_DOCS} buffers (the least recently written go), nor one older than
//   {@link UNSAVED_MAX_AGE_MS}.
// - The first load waits at most {@link UNSAVED_READ_MS} for the storage, then opens the file
//   from disk. The buffers of a deleted (or gone) workspace are deleted with its kept state.
// - Nothing of a document a conversation's card shows ({@link neverKeep}): the card may be a secret
//   conversation's. Nothing of a read-only text, a cut text or a huge file's page.
// The undo history is not kept: the restored edits are one step.

import { Text } from "@codemirror/state";
import { batch } from "solid-js";
import { isRecord } from "../api/patch";
import { onKeptWorkspacesGone } from "../state/kept";
import { onDocumentChanged, type DocFile, type EditorDocument } from "./document";
import { diffChanges } from "./merge";
import { closeDocument, documentsOf, findDocument, setUnsavedKeeper } from "./session";
import { rebaseDocument } from "./sync";
import { bufferBackend, setDocumentCloser, setHeldDocuments, unsavedServerPrefix, UNSAVED_MAX_AGE_MS, UNSAVED_READ_MS, useBufferBackend } from "./unsavedList";

/** A kept buffer, as stored. */
export interface KeptBuffer {
  /** The server's prefix and the document's key (session.ts's docKey). */
  key: string;
  path: string;
  source: string;
  /** The disk version `base` was read at. */
  version: string;
  /** The text the edits started from. */
  base: string;
  /** The buffer. */
  text: string;
  /** When it was written (ms since the epoch). */
  at: number;
}

/** Where buffers are kept (IndexedDB; a map in the tests). Each method may reject. */
export interface BufferBackend {
  get(key: string): Promise<unknown>;
  put(record: KeptBuffer): Promise<void>;
  delete(key: string): Promise<void>;
  /** Every record's key, when it was written and its file's path (none in an older record). */
  list(): Promise<{ key: string; at: number; path?: string }[]>;
}

export { UNSAVED_MAX_AGE_MS, UNSAVED_READ_MS } from "./unsavedList";

/** A buffer is written this long after its last change. */
export const UNSAVED_WRITE_MS = 1000;
/** The most text one kept buffer holds, its base and its text together (UTF-16 units). */
export const UNSAVED_MAX_CHARS = 2 * 1024 * 1024;
/** Buffers kept at most over all documents. */
export const UNSAVED_MAX_DOCS = 16;

let backend: BufferBackend | null = bufferBackend();
let now: () => number = Date.now;
/** Documents whose buffer is never kept. */
const never = new WeakSet<EditorDocument>();
/** Writes waiting for their delay, by stored key. */
const pending = new Map<string, { timer: ReturnType<typeof setTimeout>; doc: EditorDocument }>();
/** Stored keys this page wrote or restored: a clean document deletes only those. */
const stored = new Set<string>();
/** A kept buffer is being put in: the load's own changes are not written. */
let restoring = false;

/** The answer of a read that took too long ({@link UNSAVED_READ_MS}). */
const LATE = Symbol("late");

const serverPrefix = unsavedServerPrefix;
const storedKey = (key: string): string => `${serverPrefix()}${key}`;
const textOf = (s: string): Text => Text.of(s.split(/\r\n?|\n/));
const warn = (what: string) => (error: unknown) => { console.warn(`Papote: unsaved buffers: ${what} failed`, error); };

/** A stored value, checked: null for anything not a kept buffer of `key`. */
export function readKept(value: unknown, key: string): KeptBuffer | null {
  if (!isRecord(value)) return null;
  const { path, source, version, base, text, at } = value;
  if (value.key !== key || typeof path !== "string" || typeof source !== "string" || typeof version !== "string") return null;
  if (typeof base !== "string" || typeof text !== "string" || typeof at !== "number" || !Number.isFinite(at)) return null;
  if (base.length + text.length > UNSAVED_MAX_CHARS) return null;
  return { key, path, source, version, base, text, at };
}

/** Whether `doc`'s buffer is one to keep now: dirty, loaded whole and editable. */
function keepable(doc: EditorDocument): boolean {
  return doc.info.dirty && doc.state !== null && doc.file !== null && doc.info.mode === "buffer" && !doc.info.readOnly;
}

/** Forgets `key`'s kept buffer: its waiting write, and the stored one when this page has one. */
function drop(key: string): void {
  const k = storedKey(key);
  const waiting = pending.get(k);
  if (waiting) clearTimeout(waiting.timer);
  pending.delete(k);
  if (!stored.delete(k) || !backend) return;
  backend.delete(k).catch(warn("delete"));
}

/** Writes `doc`'s buffer now (or drops it, when it is no longer one to keep or too large). */
function write(doc: EditorDocument): void {
  const k = storedKey(doc.key);
  pending.delete(k);
  const state = doc.state;
  const file = doc.file;
  if (!backend || never.has(doc) || !keepable(doc) || !state || !file) {
    drop(doc.key);
    return;
  }
  const base = doc.baseText.toString();
  const text = state.doc.toString();
  // A buffer that grew past the bound: an older, smaller one would be restored as if it were it.
  if (base.length + text.length > UNSAVED_MAX_CHARS) {
    stored.add(k);
    drop(doc.key);
    return;
  }
  stored.add(k);
  const store = backend;
  store.put({ key: k, path: doc.path, source: doc.source, version: file.version, base, text, at: now() })
    .then(() => evict(store, k))
    .catch(warn("write"));
}

/** Past the bounds (count, age), the least recently written buffers go, never `keep`. */
async function evict(store: BufferBackend, keep: string): Promise<void> {
  const all = (await store.list()).filter((r) => r.key !== keep).sort((a, b) => b.at - a.at);
  const oldest = now() - UNSAVED_MAX_AGE_MS;
  const gone = all.filter((r, i) => i >= UNSAVED_MAX_DOCS - 1 || r.at < oldest);
  for (const r of gone) {
    stored.delete(r.key);
    await store.delete(r.key);
  }
}

/** A document's text or base moved: its buffer is written after a delay, or dropped at once when clean. */
function changed(doc: EditorDocument): void {
  if (restoring || !backend || never.has(doc)) return;
  if (!keepable(doc)) {
    drop(doc.key);
    return;
  }
  const k = storedKey(doc.key);
  const waiting = pending.get(k);
  if (waiting) clearTimeout(waiting.timer);
  pending.set(k, { doc, timer: setTimeout(() => { write(doc); }, UNSAVED_WRITE_MS) });
}

/** Puts `kept` in `doc`, just read from disk as `text` at `file`; false when it does not apply. */
function restore(doc: EditorDocument, kept: KeptBuffer, text: string, file: DocFile): boolean {
  if (doc.generation !== 0 || never.has(doc)) return false;
  const base = textOf(kept.base);
  const disk = textOf(text);
  const onDisk = base.eq(disk);
  restoring = true;
  // The view hears `ready`, then `dirty` (announceReady), not this edit's `dirty` before `ready`.
  const emit = doc.emit;
  doc.emit = null;
  try {
    // One batch: the node draws the text once the edits are in it. Drawn between the two, it would
    // take the edits as a change of what it shows and tell the view `scroll`, the top of a text
    // just drawn, before `ready`: a view that keeps each file's place would keep the top instead.
    batch(() => {
      // The disk moved on: the document starts where the edits did, and the rebase brings the disk in.
      if (onDisk) doc.loaded(text, file, false, null);
      else doc.loaded(kept.base, { ...file, version: kept.version }, false, null);
      const state = doc.state;
      if (state) doc.apply({ changes: diffChanges(state.doc, textOf(kept.text)), userEvent: "input.restore" });
    });
  } finally {
    restoring = false;
    doc.emit = emit;
  }
  stored.add(kept.key);
  changed(doc);
  if (!onDisk) queueMicrotask(() => { void rebaseDocument(doc); });
  return true;
}

/** The buffer an earlier page kept for `doc`, as what puts it in; null when none applies. */
async function find(doc: EditorDocument): Promise<((text: string, file: DocFile) => boolean) | null> {
  if (!backend) return null;
  const k = storedKey(doc.key);
  let kept: KeptBuffer | null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    const read = backend.get(k);
    const late = new Promise<typeof LATE>((resolve) => { timer = setTimeout(() => { resolve(LATE); }, UNSAVED_READ_MS); });
    const value = await Promise.race([read, late]);
    if (value === LATE) {
      // The file opens without it: an answer that comes later is dropped, and nothing is deleted.
      read.catch(() => undefined);
      console.warn(`Papote: unsaved buffers: no answer from the storage within ${UNSAVED_READ_MS} ms; ${doc.path} opens from disk`);
      return null;
    }
    kept = readKept(value, k);
  } catch (error) {
    warn("read")(error);
    return null;
  } finally {
    clearTimeout(timer);
  }
  // Checked after the read: a conversation's card marks its document once it has opened it.
  if (!kept || never.has(doc)) return null;
  if (kept.path !== doc.path || kept.source !== doc.source) {
    backend.delete(k).catch(warn("delete"));
    return null;
  }
  const found = kept;
  return (text, file) => restore(doc, found, text, file);
}

/**
 * `doc`'s buffer is never kept (a document a conversation's card shows), and what was kept of it
 * goes.
 */
export function neverKeep(doc: EditorDocument): void {
  if (never.has(doc)) return;
  never.add(doc);
  stored.add(storedKey(doc.key));
  drop(doc.key);
}

/** Writes at once every buffer waiting for its delay: the page goes. */
export function flushUnsaved(): void {
  for (const { timer, doc } of [...pending.values()]) {
    clearTimeout(timer);
    write(doc);
  }
}

/** Tests: where buffers go (null: nowhere) and the clock; the page's memory of them is reset. */
export function setBufferBackend(next: BufferBackend | null, clock: () => number = Date.now): void {
  for (const { timer } of pending.values()) clearTimeout(timer);
  pending.clear();
  stored.clear();
  backend = next;
  useBufferBackend(next);
  now = clock;
}

/**
 * Deletes this server's kept buffers of the workspaces `listed` says are gone (deleted, or found
 * gone): a new workspace given the same slug is never offered them. Another server's are left.
 */
export async function pruneUnsaved(listed: (slug: string) => boolean): Promise<void> {
  const prefix = serverPrefix();
  // The workspace is the key's first part (session.ts's docKey: workspace, plugin, doc).
  const gone = (k: string) => k.startsWith(prefix) && !listed(k.slice(prefix.length).split("\u0000", 1)[0] ?? "");
  for (const [k, { timer }] of [...pending]) {
    if (!gone(k)) continue;
    clearTimeout(timer);
    pending.delete(k);
  }
  const store = backend;
  if (!store) return;
  try {
    for (const { key } of await store.list()) {
      if (!gone(key)) continue;
      stored.delete(key);
      await store.delete(key);
    }
  } catch (error) {
    warn("prune")(error);
  }
}

setUnsavedKeeper({ find, closed: drop });
onDocumentChanged(changed);
onKeptWorkspacesGone((listed) => { void pruneUnsaved(listed); });
setHeldDocuments((prefix) => documentsOf(prefix).map((d) => ({ key: d.key, path: d.path, dirty: d.info.dirty })));
// A view's forgetUnsavedDocument: refused under a node or a diff that shows it (its view sends `doc.close`).
setDocumentCloser((key) => {
  const doc = findDocument(key);
  if (!doc) return "none";
  if (doc.emit !== null || doc.observers.size > 0) return "shown";
  closeDocument(key);
  return "closed";
});
if (typeof window !== "undefined") {
  window.addEventListener("pagehide", flushUnsaved);
  document.addEventListener("visibilitychange", () => { if (document.visibilityState === "hidden") flushUnsaved(); });
}
