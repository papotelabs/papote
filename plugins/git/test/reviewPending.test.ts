// The Review screen while a review is being read for a link (views/reviewDiff.ts): what the person
// chooses meanwhile wins over the file the link named. The address coming back to the file shown, a
// file picked in the tree and Next all drop the link's file; the screen's own write coming back and
// a reread of the file shown do not.

import { describe, expect, it, vi } from "vitest";
import { FakeShell, preload } from "./fakeShell.ts";
import { BRANCHES, QUERY, act, held, range, reviewOf, rowOf, shown, startScreen, texts } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/tab.ts"));

const FLAT = [rowOf("a.ts"), rowOf("b.ts"), rowOf("c.ts")];
const keyOf = (path: string): string => `file:unstaged:${path}`;
/** The files the screen wrote into the address, in order. */
const written = (s: FakeShell): string[] => s.sent("navigate").map((m) => ((m as { path?: string[] }).path ?? []).join("/"));

interface Pending {
  s: FakeShell;
  /** The file each `review.open` asked the list to hold, once it answered. */
  asked: unknown[];
  /** Every `review.open` from now on waits for `answer`. */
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
    if (holding) await open.wait();
    asked.push(args.path);
    return reviewOf(BRANCHES, FLAT.map((f) => ({ ...f })));
  };
  const { shell: s } = await startScreen(FLAT, { handlers: { "review.open": handler } });
  if (echo) await told(s, ["a.ts"]);
  expect([shown(s), written(s)]).toEqual(["a.ts", ["a.ts"]]);
  const hold = (): void => {
    holding = true;
    s.holdCalls();
  };
  const answer = async (): Promise<void> => {
    // The tab draws the whole page again once the review is read: the tree is then another node.
    const tree = s.one("ui-tree");
    open.release();
    await vi.waitFor(() => expect(s.one("ui-tree")).not.toBe(tree));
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
    // A link to b.ts is being read when the person goes back: the address names a.ts again, the file shown.
    await told(p.s, ["b.ts"]);
    await told(p.s, ["a.ts"]);
    await p.answer();
    expect([shown(p.s), p.s.one("ui-tree").props.selected, written(p.s)]).toEqual(["a.ts", [keyOf("a.ts")], ["a.ts"]]);
    expect(p.asked).toEqual([undefined, "b.ts"]);
    // The link again is another address than the one the screen is on: it opens its file.
    await told(p.s, ["b.ts"]);
    await vi.waitFor(() => expect(shown(p.s)).toBe("b.ts"));
  });

  it("keeps the file the person picked in the tree", async () => {
    const p = await start();
    p.hold();
    await told(p.s, ["b.ts"]);
    await act(p.s, p.s.one("ui-tree"), "select", { key: keyOf("c.ts"), via: "click" });
    expect(shown(p.s)).toBe("c.ts");
    await p.answer();
    expect([shown(p.s), p.s.one("ui-tree").props.selected, written(p.s)]).toEqual(["c.ts", [keyOf("c.ts")], ["a.ts", "c.ts"]]);
  });

  it("keeps the file Next went to", async () => {
    const p = await start();
    p.hold();
    await told(p.s, ["c.ts"]);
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
    await act(p.s, p.s.one("ui-tree"), "select", { key: keyOf("c.ts"), via: "click" });
    await p.answer();
    expect([shown(p.s), texts(p.s).includes("ghost.ts is not in this review.")]).toEqual(["c.ts", false]);
  });

  it("still opens the link's file when the screen's own write comes back meanwhile", async () => {
    // The screen wrote a.ts, the file it opened on; the shell tells the link first, then that write.
    const p = await start(false);
    p.hold();
    await told(p.s, ["b.ts"]);
    await told(p.s, ["a.ts"]);
    await p.answer();
    expect([shown(p.s), written(p.s)]).toEqual(["b.ts", ["a.ts", "b.ts"]]);
  });

  it("still opens the link's file when the file shown is only read again", async () => {
    const p = await start();
    p.hold();
    await told(p.s, ["b.ts"]);
    await act(p.s, p.s.one("ui-switch", { label: "Hide whitespace" }), "change", { checked: true });
    expect(shown(p.s)).toBe("a.ts");
    await p.answer();
    expect(shown(p.s)).toBe("b.ts");
  });
});
