// The Review screen's list (views/reviewTree.ts, reviewKeys.ts and the options in reviewDiff.ts): the
// filter and chips, folders, the keys j k Enter v n /, the row's menu, and the options kept in
// viewState `review.options`.

import { describe, expect, it, vi } from "vitest";
import type { Node } from "./fakeShell.ts";
import { FakeShell, preload } from "./fakeShell.ts";
import { NO_MODS, act, fileCalls, labels, listed, marks, rowOf, shown, startScreen, texts } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/tab.ts"));

const FLAT = [rowOf("a.ts"), rowOf("b.ts"), rowOf("c.ts")];
const keyOf = (path: string): string => `file:unstaged:${path}`;
const press = (shell: FakeShell, name: string, key?: string, mods: Partial<typeof NO_MODS> = {}): Promise<void> => act(shell, shell.one("ui-tree"), "key", { name, mods: { ...NO_MODS, ...mods }, key });
const chip = (shell: FakeShell, label: string): Node => shell.one("ui-chip", { label });
const kept = (shell: FakeShell): Record<string, unknown> => shell.state.get("review.options") as Record<string, unknown>;

async function menuItem(shell: FakeShell, button: string, item: string): Promise<void> {
  await act(shell, shell.one("ui-icon-button", { label: button }), "press");
  await act(shell, shell.one("ui-menu-item", { label: item }), "select");
}

describe("the filter and the chips", () => {
  const files = [rowOf("src/app.ts", "reviewed"), rowOf("src/edit.ts", "modified"), rowOf("docs/new.md", "unreviewed", { letter: "R100", from: "docs/old.md" })];

  it("lists the files whose path has the text, whatever its case, and says so when none does", async () => {
    const { shell } = await startScreen(files);
    await act(shell, shell.one("ui-text-field"), "input", { value: "EDIT" });
    expect(labels(shell)).toEqual(["src", "edit.ts"]);
    await act(shell, shell.one("ui-text-field"), "input", { value: "nothing" });
    expect(texts(shell)).toContain("No file matches.");
    expect(listed(shell)).toEqual([]);
  });

  it("finds a renamed file by the path it had", async () => {
    const { shell } = await startScreen(files);
    await act(shell, shell.one("ui-text-field"), "input", { value: "old.md" });
    expect(labels(shell)).toEqual(["docs", "new.md"]);
  });

  it("filters by the Unviewed and Edited chips and back to All", async () => {
    const { shell } = await startScreen(files);
    expect(chip(shell, "All").props.selected).toBe(true);
    await act(shell, chip(shell, "Unviewed"), "press");
    expect(chip(shell, "Unviewed").props.selected).toBe(true);
    expect(labels(shell).filter((l) => l.endsWith(".ts") || l.endsWith(".md"))).toEqual(["new.md", "edit.ts"]);
    await act(shell, chip(shell, "Edited"), "press");
    expect(labels(shell)).toEqual(["src", "edit.ts"]);
    await act(shell, chip(shell, "All"), "press");
    expect(labels(shell)).toHaveLength(5);
  });

  it("says no file matches for the Edited chip when no file is edited", async () => {
    const { shell } = await startScreen([rowOf("a.ts")]);
    await act(shell, chip(shell, "Edited"), "press");
    expect(texts(shell)).toContain("No file matches.");
  });

  it("keeps the filter field's text while the list is drawn again", async () => {
    const { shell } = await startScreen(files);
    const field = shell.one("ui-text-field");
    await act(shell, field, "input", { value: "src" });
    await act(shell, chip(shell, "All"), "press");
    expect(shell.one("ui-text-field").id).toBe(field.id);
  });
});

