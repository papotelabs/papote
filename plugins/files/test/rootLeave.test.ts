// Another root asked for while the save of the file shown is waited for (views/rootSwitch.ts,
// tab.ts): the roots are swapped only once the editor of the root left has gone, whatever is asked
// meanwhile. A file the address names then is a file of the new root, and a mode asked for does
// not keep the old root's file on screen. Run in the tab view (saveHarness.ts).

import { afterEach, describe, expect, it } from "vitest";
import { AFTER_DELAY, commands, dot, ended, init, keys, on, open, settled, shell, shownDoc, start, typed } from "./saveHarness.ts";

afterEach(ended);

/** The address shows the root `worktree`. */
async function view(worktree: string | null): Promise<void> {
  shell.post(init(worktree));
  for (let i = 0; i < 3; i += 1) await settled();
}

describe("another root while the save of the file shown is waited for", () => {
  it("a file the address names meanwhile opens at the new root, after the old root's editor has gone with its edits kept", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await view("fix-x");
    expect(commands("save.run")).toEqual([a.id]);
    await open("b.txt");
    expect(shownDoc()).toEqual(["a.txt"]);
    expect(keys()).toEqual(["a.txt"]);
    // The save is refused: a.txt keeps its edits, which belong to the root left.
    await on(a, "conflict", { theirs: "v9" });
    await settled();
    expect(commands("doc.close")).toEqual([]);
    expect(shownDoc()).toEqual(["wt:fix-x:b.txt"]);
    expect(keys()).toEqual(["b.txt"]);
    await view(null);
    expect(keys()).toContain("a.txt");
    expect(dot("a.txt")).toBe(true);
  });

  it("Rendered asked for meanwhile does not keep the old root's file on screen", async () => {
    await start(AFTER_DELAY);
    const md = await typed("README.md");
    await view("fix-x");
    await on(shell.find("ui-segmented"), "change", { value: "rendered" });
    await on(md, "saved", { version: "v2", rev: 1 });
    for (let i = 0; i < 3; i += 1) await settled();
    // The new root shows its own README.md, in its own tab.
    expect(keys()).toEqual(["README.md"]);
    expect(commands("doc.close")).toEqual([md.id]);
    expect(shell.calls.some((c) => c.args.folder === "fix-x" && c.args.path === "README.md")).toBe(true);
  });
});
