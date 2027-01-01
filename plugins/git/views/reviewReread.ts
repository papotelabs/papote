// What a re-read of the review open (Git's `changes` notice) does to the file the Review screen
// shows: kept as it is, read again, or the page drawn again (reviewDiff.ts `load`).

import type { ReviewRow } from "../shared/review.ts";

/**
 * How the screen keeps the file shown when the review is read again: `same` when its row has the
 * same id and folded state (its diff stays as it is), `edited` when the id changed (its diff is read
 * again, in place), null when the file is no longer listed or is folded another way (the page is
 * drawn again, as for any other file).
 */
export function rowAfterReread(old: ReviewRow | undefined, now: ReviewRow | undefined): "same" | "edited" | null {
  if (old === undefined || now === undefined) return null;
  if (JSON.stringify(old.folded ?? null) !== JSON.stringify(now.folded ?? null)) return null;
  return old.id === now.id ? "same" : "edited";
}
