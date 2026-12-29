// The branch chip's reads (wiki: Git plugin › Worktrees › The worktree selector): the branch list
// of the folder looked at, and the worktrees. The backend answers one call at a time, and a view
// call's deadline (15 s) counts the time it waits in line behind the others. A full `worktrees`
// runs `git status` in every worktree (about 12 s for 26), so the chip sends `branches` first and
// reads the whole list only for its open dropdown; its face needs the row of the worktree looked
// at alone (`only`). A failed read says why, in the chip's tooltip and a toast (branchTell.ts).

import { CallError, call } from "@papote/plugin/view";
import { asBranches, type Branches } from "../shared/branches.ts";
import { asWorktrees, type WorktreesOk } from "../shared/worktrees.ts";
import { failureOf } from "./failures.ts";
import { withFolder } from "./folder.ts";
import type { Words } from "./strings.ts";

/** A branch list read: the answer, or why there is none (`failure`, in words). */
export interface BranchRead {
  answer: Branches | null;
  failure: string | null;
}

/** What a failed call says: its code (`timeout`, `no-host`…) and its own message. */
export function callFailure(w: Words, e: unknown): string {
  const message = e instanceof Error ? e.message : String(e);
  return w.t("br.callFailed", { code: e instanceof CallError ? String(e.code) : "error", message });
}

/** The branches of the folder looked at. Never rejects. */
export async function readBranches(w: Words): Promise<BranchRead> {
  try {
    const answer = asBranches(await call("branches", withFolder({})));
    if (answer === null) return { answer, failure: w.t("br.listUnreadable") };
    // git itself failed (`timeout`, `failed`): no list, as for a call that failed.
    const why = failureOf(w, { ok: true, value: answer });
    return why === null ? { answer, failure: null } : { answer: null, failure: why };
  } catch (e) {
    console.error("git: branches", e);
    return { answer: null, failure: callFailure(w, e) };
  }
}

/**
 * The worktrees, every one (`only` null) or the one named, or null when the backend cannot list
 * them (an older one, a refusal, a failed call): the section and the chip's row are left out.
 */
export async function readWorktrees(only: string | null): Promise<WorktreesOk | null> {
  try {
    const list = asWorktrees(await call("worktrees", only === null ? {} : { only }));
    return list?.state === "ok" ? list : null;
  } catch {
    return null;
  }
}
