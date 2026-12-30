// What the Review pane (review.ts) lists from, read from the backend: the branches, the worktrees
// and the open pull requests, for the two-sided picker and the chooser alike. A read that failed
// keeps the list read before (its rows are still true) and says so where the list is drawn.

import type { Branches, BranchesOk } from "../shared/branches.ts";
import type { PullsOk, ReviewRefused } from "../shared/review.ts";
import type { Worktrees, WorktreesOk } from "../shared/worktrees.ts";
import type { Backend, Outcome } from "./data.ts";
import { failedState, failureOf, tell } from "./failures.ts";
import type { Lists } from "./reviewPair.ts";
import { pullsNote } from "./reviewPaneParts.ts";
import type { Words } from "./strings.ts";

export interface SourcesHost {
  words(): Words;
  backend(): Backend;
  /** Something read: what shows it is drawn again. */
  repaint(): void;
}

export class PaneSources {
  private readonly host: SourcesHost;
  pulls: Outcome<PullsOk | ReviewRefused> | "loading" | null = null;
  branches: BranchesOk | null = null;
  /** The last answer about the branches: while none is listed, what the pane says in the pickers' place (still reading, not loaded, or what the folder is). */
  branchesRead: Outcome<Branches> | null = null;
  trees: WorktreesOk | null = null;
  /** The last answer about the worktrees, for the chooser's groups (null: still reading). */
  treesRead: Outcome<Worktrees> | null = null;
  /** The last read of the worktrees, or of the pull requests, failed after one that came: what is listed is from that one. */
  treesStale = false;
  pullsStale = false;

  constructor(host: SourcesHost) {
    this.host = host;
  }

  /** The branches and the worktrees, at once (the backend answers one call at a time: the branches first). */
  async readLists(): Promise<void> {
    const backend = this.host.backend();
    const [branches, trees] = await Promise.all([backend.branches(), backend.worktrees()]);
    this.branchesRead = branches;
    this.branches = branches.ok && branches.value.state === "ok" ? branches.value : this.branches;
    this.trees = trees.ok && trees.value.state === "ok" ? trees.value : this.trees;
    this.treesStale = failed(trees) && this.treesRead !== null && !failed(this.treesRead);
    if (!this.treesStale) this.treesRead = trees;
  }

  /** The pull requests; a failure is told in a toast only when the person asked for the read (where they are listed says it anyway). */
  async loadPulls(asked: boolean): Promise<void> {
    const w = this.host.words();
    // Read again, the pull requests listed stay while it is under way.
    const had = this.pulls !== null && this.pulls !== "loading" && !failed(this.pulls) ? this.pulls : null;
    if (had === null) {
      this.pulls = "loading";
      this.host.repaint();
    }
    const read = await this.host.backend().reviewPulls();
    this.pullsStale = failed(read) && had !== null;
    this.pulls = this.pullsStale ? had : read;
    const why = failureOf(w, read);
    if (why !== null && asked) tell(w, "git-review-pulls", w.t("rv.pulls.failed", { reason: why }), () => void this.loadPulls(true));
    this.host.repaint();
  }

  /** What the pickers list from. */
  lists(): Lists {
    const p = this.pulls;
    const pulls = p !== null && p !== "loading" && p.ok && p.value.state === "ok" ? p.value.pulls : [];
    const note = pullsNote(this.host.words(), p);
    return { trees: this.trees, branches: this.branches, pulls, ...(note === null ? {} : { pullsNote: note }) };
  }
}

/** A read that failed (the call, or git out of time), as against an answer of what is there. */
const failed = (read: Outcome<{ state: string }>): boolean => !read.ok || failedState(read.value.state);
