// What the Review's two views do with `review.mark`'s answer (reviewDiff.ts, reviewRail.ts): a mark
// kept follows at once; one not kept is told in a toast. A mark refused because the file changed
// since it was shown (`reason: changed`: the row's id is older than the file) also reads the review
// again, whose rows then carry the files' ids now, so the next mark is of what is shown; the file
// stays not viewed.

import type { Outcome } from "@papote/plugin/view";
import type { Marked, ReviewMark } from "../shared/review.ts";
import { tell } from "./failures.ts";
import type { Words } from "./strings.ts";

export interface MarkHooks {
  /** The backend kept the mark: the file is `review` now. */
  kept(review: ReviewMark): void;
  /** The file changed since it was shown: the review is to be read again. */
  changed(): void;
}

/** Acts on the answer of the mark of `path`. */
export function markAnswered(w: Words, path: string, done: Outcome<Marked>, hooks: MarkHooks): void {
  if (!done.ok) {
    tell(w, "git-review-mark", w.t("rv.markFailed", { path, reason: done.reason }));
    return;
  }
  const answer = done.value;
  if (answer.state === "ok") {
    hooks.kept(answer.review);
    return;
  }
  tell(w, "git-review-mark", w.t("rv.markFailed", { path, reason: answer.message }));
  if (answer.state === "refused" && answer.reason === "changed") hooks.changed();
}
