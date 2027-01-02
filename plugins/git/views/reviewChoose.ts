// The Review pane's list for choosing what to review (reviewChooser.ts draws it), without the
// view: from what the pane read (the started reviews, the worktrees, the branches, the pull
// requests, the main checkout's changes), the groups Started, Conversations with changes, Pull
// requests, Uncommitted changes, Branches and Anything else, each row with what it opens. A review
// under Started is not listed again in its own group; a worktree with nothing to review is left out
// and counted, and listed greyed under Nothing to review when the person asks. Nothing is made up:
// a count git did not give is said not counted, a time only shown when a mark kept one.

import type { Tone } from "@papote/plugin/view";
import type { BranchesOk } from "../shared/branches.ts";
import type { Ahead, Pull, ReviewOk, ReviewSource, StartedReview } from "../shared/review.ts";
import type { Changes } from "../shared/types.ts";
import type { WorktreeRow, Worktrees } from "../shared/worktrees.ts";
import type { Outcome } from "./data.ts";
import { branchOptions, progress } from "./reviewModel.ts";
import { applyPick, fallbackBase, pairLine, sourceOf } from "./reviewPair.ts";
import type { Words } from "./strings.ts";

/** The started reviews whose counts are read after the list is drawn, at most: one `review.open` each. */
export const FILL_MAX = 3;

/** The chips above the list. */
export const CHOOSE_CHIPS = ["all", "conversations", "pulls", "branches"] as const;
export type ChooseChip = (typeof CHOOSE_CHIPS)[number];

export const GROUPS = ["started", "conversations", "pulls", "uncommitted", "branches", "else", "hidden"] as const;
export type Group = (typeof GROUPS)[number];

/** What a started review holds now, from its `review.open` (filled in after the list is drawn). */
export interface Filled {
  total: number;
  viewed: number;
  edited: number;
  /** The first file edited since it was viewed; null when none. */
  editedPath: string | null;
}

/** What the pane read; null: still reading. */
export interface ChooseData {
  started: Outcome<{ reviews: StartedReview[] }> | null;
  filled: ReadonlyMap<string, Filled>;
  trees: Outcome<Worktrees> | null;
  branches: BranchesOk | null;
  pulls: readonly Pull[] | null;
  /** The pull requests were listed whole: a started one not among them was closed. */
  pullsWhole: boolean;
  main: Outcome<Changes> | null;
  /** The Branches rows' commits (`review.ahead`, read last); absent or null: not read yet. */
  ahead?: Outcome<Ahead> | null;
  /** The started reviews whose counts are being read: their rows say so, not the marks' count. */
  counting?: ReadonlySet<string>;
}

/** What a row opens: a review, or the two-sided picker. */
export type Opening = { kind: "source"; source: ReviewSource; guessed: boolean } | { kind: "compare" };

export interface Choice {
  key: string;
  group: Group;
  /** The chip it shows under besides All. */
  family: "conversations" | "pulls" | "branches" | null;
  icon: string;
  title: string;
  /** `base ← head`, or what the row is. */
  detail: string;
  facts: string[];
  badge?: { label: string; tone: Tone };
  /** Unix seconds of the newest mark. */
  at?: number;
  /** Absent: greyed, nothing to open. */
  open?: Opening;
}

export interface ChooseView {
  chip: ChooseChip;
  text: string;
  showHidden: boolean;
}

export interface ChooseList {
  groups: { group: Group; choices: Choice[] }[];
  /** Worktrees with nothing to review, left out unless shown. */
  hidden: number;
  /** Branches to review that All leaves out (they are under Branches): said under the list, so they are not missed. */
  branchesUnlisted: number;
  /** Branches left out because they have no commit the base lacks (once counted): Branches says so when it lists none. */
  branchesEmpty: number;
  /** The chips' counts; null while not known. */
  counts: { conversations: number | null; pulls: number | null; branches: number | null };
}

/** A source's key in the marks' file, as `review::key_of` writes it. */
export function keyOfSource(s: ReviewSource): string {
  if (s.kind === "pr") return s.base === undefined ? `pr:${s.number}` : `pr:${s.number}:${s.base}`;
  if (s.kind === "folder") return `folder:${s.folder ?? ""}:${s.base}`;
  return s.uncommitted === true ? `branches:${s.base}...${s.head}+uncommitted:${s.folder ?? ""}` : `branches:${s.base}...${s.head}`;
}

