// The Changes pane's commit rules (pane.ts): when Commit is on, what the line beside it says, which
// refusals are advice said under the box rather than failures told in a toast, and which HEAD the
// subject Amend keeps was read for.

import type { ChangesOk } from "../shared/types.ts";
import type { Words } from "./strings.ts";

/** What the commit box holds now. */
export interface CommitState {
  busy: boolean;
  message: string;
  amend: boolean;
  /** The pane's filter: a filtered list may hide staged files. */
  filter: string;
  /** The subject of the commit Amend replaces, read for the HEAD shown; null while unknown. */
  lastSubject: string | null;
}

/**
 * The refusals that say what to do before committing: said under the box until the next write.
 * Any other (`failed`, `locked`, a timeout…) is a failure: a danger toast with Investigate.
 */
export const COMMIT_ADVICE: ReadonlySet<string> = new Set(["no-identity", "nothing-staged", "empty-message", "invalid-message", "no-commits", "conflicts", "operation"]);

/** Which commit HEAD is: the subject read for another one (a branch switched, a commit made elsewhere) is not shown. */
export function headKey(changes: ChangesOk): string {
  return `${changes.branch ?? ""}\u0000${changes.head ?? ""}`;
}

/** Whether something may be staged: the list shows some, or a filtered or cut-off list may hide it (the backend refuses if nothing is). */
export function mayHaveStaged(changes: ChangesOk, filter: string): boolean {
  return changes.staged.length > 0 || filter.trim() !== "" || changes.truncated;
}

export function canCommit(changes: ChangesOk, s: CommitState): boolean {
  // A merge, rebase, cherry-pick or revert in progress: the backend refuses (`operation`); git's own --continue makes that commit.
  if (s.busy || changes.operation) return false;
  const staged = mayHaveStaged(changes, s.filter);
  // Amending with no message keeps the last commit's, which needs a change to make; with a message it rewords.
  if (s.amend) return s.message.trim() !== "" || staged;
  return s.message.trim() !== "" && staged;
}

/** Why Commit does what it does or is off, beside it; null when nothing needs saying. */
export function commitWhy(w: Words, changes: ChangesOk, s: CommitState): string | null {
  if (s.busy) return null;
  if (changes.operation === "bisect") return w.t("commitDuringBisect");
  if (changes.operation) return w.t("commitDuringOperation", { operation: changes.operation });
  const empty = s.message.trim() === "";
  const staged = mayHaveStaged(changes, s.filter);
  if (s.amend && empty) {
    if (!staged) return w.t("amendNeedsChange");
    return s.lastSubject === null ? w.t("amendKeeps") : w.t("amendKeepsSubject", { subject: s.lastSubject });
  }
  if (s.amend) return null;
  if (empty) return staged ? w.t("commitNeedsMessage") : null;
  return staged ? null : w.t("commitNeedsStaged");
}
