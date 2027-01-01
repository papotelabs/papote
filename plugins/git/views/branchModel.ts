// The branch switcher's logic, without the view (wiki: Git plugin › The tab and the panes,
// decision 11; mockup papote/dev#dev-branch): what the chip shows and says, the dropdown's rows,
// the words of a refusal and of a fetch. Branch names, paths and git's sentences are data, shown
// as they are.

import { formats, type ChoiceOption, type Tone } from "@papote/plugin/view";
import type { Branches, BranchesOk, Fetched, LocalBranch, Refusal, RemoteBranch, Worktree } from "../shared/branches.ts";
import type { Key, Words } from "./strings.ts";

/** The chip's icon, the mockup's. */
export const BRANCH_ICON = "git-branch";
/**
 * The chip's width, in rem: 12 in the top bar, its narrowest as its widest, so that it keeps one
 * width whatever it says ("Branch…" while it reads, then the branch) and the tabs beside it never
 * move; a longer name is cut, and its tooltip says it whole. At phone width (`compact`) it takes
 * from 6 to 9.5, as the bar leaves room.
 */
export const CHIP_REM = 12;
export const CHIP_MIN_REM = 12;
export const CHIP_REM_COMPACT = 9.5;
export const CHIP_MIN_REM_COMPACT = 6;

/** The chip's narrowest and widest at a size class, as `ui-chip` takes them. */
export function chipWidths(size: string): { minWidth: number; maxWidth: number } {
  return size === "compact" ? { minWidth: CHIP_MIN_REM_COMPACT, maxWidth: CHIP_REM_COMPACT } : { minWidth: CHIP_MIN_REM, maxWidth: CHIP_REM };
}
/** The most files of a refused switch kept in its parts (`refusalBox`); the rest are counted. */
export const FILES_SHOWN = 8;

/** What the closed chip shows. */
export interface ChipFace {
  icon: string;
  tone: Tone;
  /** The name in full: the shell cuts it to the chip's width, the tooltip says it whole. */
  name: string;
  /** A branch or a hash, in the code font; not a word such as "Loading…". */
  mono: boolean;
  /** A detached HEAD: the chip's border dashed. */
  dashed: boolean;
  /** `↑3 ↓1`, `detached`, or null. */
  counts: string | null;
  /** `rebasing 2/5`, `merging`, or null. */
  op: string | null;
  tooltip: string;
}

/** `rebasing 2/5`, `merging`: the operation in progress, short. */
export function operationWords(w: Words, b: BranchesOk): string | null {
  const op = b.operation;
  if (!op) return null;
  if (op.kind === "rebase" && op.step !== null && op.total !== null) return w.t("br.op.rebaseStep", { step: op.step, total: op.total });
  return w.maybe(`br.op.${op.kind}`, op.kind);
}

/** The branch HEAD stands for: during a rebase, the one being rebased, else the branch, else the hash. */
export function shownBranch(b: BranchesOk): string {
  return b.operation?.branch ?? (b.detached ? (b.head ?? "HEAD") : (b.branch ?? "HEAD"));
}

/** The operation panel's title: `Rebasing fix/ci-cache onto main`, `Rebasing fix/ci-cache`, or the generic one. */
export function operationTitle(w: Words, b: BranchesOk): string {
  const op = b.operation;
  const branch = shownBranch(b);
  if (op?.kind === "rebase" && op.branch) return op.onto ? w.t("br.busy.rebaseOnto", { branch, onto: op.onto }) : w.t("br.busy.rebase", { branch });
  return w.t("br.busy.title", { operation: op?.kind ?? "", branch });
}

/** `↑3 ↓1`, `↑3`, `↓1`, or null when level or without an upstream. */
export function countsOf(w: Words, ahead: number | null, behind: number | null): string | null {
  const parts: string[] = [];
  if (ahead) parts.push(w.t("br.ahead", { count: ahead }));
  if (behind) parts.push(w.t("br.behind", { count: behind }));
  return parts.length > 0 ? parts.join(" ") : null;
}

