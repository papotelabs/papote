// The Review pane once a review is open (views/reviewRail.ts, reviewTree.ts, review.ts): the
// source, the progress and the list of files, its filter and chips, folders, the list's own keys,
// the row's menu, the options kept in viewState `review.options`; what it tells the screen in the
// tab (its list and its Refresh, tagged with their review), a file opened (this window's address)
// and the marks it follows.

import { describe, expect, it, vi } from "vitest";
import type { Node } from "./fakeShell.ts";
import { FakeShell, preload } from "./fakeShell.ts";
import { compare } from "./reviewPaneFixtures.ts";
import { NO_MODS, QUERY, act, key, labels, listed, marks, range, rowOf, shares, startRail, texts } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/review.ts"));

const FLAT = [rowOf("a.ts"), rowOf("b.ts"), rowOf("c.ts")];
const keyOf = (path: string): string => `file:unstaged:${path}`;
const press = (shell: FakeShell, name: string, at?: string, mods: Partial<typeof NO_MODS> = {}): Promise<void> => act(shell, shell.one("ui-tree"), "key", { name, mods: { ...NO_MODS, ...mods }, key: at });
const chip = (shell: FakeShell, label: string): Node => shell.one("ui-chip", { label });
const kept = (shell: FakeShell): Record<string, unknown> => shell.state.get("review.options") as Record<string, unknown>;
const lastList = (b: Parameters<typeof shares>[0]): Record<string, unknown> | undefined => shares(b).filter((s) => s.kind === "list").at(-1);

async function menuItem(shell: FakeShell, button: string, item: string): Promise<void> {
  await act(shell, shell.one("ui-icon-button", { label: button }), "press");
  await act(shell, shell.one("ui-menu-item", { label: item }), "select");
}

/** The tab's screen shows `path`: the shell tells the pane the address it wrote. */
async function showing(shell: FakeShell, path: string[]): Promise<void> {
  shell.reviewContext(path, QUERY);
  await shell.settle();
  await range(shell);
}

describe("the pane's head", () => {
  it("names the pair, says the progress and the totals, and the files edited since viewed", async () => {
    const { shell } = await startRail([rowOf("a.ts", "reviewed", { added: 3, removed: 1 }), rowOf("b.ts", "modified", { added: 2 }), rowOf("c.ts")]);
    expect(texts(shell)).toEqual(expect.arrayContaining(["main ← feature/x", "1 of 3 files viewed", "+6", "−1", "in all", "1 edited since viewed"]));
    expect(shell.one("ui-progress").props).toMatchObject({ value: 1, max: 3 });
    expect(shell.one("ui-stack", { scope: "git.review" })).toBeDefined();
    expect(shell.all("ui-diff")).toEqual([]);
  });

  it("warns when only the first files are listed", async () => {
    const { shell } = await startRail([rowOf("a.ts")], { more: { truncated: true, total: 900 } });
    expect(texts(shell)).toContain("Only the first 1 of 900 files are listed.");
  });

  it("goes back to the list for choosing with Review something else, to the picker from it, and back to the review", async () => {
    const { shell } = await startRail(FLAT);
    await act(shell, shell.byText("ui-button", "Review something else"), "press");
    expect(shell.all("ui-tree")).toEqual([]);
    expect(shell.all("ui-item-list", { label: "Anything else" })).toHaveLength(1);
    await compare(shell);
    expect(texts(shell)).toContain("Compare");
    // Back to the list, then Back to the review.
    await act(shell, shell.byText("ui-button", "Back to the list"), "press");
    expect(shell.all("ui-picker")).toEqual([]);
    await act(shell, shell.byText("ui-button", "Back to the review"), "press");
    await range(shell);
    expect(labels(shell)).toEqual(["a.ts", "b.ts", "c.ts"]);
  });

  it("reads the review again on Refresh, and tells the screen to", async () => {
    const { shell, backend } = await startRail(FLAT);
    const before = backend.reviewCalls.filter((c) => c.handler === "review.open").length;
    const tree = shell.one("ui-tree").id;
    await act(shell, shell.one("ui-icon-button", { label: "Read the review again" }), "press");
    expect(shares(backend)).toContainEqual({ kind: "reload", review: QUERY });
    expect(backend.reviewCalls.filter((c) => c.handler === "review.open")).toHaveLength(before + 1);
    // The list stays drawn: its tree keeps its scroll and its focus.
    expect(shell.one("ui-tree").id).toBe(tree);
  });
});

