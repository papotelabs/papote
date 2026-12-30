// The two sides of a reviewed file's diff, as `ui-diff` reads them through `side.open`: a commit's
// blob, the working folder's file, or nothing. A source names its worktree (a Folder source with
// none: the main checkout); the others read the folder the tab looks at.

import type { DiffSide } from "@papote/plugin/view";
import type { ReviewFile, ReviewSide } from "../shared/review.ts";
import { inFolder } from "./data.ts";
import { withFolder } from "./folder.ts";
import { shortRef, sourceFolder, type ReviewTarget } from "./reviewModel.ts";
import type { Words } from "./strings.ts";

function side(s: ReviewSide, label: string, target: ReviewTarget | null, w: Words): DiffSide {
  const slug = target === null ? null : sourceFolder(target.source);
  const named = <T extends Record<string, unknown>>(args: T): T & { folder?: string } => (slug !== null ? inFolder(args, slug) : target?.source.kind === "folder" ? args : withFolder(args));
  if (s.ref === "commit" && s.commit !== undefined) return { label, source: "side", args: named({ path: s.path, ref: "commit", commit: s.commit }) };
  if (s.ref === "worktree") return { label, source: "side", args: named({ path: s.path, ref: "worktree" }) };
  return { label: w.t("label.empty"), source: "side", args: named({ path: s.path, ref: "empty" }) };
}

/**
 * The base and head sides of `f`, labelled: the merge base by its short hash, or for one commit
 * (`commit`) its parent ("Nothing" for the first commit, which has none); the head by its name (a
 * commit by its short hash), or as the working folder.
 */
export function reviewSides(w: Words, f: ReviewFile, target: ReviewTarget | null, commit = false): { a: DiffSide; b: DiffSide } {
  const source = target?.source;
  // A pull request's head is the commit fetched for it, whatever its base: named as the pull request.
  const head = source?.kind === "branches" ? shortRef(source.head) : source?.kind === "pr" ? w.t("rv.diff.pull", { number: source.number }) : "";
  const a = side(f.a, w.t(commit ? "rv.diff.label.parent" : "rv.diff.label.base", { short: (f.a.commit ?? "").slice(0, 7) }), target, w);
  const b = side(f.b, f.b.ref === "worktree" ? w.t("rv.diff.label.worktree") : w.t("rv.diff.label.head", { ref: head }), target, w);
  return { a, b };
}
