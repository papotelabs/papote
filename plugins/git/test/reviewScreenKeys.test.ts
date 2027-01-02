// The Review screen's ways to move (views/reviewDiff.ts): the keys v n j k (the manifest's
// commands, sent to every view), the bar at the bottom, what the Review pane tells it through the
// backend (its list and its Refresh, tagged with their review), a file opened there (this window's
// address), and the marks the backend tells, the diff's
// "Change 2 of 2" with ↑ ↓, and the header's ⋯ menu.

import { describe, expect, it } from "vitest";
import { preload } from "./fakeShell.ts";
import { QUERY, act, cursor, diffCommands, fileCalls, key, mainAction, marks, navText, paneOpens, paneTells, rowOf, shares, shown, startScreen, texts, tool } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/tab.ts"));

const FLAT = [rowOf("a.ts"), rowOf("b.ts"), rowOf("c.ts")];
const opens = (b: { reviewCalls: Record<string, unknown>[] }): number => b.reviewCalls.filter((c) => c.handler === "review.open").length;

describe("the keys and the bar at the bottom", () => {
  it("marks the file with v and the main button, and shows the next one not viewed", async () => {
    const { shell, backend } = await startScreen(FLAT);
    await key(shell, "viewed");
    expect(marks(backend).map((m) => [m.path, m.reviewed])).toEqual([["a.ts", true]]);
    expect(shown(shell)).toBe("b.ts");
    expect(texts(shell)).toContain("2 files left to view");
    expect(mainAction(shell)).toBe("Viewed, next: c.ts");
    await act(shell, shell.one("ui-button", { tone: "primary" }), "press");
    expect(shown(shell)).toBe("c.ts");
    expect(mainAction(shell)).toBe("Viewed, the last file");
    await key(shell, "viewed");
    expect(shell.one("ui-empty").props.title).toBe("All 3 files viewed");
  });

  it("only moves on with v from a file viewed already", async () => {
    const { shell, backend } = await startScreen([rowOf("a.ts", "reviewed"), rowOf("b.ts")], { route: ["a.ts"] });
    expect(mainAction(shell)).toBe("Next: b.ts");
    await key(shell, "viewed");
    expect(marks(backend)).toEqual([]);
    expect(shown(shell)).toBe("b.ts");
  });

  it("goes round the list with n and Skip to the next file not viewed, and stays when there is none", async () => {
    const { shell } = await startScreen([rowOf("a.ts"), rowOf("b.ts", "reviewed"), rowOf("c.ts")]);
    await key(shell, "skip");
    expect(shown(shell)).toBe("c.ts");
    await act(shell, shell.byText("ui-button", "Skip"), "press");
    expect(shown(shell)).toBe("a.ts");
    const only = await startScreen([rowOf("a.ts"), rowOf("b.ts", "reviewed")]);
    // Nothing to skip to: no Skip.
    expect(only.shell.all("ui-button").filter((n) => only.shell.textOf(n) === "Skip")).toEqual([]);
    await key(only.shell, "skip");
    expect(shown(only.shell)).toBe("a.ts");
  });

  it("steps to the next and the previous file with j and k, not past the ends", async () => {
    const { shell } = await startScreen(FLAT);
    await key(shell, "previous");
    expect(shown(shell)).toBe("a.ts");
    await key(shell, "next");
    await key(shell, "next");
    await key(shell, "next");
    expect(shown(shell)).toBe("c.ts");
    await key(shell, "previous");
    expect(shown(shell)).toBe("b.ts");
  });

  it("ignores the keys once the tab left the review, and / which is the pane's", async () => {
    const { shell, backend } = await startScreen(FLAT);
    await key(shell, "filter");
    expect(shown(shell)).toBe("a.ts");
    shell.context([], {});
    await shell.settle();
    const before = fileCalls(backend).length;
    for (const k of ["viewed", "skip", "next", "previous"] as const) await key(shell, k);
    expect(marks(backend)).toEqual([]);
    expect(fileCalls(backend)).toHaveLength(before);
  });
});