describe("what the pane tells the screen", () => {
  it("tells its list tagged with its review when it starts, and again when a screen of that review asks", async () => {
    const { shell, backend } = await startRail(FLAT);
    expect(lastList(backend)).toMatchObject({ review: QUERY, filter: { text: "", chip: "all" }, options: { list: "tree" } });
    const told = shares(backend).length;
    // Another window's screen, on another review: this pane does not answer it.
    shell.viewEvent("review.shared", { kind: "ask", review: { ...QUERY, head: "feature/y" } });
    await shell.settle();
    expect(shares(backend)).toHaveLength(told);
    shell.viewEvent("review.shared", { kind: "ask", review: QUERY });
    await shell.settle();
    expect(shares(backend)).toHaveLength(told + 1);
  });

  it("opens a file clicked or entered in this window's address, never one the keyboard only moves to", async () => {
    const { shell, backend } = await startRail(FLAT);
    const routes = (): unknown[] => shell.sent("navigate").map((m) => [m.route, m.replace]);
    await act(shell, shell.one("ui-tree"), "select", { key: keyOf("b.ts"), via: "keyboard" });
    expect(routes()).toEqual([]);
    await act(shell, shell.one("ui-tree"), "select", { key: keyOf("b.ts"), via: "click" });
    await act(shell, shell.one("ui-tree"), "activate", { key: keyOf("c.ts") });
    await act(shell, shell.one("ui-tree"), "activate", { key: keyOf("ghost.ts") });
    expect(routes()).toEqual([[expect.stringContaining("git/b.ts?"), true], [expect.stringContaining("git/c.ts?"), true]]);
    // Nothing goes through the backend, which every window's views hear.
    expect(shares(backend).filter((s) => s.kind === "open")).toEqual([]);
    expect(shell.one("ui-tree").props.selected).toEqual([keyOf("c.ts")]);
    // The pane reads no diff: the screen does.
    expect(backend.reviewCalls.filter((c) => c.handler === "review.file")).toEqual([]);
  });

  it("selects the file the address names, opening the folders above it", async () => {
    const { shell } = await startRail([rowOf("d/x.ts", "reviewed"), rowOf("d/y.ts", "reviewed"), rowOf("z.ts")]);
    expect(labels(shell)).toEqual(["d", "z.ts"]);
    await showing(shell, ["d", "y.ts"]);
    expect(labels(shell)).toEqual(["d", "x.ts", "y.ts", "z.ts"]);
    expect(shell.one("ui-tree").props.selected).toEqual([keyOf("d/y.ts")]);
    await showing(shell, ["z.ts"]);
    expect(shell.one("ui-tree").props.selected).toEqual([keyOf("z.ts")]);
  });

  it("opens on the file the address names, its folder seeded closed as fully viewed", async () => {
    const { shell } = await startRail([rowOf("d/x.ts", "reviewed"), rowOf("d/y.ts", "reviewed"), rowOf("z.ts")], { route: ["d", "x.ts"] });
    expect(labels(shell)).toEqual(["d", "x.ts", "y.ts", "z.ts"]);
    expect(shell.one("ui-tree").props.selected).toEqual([keyOf("d/x.ts")]);
  });

  it("follows a mark the backend kept, keeping the tree node", async () => {
    const { shell } = await startRail(FLAT);
    const tree = shell.one("ui-tree").id;
    shell.viewEvent("review.marked", { state: "ok", key: "k", path: "a.ts", review: "reviewed" });
    shell.viewEvent("review.marked", { state: "ok", key: "other", path: "b.ts", review: "reviewed" });
    await shell.settle();
    await range(shell);
    expect(texts(shell)).toContain("1 of 3 files viewed");
    const row = shell.find("ui-list-item", (n) => n.props.label === "a.ts");
    expect(row.children.map((id) => shell.nodes.get(id)?.props.label)).toContain("Viewed");
    expect(shell.one("ui-tree").id).toBe(tree);
  });
});

