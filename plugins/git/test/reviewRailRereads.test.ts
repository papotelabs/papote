// The Review pane when the review open is read again (a `changes` notice, here) and its list crosses
// zero files or its notes change (views/reviewPane.ts `load` → `repaint`, reviewRail.ts `draw`/`paint`):
// the pane is drawn again, not only patched, so a review that had no changes shows its files once a
// re-read finds some, one that had files says "Nothing changed" once none are left, and the cut-list
// warning follows the read.

import { describe, expect, it } from "vitest";
import { preload } from "./fakeShell.ts";
import { BRANCHES, labels, range, reviewOf, rowOf, startRail, texts, type Started } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/review.ts"));

const NONE = "Nothing changed: there is nothing to review.";
const FILES = [rowOf("a.ts"), rowOf("b.ts", "reviewed")];

/** A pane on a review whose next answers are `answer()`'s, which a test changes between reads. */
async function startWith(first: Record<string, unknown>[], more: Record<string, unknown> = {}): Promise<{ started: Started; read: (files: Record<string, unknown>[], more?: Record<string, unknown>) => Promise<void> }> {
  let files = first;
  let extra = more;
  let reads = 0;
  const started = await startRail(first, { handlers: { "review.open": () => reviewOf(BRANCHES, structuredClone(files), extra) }, more });
  const read = async (next: Record<string, unknown>[], nextMore: Record<string, unknown> = {}): Promise<void> => {
    files = next;
    extra = nextMore;
    reads += 1;
    started.shell.viewEvent("changes", { fingerprint: `n${reads}` });
    await started.shell.settle();
    expect(started.shell.refused).toEqual([]);
    await range(started.shell);
  };
  return { started, read };
}

describe("a review read again whose list crosses zero files", () => {
  it("shows the files once a re-read of a review opened with none finds some", async () => {
    const { started, read } = await startWith([]);
    expect(texts(started.shell)).toContain(NONE);
    await read(FILES);
    expect(texts(started.shell)).not.toContain(NONE);
    expect(labels(started.shell)).toEqual(["a.ts", "b.ts"]);
  });

  it("says nothing changed once a re-read of a review with files finds none, with no empty tree", async () => {
    const { started, read } = await startWith(FILES);
    expect(labels(started.shell)).toEqual(["a.ts", "b.ts"]);
    await read([]);
    expect(texts(started.shell)).toContain(NONE);
    expect(started.shell.all("ui-tree")).toEqual([]);
    expect(started.shell.text()).not.toContain("No file matches");
  });
});

describe("a review read again whose list is cut", () => {
  it("shows the warning of a list cut once a re-read turns `truncated` on", async () => {
    const { started, read } = await startWith(FILES);
    expect(started.shell.text()).not.toContain("files are listed");
    await read(FILES, { truncated: true, total: 40 });
    expect(texts(started.shell)).toContain("Only the first 2 of 40 files are listed.");
  });

  it("drops the warning once a re-read turns `truncated` off", async () => {
    const { started, read } = await startWith(FILES, { truncated: true, total: 40 });
    expect(texts(started.shell)).toContain("Only the first 2 of 40 files are listed.");
    await read(FILES);
    expect(started.shell.text()).not.toContain("files are listed");
  });
});
