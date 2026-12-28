// The Review screen at each width (views/reviewFrame.ts): the list and the file side by side in a
// splitter from regular width; at compact width one at a time, the list first, a file opened from
// it in its place with All files to go back. And the Changes pane's message field, shorter there.

import { describe, expect, it, vi } from "vitest";
import { FakeBackend, ok } from "./fakeBackend.ts";
import { FakeShell, preload } from "./fakeShell.ts";
import { NO_MODS, QUERY, act, rowOf, shown, startScreen } from "./reviewScreenFixtures.ts";

await preload(() => Promise.all([import("../views/pane.ts"), import("../views/tab.ts")]));

/** The review's files, new for each test: the stand-in backend keeps a mark in them. */
const fresh = (): Record<string, unknown>[] => [rowOf("src/big.ts", "reviewed", { added: 50 }), rowOf("src/small.ts", "unreviewed", { added: 1 }), rowOf("docs/x/y/new.md", "unreviewed", { letter: "A", added: 9 })];
const keyOf = (path: string): string => `file:unstaged:${path}`;
/** What the screen holds: the splitter, the diff, the tree, All files. */
const parts = (shell: FakeShell): Record<string, number> => ({
  splitter: shell.all("ui-splitter").length,
  diff: shell.all("ui-diff").length,
  tree: shell.all("ui-tree").length,
  back: shell.all("ui-button").filter((n) => shell.textOf(n) === "All files").length,
});
const LIST = { splitter: 0, diff: 0, tree: 1, back: 0 };
const FILE = { splitter: 0, diff: 1, tree: 0, back: 1 };

/** At compact width: back to the list when the file is shown, then `path` opened from it. */
async function open(shell: FakeShell, path: string): Promise<void> {
  if (shell.all("ui-tree").length === 0) await act(shell, shell.byText("ui-button", "All files"), "press");
  await act(shell, shell.one("ui-tree"), "activate", { key: keyOf(path) });
}

/** The tab told another width, as the shell does when the window is resized. */
async function resize(shell: FakeShell, size: string): Promise<void> {
  shell.init([], size, QUERY);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

describe("the Review screen at compact width", () => {
  it("opens on the list with the room under the summary, the file in its place once opened, All files to go back", async () => {
    const { shell } = await startScreen(fresh(), { size: "compact" });
    expect(parts(shell)).toEqual(LIST);
    expect(shell.one("ui-progress").props).toMatchObject({ value: 1, max: 3 });
    // A click on a row opens the file in the list's place.
    await act(shell, shell.one("ui-tree"), "select", { key: keyOf("src/small.ts"), via: "click" });
    expect(parts(shell)).toEqual(FILE);
    expect(shown(shell)).toBe("src/small.ts");
    // Previous and Next stay on the file side.
    await act(shell, shell.one("ui-icon-button", { label: "Previous file" }), "press");
    expect([parts(shell), shown(shell)]).toEqual([FILE, "src/big.ts"]);
    await act(shell, shell.byText("ui-button", "All files"), "press");
    expect(parts(shell)).toEqual(LIST);
    // The row of the file shown is the one selected.
    expect(shell.one("ui-tree").props.selected).toEqual([keyOf("src/big.ts")]);
  });

  it("opens an address that names a file on that file, All files going back to the list", async () => {
    const { shell } = await startScreen(fresh(), { size: "compact", route: ["src", "small.ts"] });
    expect([parts(shell), shown(shell)]).toEqual([FILE, "src/small.ts"]);
    await act(shell, shell.byText("ui-button", "All files"), "press");
    expect(parts(shell)).toEqual(LIST);
    // A link to another file of the same review, later: that file, in the list's place.
    shell.context(["docs", "x", "y", "new.md"], QUERY);
    await vi.waitFor(async () => {
      await shell.settle();
      expect([parts(shell), shown(shell)]).toEqual([FILE, "docs/x/y/new.md"]);
    });
  });

  it("stays on the list through its own address, Refresh and a notice", async () => {
    const { shell } = await startScreen(fresh(), { size: "compact" });
    const own = shell.sent("navigate").at(-1) as { path?: string[]; query?: Record<string, string> } | undefined;
    expect(own?.path?.length).toBeGreaterThan(0);
    shell.context(own?.path ?? [], own?.query ?? {});
    await shell.settle();
    expect(parts(shell)).toEqual(LIST);
    await act(shell, shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    expect(parts(shell)).toEqual(LIST);
    shell.viewEvent("changes", { fingerprint: "moved", folder: null });
    await shell.settle();
    expect(parts(shell)).toEqual(LIST);
  });

  it("stays on the list when a key moves or marks there", async () => {
    const { shell } = await startScreen(fresh(), { size: "compact" });
    await act(shell, shell.one("ui-tree"), "select", { key: keyOf("docs/x/y/new.md"), via: "key" });
    await act(shell, shell.one("ui-tree"), "key", { name: "v", mods: NO_MODS, key: keyOf("docs/x/y/new.md") });
    expect(parts(shell)).toEqual(LIST);
  });

  it("goes side by side when the view widens, and one at a time again when it narrows", async () => {
    const { shell } = await startScreen(fresh(), { size: "compact" });
    await open(shell, "src/small.ts");
    await resize(shell, "wide");
    expect(parts(shell)).toEqual({ splitter: 1, diff: 1, tree: 1, back: 0 });
    expect(shell.one("ui-splitter").props.direction).toBe("row");
    await resize(shell, "compact");
    // The file stays the one shown.
    expect([parts(shell), shown(shell)]).toEqual([FILE, "src/small.ts"]);
    // A view narrowed while a file is read keeps it, the list a press away.
    const wide = (await startScreen(fresh(), { size: "wide" })).shell;
    const reading = shown(wide);
    await resize(wide, "compact");
    expect([parts(wide), shown(wide)]).toEqual([FILE, reading]);
  });

  it("opens another review on its list", async () => {
    const other = { kind: "branches", base: "main", head: "feature/y" };
    const { shell, backend } = await startScreen(fresh(), { size: "compact" });
    backend.reviews.set(JSON.stringify(other), { state: "ok", key: "k2", source: other, base: { ref: "main" }, head: { ref: "feature/y" }, files: [rowOf("z.ts")], counts: { unreviewed: 1, reviewed: 0, modified: 0 }, total: 1, truncated: false });
    await open(shell, "src/small.ts");
    expect(parts(shell)).toEqual(FILE);
    shell.context([], { ...QUERY, head: "feature/y" });
    await shell.settle();
    expect(parts(shell)).toEqual(LIST);
  });

  it("keeps the layout shown in the diff of each file opened", async () => {
    const { shell } = await startScreen(fresh(), { size: "compact", kept: { layout: "split" } });
    expect(shell.one("ui-segmented").props.value).toBe("split");
    await open(shell, "docs/x/y/new.md");
    expect(shell.one("ui-diff").props.layout).toBe("split");
    await open(shell, "src/small.ts");
    expect([shown(shell), shell.one("ui-diff").props.layout]).toEqual(["src/small.ts", "split"]);
  });
});

describe("the Review screen from regular width", () => {
  it("puts the list and the file side by side, with no All files", async () => {
    const { shell } = await startScreen(fresh(), { size: "wide" });
    expect(parts(shell)).toEqual({ splitter: 1, diff: 1, tree: 1, back: 0 });
    expect(shell.one("ui-progress").props).toMatchObject({ value: 1, max: 3 });
    await act(shell, shell.one("ui-tree"), "activate", { key: keyOf("src/big.ts") });
    expect([parts(shell).tree, shown(shell)]).toEqual([1, "src/big.ts"]);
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
