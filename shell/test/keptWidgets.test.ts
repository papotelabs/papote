// @vitest-environment jsdom
// What the shell keeps of the widgets it draws for plugin views (editor/keptWidget.ts and the
// stores built on it): the kept id (nothing in a conversation's card), the diff's side a with the
// hunks settled by Use b, the editor's find bar, the log's choices and follow, the terminal's zoom
// and find bar. A "reload" drops the kept cells' memory; the storage stays.

import { Text } from "@codemirror/state";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createRoot } from "solid-js";
import { createStore } from "solid-js/store";
import { resetKeptMemory } from "../src/state/keptCells";
import { keptIdOf, shortHash } from "../src/editor/keptWidget";
import { keepSettledA, SETTLED_PER_DOC, settledSideA } from "../src/editor/diffSettled";
import { keepFind, readFind, seedFind } from "../src/editor/keptFind";
import { createFindModel } from "../src/editor/find";
import { EditorDocument } from "../src/editor/document";
import { keepLog, readLog, seedLog } from "../src/log/keptLog";
import { LogStore } from "../src/log/store";
import { keepFontSize, keepTerminalFind, keptFontSize, keptTerminalFind, readTerminalFind } from "../src/terminal/keptTerminal";
import { createTerminalFind } from "../src/terminal/find";

vi.mock("../src/state/serverStorage", () => ({ serverKeyPrefix: (name: string) => `papote.${name}.` }));

const reload = () => { resetKeptMemory(); };

beforeEach(() => {
  localStorage.clear();
  resetKeptMemory();
});
afterEach(() => {
  vi.useRealTimers();
});

describe("keptIdOf", () => {
  const owner = { workspace: "w", plugin: "files", view: "shell.tab:main" };
  it("names the workspace, the plugin and the view's name", () => {
    expect(keptIdOf(owner, "doc-1")).toBe("w/files/doc-1");
  });
  it("keeps nothing in a conversation's card, nor for a missing or too long name", () => {
    expect(keptIdOf({ ...owner, view: "conversation.card:x" }, "doc")).toBeNull();
    expect(keptIdOf({ ...owner, workspace: "" }, "doc")).toBeNull();
    expect(keptIdOf(owner, "")).toBeNull();
    expect(keptIdOf(owner, "x".repeat(513))).toBeNull();
  });
  it("hashes a text to 8 stable hex digits", () => {
    expect(shortHash("abc")).toBe(shortHash("abc"));
    expect(shortHash("abc")).not.toBe(shortHash("abd"));
    expect(shortHash("")).toMatch(/^[0-9a-f]{8}$/);
  });
});

describe("the diff's settled side a", () => {
  const text = (s: string) => Text.of(s.split("\n"));
  const docOf = () => new EditorDocument("k", "a.ts", "files.editor", () => Promise.resolve(null));
  it("draws a's copy again while a and b's load are the same", () => {
    const b = docOf();
    const a = text("one\ntwo");
    const settled = text("one\nTWO");
    keepSettledA(b, "side", a, settled);
    expect(settledSideA(b, "side", text("one\ntwo"))).toBe(settled);
    // Another side a, a's text changed, b loaded again: the copy is made afresh.
    expect(settledSideA(b, "other", a)).toBe(a);
    const changed = text("one\nthree");
    expect(settledSideA(b, "side", changed)).toBe(changed);
    b.generation += 1;
    expect(settledSideA(b, "side", a)).toBe(a);
  });
  it("forgets a copy back to a's text, and keeps a few sides per document", () => {
    const b = docOf();
    const a = text("x");
    keepSettledA(b, "side", a, text("y"));
    keepSettledA(b, "side", a, text("x"));
    expect(settledSideA(b, "side", a)).toBe(a);
    for (let i = 0; i <= SETTLED_PER_DOC; i += 1) keepSettledA(b, `s${i}`, a, text(`y${i}`));
    expect(settledSideA(b, "s0", a)).toBe(a);
    expect(settledSideA(b, `s${SETTLED_PER_DOC}`, a).toString()).toBe(`y${SETTLED_PER_DOC}`);
  });
});

describe("the editor's find bar", () => {
  it("comes back after a reload, as a draft, and the closed empty bar is not kept", () => {
    vi.useFakeTimers();
    createRoot((dispose) => {
      const [model, setModel] = createFindModel();
      setModel({ open: true, query: "needle", replace: "pin", showReplace: true });
      setModel("options", "wholeWord", true);
      keepFind("w/files/a", model);
      vi.advanceTimersByTime(400);
      dispose();
    });
    expect(localStorage.length).toBe(1);
    reload();
    createRoot((dispose) => {
      const [model, setModel] = createFindModel();
      seedFind(setModel, "w/files/a");
      expect({ ...model, options: { ...model.options } }).toEqual({ open: true, showReplace: true, query: "needle", replace: "pin", options: { caseSensitive: false, wholeWord: true, regexp: false } });
      const [fresh, setFresh] = createStore({ ...model });
      seedFind(setFresh, "w/files/none");
      expect(fresh.query).toBe("needle");
      setModel({ open: false, showReplace: false, query: "", replace: "" });
      setModel("options", "wholeWord", false);
      keepFind("w/files/a", model);
      dispose();
    });
    expect(localStorage.length).toBe(0);
  });
  it("refuses a malformed bar", () => {
    expect(readFind({ open: true })).toBeUndefined();
    expect(readFind({ open: true, showReplace: false, query: "x".repeat(2001), replace: "", options: { caseSensitive: false, wholeWord: false, regexp: false } })).toBeUndefined();
    expect(readFind({ open: true, showReplace: false, query: "", replace: "", options: { caseSensitive: 1, wholeWord: false, regexp: false } })).toBeUndefined();
    expect(readFind(null)).toBeUndefined();
  });
});