describe("folders", () => {
  const files = [rowOf("d/x.ts", "reviewed"), rowOf("d/y.ts", "reviewed"), rowOf("e/z.ts"), rowOf("top.ts")];

  it("starts with the folders whose files are all viewed closed, and says how many are viewed in each", async () => {
    const { shell } = await startScreen(files);
    expect(labels(shell)).toEqual(["d", "e", "z.ts", "top.ts"]);
    const counts = shell.all("ui-list-item", { label: "d" }).flatMap((n) => n.children.map((c) => shell.textOf(shell.nodes.get(c) as Node)));
    expect(counts).toEqual(["2/2"]);
    expect(listed(shell)[0]).toMatchObject({ expanded: false, icon: "folder" });
    expect(listed(shell)[1]).toMatchObject({ expanded: true, icon: "folder-open" });
  });

  it("opens and closes a folder from its toggle and from Enter on it", async () => {
    const { shell } = await startScreen(files);
    await act(shell, shell.one("ui-tree"), "toggle", { key: "dir:unstaged:d", expanded: true });
    expect(labels(shell)).toEqual(["d", "x.ts", "y.ts", "e", "z.ts", "top.ts"]);
    await act(shell, shell.one("ui-tree"), "activate", { key: "dir:unstaged:d" });
    expect(labels(shell)).toEqual(["d", "e", "z.ts", "top.ts"]);
  });

  it("opens the folders above a file when it is shown, so its row is there", async () => {
    const { shell } = await startScreen([rowOf("d/x.ts", "reviewed"), rowOf("d/y.ts", "reviewed"), rowOf("z.ts")]);
    expect(labels(shell)).toEqual(["d", "z.ts"]);
    await act(shell, shell.one("ui-icon-button", { label: "Previous file" }), "press");
    expect(shown(shell)).toBe("d/y.ts");
    expect(labels(shell)).toEqual(["d", "x.ts", "y.ts", "z.ts"]);
    expect(shell.one("ui-tree").props.selected).toEqual(["file:unstaged:d/y.ts"]);
  });

  it("collapses and expands every folder from the options menu", async () => {
    const { shell } = await startScreen([rowOf("a/b/one.ts"), rowOf("a/c/two.ts"), rowOf("top.ts")]);
    await menuItem(shell, "List options", "Collapse all");
    expect(labels(shell)).toEqual(["a", "top.ts"]);
    await menuItem(shell, "List options", "Expand all");
    expect(labels(shell)).toEqual(["a", "b", "one.ts", "c", "two.ts", "top.ts"]);
  });
});

