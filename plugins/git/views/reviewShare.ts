// The Review pane (review.ts, in the rail) and the Review screen (reviewDiff.ts, in the tab) are two
// views with no way to each other but the backend and the address. What one tells the other goes
// through `review.share`, which the backend relays to every view of the plugin, in every window of
// the workspace, as the notice `review.shared`; a mark the backend kept comes to all of them as
// `review.marked`, whichever marked. One owner for each piece: the address names the source and the
// file shown (the screen writes the file; the pane opens one by moving its own window's address,
// which no other window hears); the pane owns the list (its filter and options, which order
// Previous, Next and the next file not viewed on the screen); the screen owns the diff's choices;
// the backend owns the marks.
//
// A view knows nothing of its window but its address (the SDK's `init` and contexts name no
// window), so a message names the review its sender's address shows (`review`), and a view whose
// address shows another drops it. Two windows on the same review still hear each other's list and
// Refresh: telling them apart needs the shell to give a view its window.

import { call } from "@papote/plugin/view";
import type { ReviewMark } from "../shared/review.ts";
import type { Filled } from "./reviewChoose.ts";
import { reviewQuery, type ReviewTarget } from "./reviewModel.ts";
import { CHIPS, readOptions, type ListFilter, type ReviewOptions } from "./reviewTreeModel.ts";

export const SHARED = "review.shared";
export const MARKED = "review.marked";

/** The review a message is about, as the address spells it (`reviewQuery`). */
export type ReviewTag = Record<string, string>;

/**
 * What one view tells the other about the review `review`: `list`, the pane's filter and options;
 * `reload`, the pane's Refresh; `ask`, the screen asks the pane for its list (it started, it moved
 * to another file, it came back in front), and goes back to all files when no pane answers.
 */
export type Shared =
  | { kind: "list"; review: ReviewTag; filter: ListFilter; options: ReviewOptions }
  | { kind: "reload"; review: ReviewTag }
  | { kind: "ask"; review: ReviewTag }
  | StartedShared;

/**
 * About no review (`review` is `{}`): `started`, what the pane's chooser read of the started reviews
 * (`review.open`'s counts, by their key in the marks' file), so that the tab's page for choosing
 * offers to continue one with files left without opening them again; `askStarted`, that page asks
 * for them (it started, or another folder is looked at).
 */
export type StartedShared = { kind: "started"; review: ReviewTag; filled: Record<string, Filled> } | { kind: "askStarted"; review: ReviewTag };

/** A mark the backend kept: `review.mark`'s answer. */
export interface MarkedFile {
  key: string;
  path: string;
  review: ReviewMark;
}

const isRec = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

/** The tag of the review `target`. */
export const tagOf = (target: ReviewTarget): ReviewTag => reviewQuery(target);

/** Whether a message's `tag` is about `target` (null: none, so no message is). */
export function sameReview(tag: ReviewTag, target: ReviewTarget | null): boolean {
  if (target === null) return false;
  const own = reviewQuery(target);
  const keys = Object.keys(own);
  return keys.length === Object.keys(tag).length && keys.every((k) => tag[k] === own[k]);
}

function readFilter(v: unknown): ListFilter | null {
  if (!isRec(v) || typeof v.text !== "string") return null;
  const chip = CHIPS.find((c) => c === v.chip);
  return chip === undefined ? null : { text: v.text, chip };
}

function readTag(v: unknown): ReviewTag | null {
  if (!isRec(v)) return null;
  const entries = Object.entries(v);
  return entries.every(([, s]) => typeof s === "string") ? Object.fromEntries(entries as [string, string][]) : null;
}

/** A `review.shared` notice read back; null when it is not one this version knows, or names no review. */
export function readShared(data: unknown): Shared | null {
  if (!isRec(data)) return null;
  const review = readTag(data.review);
  if (review === null) return null;
  if (data.kind === "list") {
    const filter = readFilter(data.filter);
    return filter === null ? null : { kind: "list", review, filter, options: readOptions(data.options) };
  }
  if (data.kind === "started") {
    const filled = readFilled(data.filled);
    return filled === null ? null : { kind: "started", review, filled };
  }
  return data.kind === "reload" || data.kind === "ask" || data.kind === "askStarted" ? { kind: data.kind, review } : null;
}

const count = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0;

/** The counts a `started` message carries; null when one is not counts. */
function readFilled(v: unknown): Record<string, Filled> | null {
  if (!isRec(v)) return null;
  const out: Record<string, Filled> = {};
  for (const [key, f] of Object.entries(v)) {
    if (!isRec(f) || !count(f.total) || !count(f.viewed) || !count(f.edited)) return null;
    out[key] = { total: f.total, viewed: f.viewed, edited: f.edited, editedPath: typeof f.editedPath === "string" ? f.editedPath : null };
  }
  return out;
}

/** A `review.marked` notice read back; null when it is not one. */
export function readMarked(data: unknown): MarkedFile | null {
  if (!isRec(data) || data.state !== "ok" || typeof data.key !== "string" || typeof data.path !== "string") return null;
  const review = data.review === "reviewed" || data.review === "unreviewed" || data.review === "modified" ? data.review : null;
  return review === null ? null : { key: data.key, path: data.path, review };
}

/** Tells the other view; a share that fails is lost (the next one says it all again), and said in the console only. */
export function share(what: Shared): void {
  call("review.share", { ...what }).catch((e: unknown) => { console.warn("git: review share not sent", e); });
}