/** The upstream's part of a tooltip: tracks, level, ahead and behind, gone, none. */
function upstreamWords(w: Words, b: BranchesOk): string {
  const current = b.local.find((l) => l.current);
  if (current?.upstreamGone && current.upstream) return w.t("br.tip.gone", { upstream: current.upstream });
  if (!b.upstream) return w.t("br.tip.noUpstream");
  const counts: string[] = [];
  if (b.ahead) counts.push(w.t("br.tip.ahead", { count: b.ahead }));
  if (b.behind) counts.push(w.t("br.tip.behind", { count: b.behind }));
  if (counts.length === 0) return w.t("br.tip.level", { upstream: b.upstream });
  return [w.t("br.tip.tracks", { upstream: b.upstream }), counts.join(", ")].join(" · ");
}

/** The chip's name for a folder Git cannot read: no repository, a linked worktree, else the repository not read. */
function refusedName(state: Exclude<Branches, BranchesOk>["state"]): "br.noRepo" | "br.linked" | "br.repoUnread" {
  if (state === "not-repository") return "br.noRepo";
  return state === "linked-worktree" ? "br.linked" : "br.repoUnread";
}

/** The chip when there is no branch to show: loading, not read (its tooltip says why), or a folder Git cannot read. */
function refusedFace(w: Words, b: Exclude<Branches, BranchesOk> | null, failure: string | false): ChipFace {
  let nameKey: "br.noRepo" | "br.linked" | "br.repoUnread" | "br.unreadable" | "br.loading" = "br.loading";
  if (b) nameKey = refusedName(b.state);
  else if (failure !== false) nameKey = "br.unreadable";
  const name = w.t(nameKey);
  const state = b ? w.maybe(`state.${b.state}`, b.state) : "";
  // The name first: the chip may cut it, the tooltip never does.
  const why = b ? `${state}: ${b.message}` : failure || "";
  const tooltip = why === "" ? name : `${name} · ${why}`;
  return { icon: BRANCH_ICON, tone: "neutral", name, mono: false, dashed: false, counts: null, op: null, tooltip };
}

/** The chip tooltip's lines, in order. */
function tooltipParts(w: Words, b: BranchesOk, full: string, rebasing: boolean, op: string | null): string[] {
  const parts: string[] = [];
  if (rebasing) parts.push(full);
  else if (b.detached) parts.push(w.t("br.tip.detached", { head: b.head ?? "" }));
  else parts.push(full, b.unborn ? w.t("br.tip.unborn") : upstreamWords(w, b));
  if (op) parts.push(op);
  if (b.dirty) parts.push(w.t("br.tip.dirty"));
  return parts;
}

/** What the chip shows beside the name: "detached", or the ahead and behind counts. */
function detachedOrCounts(w: Words, b: BranchesOk): string | null {
  return b.detached ? w.t("br.detached") : countsOf(w, b.ahead, b.behind);
}

/** The chip's face; `failure`: why the last read gave no list, or false. */
export function chipFace(w: Words, b: Branches | null, failure: string | false): ChipFace {
  if (b?.state !== "ok") return refusedFace(w, b, failure);
  const op = operationWords(w, b);
  // A rebase detaches HEAD: the branch it rebases is the name, not the hash.
  const rebasing = b.operation?.branch != null;
  const full = shownBranch(b);
  const tooltip = tooltipParts(w, b, full, rebasing, op).join(" · ");
  return {
    icon: op ? "triangle-alert" : BRANCH_ICON,
    // Amber only while an operation is under way; a detached HEAD is dashed, as the mockup draws it.
    tone: op ? "warning" : "neutral",
    name: full,
    mono: true,
    dashed: b.detached && !op,
    counts: op ? null : detachedOrCounts(w, b),
    op,
    tooltip,
  };
}

/** Whether `name` matches the filter: every word of it, in any case. */
export function matches(filter: string, name: string): boolean {
  const lower = name.toLowerCase();
  return filter.toLowerCase().split(/\s+/).filter((s) => s !== "").every((word) => lower.includes(word));
}