describe("the list's keys", () => {
  it("moves the selection with j and ArrowDown, k and ArrowUp, kept inside the list", async () => {
    const { shell } = await startScreen(FLAT);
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
    await press(shell, "k", keyOf("a.ts"));
    expect(selected()).toEqual([keyOf("a.ts")]);
    // Moving the selection does not open the file.
    expect(shown(shell)).toBe("a.ts");
  });

  it("moves from the selection when the key names no row", async () => {
    const { shell } = await startScreen(FLAT);
    await press(shell, "j");
    expect(shell.one("ui-tree").props.selected).toEqual([keyOf("b.ts")]);
  });

  it("opens the file with Enter, as the list's activate", async () => {
    const { shell, backend } = await startScreen(FLAT);
    await act(shell, shell.one("ui-tree"), "activate", { key: keyOf("c.ts") });
    expect(shown(shell)).toBe("c.ts");
    expect(fileCalls(backend).map((c) => c.path)).toEqual(["a.ts", "c.ts"]);
    // A key no row has does nothing.
    await act(shell, shell.one("ui-tree"), "activate", { key: keyOf("ghost.ts") });
    expect(shown(shell)).toBe("c.ts");
  });

  it("opens a file when it is clicked, but not when the keyboard only moves to it", async () => {
    const { shell } = await startScreen(FLAT);
    await act(shell, shell.one("ui-tree"), "select", { key: keyOf("b.ts"), via: "keyboard" });
    expect(shown(shell)).toBe("a.ts");
    await act(shell, shell.one("ui-tree"), "select", { key: keyOf("b.ts"), via: "click" });
    expect(shown(shell)).toBe("b.ts");
  });

  it("marks the file with v and shows the next one not viewed", async () => {
    const { shell, backend } = await startScreen(FLAT);
    await press(shell, "v", keyOf("a.ts"));
    expect(marks(backend).map((m) => [m.path, m.reviewed])).toEqual([["a.ts", true]]);
    expect(shown(shell)).toBe("b.ts");
    expect(texts(shell)).toContain("1 / 3 viewed");
    // v again on a viewed file takes the mark off and stays.
    await press(shell, "k", keyOf("b.ts"));
    await act(shell, shell.one("ui-tree"), "activate", { key: keyOf("a.ts") });
    await press(shell, "v");
    expect(marks(backend).at(-1)).toMatchObject({ path: "a.ts", reviewed: false });
    expect(shown(shell)).toBe("a.ts");
    expect(texts(shell)).toContain("0 / 3 viewed");
  });

  it("goes round the list with n to the next file not viewed, and stays when there is none", async () => {
    const { shell } = await startScreen([rowOf("a.ts"), rowOf("b.ts", "reviewed"), rowOf("c.ts")]);
    await press(shell, "n");
    expect(shown(shell)).toBe("c.ts");
    await press(shell, "n");
    expect(shown(shell)).toBe("a.ts");
    const only = await startScreen([rowOf("a.ts"), rowOf("b.ts", "reviewed")]);
    await press(only.shell, "n");
    expect(shown(only.shell)).toBe("a.ts");
  });

  it("walks only the files the filter shows with n", async () => {
    const { shell } = await startScreen([rowOf("a.ts"), rowOf("b.md"), rowOf("c.ts")]);
    await act(shell, shell.one("ui-text-field"), "input", { value: ".ts" });
    await press(shell, "n");
    expect(shown(shell)).toBe("c.ts");
  });

  it("shows the end message when the last file is marked with v", async () => {
    const { shell } = await startScreen([rowOf("a.ts"), rowOf("b.ts", "reviewed")]);
    await press(shell, "v");
    expect(shell.one("ui-empty").props.title).toBe("All 2 files viewed");
  });

  it("puts the focus in the filter field with /", async () => {
    const { shell } = await startScreen(FLAT);
    expect(shell.one("ui-text-field").props.autoFocus).toBeUndefined();
    await press(shell, "/");
    expect(shell.one("ui-text-field").props.autoFocus).toBe(true);
  });

  it("ignores a key with no action and a key held with Ctrl, Alt or ⌘", async () => {
    const { shell, backend } = await startScreen(FLAT);
    await press(shell, "x", keyOf("a.ts"));
    await press(shell, "Enter", keyOf("a.ts"));
    for (const mods of [{ ctrl: true }, { alt: true }, { meta: true }]) {
      await press(shell, "j", keyOf("a.ts"), mods);
      await press(shell, "v", keyOf("a.ts"), mods);
    }
    expect(shell.one("ui-tree").props.selected).toEqual([keyOf("a.ts")]);
    expect(marks(backend)).toEqual([]);
    expect(shown(shell)).toBe("a.ts");
  });

  it("asks the shell for the keys the list uses", async () => {
    const { shell } = await startScreen(FLAT);
    expect([...(shell.one("ui-tree").props.keys as string[])].sort()).toEqual(["/", "ArrowDown", "ArrowUp", "j", "k", "n", "v"]);
  });
});

describe("what a redraw keeps and follows", () => {
  const files = [rowOf("d/x.ts", "reviewed"), rowOf("d/y.ts", "reviewed"), rowOf("a.ts"), rowOf("b.ts"), rowOf("c.md")];

  it("keeps the tree node, so its focus stays, across a mark, a chip and a folder toggle", async () => {
    const { shell } = await startScreen(files);
    const id = shell.one("ui-tree").id;
    await press(shell, "v", keyOf("a.ts"));
    expect(shell.one("ui-tree").id).toBe(id);
    // The next key still reaches the list.
    await press(shell, "j", keyOf("b.ts"));
    expect(shell.one("ui-tree").id).toBe(id);
    await act(shell, chip(shell, "Unviewed"), "press");
    await act(shell, shell.one("ui-tree"), "toggle", { key: "dir:unstaged:d", expanded: true });
    expect(shell.one("ui-tree").id).toBe(id);
    expect(shell.all("ui-tree")).toHaveLength(1);
  });

  it("draws Previous and Next again when the filter changes the files the header steps through", async () => {
    const { shell } = await startScreen([rowOf("a.ts"), rowOf("b.md"), rowOf("c.ts")], { route: ["b.md"] });
    expect(shown(shell)).toBe("b.md");
    expect(shell.one("ui-icon-button", { label: "Next file" }).props.disabled).toBe(false);
    await act(shell, shell.one("ui-text-field"), "input", { value: ".md" });
    expect(shown(shell)).toBe("b.md");
    expect(shell.one("ui-icon-button", { label: "Next file" }).props.disabled).toBe(true);
    expect(shell.one("ui-icon-button", { label: "Previous file" }).props.disabled).toBe(true);
  });

  it("selects the file asked for when its folder was seeded closed as fully viewed", async () => {
    const { shell } = await startScreen([rowOf("d/x.ts", "reviewed"), rowOf("d/y.ts", "reviewed"), rowOf("z.ts")], { route: ["d", "x.ts"] });
    expect(shown(shell)).toBe("d/x.ts");
    expect(labels(shell)).toEqual(["d", "x.ts", "y.ts", "z.ts"]);
    expect(shell.one("ui-tree").props.selected).toEqual([keyOf("d/x.ts")]);
  });

  it("takes the row's id and state from the file read, and marks with that id", async () => {
    const { shell, backend } = await startScreen([rowOf("a.ts"), rowOf("b.ts")]);
    // The file was viewed since the review was opened, and its content changed.
    backend.reviewFiles.set("b.ts", { ...(backend.reviewFiles.get("b.ts") as Record<string, unknown>), review: "reviewed", id: "id-new" });
    await act(shell, shell.one("ui-tree"), "activate", { key: keyOf("b.ts") });
    expect(shell.one("ui-switch", { label: "Viewed" }).props.checked).toBe(true);
    expect(texts(shell)).toContain("1 / 2 viewed");
    await press(shell, "v");
    expect(marks(backend).at(-1)).toMatchObject({ path: "b.ts", reviewed: false, id: "id-new" });
  });
});

