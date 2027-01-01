// The storage under kept.ts (read its header first): one Solid signal per localStorage key, read
// the first time it is asked for, written when set (at once, or debounced for a draft), and the
// bound of a store by id (the least recently written ids go first). Never throws: a refused or
// full storage, or a value that is no JSON, leaves the value in memory.

import { createSignal, type Accessor } from "solid-js";
import { isRecord } from "../api/patch";
import { browserStorage, readStoredJson, storedIds, writeStored } from "./browserStorage";

/** How long a draft waits after the last keystroke before it is written, as drafts.ts does. */
export const DRAFT_WRITE_MS = 300;

interface Cell {
  get: Accessor<unknown>;
  set: (value: unknown) => void;
}

/** Every value read or set this session, by its full storage key (so a server change is a new key). */
const cells = new Map<string, Cell>();
/** Drafts waiting for their debounce, by storage key: what writes them. */
const pending = new Map<string, { timer: ReturnType<typeof setTimeout>; write: () => void }>();
/** Per store prefix: its stored ids and when each was written, least recent first. */
const orders = new Map<string, Map<string, number>>();

/** The compact JSON of `value`, or null when it is none (a cycle, a function, undefined). */
export function jsonOf(value: unknown): string | null {
  try {
    const json: unknown = JSON.stringify(value);
    return typeof json === "string" ? json : null;
  } catch {
    return null;
  }
}

/**
 * The value kept under `key`, reactive: on first ask, `initial()` reads it from storage. Signals
 * are made lazily and outside any owner, so any component may ask.
 */
export function cellValue(key: string, initial: () => unknown): unknown {
  let cell = cells.get(key);
  if (cell === undefined) {
    const [get, set] = createSignal<unknown>(initial());
    cell = { get, set: (value) => { set(() => value); } };
    cells.set(key, cell);
  }
  return cell.get();
}

/** Sets the value in memory (creating its cell when none was read yet). */
export function setCell(key: string, value: unknown): void {
  const cell = cells.get(key);
  if (cell === undefined) cellValue(key, () => value);
  else cell.set(value);
}

/** The storage keys of the cells this session holds under `prefix`. */
export function cellKeys(prefix: string): string[] {
  return [...cells.keys()].filter((k) => k.startsWith(prefix));
}

/** A stored entry of a store by id (`{ t: written at, v: value }`) read with `read`; undefined when unreadable. */
export function readEntry<T>(key: string, read: (value: unknown) => T | undefined): T | undefined {
  const stored = readStoredJson(key);
  return isRecord(stored) && "v" in stored ? read(stored.v) : undefined;
}

/** Writes `json` under `key` now (null removes it), cancelling a debounce waiting for it. */
export function writeNow(key: string, json: string | null): void {
  cancelPending(key);
  writeStored(key, json);
}

/** Writes with `write` after {@link DRAFT_WRITE_MS}, replacing a write still waiting for `key`. */
export function writeLater(key: string, write: () => void): void {
  cancelPending(key);
  const timer = setTimeout(() => {
    pending.delete(key);
    write();
  }, DRAFT_WRITE_MS);
  pending.set(key, { timer, write });
}

export function cancelPending(key: string): void {
  const waiting = pending.get(key);
  if (waiting === undefined) return;
  clearTimeout(waiting.timer);
  pending.delete(key);
}

/** Writes every draft still waiting (the page goes away), or those under `prefix`. */
export function flushPending(prefix = ""): void {
  for (const [key, waiting] of [...pending]) {
    if (!key.startsWith(prefix)) continue;
    clearTimeout(waiting.timer);
    pending.delete(key);
    waiting.write();
  }
}

if (typeof window !== "undefined") window.addEventListener("pagehide", () => { flushPending(); });

/** The ids stored under `prefix`, least recently written first, read once per prefix. */
function orderOf(prefix: string): Map<string, number> {
  let order = orders.get(prefix);
  if (order === undefined) {
    const stamped = storedIds(prefix, browserStorage()).map((id) => {
      const stored = readStoredJson(prefix + id);
      const t = isRecord(stored) && typeof stored.t === "number" ? stored.t : 0;
      return [id, t] as const;
    });
    order = new Map(stamped.sort((a, b) => a[1] - b[1]));
    orders.set(prefix, order);
  }
  return order;
}

/**
 * Writes the entry `id` of the store at `prefix` (`value` is its JSON; null removes it) and keeps
 * at most `max` ids stored: past it, the least recently written are removed from storage (what
 * this session holds of them in memory stays until the next start).
 */
export function writeEntry(prefix: string, id: string, json: string | null, max: number): void {
  const key = prefix + id;
  const order = orderOf(prefix);
  order.delete(id);
  if (json === null) {
    writeNow(key, null);
    return;
  }
  const now = Date.now();
  writeNow(key, `{"t":${now},"v":${json}}`);
  order.set(id, now);
  for (const oldest of order.keys()) {
    if (order.size <= max) break;
    order.delete(oldest);
    writeNow(prefix + oldest, null);
  }
}

/** The ids stored under `prefix` (whatever this session knows of them), for a prune. */
export function storedEntryIds(prefix: string): string[] {
  return [...new Set([...storedIds(prefix, browserStorage()), ...orderOf(prefix).keys()])];
}

/** Drops what this module holds in memory: for tests, which load a fresh storage each time. */
export function resetKeptMemory(): void {
  for (const waiting of pending.values()) clearTimeout(waiting.timer);
  pending.clear();
  cells.clear();
  orders.clear();
}
