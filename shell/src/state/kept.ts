// Kept UI state: what the person set in the shell comes back as they left it, after a tab
// switch, a reload or a restart. Every piece of shell UI state that must survive is declared here,
// once, at module level, by a name; nothing else writes a new `papote.*` key by hand.
//
// Where each thing goes:
// - What is SHOWN (the selected item, the open sub-tab, an open editor or page) goes in the
//   address, so links, Back and the restart agree: `navigate("?tab=logs")`, a route segment. Not here.
// - LASTING CHOICES (a filter, the sort, a mode, a toggle, a collapsed group, a size, a scroll
//   where it matters) go in a kept signal or store, written at once:
//     const [sort, setSort] = keptSignal("activity.sort", "new", keptRead.oneOf(["new", "old"]));
//     const folded = keptStore("settings.folded", false, keptRead.boolean, { scope: "workspace" });
//     folded.get(slug); folded.set(slug, true);
// - TYPED TEXT and "this form is open" are a DRAFT (`draft: true`): written 300 ms after the last
//   keystroke and at `pagehide`, removed at once when cleared (sent, saved, cancelled):
//     const note = keptStore("rename.draft", "", keptRead.text(2000), { scope: "conversation", draft: true });
//     note.set(id, text); … on send: note.forget(id);
// - NOT KEPT: transient things (an open menu, hover, focus, a toast, a busy flag, a confirmation
//   with nothing typed) and NEVER a secret: no password, token, key or consent answer goes here.
//
// Rules:
// - Scope, chosen at declaration: `window` (this machine: `papote.ui.<name>`), `workspace` (ids
//   are slugs) or `conversation` (ids are conversation ids). The last two belong to a server
//   (state/serverStorage.ts): each server keeps its own. An id may be composite, `<slug>/<more>`
//   or `<conversation>/<more>`: the part before the first `/` is its owner.
// - A `conversation` store never writes anything for a secret conversation (isSecretId): it stays
//   in memory. Conversation stores are pruned with the conversations list (which also drops what
//   was written before this window knew a conversation was secret), workspace stores when a
//   workspace is deleted or found gone (state/client.ts, placeMemory.ts): nothing to do per store.
// - `read` validates what storage holds: answer the value, or undefined for anything else, which
//   gives the default. No migrations, no versions: invalid means default. A stale reference (a
//   file, a conversation, a scenario that no longer exists) is the caller's to fall back from,
//   silently, when it uses the value.
// - Restore before the first draw: `get` reads storage synchronously the first time, so a
//   component reading it while it builds draws the kept value, never the default then a jump.
// - A value equal to the default removes its key. A store keeps at most `max` ids (default
//   {@link KEPT_MAX_IDS}), the least recently written dropped first.
// - Never throws: a refused or full storage keeps the value in memory for the session.
// - Existing hand-written keys (`papote.layout`, `papote.draft.*`, placeMemory.ts…) stay as they are.
// - What a component owns and its owner never reads (a splitter's size, a scroll, a fold) is kept
//   by naming the element with `keep`: ui/lib/useKept.ts, not a store of your own here.
// - Tests start clean: nothing to reset by hand. The shell's Vitest setup (test/keptSetup.ts)
//   drops the kept memory and the kept keys before each test.

import type { Accessor } from "solid-js";
import { readStoredJson } from "./browserStorage";
import {
  cancelPending, cellKeys, cellValue, flushPending, jsonOf, readEntry, setCell, storedEntryIds, writeEntry, writeLater, writeNow,
} from "./keptCells";
import { isSecretId } from "./secretConversation";
import { serverKeyPrefix } from "./serverStorage";

export { DRAFT_WRITE_MS } from "./keptCells";

/** Where a kept value belongs: this machine, a workspace (by slug) or a conversation (by id). */
export type KeptScope = "window" | "workspace" | "conversation";
/** Validates a stored value: the value, or undefined (the default is used). */
export type KeptRead<T> = (value: unknown) => T | undefined;
/** A kept signal: the Solid accessor and its setter. */
export type KeptSignal<T> = [get: Accessor<T>, set: (value: T) => void];

