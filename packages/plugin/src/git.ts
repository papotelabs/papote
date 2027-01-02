// The Git family (wiki: UI lib gaps › Git): `ui-commit-list` (with its graph column), `ui-blame`
// and `ui-conflict`. Their data is plain (rows, text); the shell lays the graph out, draws the
// lanes, parses the conflict markers and keeps the choices made. The whitespace option of `ui-diff`
// is in diff.ts and the gutter's several icons and actions are in editorExtensions.ts. Their
// entries in `ComponentProps`, `ComponentEvents` and `COMPONENTS` are in components.ts.

import type { Tone } from "./contract.js";

/** At most this many commits of a `ui-commit-list` are read. */
export const GIT_MAX_COMMITS = 2000;
/** At most this many refs of one commit are drawn. */
export const GIT_MAX_REFS = 8;
/** At most this many lines of a `ui-blame` text are drawn; the rest is cut (and said). */
export const GIT_MAX_BLAME_LINES = 20000;
/** At most this many conflicts of a `ui-conflict` are offered; the rest of the file stays as it is. */
export const GIT_MAX_CONFLICTS = 500;

/** The kind of a ref drawn on a commit, which sets its look. */
export type CommitRefKind = "head" | "branch" | "remote" | "tag";

/** A branch, tag or HEAD that points at a commit. */
export interface CommitRef {
  name: string;
  /** `branch` when absent. */
  kind?: CommitRefKind;
}

/** One commit of a `ui-commit-list`. */
export interface CommitRow {
  /** The full hash: the row's id in the events, and what `parents` name. */
  hash: string;
  /** The parents' full hashes, the first parent first. Needed for the graph; none: a root commit. */
  parents?: string[];
  subject: string;
  author?: string;
  /** When it was made, in milliseconds since the epoch; drawn as a relative time that updates itself. */
  at?: number;
  refs?: CommitRef[];
  /** A mark on the subject (a merge `primary`, a revert `warning`); none when absent. */
  tone?: Tone;
}

/**
 * A list of commits, newest first, as `git log` gives them: the short hash, the subject, the refs on
 * it, the author and when. `graph`: a column before them draws the branches and merges from each
 * commit's `parents` (the list must be in topological order, as `git log --topo-order` is, so a
 * parent comes after its children; a parent that is not in the list ends its line at the row).
 * `selected`: the hash shown selected (the view sets it back; a press selects at once). `empty`: what
 * is said when there are no commits. `label`: the list's accessible name.
 */
export interface CommitListProps {
  label: string;
  commits: CommitRow[];
  graph?: boolean;
  selected?: string;
  empty?: string;
}

/**
 * How a commit was selected: `click` a press on its row, `key` the arrow keys, Home or End. A view
 * that opens a commit on one click acts on `click` only, so arrowing past commits does not.
 */
export type CommitSelectVia = "click" | "key";

/**
 * `select`: a commit was pressed (`via` `click`) or reached with the arrow keys, Home or End (`via`
 * `key`); the second press of a double-click sends none. `activate`: Enter or a double-click on it.
 */
export interface CommitListEvents {
  select: { hash: string; via: CommitSelectVia };
  activate: { hash: string };
}

/**
 * The lines `from` to `to` (1-based, inclusive) that one commit last changed: a run of the blame.
 * `hash` empty: not committed yet.
 */
export interface BlameRow {
  from: number;
  to: number;
  hash: string;
  author?: string;
  at?: number;
  /** The commit's subject, in the tooltip. */
  summary?: string;
  tone?: Tone;
}

/**
 * A file's text with a blame column: on the first line of each run, the short hash, the author and
 * how long ago; the lines of the same run share a rule. `rows` must not overlap. `label`: the
 * region's accessible name. `selected`: a hash whose runs are marked.
 */
export interface BlameProps {
  label: string;
  /** The whole text; a line over {@link GIT_MAX_BLAME_LINES} is not drawn. */
  text: string;
  rows: BlameRow[];
  selected?: string;
}

/** `select`: the column of a run was pressed: its commit and its first line. */
export interface BlameEvents {
  select: { hash: string; line: number };
}

/** What the person chose for a conflict: one side, both (ours then theirs), or none yet. */
export type ConflictChoice = "ours" | "theirs" | "both";

/**
 * A file with merge conflict markers (`<<<<<<<`, `|||||||`, `=======`, `>>>>>>>`), each conflict
 * drawn as two columns (ours, theirs; the base under them in a diff3 conflict) with **Use ours**,
 * **Use theirs** and **Use both**. The shell keeps the choices until `text` changes, and sends the
 * text they make as `change`. `label`: the region's accessible name; `path` names the file for it.
 * `oursLabel`, `theirsLabel`: the columns' headings (the branch names when left out, as the markers
 * name them).
 */
export interface ConflictProps {
  label: string;
  path?: string;
  text: string;
  oursLabel?: string;
  theirsLabel?: string;
  /** The text of each button, in this order: Use ours, Use theirs, Use both. */
  useLabels?: [string, string, string];
}

/**
 * `change`: a choice was made or taken back. `text`: the file as it would be, a conflict left
 * unchosen still carrying its markers; `resolved` of `total` conflicts have a choice. The view
 * saves `text` when it likes (usually once `resolved === total`, on a press). `restored: true`:
 * the choices were not pressed but found again under the element's `keep` (always a partial set):
 * show the progress from it, never act on it as on a press.
 */
export interface ConflictEvents {
  change: { text: string; resolved: number; total: number; restored?: true };
}
