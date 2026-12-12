// A workspace's presets for the menus, the wands and Settings › Prepared conversations (wiki:
// Prepared conversations): `prepared.list`, asked once per workspace however many readers there
// are, and again when what it merges changes: the person's changes (the `workspace/<slug>`
// snapshot's `prepared`) or the workspace's plugins (a plugin added, updated, removed or failed).
// Held while anything reads it (`usePresets`, `usePresetList`), dropped with the last reader.
// Settings' writes answer the whole list, which replaces the held one at once (`takeList`).

import type { GonePreset } from "@bindings/GonePreset";
import type { PreparedListResult } from "@bindings/PreparedListResult";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import { createEffect, createRoot, on, onCleanup, type Accessor } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { connection, messageOf, useWorkspace } from "./client";
import { usePlugins } from "./plugins";
import { pluginsKey } from "./preparedMenu";

/** What is held of one workspace's list. */
export interface PresetList {
  presets: PreparedPreset[];
  gone: GonePreset[];
  /** The places whose wand button the person hid. */
  wandHidden: string[];
  /** The last `prepared.list` failed (the lists keep what they had, empty at first). */
  error: string | null;
}

const [lists, setLists] = createStore<Record<string, PresetList | undefined>>({});

interface Held {
  readers: number;
  dispose: () => void;
  /** Asks `prepared.list` again now (Settings' Try again). */
  ask: () => void;
}
const held = new Map<string, Held>();

/** Puts a `prepared.list` answer (or a write's) in place of the held list of `slug`. */
export function takeList(slug: string, result: PreparedListResult): void {
  if (lists[slug] === undefined) {
    setLists(slug, { presets: result.presets, gone: result.gone, wandHidden: result.wandHidden, error: null });
    return;
  }
  setLists(slug, "presets", reconcile(result.presets, { key: "id" }));
  setLists(slug, "gone", reconcile(result.gone, { key: "id" }));
  setLists(slug, "wandHidden", reconcile(result.wandHidden));
  setLists(slug, "error", null);
}

/** Starts asking `prepared.list` for `slug` again on each change; answers what stops it and what asks now. */
function watch(slug: string): Omit<Held, "readers"> {
  return createRoot((dispose) => {
    const workspace = useWorkspace(() => slug);
    const plugins = usePlugins(() => slug);
    // Read whole, so a `set` at `["prepared", id]` is seen; small (the person's changes only).
    const changes = () => JSON.stringify(workspace().data?.prepared ?? null);
    const pluginsNow = () => pluginsKey(plugins().data);
    let asked = 0;
    // Gone with the last reader: an answer still on its way must not write the list back.
    onCleanup(() => { asked += 1; });
    const ask = () => {
      const mine = ++asked;
      connection.request("prepared.list", { workspace: slug }).then(
        (result) => { if (mine === asked) takeList(slug, result); },
        // Offline or refused: no presets, so no wand; the next change asks again.
        (error: unknown) => {
          if (mine !== asked) return;
          const message = messageOf(error);
          if (lists[slug] === undefined) setLists(slug, { presets: [], gone: [], wandHidden: [], error: message });
          else setLists(slug, "error", message);
        },
      );
    };
    // Asked once the snapshot is in (or failed): before it, the answer would lack the person's changes.
    createEffect(on([changes, pluginsNow, () => workspace().status], ([, , status]) => {
      if (status !== "loading") ask();
    }));
    return { dispose, ask };
  });
}

function retain(slug: string): void {
  const h = held.get(slug);
  if (h) {
    h.readers += 1;
    return;
  }
  held.set(slug, { readers: 1, ...watch(slug) });
}

function release(slug: string): void {
  const h = held.get(slug);
  if (!h) return;
  h.readers -= 1;
  if (h.readers > 0) return;
  h.dispose();
  held.delete(slug);
  setLists(slug, undefined);
}

/** Holds `slug`'s list while the caller lives. */
function hold(slug: Accessor<string | null>): void {
  createEffect(on(slug, (s) => {
    if (s === null) return;
    retain(s);
    onCleanup(() => { release(s); });
  }));
}

/** The presets of `slug`'s workspace (hidden ones included), undefined until known; held while the caller lives. */
export function usePresets(slug: Accessor<string | null>): Accessor<readonly PreparedPreset[] | undefined> {
  hold(slug);
  return () => {
    const s = slug();
    return s === null ? undefined : lists[s]?.presets;
  };
}

/** The whole held list of `slug` (presets, gone ones, hidden wands, the last error), undefined until known. */
export function usePresetList(slug: Accessor<string | null>): Accessor<PresetList | undefined> {
  hold(slug);
  return () => {
    const s = slug();
    return s === null ? undefined : lists[s];
  };
}

/** Whether `place`'s wand button is hidden in `slug` (read inside a reader of the list). */
export function wandHiddenAt(slug: string, place: string): boolean {
  return lists[slug]?.wandHidden.includes(place) ?? false;
}

/** Asks `slug`'s list again, when something holds it. */
export function askPresetsAgain(slug: string): void {
  held.get(slug)?.ask();
}
