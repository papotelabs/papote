// What the Git views keep of what the person set, so a view found again (its tab, pane or panel left
// and come back, a reload, a restart) shows as it was left: one `keptState()` store per view
// (@papote/plugin/view, kept.ts's header is its manual), over `viewState`, which every view of the
// plugin in the workspace shares. Every value is declared here, at once on first use (a module that
// only runs under a test with no shell never makes the store), and each view's `onInit` awaits
// `loadKept()` before it draws. What belongs to one folder (the main checkout, or a conversation's
// worktree: the `wt` of the address) is a `map` by `rootId()`, so it never shows on another. The keys
// the plugin kept by hand before (`changes.compactFolders`, `review.options`, `review.diff`,
// `review.source`, `branch.favorites`, `branch.recent`) stay where they are, outside this store.

import { keptState, type DiffLayout, type KeptMap } from "@papote/plugin/view";
import type { SectionKey } from "./branchSections.ts";
import { viewedFolder } from "./folder.ts";
import { WHITESPACE, type WhitespaceName } from "./model.ts";
import type { Chip } from "./reviewTreeModel.ts";
import type { Compare, Pair } from "./reviewPair.ts";
import { CHOOSE_CHIPS, type ChooseChip } from "./reviewChoose.ts";

/** The longest `keep` name the shell takes. */
const KEEP_MAX = 200;
/** The most groups and folders kept closed, per folder of the Changes pane or per review. */
export const COLLAPSED_MAX = 100;

/** A file diff's choices; null: the default (the view's width, the `whitespace` setting; `compact`: Unified, at compact size). */
export interface DiffPick {
  layout: DiffLayout | null;
  whitespace: WhitespaceName | null;
  /** The layout picked in the ⋯ menu at compact size. */
  compact: DiffLayout | null;
}

/** A diff's choices before the person made any. */
export const NO_PICK: DiffPick = { layout: null, whitespace: null, compact: null };

/** The History's commit selected ("" for none), and how many commits were listed then (the pages to load again). */
export interface HistoryPlace {
  hash: string;
  count: number;
}

/** The Review pane's chooser: its chip and Show them (its filter is typed text, apart). */
export interface ChooserPick {
  chip: ChooseChip;
  showHidden: boolean;
}

/** What the Review pane shows in place of the review's list: the chooser (Review something else), the two-sided picker, or neither. */
export type PaneMode = "none" | "choosing" | "comparing";

const isRec = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const str = (v: unknown): string | undefined => (typeof v === "string" ? v : undefined);
const oneOf = <T extends string>(allowed: readonly T[]) => (v: unknown): T | undefined => ((allowed as readonly unknown[]).includes(v) ? (v as T) : undefined);

/** A list of strings read back: its strings, once each, at most `max`; undefined for anything else. */
export function readStrings(v: unknown, max = COLLAPSED_MAX): string[] | undefined {
  if (!Array.isArray(v)) return undefined;
  return [...new Set(v.filter((s): s is string => typeof s === "string"))].slice(0, max);
}

const readWhitespace = oneOf<WhitespaceName>(WHITESPACE);
const readLayout = (v: unknown): DiffLayout | null => (v === "inline" || v === "split" ? v : null);

function readDiffPick(v: unknown): DiffPick | undefined {
  if (!isRec(v)) return undefined;
  return { layout: readLayout(v.layout), whitespace: readWhitespace(v.whitespace) ?? null, compact: readLayout(v.compact) };
}

function readHistory(v: unknown): HistoryPlace | undefined {
  if (!isRec(v) || typeof v.hash !== "string" || !/^([0-9a-f]{4,64})?$/i.test(v.hash)) return undefined;
  const count = typeof v.count === "number" && Number.isInteger(v.count) && v.count > 0 ? v.count : 1;
  return { hash: v.hash, count };
}

function readCompare(v: unknown): Compare | null | undefined {
  if (v === null) return null;
  if (!isRec(v)) return undefined;
  const folder = typeof v.folder === "string" ? { folder: v.folder } : {};
  if (v.kind === "branch" && typeof v.name === "string" && v.name !== "") return { kind: "branch", name: v.name, uncommitted: v.uncommitted === true, ...folder };
  if (v.kind === "dirty") return { kind: "dirty", ...folder };
  if (v.kind === "pr" && typeof v.number === "number" && Number.isInteger(v.number) && v.number > 0) return { kind: "pr", number: v.number, ...(typeof v.base === "string" ? { base: v.base } : {}) };
  return undefined;
}

/** A half-filled pair read back: a base or a compare side, or undefined. */
export function readPair(v: unknown): Pair | undefined {
  if (!isRec(v) || typeof v.base !== "string") return undefined;
  const compare = readCompare(v.compare ?? null);
  if (compare === undefined || (v.base === "" && compare === null)) return undefined;
  return { base: v.base, compare };
}

function readChooser(v: unknown): ChooserPick | undefined {
  if (!isRec(v)) return undefined;
  const chip = oneOf<ChooseChip>(CHOOSE_CHIPS)(v.chip) ?? "all";
  return { chip, showHidden: v.showHidden === true };
}

function readListFilter(v: unknown): { text: string; chip: Chip } | undefined {
  if (!isRec(v)) return undefined;
  return { text: str(v.text) ?? "", chip: oneOf<Chip>(["all", "unviewed", "edited"])(v.chip) ?? "all" };
}

