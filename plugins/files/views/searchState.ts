// The Search side's state that needs no worker (wiki: Files search redesign): what the last search
// came to, the words of its summary, the backend's regex error read from its message, the recent
// searches of each root, and the pause after the last key before a search runs.

import type { SearchRun } from "../shared/types.ts";
import { strings, type Strings } from "./strings.ts";

/** The pause after the last key before the search runs (Enter runs it at once). */
export const SEARCH_DELAY_MS = 300;

/** How many recent searches a root keeps. */
export const RECENT_MAX = 5;

/** What the last search on screen came to. */
export type Outcome =
  | { kind: "idle" }
  | { kind: "results"; matches: number; listed: number; moreFiles: number; partial: boolean }
  | { kind: "none"; query: string; caseSensitive: boolean }
  | { kind: "failed"; reason: string };

/** The outcome of an answer of `search.run` for `query`. */
export function outcomeOf(answer: SearchRun, query: string, caseSensitive: boolean, s: Strings = strings("en")): Outcome {
  if (answer.files.length === 0 && answer.partial === true) {
    const why = /^files \(without rg: ([\s\S]*)\)$/.exec(answer.searchedWith ?? "")?.[1]?.trim();
    const without = why ? s.t("searchCutWithoutRg", { why }) : "";
    return { kind: "failed", reason: s.t("searchCutEmpty", { without }) };
  }
  if (answer.files.length === 0) return { kind: "none", query, caseSensitive };
  return { kind: "results", matches: answer.matches, listed: answer.files.length, moreFiles: answer.moreFiles ?? 0, partial: answer.partial === true };
}

/** The summary row's words for `outcome`; "Searching…" while a search runs. */
export function summaryOf(s: Strings, outcome: Outcome, searching: boolean): string {
  if (searching) return s.t("searching");
  switch (outcome.kind) {
    case "results":
      return s.plural("matches", outcome.matches, { files: s.plural("files", outcome.listed + outcome.moreFiles) });
    case "none":
      return s.t("searchNoMatch");
    case "failed":
      return s.t("searchFailedTitle");
    default:
      return "";
  }
}

/**
 * The reason of a regex the backend refused, from its message (`invalid regex: …`, search.rs;
 * slice 3 makes it a typed answer): the regex crate's last `error:` line when it has one, the rest
 * on one line otherwise. Null for any other failure.
 */
export function regexReason(message: string): string | null {
  const found = /(?:^|: )invalid regex: ([\s\S]*)$/.exec(message);
  if (!found) return null;
  const rest = found[1] ?? "";
  const last = rest.split("\n").reverse().find((l) => l.trim().startsWith("error:"));
  const why = (last === undefined ? rest : last.trim().slice("error:".length)).replace(/\s+/g, " ").trim();
  return why;
}

/** The longest recent search kept: a longer one is not offered again. */
const RECENT_CHARS = 500;

/** A root's recent searches as kept, or undefined for anything else. */
export function readRecents(v: unknown): string[] | undefined {
  if (!Array.isArray(v)) return undefined;
  const list = [...new Set(v.filter((q): q is string => typeof q === "string" && q.trim() !== "" && q.length <= RECENT_CHARS))].slice(0, RECENT_MAX);
  return list.length > 0 ? list : undefined;
}

/** What the recent searches are kept in: by root key. */
export interface RecentsStore {
  get(root: string): string[] | undefined;
  set(root: string, list: string[]): void;
}

const memoryStore = (): RecentsStore => {
  const byRoot = new Map<string, string[]>();
  return { get: (root) => byRoot.get(root), set: (root, list) => { byRoot.set(root, list); } };
};

/** Match case and Regular expression. */
export interface SearchOptions {
  caseSensitive: boolean;
  regex: boolean;
}

/** An options value as kept, or undefined. */
export function readSearchOptions(v: unknown): SearchOptions | undefined {
  const o = v as Partial<SearchOptions> | null;
  return typeof o === "object" && o !== null && typeof o.caseSensitive === "boolean" && typeof o.regex === "boolean" ? { caseSensitive: o.caseSensitive, regex: o.regex } : undefined;
}

/** What the Search side keeps across the view's restarts (views/kept.ts): the query, the options, the recent searches; never results. */
export interface SearchMemory {
  query: { get(): string; set(query: string): void };
  options: { get(): SearchOptions; set(options: SearchOptions): void };
  recents: RecentsStore;
}

/** The recent searches of each root (its key, root.ts), newest first; in the view's kept state when given it (views/kept.ts). */
export class Recents {
  private readonly store: RecentsStore;

  constructor(store: RecentsStore = memoryStore()) {
    this.store = store;
  }

  add(root: string, query: string): void {
    const q = query.trim();
    if (q === "" || q.length > RECENT_CHARS) return;
    const list = (this.store.get(root) ?? []).filter((x) => x !== q);
    this.store.set(root, [q, ...list].slice(0, RECENT_MAX));
  }

  of(root: string): readonly string[] {
    return this.store.get(root) ?? [];
  }
}

/** A one-shot timer, given to the side so that a test drives it. */
export interface Timers {
  set(fn: () => void, ms: number): unknown;
  clear(handle: unknown): void;
}

export const realTimers: Timers = {
  set: (fn, ms) => setTimeout(fn, ms),
  clear: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
};

/** Runs the last function scheduled once `ms` passed with no other scheduled; `cancel` drops it. */
export class Debounce {
  private handle: unknown = null;
  private readonly timers: Timers;
  private readonly ms: number;

  constructor(ms: number, timers: Timers = realTimers) {
    this.ms = ms;
    this.timers = timers;
  }

  schedule(fn: () => void): void {
    this.cancel();
    this.handle = this.timers.set(() => {
      this.handle = null;
      fn();
    }, this.ms);
  }

  cancel(): void {
    if (this.handle === null) return;
    this.timers.clear(this.handle);
    this.handle = null;
  }

  get pending(): boolean {
    return this.handle !== null;
  }
}

/** The last segment of `path`. */
export function fileName(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

/** The folder of `path`, `""` at the top. */
export function folderOf(path: string): string {
  const i = path.lastIndexOf("/");
  return i < 0 ? "" : path.slice(0, i);
}

/** The most characters of a file row's folder. */
export const FOLDER_CHARS = 24;

/**
 * The characters a file row's name and folder share. A tree row draws its children in a box that
 * never shrinks, so only the name is cut by the shell: the folder takes what the name leaves of
 * this, which keeps names such as `feature_request.yml` whole beside their folder at a 280 px side.
 */
export const ROW_CHARS = 30;

/** Fewer characters than this left for the folder: the row shows none. */
export const FOLDER_MIN = 8;

/** How many characters of its folder a file row named `name` shows: 0 for none. */
export function folderBudget(name: string): number {
  const room = Math.min(FOLDER_CHARS, ROW_CHARS - name.length);
  return room < FOLDER_MIN ? 0 : room;
}

/**
 * `folder` cut at its start to at most `max` characters, so the nearest folders stay
 * (`…backend/src/tests`), at a `/` when one is in the part kept.
 */
export function cutStart(folder: string, max: number): string {
  if (folder.length <= max) return folder;
  const from = folder.length - (max - 1);
  let tail = folder.slice(from);
  // A tail that starts inside a folder's name starts at the next folder instead.
  const slash = tail.indexOf("/");
  if (folder[from - 1] !== "/" && slash >= 0 && slash < tail.length - 1) tail = tail.slice(slash + 1);
  return `…${tail}`;
}
