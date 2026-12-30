// The Review screen's frame in every state of the file (views/reviewDiff.ts, reviewFile.ts): the
// bar stays at the bottom while a diff is read and in place of one (the stand-in scrolls straight
// under the page's root, which makes the page fill as a diff does); the line says nothing of the
// changes until the diff told their count; the bar's count speaks of the list Viewed, next walks;
// and no file shown has no layout to choose, and offers the way on.

import { describe, expect, it, vi } from "vitest";
import { FakeShell, preload } from "./fakeShell.ts";
import { act, barNode, cursor, held, key, mainAction, navText, paneOpens, paneTells, rootTags, rowOf, shown, sidesOf, startScreen, texts } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/tab.ts"));

const buttons = (shell: FakeShell): string[] => shell.all("ui-button").map((n) => shell.textOf(n));

describe("the Review screen's bar", () => {
  it("stays the root's last node, under a filling stand-in, while the next file's diff is read", async () => {
    const gate = held();
    let hold = false;
    const handlers = {
      "review.file": async (args: Record<string, unknown>): Promise<unknown> => {
        if (hold) await gate.wait();
        return sidesOf(String(args.path), { whitespace: "all" });
      },
    };
    const { shell } = await startScreen([rowOf("a.ts"), rowOf("b.ts")], { handlers });
    // A diff: the line, the diff's column, the bar.
    expect(rootTags(shell)).toEqual(["ui-page-header", "ui-row", "ui-stack", "ui-row"]);
    hold = true;
    shell.holdCalls();
    await key(shell, "next");
    expect(shown(shell)).toBe("b.ts");
    expect(shell.all("ui-spinner")).toHaveLength(1);
    // Reading: a `ui-scroll` straight under the root (the shape that makes the page fill), the bar still last.
    expect(rootTags(shell)).toEqual(["ui-page-header", "ui-row", "ui-scroll", "ui-row"]);
    expect(shell.textOf(barNode(shell))).toContain("2 files left to view");
    gate.release();
    await vi.waitFor(() => expect(gate.answered()).toBe(true));
    await shell.settle();
    expect(rootTags(shell)).toEqual(["ui-page-header", "ui-row", "ui-stack", "ui-row"]);
  });

  it("stays at the bottom in place of a binary file's diff", async () => {
    const { shell, backend } = await startScreen([rowOf("a.bin")]);
    backend.reviewFiles.set("a.bin", sidesOf("a.bin", { binary: true }));
    await act(shell, shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    expect(rootTags(shell)).toEqual(["ui-page-header", "ui-row", "ui-scroll", "ui-row"]);
  });

  it("counts the files left in the pane's filter when it leaves some out, as Viewed, next walks them", async () => {
    const { shell } = await startScreen([rowOf("a.ts"), rowOf("b.ts"), rowOf("c.md")]);
    expect(shell.textOf(barNode(shell))).toContain("3 files left to view");
    await paneTells(shell, { kind: "list", filter: { text: ".ts", chip: "all" }, options: {} });
    expect(shell.textOf(barNode(shell))).toContain("2 left in this filter");
    expect(mainAction(shell)).toBe("Viewed, next: b.ts");
    // A filter that leaves out no file not viewed is no filter for the count.
    await paneTells(shell, { kind: "list", filter: { text: "", chip: "unviewed" }, options: {} });
    expect(shell.textOf(barNode(shell))).toContain("3 files left to view");
  });

  it("shows no greyed Skip: a file reopened once all are viewed has the count alone", async () => {
    const { shell } = await startScreen([rowOf("a.ts", "reviewed"), rowOf("b.ts", "reviewed")]);
    await paneOpens(shell, "a.ts");
    expect(shown(shell)).toBe("a.ts");
    expect(shell.textOf(barNode(shell))).toBe("All files viewed");
    expect(buttons(shell)).not.toContain("Skip");
    expect(mainAction(shell)).toBeNull();
  });
});

describe("the Review screen's change line", () => {
  it("says nothing of the changes until the diff told their count, and No change only once it says none", async () => {
    const { shell } = await startScreen([rowOf("a.ts"), rowOf("b.ts")]);
    expect(navText(shell)).not.toMatch(/change/i);
    await cursor(shell, -1, 0);
    expect(navText(shell)).toContain("No change");
    // Another file: unknown again until its diff tells.
    await key(shell, "next");
    expect(navText(shell)).not.toMatch(/change/i);
    await cursor(shell, 0, 2);
    expect(navText(shell)).toContain("Change 1 of 2");
  });
});

describe("the Review screen with no file shown", () => {
  it("offers no layout on the end page", async () => {
    const { shell } = await startScreen([rowOf("a.ts", "reviewed")]);
    expect(shell.one("ui-empty").props.title).toBe("All 1 file viewed");
    expect(shell.all("ui-segmented")).toEqual([]);
  });

  it("offers no layout for a file the review lacks, and opens the first file not viewed", async () => {
    const { shell } = await startScreen([rowOf("a.ts", "reviewed"), rowOf("b.ts")], { route: ["nope.ts"] });
    expect(texts(shell)).toContain("nope.ts is not in this review.");
    expect(shell.all("ui-segmented")).toEqual([]);
    await act(shell, shell.byText("ui-button", "Open the first file not viewed"), "press");
    expect(shown(shell)).toBe("b.ts");
    expect(shell.all("ui-segmented")).toHaveLength(1);
  });
});
