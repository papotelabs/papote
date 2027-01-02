// A view's `unsavedDocuments()` (the worker message `unsaved-docs`): which documents of its own
// workspace and plugin hold unsaved edits, so a view whose worker started again (a tab switch, a
// reload, a restart) marks its unsaved tabs before their editors open. Two sources: the documents
// the shell's store holds dirty (session.ts, told here by unsaved.ts once the editor is loaded) and
// the buffers kept in IndexedDB (unsaved.ts) that no document of this page holds. Ids and paths
// only, never the text. Light on purpose: the plugin host imports it, the editor stays lazy.

import { UNSAVED_DOC_ID_MAX, UNSAVED_DOCUMENTS_MAX, type UnsavedDocument } from "@papote/plugin";
import { serverKeyPrefix } from "../state/serverStorage";
import type { BufferBackend } from "./unsaved";
import { idbBackend } from "./unsavedIdb";

/**
 * The longest a document's first load (unsaved.ts) or this list waits for the storage. Past it
 * the file opens from disk without its kept buffer, which is left in storage (a slow storage
 * deletes nothing), is not put in later in this page, and is replaced by the person's own buffer
 * once they edit the file; this list answers with the documents in memory only.
 */
export const UNSAVED_READ_MS = 1000;
/** A buffer not written for this long is dropped (and not listed). */
export const UNSAVED_MAX_AGE_MS = 30 * 24 * 60 * 60 * 1000;

/** The storage keys' server prefix: each server's buffers apart. */
export const unsavedServerPrefix = (): string => serverKeyPrefix("editor-unsaved");

/** The store's key prefix of a view's documents: session.ts's docKey (`<workspace>\0<plugin>\0<doc>`). */
export const docKeyPrefix = (workspace: string, plugin: string): string => `${workspace}\u0000${plugin}\u0000`;

let backend: BufferBackend | null | undefined;

/** Where buffers are kept: IndexedDB, made at first use; null where the browser has none. */
export function bufferBackend(): BufferBackend | null {
  if (backend === undefined) backend = idbBackend();
  return backend;
}

/** Tests (through unsaved.ts's setBufferBackend): where buffers are kept. */
export function useBufferBackend(next: BufferBackend | null): void {
  backend = next;
}

/** A document the store holds: its key, its path and whether it is dirty. */
export interface HeldDocument {
  key: string;
  path: string;
  dirty: boolean;
}

let held: (prefix: string) => HeldDocument[] = () => [];

/** Sets what lists the store's documents of a key prefix (unsaved.ts, once the editor is loaded). */
export function setHeldDocuments(list: (prefix: string) => HeldDocument[]): void {
  held = list;
}

/** What closing a store's document did: closed, refused (an editor or a diff shows it), none held. */
export type CloseOutcome = "closed" | "shown" | "none";

let closer: (key: string) => CloseOutcome = () => "none";

/** Sets what closes a store's document as `doc.close` does (unsaved.ts, once the editor is loaded). */
export function setDocumentCloser(close: (key: string) => CloseOutcome): void {
  closer = close;
}

/** `work`'s answer, or `fallback` when it fails or takes longer than `ms`. */
async function within<T>(work: Promise<T>, ms: number, fallback: T): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<T>((resolve) => { timer = setTimeout(() => { resolve(fallback); }, ms); });
  try {
    return await Promise.race([work.catch(() => fallback), late]);
  } finally {
    clearTimeout(timer);
  }
}

/** Who asks: the view's workspace slug, its plugin and the slot it is drawn in. */
export interface UnsavedAsker {
  workspace: string | null | undefined;
  plugin: string | null | undefined;
  slot: string;
}

/**
 * The asking view's documents that hold unsaved edits, at most {@link UNSAVED_DOCUMENTS_MAX}: the
 * store's dirty ones (`loaded: true`), then the kept buffers of this server no document of this
 * page holds and not too old (`loaded: false`). None for a view in a conversation's card (nothing
 * is kept for those). Never rejects: a storage that fails or does not answer within
 * {@link UNSAVED_READ_MS} gives the store's documents only.
 */
export async function unsavedDocumentsOf(asker: UnsavedAsker, now: () => number = Date.now): Promise<UnsavedDocument[]> {
  const { workspace, plugin, slot } = asker;
  if (!workspace || !plugin || slot.startsWith("conversation.")) return [];
  const prefix = docKeyPrefix(workspace, plugin);
  const out = new Map<string, UnsavedDocument>();
  const inStore = new Set<string>();
  for (const d of held(prefix)) {
    if (!d.key.startsWith(prefix)) continue;
    inStore.add(d.key);
    if (d.dirty) out.set(d.key, { doc: d.key.slice(prefix.length), path: d.path, loaded: true });
  }
  const store = bufferBackend();
  if (!store) return [...out.values()].slice(0, UNSAVED_DOCUMENTS_MAX);
  const server = unsavedServerPrefix() + prefix;
  const oldest = now() - UNSAVED_MAX_AGE_MS;
  for (const r of await within(store.list(), UNSAVED_READ_MS, [])) {
    if (!r.key.startsWith(server) || r.at < oldest) continue;
    const key = r.key.slice(unsavedServerPrefix().length);
    const doc = key.slice(prefix.length);
    if (doc === "" || inStore.has(key) || out.has(key)) continue;
    out.set(key, r.path === undefined || r.path === "" ? { doc, loaded: false } : { doc, path: r.path, loaded: false });
  }
  return [...out.values()].slice(0, UNSAVED_DOCUMENTS_MAX);
}

/** A refusal of `forgetUnsavedDocument` (the view's helper resolves on any refusal). */
function refused(code: "refused" | "shown", message: string): Error {
  return Object.assign(new Error(message), { code });
}

/**
 * Drops the asking view's document `doc` and its unsaved edits, as `doc.close` does: closed in the
 * store when loaded, its kept buffer deleted either way. The key is built here from the view's own
 * workspace and plugin, so no other plugin's or workspace's can be named. Refused in a
 * conversation's card (nothing is kept there) and while an editor or a diff shows the document
 * (the view sends that node `doc.close`). A storage that does not answer within
 * {@link UNSAVED_READ_MS} is left: the buffer goes at its next write or eviction.
 */
export async function forgetUnsavedOf(asker: UnsavedAsker, doc: unknown): Promise<void> {
  const { workspace, plugin, slot } = asker;
  if (!workspace || !plugin || slot.startsWith("conversation.")) throw refused("refused", "No document of this view can be forgotten here.");
  if (typeof doc !== "string" || doc === "" || doc.length > UNSAVED_DOC_ID_MAX) throw refused("refused", "forgetUnsavedDocument: `doc` must be a document id.");
  const key = docKeyPrefix(workspace, plugin) + doc;
  if (closer(key) === "shown") throw refused("shown", "An editor shows this document: send its node `doc.close`.");
  const store = bufferBackend();
  if (store) await within(store.delete(unsavedServerPrefix() + key), UNSAVED_READ_MS, undefined);
}

/** Answers a view's `unsaved-docs` (`{ docs }`) or `unsaved-forget` (null); rejects with a refusal of the latter. */
export async function answerUnsavedAsk(message: { t: "unsaved-docs" } | { t: "unsaved-forget"; doc: unknown }, asker: UnsavedAsker): Promise<unknown> {
  if (message.t === "unsaved-docs") return { docs: await unsavedDocumentsOf(asker) };
  await forgetUnsavedOf(asker, message.doc);
  return null;
}
