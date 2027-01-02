// What the Review tests share: the sources they open, a review's answer, and a stand-in backend
// that knows the pull request, the two branches and the folder reviews.

import { FakeBackend } from "./fakeBackend.ts";
import type { FakeShell } from "./fakeShell.ts";

/**
 * Compare two branches…, in the list the pane shows while no review is open: the two-sided picker
 * comes, and the pair it holds (kept, or the default base alone) is read.
 */
export async function compare(shell: FakeShell): Promise<void> {
  const list = shell.find("ui-item-list", (n) => n.props.label === "Anything else");
  shell.event(list, "activate", { key: "compare" });
  await shell.settle();
}

export const PR_12 = { kind: "pr", number: 12 };
export const BRANCHES = { kind: "branches", base: "main", head: "feature/x" };

/** A `review.open` answer for `source`: three files, one reviewed, one modified. */
export function review(source: unknown, more: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    state: "ok",
    key: "k",
    source,
    base: { ref: "main" },
    head: { ref: "feature/x" },
    files: [
      { path: "src/a.rs", letter: "M", added: 3, removed: 1, review: "reviewed", id: "i1" },
      { path: "src/b.rs", letter: "M", added: 1, removed: 0, review: "modified", id: "i2" },
      { path: "docs/guide/readme.md", letter: "A", added: 9, removed: 0, review: "unreviewed", id: "i3" },
    ],
    counts: { unreviewed: 1, reviewed: 1, modified: 1 },
    total: 3,
    truncated: false,
    ...more,
  };
}

export function backend(): FakeBackend {
  const b = new FakeBackend();
  b.pulls = { state: "ok", more: false, pulls: [{ number: 12, title: "Fix the cache", author: "ana", head: "fix", base: "main", draft: false, url: "https://github.com/o/r/pull/12" }] };
  b.reviews.set(JSON.stringify(PR_12), review(PR_12));
  b.reviews.set(JSON.stringify(BRANCHES), review(BRANCHES));
  b.reviews.set(JSON.stringify({ kind: "folder", base: "main" }), review({ kind: "folder", base: "main" }));
  return b;
}