/** The started reviews whose counts the pane reads (`review.open`): the newest, at most FILL_MAX, never a pull request's (it would ask GitHub). */
export function fillKeys(reviews: readonly StartedReview[]): string[] {
  return reviews.filter((r) => r.source.kind !== "pr").slice(0, FILL_MAX).map((r) => r.key);
}

/** What `review.open` says of a started review, for its row. */
export function filledOf(r: ReviewOk): Filled {
  const p = progress(r.counts);
  return { total: p.total, viewed: p.reviewed, edited: p.modified, editedPath: r.files.find((f) => f.review === "modified")?.path ?? null };
}

const treesOf = (d: ChooseData): WorktreeRow[] => (d.trees?.ok === true && d.trees.value.state === "ok" ? d.trees.value.worktrees : []);

/** A count of git's, or that it was not counted (out of time). */
function counted(w: Words, n: number | null, key: "rv.ch.commits" | "rv.ch.uncommitted"): string {
  return n === null ? w.t("rv.ch.notCounted") : w.plural(key, n);
}

/** Why a worktree has nothing to review; null when it has something (or git did not say). */
function nothingWhy(r: WorktreeRow): "gone" | "noBranch" | "nothing" | "clean" | null {
  if (r.gone) return "gone";
  if (r.branch === null) return "noBranch";
  if (r.conversation !== null) return r.ahead === 0 && r.changed === 0 ? "nothing" : null;
  return r.changed === 0 ? "clean" : null;
}

function startedOf(w: Words, d: ChooseData, s: StartedReview): Choice | null {
  const fill = d.filled.get(s.key);
  // A review with no file left is done: its row goes back to its own group.
  if (fill !== undefined && fill.viewed >= fill.total) return null;
  const src = s.source;
  const pull = src.kind === "pr" ? d.pulls?.find((p) => p.number === src.number) : undefined;
  if (src.kind === "pr" && pull === undefined && d.pullsWhole) return null;
  const folder = src.kind === "pr" ? undefined : src.folder;
  const tree = treesOf(d).find((r) => (folder !== undefined ? r.slug === folder : src.kind === "branches" && r.branch === src.head));
  const title = pull !== undefined ? w.t("rv.pulls.row", { number: pull.number, title: pull.title }) : (tree?.title ?? pairLine(w, src));
  const detail = pull !== undefined ? w.t("rv.cmp.pair", { base: src.kind === "pr" && src.base !== undefined ? src.base : pull.base, compare: pull.head }) : pairLine(w, src);
  // The marks count a file edited since it was viewed: while `review.open` counts it, the row says so rather than a number that changes.
  const facts = [fill !== undefined ? w.t("rv.viewedOf", { viewed: fill.viewed, total: fill.total }) : d.counting?.has(s.key) === true ? w.t("rv.ch.countingViewed") : w.plural("rv.ch.viewed", s.viewed)];
  // A branch started outside a conversation still shows under Branches, where it was picked.
  const family = src.kind === "pr" ? "pulls" : tree?.conversation != null ? "conversations" : src.kind === "branches" ? "branches" : null;
  return {
    key: `started:${s.key}`,
    group: "started",
    family,
    icon: "file-check",
    title,
    detail,
    facts,
    ...(fill !== undefined && fill.edited > 0 ? { badge: { label: w.t("rv.ch.edited", { count: fill.edited }), tone: "warning" as const } } : {}),
    ...(s.last.at === null ? {} : { at: s.last.at }),
    open: { kind: "source", source: src, guessed: false },
  };
}

function conversationOf(w: Words, d: ChooseData, r: WorktreeRow): Choice {
  const title = r.title ?? r.branch ?? r.slug ?? r.path;
  const why = nothingWhy(r);
  if (why !== null) return { key: `hidden:${r.slug ?? r.path}`, group: "hidden", family: null, icon: "message-square", title, detail: r.branch ?? "", facts: [w.t(`rv.ch.why.${why}`)] };
  const picked = applyPick({ base: "", compare: null }, "compare", `conv:${r.slug ?? r.path}`, { trees: d.trees?.ok === true && d.trees.value.state === "ok" ? d.trees.value : null, branches: d.branches, pulls: [] });
  const source = picked === null ? null : sourceOf(picked.pair);
  // Neither counted (out of time, with many worktrees) is said once.
  const facts = [r.ahead === null && r.changed === null ? w.t("rv.ch.notCounted") : `${counted(w, r.ahead, "rv.ch.commits")} · ${r.changed === 0 ? w.t("rv.ch.nothingUncommitted") : counted(w, r.changed, "rv.ch.uncommitted")}`];
  const base = picked?.pair.base ?? "";
  if (picked?.guessed === true) facts.push(w.t("rv.ch.guessed", { base }));
  const open: Opening | undefined = source === null ? undefined : { kind: "source", source, guessed: picked?.guessed === true };
  return { key: `conv:${r.slug ?? r.path}`, group: "conversations", family: "conversations", icon: "message-square", title, detail: w.t("rv.cmp.pair", { base, compare: r.branch ?? "" }), facts, ...(open === undefined ? {} : { open }) };
}