describe("the log's choices", () => {
  const store = () => new LogStore(() => ({ maxLines: 1000, maxMib: 1 }));
  const ui = () => ({
    wrap: true,
    timestamps: "time" as const,
    find: { open: true, query: "err", options: { caseSensitive: true, wholeWord: false, regexp: false } },
    filter: { text: "warn", options: { caseSensitive: false, wholeWord: false, regexp: true }, levels: ["error" as const] },
  });
  it("come back to a log no node drew since the reload, with follow; the view's explicit props win", () => {
    vi.useFakeTimers();
    keepLog("w/runner/run-1", ui(), false);
    vi.advanceTimersByTime(400);
    reload();
    const fresh = store().open("k");
    expect(seedLog(fresh, "w/runner/run-1", {})).toBe(false);
    expect(fresh.ui).toEqual(ui());
    expect(fresh.filter.filter.text).toBe("warn");
    const explicit = store().open("k");
    seedLog(explicit, "w/runner/run-1", { wrap: false, timestamps: "off" });
    expect(explicit.ui?.wrap).toBe(false);
    expect(explicit.ui?.timestamps).toBe("off");
  });
  it("leave a log a node already drew as it is, and give nothing when none are kept", () => {
    const drawn = store().open("k");
    drawn.ui = { ...ui(), wrap: false };
    keepLog("w/runner/run-2", ui(), true);
    expect(seedLog(drawn, "w/runner/run-2", {})).toBe(true);
    expect(drawn.ui.wrap).toBe(false);
    expect(seedLog(store().open("k"), "w/runner/none", {})).toBeUndefined();
  });
  it("at their defaults are not kept, and a malformed one is refused", () => {
    keepLog("w/runner/run-3", ui(), true);
    keepLog("w/runner/run-3", { wrap: false, timestamps: "off", find: { open: false, query: "", options: ui().find.options }, filter: { text: "", options: ui().filter.options, levels: [] } }, true);
    expect(localStorage.length).toBe(0);
    keepLog("w/runner/run-4", null, true);
    expect(localStorage.length).toBe(0);
    const good = { ...ui(), follow: true };
    expect(readLog(good)).toEqual(good);
    expect(readLog({ ...good, timestamps: "later" })).toBeUndefined();
    expect(readLog({ ...good, filter: { ...good.filter, levels: ["loud"] } })).toBeUndefined();
    expect(readLog({ ...good, find: { ...good.find, options: null } })).toBeUndefined();
    expect(readLog([])).toBeUndefined();
  });
});

describe("the terminal's zoom and find bar", () => {
  it("keep the zoom as a step from the view's size, in range", () => {
    keepFontSize("w/terminal/s1", 16, 13);
    reload();
    expect(keptFontSize("w/terminal/s1", 13)).toBe(16);
    expect(keptFontSize("w/terminal/s1", 30)).toBe(32);
    expect(keptFontSize(null, 13)).toBe(13);
    keepFontSize("w/terminal/s1", 13, 13);
    keepFontSize(null, 20, 13);
    expect(localStorage.length).toBe(0);
  });
  it("keep the find bar, and start a terminal's find from it", () => {
    vi.useFakeTimers();
    const bar = { open: true, query: "ls", options: { caseSensitive: false, wholeWord: true, regexp: false } };
    keepTerminalFind("w/terminal/s1", bar);
    keepTerminalFind(null, bar);
    vi.advanceTimersByTime(400);
    reload();
    expect(keptTerminalFind("w/terminal/s1")).toEqual(bar);
    expect(keptTerminalFind(null)).toBeUndefined();
    createRoot((dispose) => {
      const heard: unknown[] = [];
      const find = createTerminalFind({ emit: () => undefined, say: () => undefined, initial: keptTerminalFind("w/terminal/s1"), onState: (s) => { heard.push(s); } });
      expect(find.state()).toEqual(bar);
      find.close();
      expect(heard).toEqual([{ ...bar, open: false }]);
      find.dispose();
      dispose();
    });
    keepTerminalFind("w/terminal/s1", { open: false, query: "", options: bar.options });
    expect(localStorage.length).toBe(0);
    expect(readTerminalFind({ open: true, query: 3, options: bar.options })).toBeUndefined();
    expect(readTerminalFind({ open: true, query: "", options: { ...bar.options, regexp: "yes" } })).toBeUndefined();
    expect(readTerminalFind(null)).toBeUndefined();
  });
});
