// Every wait for a save ends, and none ends early (views/paneSave.ts, autoSave.ts, openFiles.ts).
// The editor may end a save with no `saved`, `conflict` or `error` (the disk's change was merged
// and the buffer is then clean, the file turned read-only): the save is given up after
// `SAVE_END_MS`, so closing a tab goes on and the file is saved by itself again. A save asked
// while another runs is waited for too, by each one that waits; closing keeps the editor while it
// waits, and acts on the file shown though another tab is picked; focus leaving the editor while a
// save runs still saves what was typed since. Run in the tab view (saveHarness.ts).

import { KEPT_TYPED_MS } from "@papote/plugin/view";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FLUSH_WAIT_MS, SAVE_END_MS } from "../views/paneSave.ts";
import { AFTER_DELAY, OFF, asking, bodyOf, commands, dot, ended, keys, on, open, press, s, settled, shell, shownDoc, start, strip, typed } from "./saveHarness.ts";

afterEach(ended);

const ON_BLUR = { autoSave: "onFocusChange", autoSaveDelayMs: 1000 };

/** `ms` go by. */
async function pass(ms: number): Promise<void> {
  await vi.advanceTimersByTimeAsync(ms);
  await settled();
}

describe("a save that ends with no word", () => {
  it("closing the tab: it closes once the save is given up, when the buffer is clean", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await on(strip(), "close", { key: "a.txt" });
    expect(commands("save.run")).toEqual([a.id]);
    // Not the save's end: `dirty: false` comes too while a write still runs (the edits undone).
    await on(a, "dirty", { dirty: false, rev: 2 });
    await pass(SAVE_END_MS / 2);
    expect(keys()).toEqual(["a.txt"]);
    await pass(SAVE_END_MS / 2);
    expect(asking()).toBe(false);
    expect(keys()).toEqual([]);
  });

  it("closing the tab: it asks once the save is given up, when edits are still unsaved", async () => {
    await start(AFTER_DELAY);
    await typed();
    await on(strip(), "close", { key: "a.txt" });
    await pass(SAVE_END_MS - 1000);
    expect(asking()).toBe(false);
    await pass(1000);
    expect(asking()).toBe(true);
    expect(dot("a.txt")).toBe(true);
  });

  it("closing with Save: the tab closes once that save is given up, when the buffer is clean", async () => {
    await start(OFF);
    const a = await typed();
    await on(strip(), "close", { key: "a.txt" });
    await press(s.t("closeSave"));
    expect(commands("save.run")).toEqual([a.id]);
    await on(a, "dirty", { dirty: false, rev: 2 });
    await pass(SAVE_END_MS);
    expect(keys()).toEqual([]);
  });

  it("the file is saved by itself again once the save is given up", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await pass(1000);
    expect(commands("save.run")).toEqual([a.id]);
    await on(a, "change", { rev: 2, lines: 3 });
    await pass(SAVE_END_MS - 2000);
    expect(commands("save.run")).toEqual([a.id]);
    await pass(3000);
    expect(commands("save.run")).toEqual([a.id, a.id]);
    await on(a, "dirty", { dirty: false, rev: 2 });
    await on(a, "saved", { version: "v2", rev: 2 });
    expect(dot("a.txt")).toBe(false);
  });

  it("a `saved` that comes after all takes the mark off, and Save in the question then just closes", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await on(strip(), "close", { key: "a.txt" });
    await pass(SAVE_END_MS);
    expect(asking()).toBe(true);
    await on(a, "dirty", { dirty: false, rev: 1 });
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(dot("a.txt")).toBe(false);
    await press(s.t("closeSave"));
    expect(commands("save.run")).toEqual([a.id]);
    expect(keys()).toEqual([]);
  });

  it("the time of a save that ended is not counted against the next one", async () => {
    await start(OFF);
    const a = await typed();
    await on(a, "save", { rev: 1 });
    await on(a, "change", { rev: 2, lines: 3 });
    await pass(SAVE_END_MS - 5000);
    await on(a, "saved", { version: "v2", rev: 1 });
    await on(a, "save", { rev: 2 });
    await on(strip(), "close", { key: "a.txt" });
    await pass(10_000);
    expect(asking()).toBe(false);
    expect(keys()).toEqual(["a.txt"]);
    await pass(SAVE_END_MS - 10_000);
    expect(asking()).toBe(true);
  });

  it("the pane leaving the file leaves no wait behind", async () => {
    await start(OFF);
    const a = await typed();
    // The kept state's writes waiting for their pause (views/kept.ts) go first: they are no save's wait.
    await pass(KEPT_TYPED_MS);
    const idle = vi.getTimerCount();
    await on(a, "save", { rev: 1 });
    expect(vi.getTimerCount()).toBe(idle + 1);
    await open("b.txt");
    await pass(FLUSH_WAIT_MS);
    expect(shownDoc()).toEqual(["b.txt"]);
    expect(vi.getTimerCount()).toBe(idle);
    await pass(SAVE_END_MS);
    expect(dot("a.txt")).toBe(true);
  });
});