function declare() {
  const store = keptState();
  return {
    store,
    /** Amend ticked in the Changes pane, per folder: the HEAD it was ticked for (commitRules.ts `headKey`). The message is commitDraft.ts's. */
    amend: store.map<string>("changes.amend", str, { max: 20 }),
    /** The Changes pane's filter, per folder. */
    filter: store.map<string>("changes.filter", str, { max: 20, typed: true }),
    /** The Changes pane's groups and folders closed, per folder. */
    collapsed: store.map<string[]>("changes.collapsed", (v) => readStrings(v), { max: 10 }),
    /** The Git tab's file diff: Unified | Split and the whitespace option, which a comparison's file shares. */
    tabDiff: store.field<DiffPick>("tab.diff", NO_PICK, readDiffPick),
    /** Unified | Split on a file of a comparison (its whitespace option is `tab.diff`'s). */
    compareDiff: store.field<DiffPick>("compare.diff", NO_PICK, readDiffPick),
    /** The diffs too large that the person loaded anyway, by page, folder and path (`diffLoadedId`). */
    diffLoaded: store.map<true>("diff.loaded", (v) => (v === true ? true : undefined), { max: 50 }),
    /** The History's commit selected, per folder. */
    history: store.map<HistoryPlace>("history.place", readHistory, { max: 20 }),
    /** The run of a blame selected (its commit, "" for lines not committed), by folder and path. */
    blameRun: store.map<string>("blame.run", str, { max: 50 }),
    /** The Review pane: the chooser or the picker open in place of the review's list. */
    paneMode: store.field<PaneMode>("review.mode", "none", oneOf<PaneMode>(["none", "choosing", "comparing"])),
    /** The two-sided picker half filled (a side not picked yet): a full pick is `review.source`. */
    halfPair: store.field<Pair | null>("review.half", null, (v) => readPair(v)),
    chooser: store.field<ChooserPick>("review.chooser", { chip: "all", showHidden: false }, readChooser),
    chooserText: store.field<string>("review.chooser.text", "", str, { typed: true }),
    /** The review list's filter and chip, for every review (as the list's options). */
    listFilter: store.field<{ text: string; chip: Chip }>("review.list.filter", { text: "", chip: "all" }, readListFilter, { typed: true }),
    /** The review list's folders closed, by folder and review. */
    reviewFolders: store.map<string[]>("review.folders", (v) => readStrings(v), { max: 10 }),
    /** The commit whose long message is unfolded in the Review pane. */
    message: store.field<string>("review.message", "", str),
    /** The folded file of the Review screen whose diff the person asked for, by folder (`rootId()\npath`). */
    foldedLoaded: store.field<string>("review.loaded", "", str),
    /** The branch selector's sections unfolded. */
    branchUnfolded: store.field<SectionKey[]>("branch.unfolded", [], (v) => readStrings(v)?.filter((s): s is SectionKey => s === "local" || s === "locked" || s === "remote")),
  };
}

export type Kept = ReturnType<typeof declare>;

let made: Kept | null = null;

/** The view's kept values, declared on first use. */
export function kept(): Kept {
  made ??= declare();
  return made;
}

/** Reads every kept value; never rejects. Awaited by each view before its first draw. */
export function loadKept(): Promise<void> {
  return kept().store.load();
}

/** The folder looked at, as kept state names it: "." for the main checkout, else the worktree's slug. */
export function rootId(): string {
  return viewedFolder() ?? ".";
}

/** The id of a diff loaded anyway: its page (`tab`, `compare`, `review`), the folder and the path. */
export function diffLoadedId(page: string, path: string): string {
  return `${page}\n${rootId()}\n${path}`;
}

/** The folded file of the Review screen whose diff the person asked for, in the folder looked at; null: none. */
export function foldedLoaded(): string | null {
  const prefix = `${rootId()}\n`;
  const v = kept().foldedLoaded.get();
  return v.startsWith(prefix) ? v.slice(prefix.length) : null;
}

/** Keeps `path` as the folded file loaded (null: none). */
export function keepFoldedLoaded(path: string | null): void {
  if (path === null) kept().foldedLoaded.clear();
  else kept().foldedLoaded.set(`${rootId()}\n${path}`);
}

/** FNV-1a of `s`, in base 36: a long `keep` name made short. */
function hash(s: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i += 1) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h.toString(36);
}

/**
 * A `keep` name for an element, by what it shows: `what`, the folder looked at and `parts`, one
 * name per file or page. A name past the shell's 200 characters keeps its start and a hash of the
 * whole, so two long paths stay apart.
 */
export function keepName(what: string, ...parts: string[]): string {
  // No control character: a path could hold one, the shell refuses the name then.
  const name = [...[what, rootId(), ...parts].join(":")].map((c) => (c < " " || c === "\u007f" ? " " : c)).join("");
  if (name.length <= KEEP_MAX) return name;
  const tail = `~${hash(name)}`;
  return name.slice(0, KEEP_MAX - tail.length) + tail;
}

/** A map's value for the folder looked at. */
export function ofRoot<T>(map: KeptMap<T>): T | undefined {
  return map.get(rootId());
}
