// The Review's compare pair, without the view: `base ← compare`, what each side's picker offers
// (conversations, worktrees, branches, uncommitted changes, pull requests), what a pick does to the
// pair, and the source the pair names. A conversation fills both sides: its branch with its worktree's
// uncommitted work, against the branch it started from. Changing a side by hand afterwards makes the
// pair plain branches again; a pull request stays one, its Base picked by hand kept with it.

import type { ChoiceOption, ListboxGroup, Outcome } from "@papote/plugin/view";
import type { BranchesOk } from "../shared/branches.ts";
import type { Pull, Review, ReviewSource } from "../shared/review.ts";
import type { WorktreeRow, WorktreesOk } from "../shared/worktrees.ts";
import { branchOptions, defaultBase, shortRef } from "./reviewModel.ts";
import type { Words } from "./strings.ts";

/** What the compare side holds: a branch (with its worktree when a conversation filled it), a folder's uncommitted changes, or a pull request. */
export type Compare =
  | { kind: "branch"; name: string; folder?: string; uncommitted: boolean }
  | { kind: "dirty"; folder?: string }
  | { kind: "pr"; number: number; /** The Base picked by hand; absent: the pull request's own. */ base?: string };

/** `base ← compare`; an empty base is not picked yet. */
export interface Pair {
  base: string;
  compare: Compare | null;
}

/** What the pickers list from. */
export interface Lists {
  trees: WorktreesOk | null;
  branches: BranchesOk | null;
  pulls: readonly Pull[];
  /** Why the pull requests are not listed (not on GitHub, not loaded): shown as one disabled item of their group. */
  pullsNote?: string;
}

/** The kinds of item the pickers group their options by (the group keys, besides `dirty`). */
type Kind = "conversations" | "worktrees" | "branches" | "pulls";

export type Side = "base" | "compare";

/** A pick's result: the new pair, and whether the base is a guess (the conversation did not say where it started). */
export interface Picked {
  pair: Pair;
  guessed: boolean;
}

/** The source a pair names; null while a side is missing. */
export function sourceOf(pair: Pair): ReviewSource | null {
  const c = pair.compare;
  if (c === null) return null;
  if (c.kind === "pr") return { kind: "pr", number: c.number, ...(c.base === undefined ? {} : { base: c.base }) };
  if (pair.base === "") return null;
  if (c.kind === "dirty") return { kind: "folder", base: pair.base, ...(c.folder === undefined ? {} : { folder: c.folder }) };
  return { kind: "branches", base: pair.base, head: c.name, ...(c.uncommitted ? { uncommitted: true } : {}), ...(c.folder === undefined ? {} : { folder: c.folder }) };
}

/** The pair a source names (a pull request on its own base has none here: its own is shown). */
export function pairOf(source: ReviewSource): Pair {
  if (source.kind === "pr") return source.base === undefined ? { base: "", compare: { kind: "pr", number: source.number } } : { base: source.base, compare: { kind: "pr", number: source.number, base: source.base } };
  const folder = source.folder === undefined ? {} : { folder: source.folder };
  if (source.kind === "folder") return { base: source.base, compare: { kind: "dirty", ...folder } };
  return { base: source.base, compare: { kind: "branch", name: source.head, uncommitted: source.uncommitted === true, ...folder } };
}

const rows = (l: Lists): readonly WorktreeRow[] => l.trees?.worktrees ?? [];

/** A worktree whose folder is there and whose branch is known: the ones a branch is checked out in. */
const live = (r: WorktreeRow): r is WorktreeRow & { branch: string } => !r.gone && r.branch !== null;

/** A conversation's worktree that has changes of its own to review. */
const usable = (r: WorktreeRow): r is WorktreeRow & { branch: string; slug: string } => live(r) && r.slug !== null;

const key = (r: WorktreeRow): string => r.slug ?? r.path;

/** The branch a Branches or Folder pair starts from when nothing says: the repository's default branch, else dev or main. */
export function fallbackBase(b: BranchesOk | null): string {
  const found = b === null ? "" : defaultBase(b);
  if (found !== "") return found;
  return b?.remote.some((r) => r.ref === "origin/dev") === true ? "dev" : "main";
}

