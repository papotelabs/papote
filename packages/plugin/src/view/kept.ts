// Kept state of a view: what the person set in a plugin view comes back as they left it, after a
// tab switch (the view's worker is stopped when its tab, pane or card goes), a reload or a restart.
// It sits on `viewState` (Papote keeps it per plugin and workspace) and replaces a hand-written
// wrapper per view. `keptState()` answers the same store at every call within a view, so each
// module (a tab, its forms, its dialogs) declares its own values at module level, and one
// `await keptState().load()` before the first draw reads them all:
//
//   // sortMenu.ts
//   export const sort = keptState().field("tree.sort", "name", (v) => (v === "name" || v === "date" ? v : undefined));
//   // noteForm.ts
//   export const note = keptState().field("note.draft", "", (v) => (typeof v === "string" ? v : undefined), { typed: true });
//   export const places = keptState().map("file.places", readPlace, { max: 100 });
//   // tab.ts
//   onInit(async () => { await keptState().load(); draw(sort.get()); });
//   … sort.set("date"); note.set(text); on send: note.clear(); places.set(path, { line: 12 });
//
// A value declared after that (a module imported later) keeps its default until the next
// `load()`, which reads only what was not read yet: await it before drawing what uses it.
//
// Beyond values the view's logic reads: the shared `keep` prop names an element whose own state
// the shell keeps (a splitter's size, a scroll position): nothing to declare here for those.
//
// Where each thing goes:
// - What is SHOWN (the selected item, the open sub-tab, an open editor or page) goes in the
//   address, so links, Back and the restart agree: `navigate({ path: ["logs"], query: { run: id } })`.
// - LASTING CHOICES (filters, sort, mode, toggles, collapsed groups, sizes, scroll where it
//   matters) are a `field`, or a `map` for one value per item (per file, per page, per scenario);
//   written at once.
// - TYPED TEXT and "this form is open" are `typed: true`: written 300 ms after the last keystroke,
//   removed at once by `clear()` (sent, saved, cancelled).
// - NOT KEPT: transient things (an open menu, hover, focus, a toast, a busy flag, a confirmation
//   with nothing typed), and NEVER a secret or a consent answer (a password, a token, a key).
//
// Rules:
// - `read` validates what the store holds: the value, or undefined for anything else (the default
//   is used). No migrations: invalid means default. A stale reference (a file, a page that no
//   longer exists) is the view's to fall back from, silently, when it uses the value.
// - Reads are synchronous once `load()` answered. A failed read gives the defaults and does not
//   block the view; nothing is written then (it would overwrite what is kept), and the next `set`
//   tries to read again. Without a workspace nothing is ever kept: the values live with the view.
// - A value equal to the default removes its key. A failed write is logged, never thrown; the next
//   change writes again. A `map` keeps at most `max` items, the least recently set dropped first,
//   and drops more when its value would pass 16 KiB.
// - The helper writes what is still waiting when the view is disposed (the shell keeps those
//   last writes during its grace), and when the shell says the window is being hidden (`flush`:
//   minimised, another app in front, and the first step of a reload or a quit). A reload of a
//   window in front is not waited for: at most the last 300 ms of typing can be lost then.

import { VIEW_STATE_KEYS_MAX, VIEW_STATE_VALUE_MAX_BYTES, stateJson, stateSetProblem, type ViewStateStore } from "../viewState.js";

/** How long typed text waits after the last keystroke before it is written. */
export const KEPT_TYPED_MS = 300;

/** Validates a kept value: the value, or undefined (the default is used). */
export type KeptRead<T> = (value: unknown) => T | undefined;

/** `loading` until `load()` answers; `unreadable` when it failed (nothing is written then). */
export type KeptStatus = "new" | "loading" | "ready" | "unreadable";

export interface KeptField<T> {
  readonly key: string;
  /** The value: the kept one once loaded, else the default. */
  get(): T;
  /** Changes it at once and writes it (debounced when typed; the default removes the key). */
  set(value: T): void;
  /** Back to the default, the key removed at once. */
  clear(): void;
}

export interface KeptMap<T> {
  readonly key: string;
  /** The value of `id`, or undefined when none is kept. */
  get(id: string): T | undefined;
  /** Sets `id`'s value, now the most recent. */
  set(id: string, value: T): void;
  delete(id: string): void;
  /** The ids kept, least recently set first. */
  ids(): string[];
  /** Drops every id for which `keep` answers false (the files gone, the pages deleted). */
  prune(keep: (id: string) => boolean): void;
}

