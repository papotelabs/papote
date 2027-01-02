// A commit the History opened (`from=history`, views/reviewModel.ts' commitHref) stays one while the
// Review screen moves between its files: every address the screen writes for it (the file shown,
// the next not viewed, none once all are viewed) keeps `from=history`, so a Review pane mounted
// later (a reload, another pane) does not keep the commit as the person's pick; a pick of the same
// review in the pane drops it. The pane's Open the review keeps it too. A reload of such an address
// draws the commit's header and a spinner from its first frame, before the repository is read.

import { describe, expect, it, vi } from "vitest";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, preload } from "./fakeShell.ts";
import { backend, compare, review } from "./reviewPaneFixtures.ts";
import { held, key, range, reviewOf, rowOf, shown, sidesOf, startScreen } from "./reviewScreenFixtures.ts";

await preload(() => Promise.all([import("../views/review.ts"), import("../views/tab.ts")]));

const PARENT = "a".repeat(40);
const HEAD = "b".repeat(40);
const COMMIT = { kind: "branches", base: PARENT, head: HEAD };
const PLAIN = { view: "review", kind: "branches", base: PARENT, head: HEAD };
const FROM_HISTORY = { ...PLAIN, from: "history" };
/** Fresh rows each time: the stand-in backend's marks change the rows it was given. */
const files = (): Record<string, unknown>[] => [rowOf("a.ts"), rowOf("b.ts")];

interface Write {
  path?: string[];
  query?: Record<string, string>;
}

const writes = (s: FakeShell): Write[] => s.sent("navigate") as Write[];

/** The shell tells the tab back the address the screen wrote last. */
async function echo(s: FakeShell): Promise<void> {
  const last = writes(s).at(-1);
  s.context(last?.path ?? [], last?.query ?? {});
  await s.settle();
  expect(s.refused).toEqual([]);
  await range(s);
}

const pressV = (s: FakeShell): Promise<void> => key(s, "viewed");
/** The person moves to the next file (`j`), whose address the screen writes; the files here are a.ts then b.ts. */
const next = (s: FakeShell): Promise<void> => key(s, "next");

describe("the Review screen on a commit the History opened", () => {
  it("keeps from=history in every address it writes: a file, another file, none once all are viewed", async () => {
    const { shell: s } = await startScreen(files(), { source: COMMIT, query: FROM_HISTORY });
    await echo(s);
    await next(s);
    await echo(s);
    await pressV(s);
    await echo(s);
    await pressV(s);
    const sent = writes(s);
    expect(sent.map((m) => (m.path ?? []).join("/"))).toEqual(["a.ts", "b.ts", "a.ts", ""]);
    for (const m of sent) expect(m.query).toEqual(FROM_HISTORY);
  });

  it("writes no mark for any other review, and drops it once the pane picks the same review", async () => {
    const plain = await startScreen(files(), { source: COMMIT, query: PLAIN });
    expect(writes(plain.shell).map((m) => m.query)).toEqual([PLAIN]);
    const { shell: s } = await startScreen(files(), { source: COMMIT, query: FROM_HISTORY });
    await echo(s);
    // The pane's own pick of that pair: its address has no mark.
    s.context([], PLAIN);
    await s.settle();
    await range(s);
    expect(writes(s).at(-1)).toMatchObject({ path: ["a.ts"], query: PLAIN });
    await echo(s);
    await next(s);
    expect(writes(s).at(-1)).toMatchObject({ path: ["b.ts"], query: PLAIN });
  });

  it("draws the commit's header and a spinner from the first frame of a reload, before the repository is read", async () => {
    const b = new FakeBackend();
    const rows = files();
    b.reviews.set(JSON.stringify(COMMIT), reviewOf(COMMIT, rows));
    for (const f of rows) b.reviewFiles.set(String(f.path), sidesOf(String(f.path)));
    const handlers = b.handlers();
    const gate = held();
    const s = new FakeShell({ ...handlers, changes: async (args) => { await gate.wait(); return handlers.changes?.(args); } });
    s.install();
    vi.resetModules();
    await import("../views/tab.ts");
    s.holdCalls();
    s.init([], "wide", FROM_HISTORY);
    await s.settle();
    expect(s.one("ui-page-header").props).toMatchObject({ title: "Commit bbbbbbb" });
    expect(s.one("ui-spinner").props.label).toBe("Reading the review…");
    gate.release();
    await vi.waitFor(async () => {
      await s.settle();
      expect(s.all("ui-diff")).toHaveLength(1);
    });
    // Once read, the header is the file's, History in its menu.
    expect(shown(s)).toBe("a.ts");
    expect(s.one("ui-page-toolbar").props.items).toContainEqual(expect.objectContaining({ key: "history" }));
  });
});

describe("the Review pane's Open the review", () => {
  /** Open the review's address, once the pane started on `query` and then, if given, was told `later`. */
  async function opened(query: Record<string, string>, later?: Record<string, string>): Promise<Record<string, string>> {
    const b = backend();
    b.reviews.set(JSON.stringify(COMMIT), review(COMMIT));
    const s = new FakeShell(b.handlers());
    s.install();
    vi.resetModules();
    await import("../views/review.ts");
    s.initReview([], query);
    await s.settle();
    if (later !== undefined) {
      s.reviewContext([], later);
      await s.settle();
    }
    // The pane is the review's list: Review something else, then Compare two branches…, show the pickers and Open the review.
    s.event(s.byText("ui-button", "Review something else"), "press");
    await s.settle();
    await compare(s);
    const button = s.all("ui-button").find((n) => s.textOf(n) === "Open the review");
    expect(button).toBeDefined();
    if (button !== undefined) s.event(button, "press");
    await s.settle();
    // The review opened again: the pane is its list.
    expect(s.all("ui-button").filter((n) => s.textOf(n) === "Review something else")).toHaveLength(1);
    const route = (s.sent("navigate").at(-1) as { route?: string } | undefined)?.route ?? "";
    return Object.fromEntries(new URLSearchParams(route.split("?")[1] ?? ""));
  }

  it("keeps from=history for a commit the History opened, and writes none for a pair the address named", async () => {
    expect(await opened(FROM_HISTORY)).toEqual({ ...FROM_HISTORY, pane: "git:review" });
    expect(await opened(PLAIN)).toEqual({ ...PLAIN, pane: "git:review" });
  });

  it("drops from=history once a link names the same commit without it, and takes it back from one that has it", async () => {
    expect(await opened(FROM_HISTORY, PLAIN)).toEqual({ ...PLAIN, pane: "git:review" });
    expect(await opened(PLAIN, FROM_HISTORY)).toEqual({ ...FROM_HISTORY, pane: "git:review" });
  });
});