/** A conversation's worktree is named by its slug; words of the slug stand for its title. Seen from a worktree, the workspace folder itself (no path under it) is the main checkout. */
export function worktreeWords(w: Words, worktree: Worktree): string {
  if (worktree.papote && worktree.slug) return w.t("br.inConversation", { name: worktree.slug.replace(/[-_]+/g, " ") });
  if (worktree.inWorkspace && worktree.path === "") return w.t("br.inMain");
  return w.t("br.inWorktree", { path: worktree.path });
}

/** The listbox groups: local branches, then remote ones without a local one. */
export const LOCAL_GROUP = "local";
export const REMOTE_GROUP = "remote";

/**
 * The listbox holds both kinds in one list, so a value says which: a local branch may be named
 * like a remote one (`origin/x`).
 */
export const localValue = (name: string): string => `local:${name}`;
export const remoteValue = (ref: string): string => `remote:${ref}`;

/** What a listbox value stands for, or null for one this view did not make. */
export function parseValue(value: string): { kind: "local" | "remote"; name: string } | null {
  if (value.startsWith("local:")) return { kind: "local", name: value.slice(6) };
  if (value.startsWith("remote:")) return { kind: "remote", name: value.slice(7) };
  return null;
}

/** A local branch's row: locked and greyed when another worktree has it. */
export function localOption(w: Words, l: LocalBranch, busy: boolean): ChoiceOption {
  const option: ChoiceOption = { value: localValue(l.name), label: l.name, group: LOCAL_GROUP };
  if (l.worktree) option.detail = worktreeWords(w, l.worktree);
  else if (l.upstream) option.detail = l.upstreamGone ? w.t("br.upstreamGone", { upstream: l.upstream }) : l.upstream;
  else option.detail = w.t("br.noUpstream");
  const counts = countsOf(w, l.ahead, l.behind);
  if (counts) option.trailing = counts;
  // The current one is marked by the listbox itself, as its value: its ✓ takes the icon's place.
  if (l.worktree) option.icon = "lock";
  if (!l.current && (l.worktree !== null || busy)) option.disabled = true;
  return option;
}

/** How long ago `iso` was, in the locale's words (`12 min. ago`); `just now` under a minute. */
export function ago(w: Words, iso: string, now: number): string | null {
  const then = Date.parse(iso);
  if (!Number.isFinite(then)) return null;
  return formats(w.locale).ago(then, now, w.t("br.justNow"));
}

/** A remote branch's row: "new local x, tracking it", with the age of its last commit. */
export function remoteOption(w: Words, r: RemoteBranch, busy: boolean, now: number): ChoiceOption {
  const option: ChoiceOption = { value: remoteValue(r.ref), label: r.ref, group: REMOTE_GROUP, icon: "globe", detail: w.t("br.newLocal", { name: r.name }) };
  const age = ago(w, r.date, now);
  if (age) option.trailing = age;
  if (busy) option.disabled = true;
  return option;
}

/** The remote Fetch fetches (origin, else the only one), as the backend picks it. */
export function fetchRemote(b: BranchesOk): BranchesOk["remotes"][number] | null {
  return b.remotes.find((r) => r.name === "origin") ?? (b.remotes.length === 1 ? (b.remotes[0] ?? null) : null);
}

/** `origin · 12 min. ago`, `origin · not fetched yet`, or `no remote`. */
export function fetchNote(w: Words, b: BranchesOk, now: number): string {
  const remote = fetchRemote(b);
  if (!remote) return w.t("br.noRemote");
  const when = remote.lastFetch ? ago(w, remote.lastFetch, now) : null;
  return when ? w.t("br.fetchWhen", { remote: remote.name, when }) : w.t("br.fetchNever", { remote: remote.name });
}