/** The value a branch has in the lists: its worktree's entry when one has it checked out, else its own. */
function branchValue(name: string, l: Lists): string {
  return rows(l).some((r) => live(r) && r.branch === name) ? `wt:${name}` : `br:${name}`;
}

/** The value of the compare side's choice. */
function compareValue(c: Compare | null, l: Lists): string | undefined {
  if (c === null) return undefined;
  if (c.kind === "pr") return `pr:${c.number}`;
  if (c.kind === "dirty") return `dirty:${c.folder ?? ""}`;
  return c.folder === undefined ? branchValue(c.name, l) : `conv:${c.folder}`;
}

/** The value of the pair's choice on `side` (a pull request's base: the one shown, `pullBase`); undefined when none. */
export function valueOn(pair: Pair, side: Side, l: Lists): string | undefined {
  if (side === "compare") return compareValue(pair.compare, l);
  const base = pullBase(pair, l.pulls);
  return base === "" ? undefined : branchValue(base, l);
}

/** The headings of the groups an option list holds. */
export function groupsOf(w: Words, options: readonly ChoiceOption[]): ListboxGroup[] {
  const label = (k: string): string => (k === "dirty" ? w.t("rv.cmp.group.dirty") : w.t(`rv.cmp.kind.${k as Kind}` as const));
  return [...new Set(options.map((o) => o.group ?? ""))].filter((k) => k !== "").map((k) => ({ key: k, label: label(k) }));
}

/** Every option of a side's picker, grouped: conversations first, then worktrees, branches, and on the compare side uncommitted changes and pull requests. */
export function allOptions(w: Words, l: Lists, side: Side): ChoiceOption[] {
  const out: ChoiceOption[] = [];
  for (const r of rows(l).filter((x) => x.conversation !== null)) {
    const ok = usable(r);
    out.push({
      value: `conv:${key(r)}`,
      label: r.title ?? r.branch ?? r.slug ?? "",
      ...(r.branch === null ? {} : { detail: r.branch }),
      trailing: ok ? w.t("rv.cmp.fills") : w.t("rv.cmp.noOwn"),
      disabled: !ok,
      group: "conversations",
    });
  }
  for (const r of rows(l).filter(live)) out.push({ value: `wt:${r.branch}`, label: r.title ?? r.branch, ...(r.title === null ? {} : { detail: r.branch }), group: "worktrees" });
  const checkedOut = new Set(rows(l).filter(live).map((r) => r.branch));
  if (l.branches !== null) for (const o of branchOptions(l.branches)) if (!checkedOut.has(o.value)) out.push({ value: `br:${o.value}`, label: o.label, group: "branches" });
  if (side === "compare") {
    out.push({ value: "dirty:", label: w.t("rv.cmp.dirty.main"), group: "dirty" });
    for (const r of rows(l).filter(usable)) out.push({ value: `dirty:${r.slug}`, label: w.t("rv.cmp.dirty.tree", { title: r.title ?? r.branch }), group: "dirty" });
    if (l.pullsNote !== undefined) out.push({ value: "pulls:note", label: l.pullsNote, disabled: true, group: "pulls" });
    for (const p of l.pulls) out.push({ value: `pr:${p.number}`, label: w.t("rv.pulls.row", { number: p.number, title: p.title }), detail: w.t("rv.pulls.author", { author: p.author, head: p.head, base: p.base }), group: "pulls" });
  }
  return out;
}

/** The options a picker shows; the chosen one stays listed (a base the lists lack, a commit, is added as it is). */
export function optionsFor(w: Words, l: Lists, side: Side, value: string | undefined, fallbackLabel: string): ChoiceOption[] {
  const all = allOptions(w, l, side);
  if (value === undefined || all.some((o) => o.value === value)) return all.length === 0 && value !== undefined ? [{ value, label: fallbackLabel }] : all;
  return [...all, { value, label: fallbackLabel }];
}

/**
 * The compare side a Base picked by hand (`base`) leaves: a conversation's branch loses its worktree
 * and uncommitted work; a pull request stays the pull request, on that base (its own: none named).
 */
function plain(c: Compare | null, base: string, pulls: readonly Pull[]): Compare | null {
  if (c === null || c.kind === "dirty") return c;
  if (c.kind === "branch") return { kind: "branch", name: c.name, uncommitted: false };
  const own = pulls.find((p) => p.number === c.number)?.base;
  return own === base ? { kind: "pr", number: c.number } : { kind: "pr", number: c.number, base };
}

