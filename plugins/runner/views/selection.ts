// The script list's selection (wiki: Remote rendering, Virtual lists; UI component guidelines,
// Selection): the rows selected, by key, as the list's `select` events give them, the entries a
// menu or a key acts on, and which of them each action applies to. Pure, so it is tested without
// a shell.

import type { SelectPayload } from "@papote/plugin/view";
import { isLive, type Entry, type Listing, type Run, type ValidScript } from "./model.ts";
import { rowKey } from "./rows.ts";

/** An entry with a name: one the file's actions (Edit, Delete) can name. */
export type Named = Entry & { name: string };

/** A script whose run can be stopped or restarted. */
export type Running = ValidScript & { run: Run };

/** The keys of every row of `listing`, in the list's order. */
export function keysOf(listing: Listing): string[] {
  return listing.scripts.map((e, i) => rowKey(e, i));
}

/**
 * The selection after a `select`: what the shell shows, and for a Shift range the rows between
 * its anchor and the row, which the shell leaves out when it does not hold them.
 */
export function afterSelect(p: Pick<SelectPayload, "index" | "selected" | "anchor">, keys: readonly string[]): string[] {
  const all = new Set(p.selected);
  if (p.anchor !== undefined) {
    for (let i = Math.min(p.anchor, p.index); i <= Math.max(p.anchor, p.index); i += 1) {
      const key = keys[i];
      if (key !== undefined) all.add(key);
    }
  }
  return [...all];
}

/** Whether two selections hold the same rows, in any order. */
export function sameKeys(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((k) => b.includes(k));
}

/** The entries of `listing` whose rows are among `keys`, in the list's order. */
export function entriesOf(listing: Listing, keys: readonly string[]): Entry[] {
  const set = new Set(keys);
  return listing.scripts.filter((e, i) => set.has(rowKey(e, i)));
}

/**
 * The rows a menu or a key acts on. By the mouse on the row `key`: the whole selection when the
 * row is in it, else that row alone (the shell selects it first); off the rows, none. By a key
 * (the Menu key, Delete) with the row `key` focused: the selection, or that row when nothing is
 * selected, since Ctrl+arrows move the focus away from what is selected.
 */
export function targetsOf(selected: readonly string[], key: string | undefined, via: "mouse" | "key"): string[] {
  if (key === undefined) return via === "key" ? [...selected] : [];
  if (selected.length === 0 || (via === "mouse" && !selected.includes(key))) return [key];
  return [...selected];
}

/** Which of some entries each action applies to. */
export interface Plan {
  /** Allowed, valid and not running: Start. */
  start: ValidScript[];
  /** Running (not already stopping): Stop and Restart. */
  live: Running[];
  /** Valid and needing the person's OK: Allow, for several at once. */
  allow: ValidScript[];
  /** Named: Delete. */
  remove: Named[];
}

/**
 * Which of `entries` Start, Stop, Restart, Allow and Delete apply to, as the row's ▶ / ■ and the head's
 * buttons decide it for one script; a script an action is under way for (`busy`) takes none.
 */
export function planOf(entries: readonly Entry[], busy: (name: string) => boolean): Plan {
  const free = entries.filter((e): e is Named => e.name !== null && !busy(e.name));
  return {
    start: free.filter((e): e is ValidScript => e.valid && !e.needsOk && !isLive(e.run)),
    live: free.filter((e): e is Running => e.valid && e.run?.state === "running"),
    allow: free.filter((e): e is ValidScript => e.valid && e.needsOk),
    remove: free,
  };
}