describe("the filter and the chips", () => {
  const files = [rowOf("src/app.ts", "reviewed"), rowOf("src/edit.ts", "modified"), rowOf("docs/new.md", "unreviewed", { letter: "R100", from: "docs/old.md" })];

  it("lists the files whose path has the text, whatever its case, tells the screen, and says so when none does", async () => {
    const { shell, backend } = await startRail(files);
    await act(shell, shell.one("ui-text-field"), "input", { value: "EDIT" });
    expect(labels(shell)).toEqual(["src", "edit.ts"]);
    expect(lastList(backend)).toMatchObject({ filter: { text: "EDIT", chip: "all" } });
    await act(shell, shell.one("ui-text-field"), "input", { value: "nothing" });
    expect(texts(shell)).toContain("No file matches.");
    expect(listed(shell)).toEqual([]);
    // The tree node stays (it keeps the focus), with no row.
    expect(shell.one("ui-tree").props.count).toBe(0);
  });

  it("finds a renamed file by the path it had", async () => {
    const { shell } = await startRail(files);
    await act(shell, shell.one("ui-text-field"), "input", { value: "old.md" });
    expect(labels(shell)).toEqual(["docs", "new.md"]);
  });

  it("filters by the Unviewed and Edited chips and back to All", async () => {
    const { shell, backend } = await startRail(files);
    expect(chip(shell, "All").props.selected).toBe(true);
    await act(shell, chip(shell, "Unviewed"), "press");
    expect(labels(shell).filter((l) => l.endsWith(".ts") || l.endsWith(".md"))).toEqual(["new.md", "edit.ts"]);
    await act(shell, chip(shell, "Edited"), "press");
    expect(labels(shell)).toEqual(["src", "edit.ts"]);
    expect(lastList(backend)).toMatchObject({ filter: { chip: "edited" } });
    await act(shell, chip(shell, "All"), "press");
    expect(labels(shell)).toHaveLength(5);
  });

  it("keeps the filter field's text while the list is drawn again", async () => {
    const { shell } = await startRail(files);
    const field = shell.one("ui-text-field");
    await act(shell, field, "input", { value: "src" });
    await act(shell, chip(shell, "All"), "press");
    expect(shell.one("ui-text-field").id).toBe(field.id);
  });

  it("puts the focus in the filter field with /", async () => {
    const { shell } = await startRail(FLAT);
    expect(shell.one("ui-text-field").props.autoFocus).toBeUndefined();
    await key(shell, "filter");
    expect(shell.one("ui-text-field").props.autoFocus).toBe(true);
  });
});

describe("folders", () => {
  const files = [rowOf("d/x.ts", "reviewed"), rowOf("d/y.ts", "reviewed"), rowOf("e/z.ts"), rowOf("top.ts")];

  it("starts with the folders whose files are all viewed closed, and says how many are viewed in each", async () => {
    const { shell } = await startRail(files);
    expect(labels(shell)).toEqual(["d", "e", "z.ts", "top.ts"]);
    const counts = shell.all("ui-list-item", { label: "d" }).flatMap((n) => n.children.map((c) => shell.textOf(shell.nodes.get(c) as Node)));
    expect(counts).toEqual(["2/2"]);
    expect(listed(shell)[0]).toMatchObject({ expanded: false, icon: "folder" });
  });

  it("opens and closes a folder from its toggle and from Enter on it", async () => {
    const { shell } = await startRail(files);
    await act(shell, shell.one("ui-tree"), "toggle", { key: "dir:unstaged:d", expanded: true });
    expect(labels(shell)).toEqual(["d", "x.ts", "y.ts", "e", "z.ts", "top.ts"]);
    await act(shell, shell.one("ui-tree"), "activate", { key: "dir:unstaged:d" });
    expect(labels(shell)).toEqual(["d", "e", "z.ts", "top.ts"]);
  });

  it("collapses and expands every folder from the options menu", async () => {
    const { shell } = await startRail([rowOf("a/b/one.ts"), rowOf("a/c/two.ts"), rowOf("top.ts")]);
    await menuItem(shell, "List options", "Collapse all");
    expect(labels(shell)).toEqual(["a", "top.ts"]);
    await menuItem(shell, "List options", "Expand all");
    expect(labels(shell)).toEqual(["a", "b", "one.ts", "c", "two.ts", "top.ts"]);
  });
});