/**
 * What a folder's uncommitted files are measured from: what it has checked out (HEAD when
 * detached), so a `folder` review holds those files alone, never the branch's commits.
 */
const checkedOut = (branch: string | null): string => branch ?? "HEAD";

function treeUncommitted(w: Words, r: WorktreeRow & { slug: string }): Choice {
  const title = w.t("rv.cmp.dirty.tree", { title: r.title ?? r.branch ?? r.slug });
  const why = nothingWhy(r);
  if (why !== null) return { key: `hidden:${r.slug}`, group: "hidden", family: null, icon: "file-pen", title, detail: r.branch ?? "", facts: [w.t(`rv.ch.why.${why}`)] };
  const source: ReviewSource = { kind: "folder", base: checkedOut(r.branch), folder: r.slug };
  return { key: `dirty:${r.slug}`, group: "uncommitted", family: null, icon: "file-pen", title, detail: r.branch ?? "", facts: [counted(w, r.changed, "rv.ch.uncommitted")], open: { kind: "source", source, guessed: false } };
}

function mainOf(w: Words, d: ChooseData): Choice | null {
  const read = d.main;
  if (read?.ok !== true || read.value.state !== "ok" || read.value.files === 0) return null;
  const c = read.value;
  const facts = [c.branch === null ? w.plural("rv.ch.mainDetached", c.files) : w.plural("rv.ch.mainFiles", c.files, { branch: c.branch })];
  const source: ReviewSource = { kind: "folder", base: checkedOut(c.branch) };
  return { key: "dirty:", group: "uncommitted", family: null, icon: "file-pen", title: w.t("rv.ch.main"), detail: "", facts, open: { kind: "source", source, guessed: false } };
}

function pullOf(w: Words, p: Pull): Choice {
  const source: ReviewSource = { kind: "pr", number: p.number };
  return {
    key: `pr:${p.number}`,
    group: "pulls",
    family: "pulls",
    icon: "git-pull-request",
    title: w.t("rv.pulls.row", { number: p.number, title: p.title }),
    detail: w.t("rv.cmp.pair", { base: p.base, compare: p.head }),
    facts: [w.t("rv.ch.by", { author: p.author })],
    ...(p.draft ? { badge: { label: w.t("rv.pulls.draft"), tone: "neutral" as const } } : {}),
    open: { kind: "source", source, guessed: false },
  };
}

/**
 * A Branches row's commits the base has not: nothing while not read (or read for another base,
 * read again), nothing for a branch the count missed, and nothing when git could not count them:
 * the group says why once (reviewChooser.ts), as an older git never will.
 */
function aheadFacts(w: Words, d: ChooseData, base: string, branch: string): string[] {
  const n = aheadOf(d, base, branch);
  return n === undefined ? [] : [counted(w, n, "rv.ch.commits")];
}

/** A branch's commits the base has not, once counted for that base; undefined while not known. */
function aheadOf(d: ChooseData, base: string, branch: string): number | undefined {
  const read = d.ahead;
  if (read === undefined || read === null || !read.ok || read.value.state === "failed") return undefined;
  return read.value.base === base ? read.value.ahead.get(branch) : undefined;
}

/** The branches besides the base, and how many of them have no commit it lacks: nothing to review, they are not listed. */
function branchRows(d: ChooseData): { base: string; heads: string[]; empty: number } {
  if (d.branches === null) return { base: "", heads: [], empty: 0 };
  const base = fallbackBase(d.branches);
  const others = branchOptions(d.branches).filter((o) => o.value !== base && o.value !== `origin/${base}`);
  const heads = others.filter((o) => aheadOf(d, base, o.value) !== 0).map((o) => o.value);
  return { base, heads, empty: others.length - heads.length };
}

