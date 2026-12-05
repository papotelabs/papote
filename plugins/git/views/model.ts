// The Git tab's logic, without the view: its address, the links of its rows, which changes a file
// has, the sides `ui-diff` reads. The address is the view's part of `/w/<ws>/git/…`: the file's
// path as the sub-path, and `?side=staged|unstaged|untracked|conflict` for which of its changes
// (wiki: URL format › A plugin's part of the address). Nothing for the overview.

import { workspaceLink, type DiffLayout, type DiffSide, type Tone, type ViewSize } from "@papote/plugin/view";
import type { ChangeRow, ChangesOk, DiffSideName, FileDiff } from "../shared/types.ts";

export const SIDES: readonly DiffSideName[] = ["conflict", "staged", "unstaged", "untracked"];
export const WHITESPACE = ["all", "ignore-change", "ignore-all", "ignore-cr-at-eol"] as const;
export type WhitespaceName = (typeof WHITESPACE)[number];

/** What the tab's address asks for. */
export interface Place {
  path: string;
  side: DiffSideName | null;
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
  return { path: strings(context.path).join("/"), side: sideOf(queryOf(context.query).side) };
}

/** A pane's context: the work area's route, a place when it shows the Git tab. */
export function routePlace(context: Record<string, unknown>): Place | null {
  const route = queryOf(context.route);
  return route.tab === "git" ? { path: strings(route.path).join("/"), side: sideOf(queryOf(route.query).side) } : null;
}

/** The link a row opens: its file's diff on that side, in the Git tab. */
export function diffHref(path: string, side: DiffSideName): string {
  return workspaceLink(["git", ...path.split("/")], { side });
}

/** The Git tab's overview. */
export function overviewHref(): string {
  return workspaceLink(["git"]);
}

/** The file in Files' tab (`/w/<ws>/files/<path>`). */
export function editorHref(path: string): string {
  return workspaceLink(["files", ...path.split("/")]);
}

/** A path's file name and its folder (`""` at the top). */
export function splitPath(path: string): { name: string; dir: string } {
  const at = path.lastIndexOf("/");
  return at < 0 ? { name: path, dir: "" } : { name: path.slice(at + 1), dir: path.slice(0, at) };
}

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

export function isWhitespace(v: string): v is WhitespaceName {
  return (WHITESPACE as readonly string[]).includes(v);
}

/** The two sides `ui-diff` reads through the backend's `side.open` and `side.read`. */
export function diffSides(file: FileDiff, labels: { a: string; b: string }): { a: DiffSide; b: DiffSide } {
  // The whitespace options that ignore a CR at the end of a line also drop it from the texts:
  // ui-diff compares them as they are.
  const stripCr = file.whitespace !== "all";
  const side = (s: FileDiff["a"], label: string): DiffSide => ({ label, source: "side", args: { path: s.path, ref: s.ref, stripCr } });
  return { a: side(file.a, labels.a), b: side(file.b, labels.b) };
}

/** Whether the change leaves a file to open in the editor (a deletion does not). */
export function onDisk(file: FileDiff): boolean {
  return file.b.ref !== "empty";
}