export interface KeptState {
  /** Declares one kept value under `key` (a `viewState` key); the next `load()` reads it. */
  field<T>(key: string, fallback: T, read: KeptRead<T>, options?: { typed?: boolean }): KeptField<T>;
  /** Declares one value per item under `key`, at most `max` items (default 100); the next `load()` reads it. */
  map<T>(key: string, read: KeptRead<T>, options?: { max?: number; typed?: boolean }): KeptMap<T>;
  /**
   * Reads every declared key not read yet in one `viewState.getAll` (answers at once when none is
   * left); never rejects. Await it before the first draw, and before drawing a value declared later.
   */
  load(): Promise<void>;
  /** Writes what is still waiting (typed text in its debounce). Also runs at dispose. */
  flush(): void;
  /** `new` before any read; `loading` while one runs; `unreadable` when a key's read failed; else `ready`. */
  status(): KeptStatus;
}

/** What the helper needs of the view: its store, its end, and the window being hidden (`flush`). */
export interface KeptHost {
  state: ViewStateStore;
  onDispose(fn: () => unknown): void;
  onFlush?(fn: () => unknown): void;
}

interface Slot {
  key: string;
  typed: boolean;
  /** Its read: nothing is written until it is `ready` (a write would overwrite what is kept). */
  state: "new" | "reading" | "ready" | "unreadable";
  /** Set since the last write (or since before the read). */
  dirty: boolean;
  timer: ReturnType<typeof setTimeout> | null;
  /** Takes what the store holds; `late`: a read after a failed one, when the view already drew. */
  apply(raw: unknown, late: boolean): void;
  /** What to write: null when it is the default. */
  value(): unknown;
}

function safely<T>(read: KeptRead<T>, value: unknown): T | undefined {
  try {
    return value === undefined || value === null ? undefined : read(value);
  } catch {
    return undefined;
  }
}

const bytes = (value: unknown): number => new TextEncoder().encode(stateJson(value) ?? "").length;
const codeOf = (error: unknown): unknown => (typeof error === "object" && error !== null ? (error as { code?: unknown }).code : undefined);

