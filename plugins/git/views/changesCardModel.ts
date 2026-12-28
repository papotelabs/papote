// The card of `git.show_changes`, without the view: its data as the backend wrote it
// (`backend/src/show_tool.rs`, version 1), checked before anything is drawn, and the Review
// screen's address its button opens. A card is kept with its conversation: one written by another
// version of the plugin, or one whose data is not what this one writes, is not a card here.
//
// The address is never taken from the data as it is: the route's query is read as a review source
// (`readTarget`, as the tab reads its own address) and written again with `reviewHref`, so the
// button only ever opens the Git tab's Review screen.

import { isNum, isRec, isStr, strings } from "../shared/guards.ts";
import { readTarget, reviewHref, shortRef, type ReviewTarget } from "./reviewModel.ts";
import type { Words } from "./strings.ts";

/** The version of the card's data this view reads. */
const VERSION = 1;

export type Shown = "uncommitted" | "branch" | "commit";

export interface ChangesCard {
  /** The Review screen on the change, and on `path` when one is selected. */
  href: string;
  /** Where the change is: a worktree by its slug and its conversation's title; both null: the main checkout. */
  slug: string | null;
  title: string | null;
  show: Shown;
  base: string;
  head: string;
  uncommitted: boolean;
  /** A commit's subject. */
  subject: string | null;
  files: number;
  added: number;
  removed: number;
  /** The counts are a minimum: git's own list of the files was cut, so more files changed. */
  cut: boolean;
  /** The counts are a minimum: that many untracked files were too large or unreadable, their lines not counted. */
  uncounted: number;
  /** The file the screen opens on; null: its first. */
  path: string | null;
}

const count = (v: unknown): v is number => isNum(v) && Number.isInteger(v) && v >= 0;
const text = (v: unknown): string | null => (isStr(v) && v.trim() !== "" ? v.trim() : null);
/** A path segment the shell's router refuses once decoded (`badSegment` in shell/src/state/routes.ts): a link to it leads to no page. */
const REFUSED = /^\.{1,2}$|[\u0000-\u001f\u007f]/;

/** The review and the file a route names; null when it is not the Review screen's, or names a file no address can carry. */
export function readRoute(route: unknown): { target: ReviewTarget; path: string } | null {
  if (!isRec(route) || route.tab !== "git" || !isRec(route.query) || route.query.view !== "review") return null;
  const target = readTarget(route.query);
  const segments = strings(route.path);
  if (target === null || segments === null || segments.some((s) => s === "" || s.includes("/") || REFUSED.test(s))) return null;
  return { target, path: segments.join("/") };
}

/** The card's data, checked; null when it is not a card this view can draw. */
export function asChangesCard(data: unknown): ChangesCard | null {
  if (!isRec(data) || data.v !== VERSION) return null;
  const route = readRoute(data.route);
  const { show, base, head, files, added, removed } = data;
  if (route === null || (show !== "uncommitted" && show !== "branch" && show !== "commit")) return null;
  const folder = data.folder;
  if (!isStr(base) || !isStr(head) || !count(files) || !count(added) || !count(removed) || !isRec(folder)) return null;
  return {
    href: reviewHref(route.target, route.path),
    slug: text(folder.slug),
    title: text(folder.title),
    show,
    base,
    head,
    uncommitted: data.uncommitted === true,
    subject: text(data.subject),
    files,
    added,
    removed,
    // A card written before these were said has neither: its counts are taken as whole.
    cut: data.cut === true,
    uncounted: count(data.uncounted) ? data.uncounted : 0,
    path: route.path === "" ? null : route.path,
  };
}

/** What is compared, in words; a commit by its short hash. */
export function whatText(w: Words, c: ChangesCard): string {
  const [base, head] = [shortRef(c.base), shortRef(c.head)];
  if (c.show === "uncommitted") return w.t("card.what.uncommitted");
  if (c.show === "commit") return c.subject === null ? w.t("card.what.commit", { short: head }) : w.t("card.what.commitSubject", { short: head, subject: c.subject });
  return w.t(c.uncommitted ? "card.what.branchDirty" : "card.what.branch", { base, head });
}

/** Why the counts are a minimum, a sentence for each reason; none when every file and line was counted. */
export function minimumTexts(w: Words, c: ChangesCard): string[] {
  return [...(c.cut ? [w.t("card.cut")] : []), ...(c.uncounted > 0 ? [w.plural("card.uncounted", c.uncounted)] : [])];
}

/** Where the change is: the main checkout, or a worktree by its conversation's title. */
export function whereText(w: Words, c: ChangesCard): string {
  if (c.slug === null) return w.t("card.where.main");
  return c.title === null ? w.t("card.where.slug", { slug: c.slug }) : w.t("card.where.tree", { title: c.title });
}