describe("a save asked while another runs (Ctrl S twice)", () => {
  /** Ctrl S, an edit, Ctrl S again, then the tab is closed: the editor saves once more after the save running. */
  async function twice(): Promise<Awaited<ReturnType<typeof typed>>> {
    await start(OFF);
    const a = await typed();
    await on(a, "save", { rev: 1 });
    await on(a, "change", { rev: 2, lines: 3 });
    await on(a, "save", { rev: 2 });
    await on(strip(), "close", { key: "a.txt" });
    return a;
  }

  it("closing the tab waits for both: the first `saved` is the older text's", async () => {
    const a = await twice();
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(asking()).toBe(false);
    expect(keys()).toEqual(["a.txt"]);
    await on(a, "dirty", { dirty: false, rev: 2 });
    await on(a, "saved", { version: "v3", rev: 2 });
    expect(asking()).toBe(false);
    expect(keys()).toEqual([]);
  });

  it("a first save that leaves the buffer clean is the end: the editor saves nothing more", async () => {
    const a = await twice();
    await on(a, "dirty", { dirty: false, rev: 2 });
    await on(a, "saved", { version: "v2", rev: 2 });
    expect(keys()).toEqual([]);
  });

  it("a first save that fails is the end: the editor does not run the second", async () => {
    const a = await twice();
    await on(a, "error", { code: "save-failed", message: "the disk is full" });
    expect(asking()).toBe(true);
  });
});

describe("two waits for the same save", () => {
  it("closing the tab while Rendered waits: both wait for the save of the newer edits, and nothing is asked while it is written", async () => {
    await start(AFTER_DELAY);
    const md = await typed("README.md");
    await pass(1000);
    await on(md, "change", { rev: 2, lines: 3 });
    await on(shell.find("ui-segmented"), "change", { value: "rendered" });
    await on(strip(), "close", { key: "README.md" });
    await on(md, "saved", { version: "v2", rev: 1 });
    expect(commands("save.run")).toEqual([md.id, md.id]);
    expect(asking("README.md")).toBe(false);
    expect(keys()).toEqual(["README.md"]);
    await on(md, "dirty", { dirty: false, rev: 2 });
    await on(md, "saved", { version: "v3", rev: 2 });
    expect(asking("README.md")).toBe(false);
    expect(keys()).toEqual([]);
  });

  it.each([["Rendered asked for first", true], ["Rendered asked for while closing waits", false]])("closing the tab, a save slower than the going's cap, %s: the file stays in Text and nothing is asked while it is written", async (_, first) => {
    await start(AFTER_DELAY);
    const md = await typed("README.md");
    if (first) await on(shell.find("ui-segmented"), "change", { value: "rendered" });
    await on(strip(), "close", { key: "README.md" });
    if (!first) await on(shell.find("ui-segmented"), "change", { value: "rendered" });
    expect(commands("save.run")).toEqual([md.id]);
    await pass(FLUSH_WAIT_MS);
    expect(asking("README.md")).toBe(false);
    expect(shownDoc()).toEqual(["README.md"]);
    await on(md, "saved", { version: "v2", rev: 1 });
    expect(asking("README.md")).toBe(false);
    expect(keys()).toEqual([]);
  });

  it("another file asked for while closing asks: the save held is not waited for", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await on(strip(), "close", { key: "a.txt" });
    await on(a, "error", { code: "save-failed", message: "the disk is full" });
    await on(a, "change", { rev: 2, lines: 3 });
    expect(asking()).toBe(true);
    await open("b.txt");
    expect(shownDoc()).toEqual(["b.txt"]);
    expect(commands("save.run")).toEqual([a.id]);
    expect(dot("a.txt")).toBe(true);
  });
});

