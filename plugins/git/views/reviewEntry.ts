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

/** The Branch chip's Review: its branch and address, or why there is none (`detached`, `same`: the branch is its own base with nothing to push; null: not known yet). */
export type ChipReview = { branch: string; href: string } | { branch: string | null; href: null; why: "detached" | "same" | null };

/**
 * The Review of the branch the Branch chip shows, and its address: the main checkout's branch (none
 * when HEAD is detached), or the branch of the worktree looked at (`row`, with its folder). On the
 * base branch itself (main, say), its commits not pushed yet are what there is to review: it is
 * compared with its upstream. Else nothing to compare, and why.
 */
export function chipReview(branches: BranchesOk | null, row: WorktreeRow | null, inWorktree: boolean): ChipReview {
  const detached = !inWorktree && branches?.detached === true;
  const branch = inWorktree ? (row?.branch ?? null) : detached ? null : (branches?.branch ?? null);
  if (branch === null) return { branch, href: null, why: detached ? "detached" : null };
  const href = branchReviewHref(branch, branches, row) ?? aheadOfUpstream(branch, branches, inWorktree);
  return href === null ? { branch, href, why: "same" } : { branch, href };
}

/** The Review of `branch` against its upstream, when the main checkout's branch has commits not pushed there; else null. */
function aheadOfUpstream(branch: string, branches: BranchesOk | null, inWorktree: boolean): string | null {
  const upstream = branches?.upstream ?? null;
  if (inWorktree || upstream === null || (branches?.ahead ?? 0) < 1) return null;
  const source = sourceOf({ base: upstream, compare: { kind: "branch", name: branch, uncommitted: false } });
  return source === null ? null : reviewHref({ source, folder: null });
}
