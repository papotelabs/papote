// What the Dashboard panel Quick start (`runner.quickstart`) reads from its context and shows of the
// backend's `scripts` answer: the scripts the person picked for it, kept in the panel's `config`
// (`{ scripts: [names] }`, saved on its dashboard, a file that may come from git: untrusted), and
// for each the buttons it offers. Pure, so it is tested without a shell.
//
// The panel never decides whether a script may run: Start, Stop and Restart call the same handlers
// as the Runner tab, which refuse as they refuse the tab. It only leaves out what would be refused
// anyway: no Start for a script that needs the person's OK or cannot run, which shows a link to
// the Runner tab instead, where Allow is.

import { workspaceLink } from "@papote/plugin/view";
import { find, isLive, keyOf, shownOf, type Entry, type Listing, type ValidScript } from "../model.ts";

/** The most scripts one panel holds: it is a row of buttons, not a second list. */
export const MOST_PICKED = 12;
/** The longest name kept from the config: the backend's own limit for a script's name. */
const LONGEST_NAME = 60;

/** The picked scripts' names in the panel's `config`, read as untrusted: strings, once each (ignoring case), at most {@link MOST_PICKED}. */
export function pickedOf(config: unknown): string[] {
  const list = typeof config === "object" && config !== null ? (config as { scripts?: unknown }).scripts : undefined;
  if (!Array.isArray(list)) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const v of list) {
    if (typeof v !== "string") continue;
    const name = v.trim();
    if (name === "" || name.length > LONGEST_NAME || seen.has(keyOf(name))) continue;
    seen.add(keyOf(name));
    out.push(name);
    if (out.length === MOST_PICKED) break;
  }
  return out;
}

/** What a picked script's place offers. */
export type QuickKind =
  /** Allowed and not running: Start. */
  | "idle"
  /** Its workspace run is live: Stop, and Restart when it is allowed. */
  | "live"
  /** It needs the person's OK, or cannot run as written: a link to the Runner tab, never Start. */
  | "review"
  /** No script of that name in the file: Remove from the panel. */
  | "missing";

/** One picked script, as the panel draws it. */
export interface QuickItem {
  /** As the file writes it when found, else as the config wrote it. */
  name: string;
  kind: QuickKind;
  /** The file's entry; null for a missing one. */
  entry: Entry | null;
  /** The live run to stop; null when none. */
  run: string | null;
  /** Whether Restart is offered (a live run of an allowed script). */
  restart: boolean;
  /** Whether Stop is offered but its run is already stopping. */
  stopping: boolean;
}

/** The place of a picked `name` in `listing`. */
export function itemOf(name: string, listing: Listing): QuickItem {
  const entry = find(listing, name) ?? null;
  if (!entry || entry.name === null) return { name, kind: "missing", entry: null, run: null, restart: false, stopping: false };
  const named = entry.name;
  if (isLive(entry.run)) {
    const run = entry.run;
    const allowed = entry.valid && !entry.needsOk;
    return { name: named, kind: "live", entry, run: run?.id ?? null, restart: allowed, stopping: run?.state === "stopping" };
  }
  const shown = shownOf(entry);
  const kind: QuickKind = shown === "needs-ok" || shown === "invalid" ? "review" : "idle";
  return { name: named, kind, entry, run: null, restart: false, stopping: false };
}

/** The picked scripts in the order the person picked them. */
export function quickItems(picked: readonly string[], listing: Listing): QuickItem[] {
  return picked.map((name) => itemOf(name, listing));
}

/** Whether an item's script needs the person's OK (rather than being unreadable as written). */
export function needsOk(item: QuickItem): boolean {
  return item.entry !== null && item.entry.valid && (item.entry as ValidScript).needsOk;
}

/** The Runner tab on the script named `name`, where its Allow, Edit and runs are. */
export function scriptHref(name: string): string {
  return workspaceLink(["runner"], { script: name });
}

/** The scripts the picker offers: every named one of the file, then the picked ones it no longer holds. */
export function pickable(listing: Listing | null, picked: readonly string[]): string[] {
  const names = (listing?.scripts ?? []).map((e) => e.name).filter((n): n is string => n !== null);
  const keys = new Set(names.map(keyOf));
  return [...names, ...picked.filter((n) => !keys.has(keyOf(n)))];
}

/**
 * The picks after the person checked or unchecked `name`: a new one goes at the end, so the
 * panel keeps the order they were picked in; past {@link MOST_PICKED}, nothing is added.
 */
export function toggled(picked: readonly string[], name: string, on: boolean): string[] {
  const without = picked.filter((n) => keyOf(n) !== keyOf(name));
  if (!on) return without;
  if (without.length !== picked.length) return [...picked];
  return picked.length >= MOST_PICKED ? [...picked] : [...picked, name];
}

/** Whether the same names, in the same order, ignoring case. */
export function samePicks(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((n, i) => keyOf(n) === keyOf(b[i] ?? ""));
}
