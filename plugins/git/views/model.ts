// The Git tab's logic, without the view: its address, the links of its rows, which changes a file
// has, the sides `ui-diff` reads. The address is the view's part of `/w/<ws>/git/…`: the file's
// path as the sub-path, and `?side=staged|unstaged|untracked|conflict` for which of its changes
// (wiki: URL format › A plugin's part of the address). Nothing for the overview.

import { fileLink, workspaceLink, type ComponentProps, type DiffLayout, type DiffSide, type Tone, type ViewSize } from "@papote/plugin/view";
import type { BlameRun, ChangeRow, ChangesOk, DiffSideName, FileDiff, HistoryCommit } from "../shared/types.ts";
import { viewedFolder, withFolder } from "./folder.ts";
import { FROM_HISTORY, readTarget, sameTarget, type ReviewTarget } from "./reviewModel.ts";

// The git family's row types are not exported by @papote/plugin/view: taken from the props.
type CommitRow = ComponentProps["ui-commit-list"]["commits"][number];
type BlameRow = ComponentProps["ui-blame"]["rows"][number];

export const SIDES: readonly DiffSideName[] = ["conflict", "staged", "unstaged", "untracked"];
export const WHITESPACE = ["all", "ignore-change", "ignore-all", "ignore-cr-at-eol"] as const;
export type WhitespaceName = (typeof WHITESPACE)[number];

/**
 * How a file is shown, when the address says (`?view=`): its diff, its blame (a conflict opens as
 * the resolver); or `compare`, the comparison of two refs (`&base=<ref>&head=<ref>`), its list of
 * files without a path, one file's diff with one.
 */
export type PlaceView = "diff" | "blame" | "compare" | "review";

/** What the tab's address asks for. */
export interface Place {
  path: string;
  side: DiffSideName | null;
  view?: PlaceView | null;
  /** The comparison's refs (`?view=compare&base=…&head=…`), as the address gives them; "" when missing. */
  base?: string;
  head?: string;
  /** The Review panel's source (`?view=review&kind=…`); null when the address names none. */
  review?: ReviewTarget | null;
  /** The review is one commit the History opened (`&from=history`): its header names the commit before it is read. */
  fromHistory?: boolean;
}

function viewOf(v: unknown): PlaceView | null {
  return v === "diff" || v === "blame" || v === "compare" || v === "review" ? v : null;
}

function text(v: unknown): string {
  return typeof v === "string" ? v : "";
}

function strings(v: unknown): string[] {
  return Array.isArray(v) ? v.filter((s): s is string => typeof s === "string" && s !== "") : [];
}

function queryOf(v: unknown): Record<string, unknown> {
  return typeof v === "object" && v !== null ? (v as Record<string, unknown>) : {};
}

function sideOf(v: unknown): DiffSideName | null {
  return typeof v === "string" && (SIDES as readonly string[]).includes(v) ? (v as DiffSideName) : null;
}

/** The tab's context (`{ tab, path, query }`) read as a place. */
export function readPlace(context: Record<string, unknown>): Place {
  const query = queryOf(context.query);
  const place: Place = { path: strings(context.path).join("/"), side: sideOf(query.side), view: viewOf(query.view) };
  if (place.view === "compare") return { ...place, side: null, base: text(query.base), head: text(query.head) };
  if (place.view === "review") return { ...place, side: null, review: readTarget(query), ...(query.from === FROM_HISTORY ? { fromHistory: true } : {}) };
  return place;
}

/**
 * Whether two places are one page, which a read refreshes in place: the same file on the same side
 * and view, the same comparison and file, or the same review (on any of its files: the Review
 * screen moves between them itself). Another page is drawn at once, with its header, while it is read.
 */
export function samePage(a: Place, b: Place): boolean {
  if ((a.view ?? null) !== (b.view ?? null)) return false;
  if (a.view === "review") return sameTarget(a.review ?? null, b.review ?? null);
  if (a.view === "compare") return a.base === b.base && a.head === b.head && a.path === b.path;
  return a.path === b.path && a.side === b.side;
}

/** A pane's context: the work area's route, a place when it shows the Git tab (not a comparison, whose files are not changes). */
export function routePlace(context: Record<string, unknown>): Place | null {
  const route = queryOf(context.route);
  const view = viewOf(queryOf(route.query).view);
  if (route.tab !== "git" || view === "compare" || view === "review") return null;
  return { path: strings(route.path).join("/"), side: sideOf(queryOf(route.query).side) };
}

/**
 * The comparison of `base` and `head` as a pull request shows it: its list of files
 * (`/w/<ws>/git?view=compare&base=…&head=…`), or one file's diff (`/w/<ws>/git/<path>?view=compare&…`).
 */
export function compareHref(base: string, head: string, path = ""): string {
  return workspaceLink(["git", ...(path === "" ? [] : path.split("/"))], { view: "compare", base, head });
}

/** The link a row opens: its file's diff on that side, in the Git tab. */
export function diffHref(path: string, side: DiffSideName): string {
  return workspaceLink(["git", ...path.split("/")], { side });
}

/** The link of a file's blame, or of its diff when `view` is "diff" (a conflict opens as the resolver unless asked). */
export function viewHref(path: string, side: DiffSideName | null, view: PlaceView): string {
  return workspaceLink(["git", ...path.split("/")], side === null ? { view } : { side, view });
}

/** The Git tab's overview. */
export function overviewHref(): string {
  return workspaceLink(["git"]);
}