function branchesOf(w: Words, d: ChooseData): Choice[] {
  if (d.branches === null) return [];
  const { base, heads } = branchRows(d);
  const kept = new Set(heads);
  return branchOptions(d.branches)
    .filter((o) => kept.has(o.value))
    .map((o) => {
      const source: ReviewSource = { kind: "branches", base, head: o.value };
      const facts = aheadFacts(w, d, base, o.value);
      return { key: `br:${o.value}`, group: "branches" as const, family: "branches" as const, icon: "git-branch", title: o.label, detail: w.t("rv.cmp.pair", { base, compare: o.value }), facts, open: { kind: "source" as const, source, guessed: false } };
    });
}

/** Every row the data gives, before the chip and the filter. */
export function allChoices(w: Words, d: ChooseData): Choice[] {
  const started = (d.started?.ok === true ? d.started.value.reviews : []).map((s) => startedOf(w, d, s)).filter((c): c is Choice => c !== null);
  const startedSources = started.flatMap((c) => (c.open?.kind === "source" ? [c.open.source] : []));
  const startedKeys = new Set(startedSources.map(keyOfSource));
  // A pull request started on a base of the person's, a conversation started with or without its
  // uncommitted files: the same thing, under Started alone.
  const startedPulls = new Set(startedSources.flatMap((s) => (s.kind === "pr" ? [s.number] : [])));
  const startedFolders = new Set(startedSources.flatMap((s) => (s.kind !== "pr" && s.folder !== undefined ? [s.folder] : [])));
  const startedHeads = new Set(startedSources.flatMap((s) => (s.kind === "branches" ? [s.head] : [])));
  const fresh = (c: Choice): boolean => c.open?.kind !== "source" || !startedKeys.has(keyOfSource(c.open.source));
  const trees = treesOf(d);
  const conversations = trees
    .filter((r) => r.conversation !== null && !(r.slug !== null && startedFolders.has(r.slug)) && !(r.branch !== null && startedHeads.has(r.branch)))
    .map((r) => conversationOf(w, d, r));
  const others = trees.filter((r): r is WorktreeRow & { slug: string } => r.conversation === null && r.slug !== null).map((r) => treeUncommitted(w, r));
  const main = mainOf(w, d);
  const pulls = (d.pulls ?? []).filter((p) => !startedPulls.has(p.number)).map((p) => pullOf(w, p));
  const rest = [...conversations, ...pulls, ...(main === null ? [] : [main]), ...others, ...branchesOf(w, d)].filter(fresh);
  // Under All and under Branches: it compares branches.
  const compare: Choice = { key: "compare", group: "else", family: "branches", icon: "git-branch", title: w.t("rv.ch.compare"), detail: w.t("rv.ch.compareHint"), facts: [], open: { kind: "compare" } };
  return [...started, ...rest, compare];
}

/** Whether the filter finds a row: in its title, detail and facts, or in the name of its group ("uncommitted" finds the Main checkout). */
const matches = (w: Words, c: Choice, text: string): boolean =>
  text === "" || `${c.title}\n${c.detail}\n${c.facts.join("\n")}\n${w.t(`rv.ch.group.${c.group}`)}`.toLowerCase().includes(text);

/** Which groups a chip shows: All shows branches only while a filter is typed, the other chips their own family. */
function shown(c: Choice, view: ChooseView, text: string): boolean {
  if (view.chip === "all") return c.group !== "branches" || text !== "";
  return c.family === view.chip || (c.group === "hidden" && view.chip === "conversations");
}

/** The list as drawn: the groups in their order, each holding what the chip and the filter keep. */
export function chooseList(w: Words, d: ChooseData, view: ChooseView): ChooseList {
  const all = allChoices(w, d);
  const text = view.text.trim().toLowerCase();
  const hidden = all.filter((c) => c.group === "hidden").length;
  const kept = all.filter((c) => (c.group !== "hidden" || view.showHidden) && shown(c, view, text) && matches(w, c, text));
  const groups = GROUPS.map((group) => ({ group, choices: kept.filter((c) => c.group === group) })).filter((g) => g.choices.length > 0);
  const treesRead = d.trees !== null;
  const conversations = treesRead ? all.filter((c) => c.family === "conversations").length : null;
  const pulls = d.pulls === null ? null : all.filter((c) => c.family === "pulls").length;
  // What there is to review under Branches; Compare two branches is a way, not a branch.
  const branches = d.branches === null ? null : all.filter((c) => c.family === "branches" && c.open?.kind !== "compare").length;
  const unlisted = view.chip === "all" && text === "" ? all.filter((c) => c.group === "branches").length : 0;
  return { groups, hidden, branchesUnlisted: unlisted, branchesEmpty: branchRows(d).empty, counts: { conversations, pulls, branches } };
}
