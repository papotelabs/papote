// The Review screen when its review is read again (Git's `changes` notice, while an agent edits other
// files): the file being read stays where it is. A re-read whose shown row keeps its id repaints only
// the line and the bar (no new `ui-diff`, no second read of the file, the page not drawn again); one
// whose row has another id redraws the diff in place; and the diff steps to its first change only for
// a file newly shown (another path), never again for the same one.

import { describe, expect, it } from "vitest";
import { preload } from "./fakeShell.ts";
import { BRANCHES, cursor, diffCommands, fileCalls, key, navText, reviewOf, rowOf, shown, sidesOf, startScreen, type Started } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/tab.ts"));

const A = rowOf("a.ts");
const B = rowOf("b.ts");

/** The page's root, which the tab removes and inserts again when it draws the page again. */
const pageRoot = (s: Started): string => s.shell.nodes.get("~")?.children[0] ?? "";

/** The tab on a review of a.ts alone, whose diff said it has 2 changes and showed the first, the person then standing on the 2nd. */
async function start(): Promise<Started> {
  const started = await startScreen([A]);
  await cursor(started.shell, -1, 2);
  await cursor(started.shell, 1, 2);
  expect(diffCommands(started.shell)).toEqual(["next-hunk"]);
  return started;
}

/** The backend now lists `files` (b.ts read as it was), and a notice tells the tab to read again. */
async function reread(started: Started, files: Record<string, unknown>[]): Promise<void> {
  started.backend.reviews.set(JSON.stringify(BRANCHES), reviewOf(BRANCHES, files));
  for (const f of files) started.backend.reviewFiles.set(String(f.path), sidesOf(String(f.path), { id: f.id }));
  started.shell.viewEvent("changes", { fingerprint: "f2" });
  await started.shell.settle();
  expect(started.shell.refused).toEqual([]);
}

describe("a re-read of the review that lists another file, the file shown keeping its row's id", () => {
  it("repaints the line and the bar only: the page is not drawn again and the diff is the same node", async () => {
    const started = await start();
    const [root, diff] = [pageRoot(started), started.shell.one("ui-diff").id];
    await reread(started, [A, B]);
    expect(navText(started.shell)).toContain("File 1 of 2");
    expect(pageRoot(started)).toBe(root);
    expect(started.shell.one("ui-diff").id).toBe(diff);
  });

  it("does not read the file's diff again", async () => {
    const started = await start();
    const reads = fileCalls(started.backend).length;
    await reread(started, [A, B]);
    expect(navText(started.shell)).toContain("File 1 of 2");
    expect(fileCalls(started.backend)).toHaveLength(reads);
  });

  it("does not step to the first change again", async () => {
    const started = await start();
    await reread(started, [A, B]);
    // Whatever diff is on screen says its cursor is before its first change, as a diff just drawn does.
    await cursor(started.shell, -1, 2);
    expect(diffCommands(started.shell)).toEqual(["next-hunk"]);
  });
});

describe("a re-read whose row of the file shown has another id", () => {
  const EDITED = { ...A, id: "id-a.ts-edited" };

  it("redraws the diff in place: the page is not drawn again, the diff is a new node", async () => {
    const started = await start();
    const [root, diff] = [pageRoot(started), started.shell.one("ui-diff").id];
    await reread(started, [EDITED, B]);
    expect(shown(started.shell)).toBe("a.ts");
    expect(pageRoot(started)).toBe(root);
    expect(started.shell.one("ui-diff").id).not.toBe(diff);
  });

  it("does not step to the first change of the diff drawn again", async () => {
    const started = await start();
    await reread(started, [EDITED, B]);
    await cursor(started.shell, -1, 2);
    expect(diffCommands(started.shell)).toEqual(["next-hunk"]);
  });
});

describe("a file newly shown", () => {
  it("steps to its first change (the same path does not, the other one does)", async () => {
    const started = await startScreen([A, B]);
    await cursor(started.shell, -1, 2);
    await key(started.shell, "next");
    expect(shown(started.shell)).toBe("b.ts");
    await cursor(started.shell, -1, 3);
    expect(diffCommands(started.shell)).toEqual(["next-hunk", "next-hunk"]);
  });
});