/** Ids a store keeps at most unless told otherwise. */
export const KEPT_MAX_IDS = 200;

export interface KeptSignalOptions {
  /** Typed text or an open form: written debounced, removed at once when back to the default. */
  draft?: boolean;
}

export interface KeptStoreOptions extends KeptSignalOptions {
  scope: KeptScope;
  /** Ids kept at most in storage; the least recently written go first. */
  max?: number;
}

/** One value per id: per workspace, per conversation, per any id the caller builds. */
export interface KeptStore<T> {
  /** The value of `id`, reactive per id: the kept one, else the default. */
  get(id: string): T;
  /**
   * Sets `id`'s value, shown at once and written (debounced for a draft). `draft` overrides the
   * store's own for this write: a value that changes continuously (a scroll) waits too.
   */
  set(id: string, value: T, options?: { draft?: boolean }): void;
  /** Back to the default, and removed from storage at once (a draft sent, a thing deleted). */
  forget(id: string): void;
  /** Forgets every id, stored or in memory, for which `keep` answers false. */
  prune(keep: (id: string) => boolean): void;
  /** Writes this store's drafts still waiting for their debounce. */
  flush(): void;
}

/** Ready-made readers for `read`. */
export const keptRead = {
  boolean: (v: unknown): boolean | undefined => (typeof v === "boolean" ? v : undefined),
  /** A string of at most `max` characters. */
  text: (max: number) => (v: unknown): string | undefined => (typeof v === "string" && v.length <= max ? v : undefined),
  /** One of `values`. */
  oneOf: <const V extends string>(values: readonly V[]) => (v: unknown): V | undefined => values.find((x) => x === v),
  /** A finite number from `min` to `max`. */
  number: (min: number, max: number) => (v: unknown): number | undefined =>
    (typeof v === "number" && Number.isFinite(v) && v >= min && v <= max ? v : undefined),
};

const NAME = /^[A-Za-z0-9][A-Za-z0-9.-]{0,63}$/;
const registry = new Map<string, { scope: KeptScope; kind: "signal" | "store" }>();
const scopedStores: { scope: KeptScope; prune: (keep: (id: string) => boolean) => void }[] = [];

function register(name: string, scope: KeptScope, kind: "signal" | "store"): void {
  if (!NAME.test(name)) warnDev(`kept state: "${name}" is no name (letters, digits, '.' and '-', at most 64)`);
  const known = registry.get(name);
  if (known && (known.scope !== scope || known.kind !== kind)) {
    warnDev(`kept state: "${name}" is declared twice, as a ${known.scope} ${known.kind} and a ${scope} ${kind}`);
  }
  registry.set(name, { scope, kind });
}

function warnDev(message: string): void {
  if (import.meta.env.DEV) console.warn(`Papote: ${message}`);
}

/** Every name declared, with its scope and kind: for tests and audits. */
export function keptNames(): { name: string; scope: KeptScope; kind: "signal" | "store" }[] {
  return [...registry].map(([name, r]) => ({ name, ...r })).sort((a, b) => (a.name < b.name ? -1 : 1));
}

/** `read`, with anything it throws taken as "invalid". */
function safely<T>(read: KeptRead<T>, value: unknown): T | undefined {
  try {
    return value === undefined ? undefined : read(value);
  } catch {
    return undefined;
  }
}

/**
 * A value of this machine's window (`papote.ui.<name>`), read from storage when first used,
 * written when set. See this file's header for when to use it.
 */
export function keptSignal<T>(name: string, fallback: T, read: KeptRead<T>, options: KeptSignalOptions = {}): KeptSignal<T> {
  register(name, "window", "signal");
  const key = `papote.ui.${name}`;
  const fallbackJson = jsonOf(fallback);
  const initial = () => safely(read, readStoredJson(key)) ?? fallback;
  const get = () => cellValue(key, initial) as T;
  const set = (value: T) => {
    setCell(key, value);
    const json = jsonOf(value);
    if (json === null) return;
    const write = () => { writeNow(key, json === fallbackJson ? null : json); };
    if (options.draft === true && json !== fallbackJson) writeLater(key, write);
    else write();
  };
  return [get, set];
}

