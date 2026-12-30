// The Review pane's list when a read or a mark goes wrong (views/review.ts, reviewRail.ts,
// reviewMarking.ts), and what a row says to the keyboard (reviewTree.ts' rowTip): a failed re-read
// of the same review keeps the list read before, said not refreshed, with Retry; a mark refused
// because the file changed reads the review again, so the next mark is of the file as it is now;
// a row reached by the keyboard announces its status and old path, and its menu heads with them.

import { describe, expect, it } from "vitest";
import type { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, preload } from "./fakeShell.ts";
import { BRANCHES, NO_MODS, act, labels, marks, reviewOf, rowOf, startRail, texts } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/review.ts"));

const STALE = "Not refreshed: this list is from the last read.";
const keyOf = (path: string): string => `file:unstaged:${path}`;
const opens = (b: FakeBackend): number => b.reviewCalls.filter((c) => c.handler === "review.open").length;
const refresh = (s: FakeShell): Promise<void> => act(s, s.one("ui-icon-button", { label: "Read the review again" }), "press");
const announced = (s: FakeShell): string[] => s.sent("announce").map((m) => String(m.text));

describe("a failed read of the review open", () => {
  it("keeps the list read before, its tree and its folders, says it is not refreshed, and Retry reads again", async () => {
    let fail = false;
    const files = [rowOf("d/x.ts", "reviewed"), rowOf("e/y.ts"), rowOf("z.ts")];
    const handler = (): unknown => {
      if (fail) throw new Error("git timed out");
      return reviewOf(BRANCHES, structuredClone(files));
    };
    const { shell: s } = await startRail(files, { handlers: { "review.open": handler } });
    // d is closed, as a folder whose files are all viewed.
    expect(labels(s)).toEqual(["d", "e", "y.ts", "z.ts"]);
    const tree = s.one("ui-tree").id;
    fail = true;
    await refresh(s);
    expect(labels(s)).toEqual(["d", "e", "y.ts", "z.ts"]);
    expect(s.one("ui-tree").id).toBe(tree);
    expect(texts(s)).toEqual(expect.arrayContaining([STALE, "1 of 3 files viewed"]));
    fail = false;
    await act(s, s.byText("ui-button", "Retry"), "press");
    expect(texts(s)).not.toContain(STALE);
    expect(s.one("ui-tree").id).toBe(tree);
  });
});

describe("a mark refused because the file changed", () => {
  it("reads the review again, leaves the file not viewed, and marks the file as it is now next time", async () => {
    let refuse = true;
    let backend: FakeBackend | null = null;
    const handler = (args: Record<string, unknown>): unknown => {
      if (!refuse) return backend?.handlers()["review.mark"]?.(args);
      backend?.reviewCalls.push({ handler: "review.mark", ...args });
      refuse = false;
      // The file was edited since the list was read: it has another id now.
      const review = backend?.reviews.get(JSON.stringify(BRANCHES)) as { files: { path: string; id: string }[] };
      const row = review.files.find((f) => f.path === "a.ts");
      if (row !== undefined) row.id = "id-a.ts-now";
      return { state: "refused", reason: "changed", message: "a.ts changed since it was shown" };
    };
    const started = await startRail([rowOf("a.ts"), rowOf("b.ts")], { handlers: { "review.mark": handler } });
    const s = started.shell;
    backend = started.backend;
    const markA = async (): Promise<void> => {
      await act(s, s.one("ui-tree"), "contextmenu", { key: keyOf("a.ts"), x: 1, y: 1 });
      await act(s, s.one("ui-menu-item", { label: "Mark as viewed" }), "select");
    };
    const before = opens(backend);
    await markA();
    expect(s.told("danger")).toEqual(["Could not mark a.ts: a.ts changed since it was shown"]);
    expect(opens(backend)).toBe(before + 1);
    expect(texts(s)).toContain("0 of 2 files viewed");
    await markA();
    expect(marks(backend).map((m) => m.id)).toEqual(["id-a.ts", "id-a.ts-now"]);
    expect(texts(s)).toContain("1 of 2 files viewed");
  });
});

describe("a row's status for the keyboard and a screen reader", () => {
  const FILES = [rowOf("a.ts"), rowOf("new.ts", "unreviewed", { letter: "R100", from: "old.ts" })];

  it("is announced when the keyboard reaches the row, and heads its menu", async () => {
    const { shell: s } = await startRail(FILES, { route: ["a.ts"] });
    await act(s, s.one("ui-tree"), "key", { name: "j", mods: NO_MODS, key: keyOf("a.ts") });
    await act(s, s.one("ui-tree"), "select", { key: keyOf("a.ts"), via: "key" });
    // A click opens the file: the screen says what it is, the list announces nothing.
    await act(s, s.one("ui-tree"), "select", { key: keyOf("new.ts"), via: "click" });
    expect(announced(s)).toEqual(["Renamed: new.ts, was old.ts", "Modified: a.ts"]);
    await act(s, s.one("ui-tree"), "contextmenu", { key: keyOf("new.ts"), x: 1, y: 1 });
    expect(s.one("ui-menu-heading").props.label).toBe("Renamed: new.ts, was old.ts");
  });
});