describe("closing the tab of the file shown while another tab is picked already", () => {
  /** a.txt, shown, is being saved (Ctrl S) when b.txt's tab is picked: the strip names b.txt, the pane still shows a.txt. */
  async function picked(): Promise<Awaited<ReturnType<typeof typed>>> {
    await start(OFF);
    await open("b.txt");
    const a = await typed("a.txt");
    await on(a, "save", { rev: 1 });
    await on(strip(), "select", { key: "b.txt" });
    expect(shownDoc()).toEqual(["a.txt"]);
    return a;
  }

  it("closes it once its save is on disk, and shows the tab picked", async () => {
    const a = await picked();
    await on(strip(), "close", { key: "a.txt" });
    await on(a, "dirty", { dirty: false, rev: 1 });
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(asking()).toBe(false);
    expect(keys()).toEqual(["b.txt"]);
    expect(shownDoc()).toEqual(["b.txt"]);
  });

  it("asks about it in its own editor when its save is refused: the tab picked is not shown meanwhile", async () => {
    const a = await picked();
    const closed = commands("doc.close");
    await on(strip(), "close", { key: "a.txt" });
    await on(a, "conflict", { theirs: "v9" });
    expect(asking()).toBe(true);
    expect(shownDoc()).toEqual(["a.txt"]);
    await press(s.t("closeDiscard"));
    expect(commands("doc.close")).toEqual([...closed, a.id]);
    expect(keys()).toEqual(["b.txt"]);
    expect(shownDoc()).toEqual(["b.txt"]);
  });
});

describe("focus leaving the editor while a save runs (auto save on focus change)", () => {
  it("the edits typed since are saved once it ended", async () => {
    await start(ON_BLUR);
    const a = await typed();
    await on(bodyOf(a), "blur", {});
    expect(commands("save.run")).toEqual([a.id]);
    await on(a, "change", { rev: 2, lines: 3 });
    await on(bodyOf(a), "blur", {});
    await on(a, "saved", { version: "v2", rev: 1 });
    await pass(1000);
    expect(commands("save.run")).toEqual([a.id, a.id]);
    await on(a, "dirty", { dirty: false, rev: 2 });
    await on(a, "saved", { version: "v3", rev: 2 });
    await pass(3000);
    expect(commands("save.run")).toEqual([a.id, a.id]);
    expect(dot("a.txt")).toBe(false);
  });

  it("another file asked for before then: they are saved first", async () => {
    await start(ON_BLUR);
    const a = await typed();
    await on(bodyOf(a), "blur", {});
    await on(a, "change", { rev: 2, lines: 3 });
    await on(bodyOf(a), "blur", {});
    await open("b.txt");
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(commands("save.run")).toEqual([a.id, a.id]);
    expect(shownDoc()).toEqual(["a.txt"]);
    await on(a, "dirty", { dirty: false, rev: 2 });
    await on(a, "saved", { version: "v3", rev: 2 });
    expect(shownDoc()).toEqual(["b.txt"]);
    expect(commands("doc.close")).toEqual([a.id]);
  });
});