describe("a row's menu", () => {
  const files = [rowOf("a.ts"), rowOf("b.ts", "reviewed"), rowOf("gone.ts", "unreviewed", { letter: "D" })];

  async function menuOf(shell: FakeShell, path: string): Promise<void> {
    await act(shell, shell.one("ui-tree"), "contextmenu", { key: keyOf(path), x: 10, y: 20 });
  }

  it("marks a file as viewed from its menu and closes the menu", async () => {
    const { shell, backend } = await startScreen(files);
    await menuOf(shell, "a.ts");
    expect(shell.one("ui-menu").props).toMatchObject({ open: true, at: { x: 10, y: 20 } });
    await act(shell, shell.one("ui-menu-item", { label: "Mark as viewed" }), "select");
    expect(marks(backend).map((m) => [m.path, m.reviewed])).toEqual([["a.ts", true]]);
    expect(shell.all("ui-menu")).toEqual([]);
    expect(shown(shell)).toBe("a.ts");
  });

  it("takes the mark off a viewed file", async () => {
    const { shell, backend } = await startScreen(files);
    await menuOf(shell, "b.ts");
    await act(shell, shell.one("ui-menu-item", { label: "Mark as not viewed" }), "select");
    expect(marks(backend).map((m) => [m.path, m.reviewed])).toEqual([["b.ts", false]]);
  });

  it("offers to copy the path, and to open the file in the editor unless it is deleted", async () => {
    const { shell } = await startScreen(files);
    await menuOf(shell, "a.ts");
    expect(shell.one("ui-menu-item", { label: "Copy path" }).props.copyText).toBe("a.ts");
    expect(shell.one("ui-menu-item", { icon: "file-pen" }).props.disabled).toBe(false);
    await act(shell, shell.one("ui-menu-item", { icon: "file-pen" }), "select");
    expect(JSON.stringify(shell.sent("navigate"))).toContain("a.ts");
    await menuOf(shell, "gone.ts");
    expect(shell.one("ui-menu-item", { icon: "file-pen" }).props.disabled).toBe(true);
    await act(shell, shell.one("ui-menu-item", { label: "Copy path" }), "select");
    expect(shell.all("ui-menu")).toEqual([]);
  });

  it("closes without acting, and opens no menu for a folder or a key the list lacks", async () => {
    const { shell, backend } = await startScreen([rowOf("d/a.ts"), rowOf("b.ts")]);
    await act(shell, shell.one("ui-tree"), "contextmenu", { key: "dir:unstaged:d", x: 1, y: 1 });
    await act(shell, shell.one("ui-tree"), "contextmenu", { x: 1, y: 1 });
    expect(shell.all("ui-menu")).toEqual([]);
    await menuOf(shell, "b.ts");
    await act(shell, shell.one("ui-menu"), "close");
    expect(shell.all("ui-menu")).toEqual([]);
    expect(marks(backend)).toEqual([]);
  });
});

