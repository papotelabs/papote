// The Review screen while a review is being read for a link (views/reviewDiff.ts): what the person
// chooses meanwhile wins over the file the link named. The link names d.ts, a file the list read
// before lacks (a link to a file of that list shows it at once): the review is read again for it.
// The address coming back to the file shown, a file picked in the pane's list (the address it
// writes) and Next all drop the link's file; the screen's own write coming back and a reread of the
// file shown do not.

import { describe, expect, it, vi } from "vitest";
import { FakeShell, preload } from "./fakeShell.ts";
import { BRANCHES, QUERY, act, held, paneOpens, range, reviewOf, rowOf, shown, sidesOf, startScreen, texts } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/tab.ts"));

const FLAT = [rowOf("a.ts"), rowOf("b.ts"), rowOf("c.ts")];
/** The person opens `path` in the pane's list, which writes the window's address. */
const pick = (s: FakeShell, path: string): Promise<void> => paneOpens(s, path);
/** The files the screen wrote into the address, in order. */
const written = (s: FakeShell): string[] => s.sent("navigate").map((m) => ((m as { path?: string[] }).path ?? []).join("/"));

interface Pending {
  s: FakeShell;
  /** The file each `review.open` asked the list to hold, once it answered. */
  asked: unknown[];
  /** Every `review.open` from now on waits for `answer`, and its review holds d.ts too. */
  hold(): void;
  /** The reviews held answer, and the tab draws what they brought. */
  answer(): Promise<void>;
}

/** The screen on a.ts, the first file of the review; `echo`: its write of that address came back. */
async function start(echo = true): Promise<Pending> {
  const open = held();
  const asked: unknown[] = [];
  let holding = false;
  const handler = async (args: Record<string, unknown>): Promise<unknown> => {
    const files = holding ? [...FLAT, rowOf("d.ts")] : FLAT;
    if (holding) await open.wait();
    asked.push(args.path);
    return reviewOf(BRANCHES, files.map((f) => ({ ...f })));
  };
  const { shell: s, backend } = await startScreen(FLAT, { handlers: { "review.open": handler } });
  backend.reviewFiles.set("d.ts", sidesOf("d.ts"));
  if (echo) await told(s, ["a.ts"]);
  expect([shown(s), written(s)]).toEqual(["a.ts", ["a.ts"]]);
  const hold = (): void => {
    holding = true;
    s.holdCalls();
  };
  const answer = async (): Promise<void> => {
    // The tab draws the whole page again once the review is read: the header is then another node.
    const head = s.one("ui-page-header");
    open.release();
    await vi.waitFor(() => expect(s.one("ui-page-header")).not.toBe(head));
    await s.settle();
    await range(s);
  };
  return { s, asked, hold, answer };
}

/** The shell tells the tab an address: a link the person followed, Back, or the screen's own write. */
async function told(s: FakeShell, path: string[]): Promise<void> {
  s.context(path, QUERY);
  await s.settle();
  expect(s.refused).toEqual([]);
  await range(s);
}

describe("the Review screen while a link's review is being read", () => {
  it("stays on the file the address came back to", async () => {
    const p = await start();
    p.hold();
    // A link to d.ts is being read when the person goes back: the address names a.ts again, the file shown.
    await told(p.s, ["d.ts"]);
    await told(p.s, ["a.ts"]);
    await p.answer();
    expect([shown(p.s), written(p.s)]).toEqual(["a.ts", ["a.ts"]]);
    expect(p.asked).toEqual([undefined, "d.ts"]);
    // The link again is another address than the one the screen is on: it opens its file.
    await told(p.s, ["d.ts"]);
    await vi.waitFor(() => expect(shown(p.s)).toBe("d.ts"));
  });

  it("keeps the file the person picked in the pane's list", async () => {
    const p = await start();
    p.hold();
    await told(p.s, ["d.ts"]);
    await pick(p.s, "c.ts");
    expect(shown(p.s)).toBe("c.ts");
    await p.answer();
    // The pane wrote c.ts: the screen writes nothing for it.
    expect([shown(p.s), written(p.s)]).toEqual(["c.ts", ["a.ts"]]);
  });

  it("keeps the file Next went to", async () => {
    const p = await start();
    p.hold();
    await told(p.s, ["d.ts"]);
    await act(p.s, p.s.one("ui-icon-button", { label: "Next file" }), "press");
    await p.answer();
    expect([shown(p.s), written(p.s)]).toEqual(["b.ts", ["a.ts", "b.ts"]]);
  });

  it("keeps the file picked while a review that lacked the address's file is read again", async () => {
    const p = await start();
    await told(p.s, ["ghost.ts"]);
    expect(texts(p.s)).toContain("ghost.ts is not in this review.");
    p.hold();
    await act(p.s, p.s.one("ui-page-toolbar"), "press", { key: "refresh" });
    await pick(p.s, "c.ts");
    await p.answer();
    expect([shown(p.s), texts(p.s).includes("ghost.ts is not in this review.")]).toEqual(["c.ts", false]);
  });

  it("still opens the link's file when the screen's own write comes back meanwhile", async () => {
    // The screen wrote a.ts, the file it opened on; the shell tells the link first, then that write.
    const p = await start(false);
    p.hold();
    await told(p.s, ["d.ts"]);
    await told(p.s, ["a.ts"]);
    await p.answer();
    expect([shown(p.s), written(p.s)]).toEqual(["d.ts", ["a.ts", "d.ts"]]);
  });

  it("still opens the link's file when the file shown is only read again", async () => {
    const p = await start();
    p.hold();
    await told(p.s, ["d.ts"]);
    await act(p.s, p.s.one("ui-page-toolbar"), "press", { key: "whitespace" });
    expect(shown(p.s)).toBe("a.ts");
    await p.answer();
    expect(shown(p.s)).toBe("d.ts");
  });
});
