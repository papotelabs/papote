// The Review's entry points from elsewhere (the Branch chip's menu, the End-worktree card): the
// address of a Review with the compare picker already filled in. They build a `base ← compare` pair
// (reviewPair.ts) and ask `reviewHref` for its address, so the picker reads the same pair back.

import type { BranchesOk } from "../shared/branches.ts";
import type { WorktreeRow } from "../shared/worktrees.ts";
import { reviewHref, type ReviewTarget } from "./reviewModel.ts";
import { fallbackBase, sourceOf } from "./reviewPair.ts";

/**
 * What to review for `branch`: Compare is the branch, Base is the branch its worktree started from
 * (`row.base`) or else the repository's default branch. A worktree's row adds its `folder`, with its
 * uncommitted work. Null when the base would be the branch itself (nothing to compare).
 */
export function branchTarget(branch: string, branches: BranchesOk | null, row: WorktreeRow | null = null): ReviewTarget | null {
  const base = row?.base?.branch ?? fallbackBase(branches);
  const folder = row?.slug ?? undefined;
  const source = sourceOf({ base, compare: { kind: "branch", name: branch, uncommitted: folder !== undefined, ...(folder === undefined ? {} : { folder }) } });
  return source === null || base === branch ? null : { source, folder: null };
}

/** The Review's address for `branch`, as `branchTarget` names it; null when there is nothing to compare. */
export function branchReviewHref(branch: string, branches: BranchesOk | null, row: WorktreeRow | null = null): string | null {
  const target = branchTarget(branch, branches, row);
  return target === null ? null : reviewHref(target);
}