describe("the options kept for the plugin", () => {
  const files = [rowOf("src/big.ts", "reviewed", { added: 50 }), rowOf("src/small.ts", "unreviewed", { added: 1 }), rowOf("docs/x/y/new.md", "unreviewed", { letter: "A", added: 9 })];

  it("keeps the list mode and draws whole paths in the flat list", async () => {
    const { shell } = await startScreen(files);
    await menuItem(shell, "List options", "Flat list");
    expect(kept(shell)).toMatchObject({ list: "flat" });
    expect(labels(shell)).toEqual(["docs/x/y/new.md", "src/big.ts", "src/small.ts"]);
    await menuItem(shell, "List options", "Tree");
    expect(kept(shell)).toMatchObject({ list: "tree" });
    expect(labels(shell)).toContain("docs/x/y");
  });

  it("sorts by the most changed lines and by status", async () => {
    const { shell } = await startScreen(files, { kept: { list: "flat" } });
    await menuItem(shell, "List options", "Most changed lines");
    expect(kept(shell)).toMatchObject({ sort: "changes" });
    expect(labels(shell)).toEqual(["src/big.ts", "docs/x/y/new.md", "src/small.ts"]);
    await menuItem(shell, "List options", "Status");
    expect(labels(shell)).toEqual(["docs/x/y/new.md", "src/big.ts", "src/small.ts"]);
    await menuItem(shell, "List options", "Path");
    expect(kept(shell)).toMatchObject({ sort: "path" });
  });

  it("puts viewed files at the end, hides them, and puts them back in place", async () => {
    const { shell } = await startScreen(files, { kept: { list: "flat" } });
    await menuItem(shell, "List options", "At the end");
    expect(labels(shell)).toEqual(["docs/x/y/new.md", "src/small.ts", "src/big.ts"]);
    await menuItem(shell, "List options", "Hidden");
    expect(kept(shell)).toMatchObject({ viewed: "hidden" });
    expect(labels(shell)).toEqual(["docs/x/y/new.md", "src/small.ts"]);
    await menuItem(shell, "List options", "In place");
    expect(labels(shell)).toHaveLength(3);
  });

  it("turns compact folders off and on", async () => {
    const { shell } = await startScreen(files);
    expect(labels(shell)).toContain("docs/x/y");
    await menuItem(shell, "List options", "Compact folders");
    expect(kept(shell)).toMatchObject({ compact: false });
    expect(labels(shell)).toEqual(expect.arrayContaining(["docs", "x", "y"]));
    await menuItem(shell, "List options", "Compact folders");
    expect(kept(shell)).toMatchObject({ compact: true });
  });

  it("checks the options in the menu that are on", async () => {
    const { shell } = await startScreen(files, { kept: { list: "flat", sort: "status", viewed: "end", compact: false } });
    await act(shell, shell.one("ui-icon-button", { label: "List options" }), "press");
    const on = shell.all("ui-menu-item", { checked: true }).map((n) => n.props.label);
    expect(on).toEqual(["Flat list", "Status", "At the end"]);
  });

  it("draws the list as it was kept, and the defaults for a kept value that is not valid", async () => {
    const flat = await startScreen(files, { kept: { list: "flat", viewed: "end", layout: "inline" } });
    expect(labels(flat.shell)).toEqual(["docs/x/y/new.md", "src/small.ts", "src/big.ts"]);
    expect(flat.shell.one("ui-segmented").props.value).toBe("inline");
    const bad = await startScreen(files, { kept: { list: 3, sort: "nope", viewed: null, compact: "x", layout: "wide" } });
    expect(labels(bad.shell)).toContain("docs/x/y");
    expect(bad.shell.one("ui-segmented").props.value).toBe("inline");
    const junk = await startScreen(files, { kept: "nonsense" });
    expect(labels(junk.shell)).toContain("docs/x/y");
  });

  it("keeps the layout the person picks, in the diff and across views", async () => {
    const { shell } = await startScreen(files);
    expect(shell.one("ui-diff").props.layout).toBe("inline");
    await act(shell, shell.one("ui-segmented"), "change", { value: "split" });
    expect(kept(shell)).toMatchObject({ layout: "split" });
    expect(shell.one("ui-diff").props.layout).toBe("split");
    await act(shell, shell.one("ui-segmented"), "change", { value: "inline" });
    expect(kept(shell)).toMatchObject({ layout: "inline" });
    expect(shell.one("ui-diff").props.layout).toBe("inline");
  });

  it("draws the diff in the layout shown, at any width, on the first draw and on each file opened", async () => {
    for (const size of ["compact", "wide"]) {
      const unified = await startScreen(files, { size });
      expect(unified.shell.one("ui-segmented").props.value).toBe("inline");
      expect(unified.shell.one("ui-diff").props.layout).toBe("inline");
      const split = await startScreen(files, { size, kept: { layout: "split" } });
      expect(split.shell.one("ui-segmented").props.value).toBe("split");
      expect(split.shell.one("ui-diff").props.layout).toBe("split");
      const first = shown(split.shell);
      await act(split.shell, split.shell.one("ui-tree"), "activate", { key: keyOf("src/small.ts") });
      expect(shown(split.shell)).not.toBe(first);
      expect(split.shell.one("ui-diff").props.layout).toBe("split");
    }
  });

  it("puts the tree and the diff side by side from regular width, stacked when compact, with the bar under the summary", async () => {
    const wide = await startScreen(files, { size: "wide" });
    expect(wide.shell.one("ui-splitter").props.direction).toBe("row");
    expect(wide.shell.one("ui-progress").props).toMatchObject({ value: 1, max: 3 });
    const narrow = await startScreen(files, { size: "compact" });
    expect(narrow.shell.one("ui-splitter").props.direction).toBe("column");
  });

  it("keeps Hide whitespace and reads the file again ignoring whitespace", async () => {
    const { shell, backend } = await startScreen(files);
    await act(shell, shell.one("ui-switch", { label: "Hide whitespace" }), "change", { checked: true });
    expect(kept(shell)).toMatchObject({ hideWhitespace: true });
    expect(fileCalls(backend).at(-1)).toMatchObject({ whitespace: "ignore-all" });
    await act(shell, shell.one("ui-switch", { label: "Hide whitespace" }), "change", { checked: false });
    expect(kept(shell)).toMatchObject({ hideWhitespace: false });
    expect(fileCalls(backend).at(-1)).toMatchObject({ whitespace: "all" });
  });

  it("keeps a Hide whitespace turned off as a choice, so the setting no longer applies after a reopening", async () => {
    const { shell } = await startScreen(files);
    await act(shell, shell.one("ui-switch", { label: "Hide whitespace" }), "change", { checked: false });
    expect(kept(shell)).toMatchObject({ hideWhitespace: false, whitespaceChosen: true });
    const again = await startScreen(files, { kept: kept(shell) });
    expect(fileCalls(again.backend)[0]).toMatchObject({ whitespace: "all" });
    const untouched = await startScreen(files, { kept: { hideWhitespace: false } });
    expect(fileCalls(untouched.backend)[0]?.whitespace).toBeUndefined();
  });

  it("turns the switch off and keeps the option when Show all is pressed on a file with no change under it", async () => {
    const { shell, backend } = await startScreen(files, { kept: { hideWhitespace: true } });
    const noChange = (on: boolean): void => {
      for (const [path, read] of backend.reviewFiles) backend.reviewFiles.set(path, { ...(read as Record<string, unknown>), noChange: on });
    };
    noChange(true);
    await act(shell, shell.one("ui-switch", { label: "Hide whitespace" }), "change", { checked: true });
    noChange(false);
    await act(shell, shell.byText("ui-button", "Show all"), "press");
    expect(shell.one("ui-switch", { label: "Hide whitespace" }).props.checked).toBe(false);
    expect(kept(shell)).toMatchObject({ hideWhitespace: false, whitespaceChosen: true });
    expect(fileCalls(backend).at(-1)).toMatchObject({ whitespace: "all" });
  });

  it("reads the first file with whitespace hidden when that was kept", async () => {
    const { shell, backend } = await startScreen(files, { kept: { hideWhitespace: true } });
    expect(fileCalls(backend)[0]).toMatchObject({ whitespace: "ignore-all" });
    expect(shell.one("ui-switch", { label: "Hide whitespace" }).props.checked).toBe(true);
  });

  it("still works when the options cannot be kept", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    try {
      const { shell } = await startScreen(files);
      shell.state.set = () => { throw new Error("no store"); };
      await menuItem(shell, "List options", "Flat list");
      // The list follows the choice though it was not kept.
      expect(labels(shell)).toHaveLength(3);
      expect(warn).toHaveBeenCalledWith("git: review options not kept", expect.any(Error));
    } finally {
      warn.mockRestore();
    }
  });
});
