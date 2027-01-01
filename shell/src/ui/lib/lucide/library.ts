// The whole Lucide library, for the names the shell's own drawings (Icon.tsx) do not hold. Its
// data (drawings.json, tags.json) is generated from the pinned lucide-static package by
// scripts/lucide-icons.mjs and served with the app as chunks of their own, never from the network:
// drawings.json the first time such a name is drawn, tags.json when a picker offers the whole
// library. Until a chunk arrives the icon is drawn empty; when its load fails it is the
// placeholder, and the first ask after RETRY_MS loads it again. Every lookup is by own key: a
// name such as `toString` reaches nothing.

import { createSignal, untrack, type Accessor } from "solid-js";
import { COMMON_ICONS } from "@papote/plugin";

/** A node of a drawing: a path's `d`, or a shape's tag and attributes. */
export type DrawNode = string | readonly [string, Readonly<Record<string, string>>];

export interface IconLibrary {
  readonly version: string;
  /** The names a picker offers: COMMON_ICONS first, then the rest in alphabetical order. */
  readonly names: readonly string[];
  /** A name's drawing (an older name's is its current one's); undefined for any other name. */
  drawing(name: string): readonly DrawNode[] | undefined;
}

/** How long a failed load waits before an ask loads it again. */
export const RETRY_MS = 10_000;

/** A data chunk loaded once, on demand, and loaded again after a failure. */
export interface LazyChunk<T> {
  /** The data once loaded; null before (read in a tracking scope, it redraws when it arrives). */
  readonly value: Accessor<T | null>;
  /** Whether the last load failed (and no load has worked since). */
  readonly failed: Accessor<boolean>;
  /** Loads it unless loaded, loading, or failed less than RETRY_MS ago; the data, or null. */
  load(): Promise<T | null>;
  /** Tests: forget the data and the failure, and load with `fetch` from now on (the chunk's own when absent). */
  reset(fetch?: () => Promise<string>): void;
}

function lazyChunk<T>(fetchText: () => Promise<string>, parse: (text: string) => T): LazyChunk<T> {
  const [value, setValue] = createSignal<T | null>(null);
  const [failed, setFailed] = createSignal(false);
  let fetch = fetchText;
  let pending: Promise<T | null> | null = null;
  let failedAt = Number.NEGATIVE_INFINITY;
  let generation = 0;
  const load = (): Promise<T | null> => {
    const ready = untrack(value);
    if (ready !== null) return Promise.resolve(ready);
    if (pending) return pending;
    if (Date.now() - failedAt < RETRY_MS) return Promise.resolve(null);
    const mine = generation;
    const settle = (data: T | null): T | null => {
      if (mine !== generation) return null;
      pending = null;
      if (data === null) {
        failedAt = Date.now();
        setFailed(true);
      } else {
        setValue(() => data);
        setFailed(false);
      }
      return data;
    };
    // A text that does not parse fails as a failed fetch does.
    pending = fetch().then(parse).then(settle, () => settle(null));
    return pending;
  };
  const reset = (next?: () => Promise<string>) => {
    generation += 1;
    pending = null;
    failedAt = Number.NEGATIVE_INFINITY;
    fetch = next ?? fetchText;
    setValue(null);
    setFailed(false);
  };
  return { value, failed, load, reset };
}

const own = (value: unknown): Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : {};

/** drawings.json's text as a library; a file of another shape gives an empty one. */
export function parseLibrary(text: string): IconLibrary {
  const file = own(JSON.parse(text) as unknown);
  const drawings = new Map<string, readonly DrawNode[]>();
  for (const [name, nodes] of Object.entries(own(file.icons))) if (Array.isArray(nodes)) drawings.set(name, nodes as DrawNode[]);
  const older = new Map<string, string>();
  for (const [name, to] of Object.entries(own(file.aliases))) if (typeof to === "string") older.set(name, to);
  const common = new Set<string>(COMMON_ICONS);
  const names = [...COMMON_ICONS.filter((n) => drawings.has(n)), ...[...drawings.keys()].filter((n) => !common.has(n))];
  return {
    version: typeof file.version === "string" ? file.version : "",
    names,
    drawing: (name) => drawings.get(name) ?? drawings.get(older.get(name) ?? ""),
  };
}

/** tags.json's text: each name's search words, joined by commas. */
export function parseTags(text: string): ReadonlyMap<string, string> {
  const out = new Map<string, string>();
  for (const [name, words] of Object.entries(own(own(JSON.parse(text) as unknown).tags))) if (typeof words === "string") out.set(name, words);
  return out;
}

/** The drawings, in their own chunk. */
export const lucideDrawings: LazyChunk<IconLibrary> = lazyChunk(
  () => import("./drawings.json?raw").then((m) => m.default),
  parseLibrary,
);

/** The search words, in their own chunk. */
export const lucideTags: LazyChunk<ReadonlyMap<string, string>> = lazyChunk(
  () => import("./tags.json?raw").then((m) => m.default),
  parseTags,
);
