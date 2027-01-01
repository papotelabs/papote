// What makes a Git view follow the repository when it changes outside Papote (a terminal's
// `git init`, `git checkout --detach`, `git remote add`, a commit, a merge begun): Papote watches the
// repository's own files for the view (`papote:watch`), and the view reads again within a second or
// two, as the branch chip does (branch.ts). The Changes pane, the Git tab and the Review pane each
// hold one watch, of the folder they look at; without it (no grant, the plugin's watches all taken)
// they still read on Refresh and on Git's notices.

import { ask, watchPaths } from "@papote/plugin/view";
import { asChanges } from "../shared/types.ts";
import { viewedFolder, withFolder } from "./folder.ts";

/** The watch's name in the view: watching again under it replaces its paths. */
export const WATCH_ID = "repository";

/**
 * What moves when the repository does: HEAD (a switch, a detach, `git init` making it) and its log
 * (every commit, merge or reset of the branch checked out), the index, the branches (a folder's
 * entries one level deep: Papote's `papote/…` branches are watched apart), the config (a remote added
 * or removed), a fetch, and the files that say a merge, a rebase, a cherry-pick, a revert or a bisect
 * is under way. A path not there yet is watched too.
 */
export const REPO_FILES = [
  ".git/HEAD",
  ".git/logs/HEAD",
  ".git/index",
  ".git/packed-refs",
  ".git/refs/heads/",
  ".git/refs/heads/papote/",
  ".git/config",
  ".git/FETCH_HEAD",
  ".git/MERGE_HEAD",
  ".git/CHERRY_PICK_HEAD",
  ".git/REVERT_HEAD",
  ".git/BISECT_LOG",
  ".git/rebase-merge",
  ".git/rebase-apply",
];

/** How long the changes of one git command are gathered before the view reads once. */
export const SETTLE_MS = 250;

/** The paths for the folder `slug` (null: the main checkout): a worktree's own HEAD, index and operation files are in its git directory. */
export function repoFiles(slug: string | null): string[] {
  return slug === null ? [...REPO_FILES] : [...REPO_FILES, `.git/worktrees/${slug}`];
}

/**
 * A view that follows the repository: the reads it has out, and its read again (`asked` false: the
 * person did not ask, as for a notice). One that has a `fingerprint` (what it last read of the
 * changes; null: none) reads again only when the changes' fingerprint is another, so a page whose
 * read redraws it (the Git tab's) keeps its scroll when nothing it shows moved.
 */
export interface Follower {
  readonly reading: number;
  readonly fingerprint?: string | null;
  load(asked?: boolean): Promise<void>;
}

/** The fingerprint of the changes of the folder looked at, as the backend says it now; null when it gave none. */
async function fingerprintNow(): Promise<string | null> {
  const read = await ask("changes", withFolder({}), asChanges, "");
  return read.ok && read.value.state === "ok" ? read.value.fingerprint : null;
}

/**
 * Watches the folder the view looks at and reads again once the changes settle; a change that
 * comes while a read is out is followed once that read ends, so none is lost.
 */
export class RepoWatch {
  private readonly view: () => Follower | null;
  private timer: ReturnType<typeof setTimeout> | null = null;
  /** A look at the fingerprint is out: one at a time, so a slow repository's looks do not pile up. */
  private looking = false;
  /** A change settled while the look was out: looked at once more after it. */
  private again = false;

  constructor(view: () => Follower | null) {
    this.view = view;
  }

  /** Watches the folder looked at now (again after a change of folder: the same id replaces the paths); whether Papote watches. */
  watch(): Promise<boolean> {
    return watchPaths(WATCH_ID, repoFiles(viewedFolder()), () => this.changed()).then(
      () => true,
      () => false,
    );
  }

  private changed(): void {
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = setTimeout(() => {
      this.timer = null;
      void this.settled();
    }, SETTLE_MS);
  }

  private async settled(): Promise<void> {
    const view = this.view();
    if (view === null) return;
    // A read out may have started before the change: this one is read once it ends.
    if (view.reading > 0) {
      this.changed();
      return;
    }
    if (view.fingerprint !== undefined) {
      if (this.looking) {
        this.again = true;
        return;
      }
      this.looking = true;
      const now = await fingerprintNow().finally(() => (this.looking = false));
      if (this.again) {
        // What settled meanwhile may be newer than this answer: one more look, after the wait.
        this.again = false;
        this.changed();
      }
      // A read began meanwhile (a notice this very read made the backend send): it shows the change.
      if (view.reading > 0 || (now !== null && now === view.fingerprint)) return;
    }
    await view.load(false);
  }
}
