// Saving and closing act on the file they name, and say only what is true (views/openFiles.ts,
// paneSave.ts): a tab picked while the pane still waits for the save of the file shown is not that
// file yet, and closing asks nothing while a write still runs, nor lets one start while it asks:
// "Don't save" then drops edits that no write can still put on disk. Run in the tab view
// (saveHarness.ts).

import { afterEach, describe, expect, it, vi } from "vitest";
import { FLUSH_WAIT_MS } from "../views/paneSave.ts";
import { AFTER_DELAY, OFF, asking, bodyOf, commands, dot, editor, ended, keys, menu, on, press, s, settled, shownDoc, start, strip, typed } from "./saveHarness.ts";

afterEach(ended);

type Node = Awaited<ReturnType<typeof typed>>;

describe("a tab picked while the pane still waits for the save of the file shown", () => {
  /** b.txt has unsaved edits; a.txt, shown, is being saved (Ctrl S) when b.txt's tab is picked. */
  async function picked(): Promise<Node> {
    await start(OFF);
    await typed("b.txt");
    const a = await typed("a.txt");
    await on(a, "save", { rev: 1 });
    await on(strip(), "select", { key: "b.txt" });
    expect(shownDoc()).toEqual(["a.txt"]);
    expect(commands("save.run")).toEqual([a.id]);
    return a;
  }

  it("Save on that tab saves its file, once it is shown, not the file still shown", async () => {
    const a = await picked();
    await menu("tab-save", "b.txt");
    expect(commands("save.run")).toEqual([a.id]);
    await on(a, "saved", { version: "v2", rev: 1 });
    const b = editor();
    expect(b.props.doc).toBe("b.txt");
    expect(commands("save.run")).toEqual([a.id, b.id]);
  });

  it("closing that tab asks about its own edits, though the file shown was saved", async () => {
    const a = await picked();
    await on(strip(), "close", { key: "b.txt" });
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(asking("b.txt")).toBe(true);
    expect(keys()).toEqual(["b.txt", "a.txt"]);
    expect(dot("b.txt")).toBe(true);
  });

  it("Don't save then drops that tab's edits, never those of the file that was shown", async () => {
    const a = await picked();
    await on(strip(), "close", { key: "b.txt" });
    await on(a, "conflict", { theirs: "v9" });
    const b = editor();
    expect(b.props.doc).toBe("b.txt");
    await press(s.t("closeDiscard"), "b.txt");
    expect(commands("doc.close")).toEqual([b.id]);
    expect(keys()).toEqual(["a.txt"]);
    expect(dot("a.txt")).toBe(true);
  });

  it("Close the others asks about that tab's edits too", async () => {
    const a = await picked();
    await menu("tab-close-others", "a.txt");
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(asking("b.txt")).toBe(true);
    expect(commands("doc.close")).toEqual([a.id]);
  });
});

describe("closing a tab whose save still runs", () => {
  it("asks nothing while the write runs, well past the going's cap, and closes once it is on disk", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await on(strip(), "close", { key: "a.txt" });
    expect(commands("save.run")).toEqual([a.id]);
    await vi.advanceTimersByTimeAsync(FLUSH_WAIT_MS * 3);
    await settled();
    expect(asking()).toBe(false);
    expect(keys()).toEqual(["a.txt"]);
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(asking()).toBe(false);
    expect(keys()).toEqual([]);
  });

  it("asks once the write failed, however late", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await on(strip(), "close", { key: "a.txt" });
    await vi.advanceTimersByTimeAsync(FLUSH_WAIT_MS * 3);
    await settled();
    expect(asking()).toBe(false);
    await on(a, "error", { code: "save-failed", message: "the plugin did not answer" });
    expect(asking()).toBe(true);
    expect(dot("a.txt")).toBe(true);
  });

});

describe("while closing asks about unsaved edits", () => {
  it("focus leaving the editor saves nothing (auto save on focus change), so Don't save is true", async () => {
    await start({ autoSave: "onFocusChange", autoSaveDelayMs: 1000 });
    const a = await typed();
    await on(strip(), "close", { key: "a.txt" });
    expect(asking()).toBe(true);
    await on(bodyOf(a), "blur", {});
    expect(commands("save.run")).toEqual([]);
    await press(s.t("closeDiscard"));
    expect(commands("save.run")).toEqual([]);
    expect(commands("doc.close")).toEqual([a.id]);
    expect(keys()).toEqual([]);
  });

  it("a delayed save that waits is held, and runs after Cancel", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await on(strip(), "close", { key: "a.txt" });
    // The save fails, and the editor then tells of what was typed while it ran: its delayed save waits.
    await on(a, "error", { code: "save-failed", message: "the disk is full" });
    await on(a, "change", { rev: 2, lines: 3 });
    expect(asking()).toBe(true);
    await vi.advanceTimersByTimeAsync(3000);
    await settled();
    expect(commands("save.run")).toEqual([a.id]);
    await press(s.t("cancel"));
    await vi.advanceTimersByTimeAsync(1000);
    await settled();
    expect(commands("save.run")).toEqual([a.id, a.id]);
    expect(keys()).toEqual(["a.txt"]);
  });
});