describe("the list's own keys", () => {
  it("moves the selection with j and ArrowDown, k and ArrowUp, kept inside the list, opening nothing", async () => {
    const { shell, backend } = await startRail(FLAT, { route: ["a.ts"] });
    const selected = (): unknown => shell.one("ui-tree").props.selected;
    expect(selected()).toEqual([keyOf("a.ts")]);
    await press(shell, "j", keyOf("a.ts"));
    expect(selected()).toEqual([keyOf("b.ts")]);
    expect(shell.one("ui-tree").props.focusKey).toBe(keyOf("b.ts"));
    await press(shell, "ArrowDown", keyOf("b.ts"));
    await press(shell, "j", keyOf("c.ts"));
    expect(selected()).toEqual([keyOf("c.ts")]);
    await press(shell, "k", keyOf("c.ts"));
    await press(shell, "ArrowUp", keyOf("b.ts"));
    expect(selected()).toEqual([keyOf("a.ts")]);
    expect([shell.sent("navigate"), shares(backend).filter((s) => s.kind === "open")]).toEqual([[], []]);
  });

  it("ignores a key with no action and a key held with Ctrl, Alt or ⌘", async () => {
    const { shell, backend } = await startRail(FLAT, { route: ["a.ts"] });
    await press(shell, "x", keyOf("a.ts"));
    for (const mods of [{ ctrl: true }, { alt: true }, { meta: true }]) await press(shell, "j", keyOf("a.ts"), mods);
    expect(shell.one("ui-tree").props.selected).toEqual([keyOf("a.ts")]);
    expect(marks(backend)).toEqual([]);
  });

  it("asks the shell for the keys the list moves with; the others are the review's commands", async () => {
    const { shell } = await startRail(FLAT);
    expect([...(shell.one("ui-tree").props.keys as string[])].sort()).toEqual(["ArrowDown", "ArrowUp", "j", "k"]);
  });
});

describe("a row's menu", () => {
  const files = [rowOf("a.ts"), rowOf("b.ts", "reviewed"), rowOf("gone.ts", "unreviewed", { letter: "D" })];
  const menuOf = (shell: FakeShell, path: string): Promise<void> => act(shell, shell.one("ui-tree"), "contextmenu", { key: keyOf(path), x: 10, y: 20 });

  it("marks a file as viewed and takes the mark off, the progress following", async () => {
    const { shell, backend } = await startRail(files);
    await menuOf(shell, "a.ts");
    expect(shell.one("ui-menu").props).toMatchObject({ open: true, at: { x: 10, y: 20 } });
    await act(shell, shell.one("ui-menu-item", { label: "Mark as viewed" }), "select");
    expect(shell.all("ui-menu")).toEqual([]);
    expect(texts(shell)).toContain("2 of 3 files viewed");
    await menuOf(shell, "b.ts");
    await act(shell, shell.one("ui-menu-item", { label: "Mark as not viewed" }), "select");
    expect(marks(backend).map((m) => [m.path, m.reviewed])).toEqual([["a.ts", true], ["b.ts", false]]);
    expect(texts(shell)).toContain("1 of 3 files viewed");
  });

  it("tells a mark not kept in a toast", async () => {
    const { shell } = await startRail(files, { handlers: { "review.mark": () => { throw new Error("boom"); } } });
    await menuOf(shell, "a.ts");
    await act(shell, shell.one("ui-menu-item", { label: "Mark as viewed" }), "select");
    expect(shell.toasts().at(-1)).toMatchObject({ id: "git-review-mark", tone: "danger", text: "Could not mark a.ts: boom" });
    expect(texts(shell)).toContain("1 of 3 files viewed");
  });

  it("offers to copy the path, and to open the file in the editor unless it is deleted", async () => {
    const { shell } = await startRail(files);
    await menuOf(shell, "a.ts");
    expect(shell.one("ui-menu-item", { label: "Copy path" }).props.copyText).toBe("a.ts");
    await act(shell, shell.one("ui-menu-item", { icon: "file-pen" }), "select");
    expect(JSON.stringify(shell.sent("navigate"))).toContain("a.ts");
    await menuOf(shell, "gone.ts");
    expect(shell.one("ui-menu-item", { icon: "file-pen" }).props.disabled).toBe(true);
  });

  it("opens no menu for a folder or a key the list lacks", async () => {
    const { shell } = await startRail([rowOf("d/a.ts"), rowOf("b.ts")]);
    await act(shell, shell.one("ui-tree"), "contextmenu", { key: "dir:unstaged:d", x: 1, y: 1 });
    await act(shell, shell.one("ui-tree"), "contextmenu", { x: 1, y: 1 });
    expect(shell.all("ui-menu")).toEqual([]);
  });
});

