// The Review at a narrow width: the tab holds the file alone at every width (views/reviewDiff.ts),
// its list being the Review pane's, which the shell stands above the page in a narrow window; the
// header's "Show the list of files" opens that pane again when it was closed, on the file shown. And
// the Changes pane's message field, shorter there.

import { describe, expect, it, vi } from "vitest";
import { FakeBackend, ok } from "./fakeBackend.ts";
import { FakeShell, preload } from "./fakeShell.ts";
import { QUERY, act, mainAction, rowOf, shown, startScreen, tool } from "./reviewScreenFixtures.ts";

await preload(() => Promise.all([import("../views/pane.ts"), import("../views/tab.ts")]));

const FILES = [rowOf("src/big.ts", "reviewed", { added: 50 }), rowOf("src/small.ts", "unreviewed", { added: 1 }), rowOf("docs/x/y/new.md", "unreviewed", { letter: "A", added: 9 })];

/** The tab told another width, as the shell does when the window is resized. */
async function resize(shell: FakeShell, size: string, path: string[] = []): Promise<void> {
  shell.init(path, size, QUERY);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

describe("the Review screen at compact width", () => {
  it("shows the file alone, with its line and its bar, and no list", async () => {
    const { shell } = await startScreen(FILES, { size: "compact" });
    expect(shown(shell)).toBe("docs/x/y/new.md");
    expect([shell.all("ui-tree"), shell.all("ui-splitter")]).toEqual([[], []]);
    expect(shell.all("ui-diff")).toHaveLength(1);
    expect(mainAction(shell)).toBe("Viewed, next: small.ts");
  });

  it("brings the list back in the pane on the file shown", async () => {
    const { shell } = await startScreen(FILES, { size: "compact", route: ["src", "small.ts"] });
    await tool(shell, "files");
    const to = shell.sent("navigate").at(-1) as { route?: string };
    expect(to.route).toContain("papote:git/src/small.ts?");
    expect(to.route).toContain("pane=git%3Areview");
  });

  it("keeps the file shown and the layout picked when the view widens or narrows", async () => {
    const { shell } = await startScreen(FILES, { size: "compact", kept: { layout: "split" }, route: ["src", "small.ts"] });
    expect(shell.one("ui-diff").props.layout).toBe("split");
    await resize(shell, "wide", ["src", "small.ts"]);
    expect([shown(shell), shell.one("ui-diff").props.layout]).toEqual(["src/small.ts", "split"]);
    await act(shell, shell.one("ui-segmented", { label: "Layout" }), "change", { value: "inline" });
    await resize(shell, "compact", ["src", "small.ts"]);
    expect([shown(shell), shell.one("ui-diff").props.layout]).toEqual(["src/small.ts", "inline"]);
  });
});

describe("the Changes pane's message field", () => {
  async function startPane(size: string): Promise<FakeShell> {
    const b = new FakeBackend();
    b.changes = ok({ unstaged: [{ path: "a.ts", letter: "M", added: 1, removed: 0 }] });
    const shell = new FakeShell(b.handlers());
    shell.install();
    vi.resetModules();
    await import("../views/pane.ts");
    shell.initPane([], size);
    await shell.settle();
    expect(shell.refused).toEqual([]);
    return shell;
  }

  it("is two rows at compact size, three wider, and follows the pane's size", async () => {
    const shell = await startPane("compact");
    expect(shell.one("ui-text-area").props.rows).toBe(2);
    shell.initPane([], "regular");
    await shell.settle();
    expect(shell.one("ui-text-area").props.rows).toBe(3);
    expect((await startPane("regular")).one("ui-text-area").props.rows).toBe(3);
  });
});