describe("what the pane tells", () => {
  it("asks the pane for the list of the review its address names", async () => {
    const { backend } = await startScreen(FLAT);
    expect(shares(backend)).toEqual([{ kind: "ask", review: QUERY }]);
  });

  it("shows a file the pane opened by this window's address, and hears nothing a pane of another review tells", async () => {
    const { shell, backend } = await startScreen(FLAT);
    // The screen's own write of a.ts comes back first.
    shell.context(["a.ts"], QUERY);
    await shell.settle();
    await paneOpens(shell, "c.ts");
    expect(shown(shell)).toBe("c.ts");
    expect(fileCalls(backend).map((c) => c.path)).toEqual(["a.ts", "c.ts"]);
    // The address already names it: the screen writes nothing.
    expect(shell.sent("navigate").map((m) => (m as { path?: string[] }).path)).toEqual([["a.ts"]]);
    // Another window's pane, on another review: its list, its Refresh and an old `open` move nothing here.
    const other = { ...QUERY, head: "feature/y" };
    const before = opens(backend);
    await paneTells(shell, { kind: "list", review: other, filter: { text: "b", chip: "all" }, options: {} });
    await paneTells(shell, { kind: "reload", review: other });
    await paneTells(shell, { kind: "open", key: "k", path: "a.ts" });
    expect([shown(shell), navText(shell), opens(backend)]).toEqual(["c.ts", expect.stringContaining("File 3 of 3"), before]);
  });

  it("walks the files the pane's filter shows, and says a file it leaves out", async () => {
    const { shell } = await startScreen([rowOf("a.ts"), rowOf("b.md"), rowOf("c.ts")]);
    await paneTells(shell, { kind: "list", filter: { text: ".ts", chip: "all" }, options: {} });
    expect(navText(shell)).toContain("File 1 of 2");
    await key(shell, "skip");
    expect(shown(shell)).toBe("c.ts");
    await paneTells(shell, { kind: "list", filter: { text: ".md", chip: "all" }, options: {} });
    expect(navText(shell)).toContain("Not among the 1 file listed");
    await key(shell, "next");
    expect(shown(shell)).toBe("b.md");
  });

  it("reads the review again on the pane's Refresh", async () => {
    const { shell, backend } = await startScreen(FLAT);
    const before = opens(backend);
    await paneTells(shell, { kind: "reload" });
    expect(opens(backend)).toBe(before + 1);
    expect(shown(shell)).toBe("a.ts");
  });

  it("follows a mark the pane kept, and none of another review", async () => {
    const { shell } = await startScreen(FLAT);
    shell.viewEvent("review.marked", { state: "ok", key: "other", path: "a.ts", review: "reviewed" });
    shell.viewEvent("review.marked", { state: "ok", key: "k", path: "a.ts", review: "nonsense" });
    shell.viewEvent("review.marked", { state: "refused", key: "k", path: "a.ts", review: "reviewed" });
    await shell.settle();
    expect(texts(shell)).toContain("3 files left to view");
    shell.viewEvent("review.marked", { state: "ok", key: "k", path: "a.ts", review: "reviewed" });
    await shell.settle();
    expect(texts(shell)).toContain("2 files left to view");
    expect(shell.one("ui-switch", { label: "Viewed" }).props.checked).toBe(true);
    expect(shown(shell)).toBe("a.ts");
  });

  it("ignores what is not a share", async () => {
    const { shell } = await startScreen(FLAT);
    for (const data of [null, 3, { kind: "open" }, { kind: "list", filter: 1 }, { kind: "what" }]) shell.viewEvent("review.shared", data);
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shown(shell)).toBe("a.ts");
  });
});

describe("the diff's changes", () => {
  it("shows the first change of a diff just drawn, then says where the cursor is", async () => {
    const { shell } = await startScreen(FLAT);
    await cursor(shell, -1, 2);
    expect(diffCommands(shell)).toEqual(["next-hunk"]);
    expect(navText(shell)).toContain("2 changes");
    await cursor(shell, 0, 2);
    expect(navText(shell)).toContain("Change 1 of 2");
    await act(shell, shell.one("ui-icon-button", { label: "Next change" }), "press");
    await act(shell, shell.one("ui-icon-button", { label: "Previous change" }), "press");
    expect(diffCommands(shell)).toEqual(["next-hunk", "next-hunk", "previous-hunk"]);
  });

  it("jumps nowhere in a diff with no change", async () => {
    const { shell } = await startScreen(FLAT);
    await cursor(shell, -1, 0);
    expect(diffCommands(shell)).toEqual([]);
    expect(navText(shell)).toContain("No change");
  });
});

describe("the header's ⋯ menu", () => {
  it("brings the list back in the pane, on the file shown", async () => {
    const { shell } = await startScreen(FLAT);
    await tool(shell, "files");
    const to = JSON.stringify(shell.sent("navigate").at(-1));
    expect(to).toContain("pane=git%3Areview");
    expect(to).toContain("a.ts");
  });

  it("hides whitespace, keeps the choice and reads the file again", async () => {
    const { shell, backend } = await startScreen(FLAT);
    await tool(shell, "whitespace");
    expect(shell.state.get("review.diff")).toMatchObject({ hideWhitespace: true, whitespaceChosen: true });
    expect(fileCalls(backend).at(-1)).toMatchObject({ path: "a.ts", whitespace: "ignore-all" });
    expect((shell.one("ui-page-toolbar").props.items as { key: string; pressed?: boolean }[]).find((i) => i.key === "whitespace")?.pressed).toBe(true);
  });

  it("keeps the layout picked, apart from the list's options", async () => {
    const { shell } = await startScreen(FLAT, { kept: { list: "flat", layout: "split" } });
    expect(shell.one("ui-diff").props.layout).toBe("split");
    await act(shell, shell.one("ui-segmented", { label: "Layout" }), "change", { value: "inline" });
    expect(shell.one("ui-diff").props.layout).toBe("inline");
    expect(shell.state.get("review.diff")).toMatchObject({ layout: "inline" });
    expect(shell.state.get("review.options")).toMatchObject({ list: "flat", layout: "split" });
  });

  it("reads the first file with whitespace hidden when that was kept, the diff's own choices first", async () => {
    const { shell, backend } = await startScreen(FLAT, { kept: { hideWhitespace: true, layout: "split" } });
    expect(fileCalls(backend)[0]).toMatchObject({ whitespace: "ignore-all" });
    expect(shell.one("ui-diff").props.layout).toBe("split");
    // Once the screen kept its own (`review.diff`), the list's options no longer say its choices.
    const own = await startScreen(FLAT, { kept: { hideWhitespace: true, layout: "split" }, diff: { layout: "inline" } });
    expect(own.shell.one("ui-diff").props.layout).toBe("inline");
    expect(fileCalls(own.backend)[0]?.whitespace).toBeUndefined();
  });

  it("opens the file in the editor, and reads the review again on Refresh", async () => {
    const { shell, backend } = await startScreen(FLAT);
    await tool(shell, "editor");
    expect(JSON.stringify(shell.sent("navigate").at(-1))).toContain("a.ts");
    const before = opens(backend);
    await tool(shell, "refresh");
    expect(opens(backend)).toBe(before + 1);
  });
});