describe("the options kept for the plugin", () => {
  const files = [rowOf("src/big.ts", "reviewed", { added: 50 }), rowOf("src/small.ts", "unreviewed", { added: 1 }), rowOf("docs/x/y/new.md", "unreviewed", { letter: "A", added: 9 })];

  it("keeps the list mode, tells the screen, and draws whole paths in the flat list", async () => {
    const { shell, backend } = await startRail(files);
    await menuItem(shell, "List options", "Flat list");
    expect(kept(shell)).toMatchObject({ list: "flat" });
    expect(lastList(backend)).toMatchObject({ options: { list: "flat" } });
    expect(labels(shell)).toEqual(["docs/x/y/new.md", "src/big.ts", "src/small.ts"]);
    await menuItem(shell, "List options", "Tree");
    expect(labels(shell)).toContain("docs/x/y");
  });

  it("sorts by the most changed lines and by status", async () => {
    const { shell } = await startRail(files, { kept: { list: "flat" } });
    await menuItem(shell, "List options", "Most changed lines");
    expect(kept(shell)).toMatchObject({ sort: "changes" });
    expect(labels(shell)).toEqual(["src/big.ts", "docs/x/y/new.md", "src/small.ts"]);
    await menuItem(shell, "List options", "Status");
    expect(labels(shell)).toEqual(["docs/x/y/new.md", "src/big.ts", "src/small.ts"]);
  });

  it("puts viewed files at the end, hides them, and puts them back in place", async () => {
    const { shell } = await startRail(files, { kept: { list: "flat" } });
    await menuItem(shell, "List options", "At the end");
    expect(labels(shell)).toEqual(["docs/x/y/new.md", "src/small.ts", "src/big.ts"]);
    await menuItem(shell, "List options", "Hidden");
    expect(labels(shell)).toEqual(["docs/x/y/new.md", "src/small.ts"]);
    await menuItem(shell, "List options", "In place");
    expect(labels(shell)).toHaveLength(3);
  });

  it("turns compact folders off and on, and checks the options that are on", async () => {
    const { shell } = await startRail(files);
    await menuItem(shell, "List options", "Compact folders");
    expect(kept(shell)).toMatchObject({ compact: false });
    expect(labels(shell)).toEqual(expect.arrayContaining(["docs", "x", "y"]));
    const set = await startRail(files, { kept: { list: "flat", sort: "status", viewed: "end", compact: false } });
    await act(set.shell, set.shell.one("ui-icon-button", { label: "List options" }), "press");
    expect(set.shell.all("ui-menu-item", { checked: true }).map((n) => n.props.label)).toEqual(["Flat list", "Status", "At the end"]);
  });

  it("draws the defaults for a kept value that is not valid", async () => {
    const bad = await startRail(files, { kept: { list: 3, sort: "nope", viewed: null, compact: "x" } });
    expect(labels(bad.shell)).toContain("docs/x/y");
    const junk = await startRail(files, { kept: "nonsense" });
    expect(labels(junk.shell)).toContain("docs/x/y");
  });

  it("still works when the options cannot be kept", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    try {
      const { shell } = await startRail(files);
      shell.state.set = () => { throw new Error("no store"); };
      await menuItem(shell, "List options", "Flat list");
      expect(labels(shell)).toHaveLength(3);
      expect(warn).toHaveBeenCalledWith("git: review options not kept", expect.any(Error));
    } finally {
      warn.mockRestore();
    }
  });
});