/** What a pick of `value` on `side` does to the pair; null when the value names nothing pickable. */
export function applyPick(pair: Pair, side: Side, value: string, l: Lists): Picked | null {
  const at = value.indexOf(":");
  const [kind, rest] = at < 0 ? [value, ""] : [value.slice(0, at), value.slice(at + 1)];
  if (kind === "conv") {
    const row = rows(l).find((r) => key(r) === rest);
    if (row === undefined || !usable(row)) return null;
    const known = row.base !== undefined && row.base !== null;
    const base = known ? (row.base?.branch ?? row.base?.commit ?? "") : fallbackBase(l.branches);
    return { pair: { base, compare: { kind: "branch", name: row.branch, folder: row.slug, uncommitted: true } }, guessed: !known };
  }
  if (side === "base") return kind === "wt" || kind === "br" ? { pair: { base: rest, compare: plain(pair.compare, rest, l.pulls) }, guessed: false } : null;
  if (kind === "wt" || kind === "br") return { pair: { ...pair, compare: { kind: "branch", name: rest, uncommitted: false } }, guessed: false };
  if (kind === "dirty") return { pair: { ...pair, compare: { kind: "dirty", ...(rest === "" ? {} : { folder: rest }) } }, guessed: false };
  const number = Number(rest);
  return kind === "pr" && Number.isInteger(number) ? { pair: { ...pair, compare: { kind: "pr", number } }, guessed: false } : null;
}

/** The conversation the compare side holds (its worktree's row); null for anything else. */
export function conversationOf(pair: Pair, l: Lists): { title: string; uncommitted: boolean } | null {
  const c = pair.compare;
  if (c === null || c.kind !== "branch" || c.folder === undefined) return null;
  const row = rows(l).find((r) => r.slug === c.folder);
  return { title: row?.title ?? c.name, uncommitted: c.uncommitted };
}

/** The pair with the conversation's uncommitted work included or not. */
export function withUncommitted(pair: Pair, on: boolean): Pair {
  const c = pair.compare;
  return c !== null && c.kind === "branch" ? { ...pair, compare: { ...c, uncommitted: on } } : pair;
}

/** The base shown on the base side: for a pull request, the one picked by hand, else its own (once listed). */
export function pullBase(pair: Pair, pulls: readonly Pull[]): string {
  const c = pair.compare;
  return c !== null && c.kind === "pr" ? (c.base ?? pulls.find((p) => p.number === c.number)?.base ?? "") : pair.base;
}

/** A folder's uncommitted changes, in words. */
const dirtyLabel = (w: Words, folder: string | undefined): string => (folder === undefined ? w.t("rv.cmp.dirty.main") : w.t("rv.cmp.dirty.tree", { title: folder }));

/** The compare side in words, for a choice the lists lack (a commit, a branch not fetched, a worktree that is gone): a commit by its short hash. */
export function compareLabel(w: Words, c: Compare | null): string {
  if (c === null) return "";
  if (c.kind === "pr") return w.t("rv.diff.pull", { number: c.number });
  return c.kind === "dirty" ? dirtyLabel(w, c.folder) : shortRef(c.name);
}

/**
 * The pair in a line: "dev ← chat/refactor-queue"; a commit by its short hash. A pull request on a
 * base picked by hand: "dev ← Pull request #12 (fix)", its branch from the review `read` once read.
 */
export function pairLine(w: Words, source: ReviewSource, read: Outcome<Review> | null = null): string {
  if (source.kind === "pr") {
    const pull = w.t("rv.diff.pull", { number: source.number });
    if (source.base === undefined) return pull;
    const branch = read?.ok === true && read.value.state === "ok" ? read.value.pull?.head : undefined;
    return w.t("rv.cmp.pair", { base: shortRef(source.base), compare: branch === undefined ? pull : w.t("rv.diff.pullBranch", { number: source.number, branch }) });
  }
  return w.t("rv.cmp.pair", { base: shortRef(source.base), compare: source.kind === "folder" ? dirtyLabel(w, source.folder) : shortRef(source.head) });
}