/** What a fetch got, in one line. */
export function fetchedWords(w: Words, f: Fetched): string {
  const parts: string[] = f.behind.filter((b) => b.behind > 0).map((b) => w.t("br.fetched.behind", { branch: b.branch, count: b.behind }));
  if (f.new.length) parts.push(w.plural("br.fetched.new", f.new.length));
  if (f.updated.length) parts.push(w.plural("br.fetched.updated", f.updated.length));
  if (f.gone.length) parts.push(w.plural("br.fetched.gone", f.gone.length));
  return w.t("br.fetched", { remote: f.remote, what: parts.length > 0 ? parts.join(", ") : w.t("br.fetchedNothing") });
}

/** Which write was refused, and on what. */
export type Action = { kind: "switch" | "create" | "track" | "pull" | "push"; target: string } | { kind: "fetch"; target: string };

/** The most files of a refused switch named in its toast; the rest are counted. */
export const FILES_TOLD = 3;

/** A refusal in one line, for its toast: what was refused, why, the first files in the way, and git's own sentence. */
export function refusalWords(w: Words, action: Action, r: Refusal): string {
  const box = refusalBox(w, action, r);
  const parts = [`${box.title}.`, box.text];
  if (box.files.length > 0) {
    const named = box.files.slice(0, FILES_TOLD);
    const rest = box.more + box.files.length - named.length;
    parts.push(`${named.join(", ")}${rest > 0 ? ` ${w.t("br.moreFiles", { count: rest })}` : ""}.`);
  }
  if (box.end) parts.push(box.end);
  if (box.detail) parts.push(box.detail);
  return parts.join(" ");
}

/** What a write says when it starts: a fetch names its remote, the others the branch (a create and a track switch to it). */
export function startedWords(w: Words, action: Action): string {
  const kind = action.kind === "create" || action.kind === "track" ? "switch" : action.kind;
  return w.t(`br.started.${kind}`, { branch: action.target, remote: action.target });
}

/** A refusal in its parts: its title, its sentences, the files in the way. */
export interface RefusalBox {
  title: string;
  /** The plain sentence; for an overwrite, the line before the files. */
  text: string;
  files: string[];
  more: number;
  /** The closing line under the files. */
  end: string | null;
  /** Git's own sentence, when the plain one does not say it all. */
  detail: string | null;
  /** Offer the way to Git › Changes. */
  changes: boolean;
}

export function refusalBox(w: Words, action: Action, r: Refusal): RefusalBox {
  const target = action.kind === "fetch" ? (r.remote ?? action.target) : action.target;
  const title = w.t(`br.refused.${action.kind}` as Key, { branch: target, remote: target });
  if (r.reason === "overwrite") {
    const files = (r.files ?? []).map((f) => (f.untracked ? w.t("br.untracked", { path: f.path }) : f.path));
    const total = Math.max(r.filesTotal ?? files.length, files.length);
    return { title, text: w.t("br.overwrite"), files: files.slice(0, FILES_SHOWN), more: total - Math.min(files.length, FILES_SHOWN), end: w.t("br.overwriteEnd"), detail: null, changes: true };
  }
  let text = w.maybe(`br.why.${r.reason}`, "", { remote: r.remote ?? action.target });
  if (r.reason === "exists" && r.tracks === true) text = w.t("br.why.existsTracking");
  if (action.kind === "pull" && r.reason === "conflicts") text = w.t("br.why.pullConflicts");
  // Fetch's own words for no-remote; a pull or a push says why in the backend's sentence.
  if (action.kind !== "fetch" && r.reason === "no-remote") text = "";
  if (r.reason === "elsewhere" && r.worktree) text = `${text} (${worktreeWords(w, r.worktree)})`;
  // Plain words say it all for these; the others keep git's sentence under them.
  // A refused push to a remote that is not https: the why (its hooks would run outside the sandbox) is the cause Investigate hands over.
  const plain = ["operation", "elsewhere", "exists", "invalid-name", "credentials", "ssh", "host-not-granted", "no-remote", "locked", "worktree", "not-https"].includes(r.reason);
  return { title, text: text === "" ? r.message : text, files: [], more: 0, end: null, detail: plain || text === "" ? null : r.message, changes: r.reason === "conflicts" };
}
