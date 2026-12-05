// The update news as one toast, a digest (wiki: Updates and distribution › Papote updates,
// Principles: "one notification per piece of news"; Plugin updates: "one digest notification").
// A digest holds a list of update items: Papote itself, the desktop app's update, and the plugin
// updates their own sources offer (state/pluginUpdateNews.ts). Pure but for the Solid effect that
// watches the store, so the rules are tested without a page; state/updateToast.ts wires it to the
// toasts.

import type { UpdateState } from "@bindings/UpdateState";
import { createEffect, createRoot, on } from "solid-js";
import { gearUpdate } from "./updates";

/** One update the digest announces. */
export interface UpdateItem {
  /** What is updated, as the person reads it: `Papote`, a plugin's name. */
  name: string;
  version: string;
  /** A plugin's id: what it is remembered by, whatever its name reads; absent for Papote. */
  plugin?: string;
}

/** What the digest reads of the update store (state/updateClient.ts's `UpdatesState`). */
export interface UpdateSource {
  status: { state: UpdateState } | null;
  laterVersion: string | null;
}

/** Papote's own item: on `available` and `ready`, unless the person said Later to that version. */
export function papoteItem(source: UpdateSource): UpdateItem | null {
  const update = gearUpdate(source.status?.state, source.laterVersion);
  return update === null ? null : { name: "Papote", version: update.version };
}

/** The items on offer now: Papote first, then the plugins. */
export function updateItems(source: UpdateSource, plugins: readonly UpdateItem[] = []): UpdateItem[] {
  const papote = papoteItem(source);
  return papote === null ? [...plugins] : [papote, ...plugins];
}

/** `Papote 0.3.0 is available`, or `2 updates are available`. */
export function digestText(items: readonly UpdateItem[]): string {
  const [only] = items;
  if (items.length === 1 && only !== undefined) return `${only.name} ${only.version} is available`;
  return `${items.length} updates are available`;
}

const itemKey = (item: UpdateItem) => `${item.plugin ?? item.name}@${item.version}`;

/**
 * Remembers, for this run, which items were announced. `fresh` says whether `items` holds one not
 * yet announced, and marks them all announced: the toast is raised once per version per run,
 * whatever the status does after (downloading, ready, a failed check, a new check finding it again).
 */
export function createDigestMemory() {
  const announced = new Set<string>();
  return {
    fresh(items: readonly UpdateItem[]): boolean {
      let any = false;
      for (const item of items) {
        const key = itemKey(item);
        if (!announced.has(key)) {
          announced.add(key);
          any = true;
        }
      }
      return any;
    },
  };
}

/**
 * Watches `source` (and the plugin items, when given) for as long as the page lives and calls
 * `show` with every item on offer whenever one is new to this run. Check progress and errors carry
 * no item, so they show nothing. Returns the stop (tests).
 */
export function watchUpdateDigest(source: UpdateSource, show: (items: UpdateItem[]) => void, plugins: () => readonly UpdateItem[] = () => []): () => void {
  return watchItems(() => updateItems(source, plugins()), show);
}

/**
 * Calls `show` with every item of `items` whenever one is new to this run, with its own memory:
 * the digest, and each kind of plugin news that has a notification of its own.
 */
export function watchItems(items: () => UpdateItem[], show: (items: UpdateItem[]) => void): () => void {
  const memory = createDigestMemory();
  return createRoot((dispose) => {
    createEffect(
      on(items, (now) => {
        if (memory.fresh(now)) show(now);
      }),
    );
    return dispose;
  });
}