/** A view's kept state on `host` (in a view, `keptState()` answers the view's one). Flushes itself at dispose. */
export function createKeptState(host: KeptHost): KeptState {
  const slots = new Map<string, Slot>();
  let reading: Promise<void> | null = null;
  /** Why the last read failed: `no-workspace` is not tried again. */
  let failure: unknown = null;
  let queue: Promise<void> = Promise.resolve();

  function declare(slot: Slot): void {
    if (slots.has(slot.key)) throw new Error(`keptState: "${slot.key}" is declared twice`);
    if (stateSetProblem(slot.key, null) !== null) throw new Error(`keptState: "${slot.key}" is no viewState key`);
    slots.set(slot.key, slot);
  }

  function write(slot: Slot): void {
    if (slot.timer !== null) clearTimeout(slot.timer);
    slot.timer = null;
    if (!slot.dirty || slot.state !== "ready") return;
    slot.dirty = false;
    const value = slot.value();
    const problem = stateSetProblem(slot.key, value);
    if (problem !== null) {
      console.warn(`keptState: "${slot.key}" was not kept: ${problem}`);
      return;
    }
    queue = queue.then(() => host.state.set(slot.key, value)).catch((e: unknown) => {
      if (codeOf(e) !== "disposed") console.warn(`keptState: "${slot.key}" was not kept`, e);
    });
  }

  /** A change: written now, or after the debounce for typed text (`now` when cleared). */
  function changed(slot: Slot, now: boolean): void {
    slot.dirty = true;
    if (slot.state === "unreadable" && reading === null && codeOf(failure) !== "no-workspace") void read();
    if (slot.state !== "ready") return;
    if (!slot.typed || now) {
      write(slot);
      return;
    }
    if (slot.timer !== null) clearTimeout(slot.timer);
    slot.timer = setTimeout(() => { write(slot); }, KEPT_TYPED_MS);
  }

  /** Reads the keys not read yet (new ones, and those whose read failed), in one `getAll`. */
  function read(): Promise<void> {
    const asked = [...slots.values()].filter((s) => s.state === "new" || s.state === "unreadable").slice(0, VIEW_STATE_KEYS_MAX);
    if (asked.length === 0) return Promise.resolve();
    const late = new Set(asked.filter((s) => s.state === "unreadable"));
    for (const slot of asked) slot.state = "reading";
    reading = (async () => {
      try {
        const raw = await host.state.getAll(asked.map((s) => s.key));
        for (const slot of asked) {
          slot.apply(raw[slot.key], late.has(slot));
          slot.state = "ready";
        }
        for (const slot of asked) if (slot.dirty) write(slot);
      } catch (e) {
        for (const slot of asked) slot.state = "unreadable";
        failure = e;
        if (codeOf(e) !== "no-workspace") console.warn("keptState: the kept values were not read", e);
      } finally {
        reading = null;
      }
      // Declared while this read ran: read them too before answering.
      if ([...slots.values()].some((s) => s.state === "new")) await read();
    })();
    return reading;
  }

  function status(): KeptStatus {
    const all = [...slots.values()];
    if (reading !== null) return "loading";
    if (all.some((s) => s.state === "unreadable")) return "unreadable";
    return all.length > 0 && all.every((s) => s.state === "new") ? "new" : "ready";
  }

  const kept: KeptState = {
    field<T>(key: string, fallback: T, readValue: KeptRead<T>, options: { typed?: boolean } = {}): KeptField<T> {
      const fallbackJson = stateJson(fallback);
      let current = fallback;
      const slot: Slot = {
        key, typed: options.typed === true, state: "new", dirty: false, timer: null,
        apply(raw, late) {
          // Set before the read answered, or shown already after a failed one: memory wins.
          if (!slot.dirty && !late) current = safely(readValue, raw) ?? fallback;
        },
        value: () => (stateJson(current) === fallbackJson ? null : current),
      };
      declare(slot);
      return {
        key,
        get: () => current,
        set(value) {
          current = value;
          changed(slot, stateJson(value) === fallbackJson);
        },
        clear() {
          current = fallback;
          changed(slot, true);
        },
      };
    },

    map<T>(key: string, readValue: KeptRead<T>, options: { max?: number; typed?: boolean } = {}): KeptMap<T> {
      const max = Math.max(1, options.max ?? 100);
      let entries = new Map<string, T>();
      /** Deleted before the read answered: what the store holds of them is stale. */
      const deleted = new Set<string>();
      const trim = () => { for (const id of entries.keys()) if (entries.size > max) entries.delete(id); };
      const slot: Slot = {
        key, typed: options.typed === true, state: "new", dirty: false, timer: null,
        apply(raw) {
          const stored = new Map<string, T>();
          for (const pair of Array.isArray(raw) ? (raw as unknown[]) : []) {
            if (!Array.isArray(pair) || typeof pair[0] !== "string" || deleted.has(pair[0])) continue;
            const v = safely(readValue, pair[1]);
            if (v !== undefined) stored.set(pair[0], v);
          }
          // What the view set meanwhile is the most recent.
          for (const id of entries.keys()) stored.delete(id);
          entries = new Map([...stored, ...entries]);
          trim();
        },
        value() {
          const pairs = [...entries];
          while (pairs.length > 0 && bytes(pairs) > VIEW_STATE_VALUE_MAX_BYTES) entries.delete(pairs.shift()?.[0] ?? "");
          return pairs.length === 0 ? null : pairs;
        },
      };
      declare(slot);
      const map: KeptMap<T> = {
        key,
        get: (id) => entries.get(id),
        set(id, value) {
          entries.delete(id);
          entries.set(id, value);
          deleted.delete(id);
          trim();
          changed(slot, false);
        },
        delete(id) {
          deleted.add(id);
          // Before the read, what the store holds of it must go too.
          if (entries.delete(id) || slot.state !== "ready") changed(slot, true);
        },
        ids: () => [...entries.keys()],
        prune(keep) {
          for (const id of [...entries.keys()]) if (!keep(id)) map.delete(id);
        },
      };
      return map;
    },

    load() {
      return reading ?? read();
    },

    flush() {
      for (const slot of slots.values()) if (slot.timer !== null) write(slot);
    },

    status,
  };
  host.onDispose(() => { kept.flush(); });
  host.onFlush?.(() => { kept.flush(); });
  return kept;
}
