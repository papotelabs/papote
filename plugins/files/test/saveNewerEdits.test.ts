// A save that ends while the buffer holds newer edits (views/editorEvents.ts, paneSave.ts): the
// person typed while the save ran, so what was saved is an older revision. The editor then says
// `saved` with no `dirty: false` (the buffer was unsaved already, and still is): the unsaved mark
// stays, the newer edits are saved in their turn before the editor goes, and a document that
// still has some is never closed without a question. Run in the tab view (saveHarness.ts).

import { afterEach, describe, expect, it, vi } from "vitest";
import { AFTER_DELAY, OFF, asking, commands, dot, editor, ended, init, keys, on, open, press, s, settled, shell, shownDoc, start, strip, typed } from "./saveHarness.ts";

afterEach(ended);

type Node = Awaited<ReturnType<typeof typed>>;

/** The delayed save of revision 1 runs, and the person types revision 2 before it ends. */
async function typedWhileSaving(path = "a.txt"): Promise<Node> {
  const node = await typed(path);
  await vi.advanceTimersByTimeAsync(1000);
  await settled();
  expect(commands("save.run")).toEqual([node.id]);
  await on(node, "change", { rev: 2, lines: 3 });
  return node;
}

describe("edits typed while a save runs", () => {
  it("keep the unsaved mark when the older revision is saved, and are saved after the delay", async () => {
    await start(AFTER_DELAY);
    const a = await typedWhileSaving();
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(dot("a.txt")).toBe(true);
    expect(commands("save.run")).toEqual([a.id]);
    await vi.advanceTimersByTimeAsync(1000);
    await settled();
    expect(commands("save.run")).toEqual([a.id, a.id]);
    await on(a, "saved", { version: "v3", rev: 2 });
    expect(dot("a.txt")).toBe(false);
  });

  it("another file: they are saved too before the editor goes, and its document is closed only then", async () => {
    await start(AFTER_DELAY);
    const a = await typedWhileSaving();
    await open("b.txt");
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(shownDoc()).toEqual(["a.txt"]);
    expect(commands("save.run")).toEqual([a.id, a.id]);
    expect(commands("doc.close")).toEqual([]);
    await on(a, "saved", { version: "v3", rev: 2 });
    expect(shownDoc()).toEqual(["b.txt"]);
    expect(dot("a.txt")).toBe(false);
    expect(commands("doc.close")).toEqual([a.id]);
  });

  it("another file: typed while the save the going itself started runs, they are saved in their turn too", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await open("b.txt");
    expect(commands("save.run")).toEqual([a.id]);
    await on(a, "change", { rev: 2, lines: 3 });
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(commands("save.run")).toEqual([a.id, a.id]);
    expect(shownDoc()).toEqual(["a.txt"]);
    await on(a, "saved", { version: "v3", rev: 2 });
    expect(shownDoc()).toEqual(["b.txt"]);
    expect(commands("doc.close")).toEqual([a.id]);
  });

  it("another file: when their own save is refused they stay in the buffer, with their mark", async () => {
    await start(AFTER_DELAY);
    const a = await typedWhileSaving();
    await open("b.txt");
    await on(a, "saved", { version: "v2", rev: 1 });
    await on(a, "conflict", { theirs: "v9" });
    expect(shownDoc()).toEqual(["b.txt"]);
    expect(dot("a.txt")).toBe(true);
    expect(commands("doc.close")).toEqual([]);
  });

  it("Rendered: the document is drawn once they are saved too", async () => {
    await start(AFTER_DELAY);
    const md = await typedWhileSaving("README.md");
    await on(shell.find("ui-segmented"), "change", { value: "rendered" });
    await on(md, "saved", { version: "v2", rev: 1 });
    expect(commands("save.run")).toEqual([md.id, md.id]);
    expect(shell.all("ui-markdown")).toEqual([]);
    await on(md, "saved", { version: "v3", rev: 2 });
    expect(shell.all("ui-code-editor")).toEqual([]);
    expect(shell.all("ui-markdown").length).toBe(1);
    expect(shell.all("ui-text").some((n) => shell.text(n) === s.t("renderedUnsaved"))).toBe(false);
  });

  it("closing the tab: it closes without asking once they are saved too", async () => {
    await start(AFTER_DELAY);
    const a = await typedWhileSaving();
    await on(strip(), "close", { key: "a.txt" });
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(keys()).toEqual(["a.txt"]);
    expect(asking()).toBe(false);
    expect(commands("save.run")).toEqual([a.id, a.id]);
    await on(a, "saved", { version: "v3", rev: 2 });
    expect(keys()).toEqual([]);
    expect(asking()).toBe(false);
  });

  it("closing the tab without auto save: Ctrl S saved the older revision, so closing asks, and nothing is dropped", async () => {
    await start(OFF);
    const a = await typed();
    await on(a, "save", { rev: 1 });
    await on(a, "change", { rev: 2, lines: 3 });
    await on(strip(), "close", { key: "a.txt" });
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(asking()).toBe(true);
    expect(dot("a.txt")).toBe(true);
    expect(commands("doc.close")).toEqual([]);
    expect(commands("save.run")).toEqual([a.id]);
  });

  it("closing the tab with Save: typed while that save runs, the tab stays open with them", async () => {
    await start(OFF);
    const a = await typed();
    await on(strip(), "close", { key: "a.txt" });
    await press(s.t("closeSave"));
    expect(commands("save.run")).toEqual([a.id]);
    await on(a, "change", { rev: 2, lines: 3 });
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(keys()).toEqual(["a.txt"]);
    expect(dot("a.txt")).toBe(true);
    expect(shownDoc()).toEqual(["a.txt"]);
    expect(commands("doc.close")).toEqual([]);
  });

  it("another root: they are saved at the root left before the root changes", async () => {
    await start(AFTER_DELAY);
    const a = await typedWhileSaving();
    shell.post(init("fix-x"));
    await settled();
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(commands("save.run")).toEqual([a.id, a.id]);
    expect(shell.calls.some((c) => c.args.folder === "fix-x")).toBe(false);
    await on(a, "saved", { version: "v3", rev: 2 });
    await settled();
    expect(shell.calls.some((c) => c.args.folder === "fix-x")).toBe(true);
    expect(commands("doc.close")).toEqual([a.id]);
  });
});

describe("a save whose chain changed the text", () => {
  it("ends clean: the editor says so before `saved`, and the transform's own change saves nothing more", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await vi.advanceTimersByTimeAsync(1000);
    await settled();
    // The transform is revision 2 of the buffer, which is then the text on disk.
    await on(a, "dirty", { dirty: false, rev: 2 });
    await on(a, "saved", { version: "v2", rev: 1 });
    await on(a, "change", { rev: 2, lines: 3 });
    expect(dot("a.txt")).toBe(false);
    await vi.advanceTimersByTimeAsync(2000);
    await settled();
    expect(commands("save.run")).toEqual([a.id]);
    await open("b.txt");
    expect(shownDoc()).toEqual(["b.txt"]);
    expect(commands("doc.close")).toEqual([a.id]);
    expect(editor().props.doc).toBe("b.txt");
  });
});