/** The file in Files' tab (`/w/<ws>/files/<path>`), at `line` (a place the diff's `navigate` found). */
export function editorHref(path: string, line?: number): string {
  return fileLink(path, line);
}

export { splitPath } from "@papote/plugin/view";

/** The groups of a Changes answer, in the pane's order. */
export function groupsOf(changes: ChangesOk): { side: DiffSideName; rows: ChangeRow[] }[] {
  return [
    { side: "conflict", rows: changes.conflicts },
    { side: "staged", rows: changes.staged },
    { side: "unstaged", rows: changes.unstaged },
    { side: "untracked", rows: changes.untracked },
  ];
}

/** The changes `path` has, each with its row (a file staged and changed again has two). */
export function changesOf(changes: ChangesOk, path: string): { side: DiffSideName; row: ChangeRow }[] {
  return groupsOf(changes).flatMap(({ side, rows }) => rows.filter((r) => r.path === path).map((row) => ({ side, row })));
}

/** The change to show: the one asked if the file has it, else its first. */
export function pickChange(found: { side: DiffSideName; row: ChangeRow }[], asked: DiffSideName | null): { side: DiffSideName; row: ChangeRow } | null {
  return found.find((f) => f.side === asked) ?? found[0] ?? null;
}

/** The tone of a status letter. */
export function letterTone(letter: string, side: DiffSideName): Tone {
  if (side === "conflict") return "danger";
  switch (letter) {
    case "A":
    case "?":
      return "success";
    case "D":
      return "danger";
    case "R":
    case "C":
      return "primary";
    default:
      return "warning";
  }
}

/** Unified (one column) or split, before the person picks: unified on a narrow view. */
export function defaultLayout(size: ViewSize): DiffLayout {
  return size === "compact" ? "inline" : "split";
}

/**
 * The layout drawn: at compact size the one picked there (the ⋯ menu), else Unified, as a Split
 * picked wider gives columns too narrow to read (QA: Split kept at 400 px, columns of 180 px);
 * wider, the pick, else the width's.
 */
export function shownLayout(picked: DiffLayout | null, size: ViewSize, compactPicked: DiffLayout | null = null): DiffLayout {
  return size === "compact" ? (compactPicked ?? "inline") : (picked ?? defaultLayout(size));
}

export function isWhitespace(v: string): v is WhitespaceName {
  return (WHITESPACE as readonly string[]).includes(v);
}

/**
 * The slots side b asks when it shows the working copy: the hover, the places (definition, type
 * definition, implementations, references) and the marks. Not `changes`: the diff draws them.
 */
export const DIFF_EXTENSIONS = [
  "files.editor.hover",
  "files.editor.definition",
  "files.editor.type-definition",
  "files.editor.implementation",
  "files.editor.references",
  "files.editor.diagnostics",
  "files.editor.gutter",
  "files.editor.lens",
  "files.editor.completion",
  "files.editor.signature",
  "files.editor.rename",
  "files.editor.actions",
  "files.editor.symbols",
  "files.editor.highlights",
  "files.editor.inlay-hints",
  "files.editor.folding",
] as const;

/**
 * The two sides `ui-diff` reads through the backend's `side.open` and `side.read`. Side b, when it
 * is the working copy of the main checkout, also names the file and the slots to ask, so the
 * diff has the editor's hover, definition and references there; a commit's or the index's blob has
 * none (Files' backend answers about the file on disk, and a worktree's file is not at that path).
 */
export function diffSides(file: FileDiff, labels: { a: string; b: string }): { a: DiffSide; b: DiffSide } {
  // The texts are read as they are: ui-diff applies the whitespace option itself.
  // `ui-diff` calls the handlers itself: the sides name the folder looked at too.
  const side = (s: FileDiff["a"], label: string): DiffSide => ({ label, source: "side", args: withFolder({ path: s.path, ref: s.ref }) });
  const b = side(file.b, labels.b);
  if (file.b.ref === "worktree" && viewedFolder() === null && "source" in b) return { a: side(file.a, labels.a), b: { ...b, extensions: [...DIFF_EXTENSIONS], file: file.b.path } };
  return { a: side(file.a, labels.a), b };
}



/** The log's commits as `ui-commit-list` rows: a merge marked, each ref as its kind. */
export function commitRows(commits: readonly HistoryCommit[]): CommitRow[] {
  return commits.map((c) => {
    const at = Date.parse(c.date);
    const row: CommitRow = { hash: c.hash, parents: c.parents, subject: c.subject, author: c.author };
    if (!Number.isNaN(at)) row.at = at;
    if (c.refs.length > 0) row.refs = c.refs.map((r) => ({ name: r.name, kind: r.kind }));
    if (c.parents.length > 1) row.tone = "primary";
    return row;
  });
}

/** The blame's runs as `ui-blame` rows: lines not committed yet have an empty hash. */
export function blameRows(runs: readonly BlameRun[]): BlameRow[] {
  return runs.map((r) => {
    const row: BlameRow = { from: r.start, to: r.end, hash: r.hash ?? "" };
    if (r.author !== null) row.author = r.author;
    const at = r.date === null ? Number.NaN : Date.parse(r.date);
    if (!Number.isNaN(at)) row.at = at;
    if (r.summary !== null) row.summary = r.summary;
    if (r.hash === null) row.tone = "warning";
    return row;
  });
}

/** Whether the change leaves a file to open in the editor (a deletion does not). */
export function onDisk(file: FileDiff): boolean {
  return file.b.ref !== "empty";
}