/** The part of an id before its first `/`: the workspace or conversation it belongs to. */
const ownerOf = (id: string): string => id.split("/", 1)[0] ?? id;

/**
 * One value per id, in `options.scope`, at most `options.max` ids kept. See this file's header.
 * A `conversation` store keeps nothing of a secret conversation in storage.
 */
export function keptStore<T>(name: string, fallback: T, read: KeptRead<T>, options: KeptStoreOptions): KeptStore<T> {
  const { scope } = options;
  register(name, scope, "store");
  const max = Math.max(1, options.max ?? KEPT_MAX_IDS);
  const fallbackJson = jsonOf(fallback);
  // Computed at each use: the server (so the prefix) may change, and a value never crosses servers.
  const prefix = () => `${scope === "window" ? "papote.ui." : serverKeyPrefix("ui")}${name}:`;
  const secret = (id: string) => scope === "conversation" && isSecretId(ownerOf(id));
  const store: KeptStore<T> = {
    get(id) {
      const p = prefix();
      return cellValue(p + id, () => (secret(id) ? undefined : readEntry(p + id, (v) => safely(read, v))) ?? fallback) as T;
    },
    set(id, value, how) {
      const p = prefix();
      setCell(p + id, value);
      const json = jsonOf(value);
      if (json === null) return;
      // Checked when it is written: a conversation found secret meanwhile keeps nothing.
      const write = () => { writeEntry(p, id, secret(id) || json === fallbackJson ? null : json, max); };
      if ((how?.draft ?? options.draft) === true && json !== fallbackJson) writeLater(p + id, write);
      else write();
    },
    forget(id) {
      const p = prefix();
      cancelPending(p + id);
      setCell(p + id, fallback);
      writeEntry(p, id, null, max);
    },
    prune(keep) {
      const p = prefix();
      const ids = new Set([...storedEntryIds(p), ...cellKeys(p).map((k) => k.slice(p.length))]);
      for (const id of ids) if (!keep(id)) store.forget(id);
    },
    flush() {
      flushPending(prefix());
    },
  };
  scopedStores.push({ scope, prune: (keep) => { store.prune(keep); } });
  return store;
}

/**
 * Forgets, in every conversation store, the conversations `listed` says are gone: run with the
 * `conversations` snapshot, which lists every conversation on this server (state/client.ts).
 */
export function pruneKeptConversations(listed: (conversation: string) => boolean): void {
  // A conversation now known secret: what was written before this window knew goes too.
  const kept = (id: string) => listed(ownerOf(id)) && !isSecretId(ownerOf(id));
  for (const s of scopedStores) if (s.scope === "conversation") s.prune(kept);
}

/** What else forgets gone workspaces (the editor's unsaved buffers), and the slugs forgotten this page. */
const goneListeners: ((listed: (slug: string) => boolean) => void)[] = [];
const forgottenSlugs = new Set<string>();

/**
 * Hears each pruning of gone workspaces, with the same `listed`. A listener registered late (a
 * lazily loaded module) first hears the workspaces forgotten earlier in this page.
 */
export function onKeptWorkspacesGone(listener: (listed: (slug: string) => boolean) => void): void {
  goneListeners.push(listener);
  const gone = new Set(forgottenSlugs);
  if (gone.size > 0) listener((s) => !gone.has(s));
}

/** Forgets, in every workspace store, the workspaces `listed` says are gone (this server's list). */
export function pruneKeptWorkspaces(listed: (slug: string) => boolean): void {
  for (const s of scopedStores) if (s.scope === "workspace") s.prune((id) => listed(ownerOf(id)));
  for (const listener of goneListeners) listener(listed);
}

/** Forgets the workspace `slug` in every workspace store: it was deleted, or found gone. */
export function forgetKeptWorkspace(slug: string): void {
  forgottenSlugs.add(slug);
  pruneKeptWorkspaces((s) => s !== slug);
}
