// @vitest-environment jsdom
// Kept UI state (state/kept.ts, keptCells.ts): a kept signal and a kept store by id, read from
// localStorage on first use, written when set (debounced for a draft), bounded, never throwing,
// each server's apart, nothing of a secret conversation stored. Each "page" is a fresh load of the
// modules, as a reload is; the storage is the one they share.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const place = vi.hoisted(() => ({ address: null as string | null, remote: false }));
vi.mock("../src/api/launch", () => ({ isBrowserMode: () => false, launchAddress: () => place.address }));
vi.mock("../src/state/remoteServer", () => ({ serverIsRemote: () => place.remote }));

class MemoryStorage implements Storage {
  readonly items = new Map<string, string>();
  refuse = false;
  get length() { return this.items.size; }
  clear() { this.items.clear(); }
  getItem(key: string) { return this.items.get(key) ?? null; }
  key(i: number) { return [...this.items.keys()][i] ?? null; }
  removeItem(key: string) { this.items.delete(key); }
  setItem(key: string, value: string) {
    if (this.refuse) throw new Error("QuotaExceededError");
    this.items.set(key, value);
  }
  keys() { return [...this.items.keys()].sort(); }
}

let store: MemoryStorage;
beforeEach(() => {
  store = new MemoryStorage();
  vi.stubGlobal("localStorage", store);
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  Object.assign(place, { address: null, remote: false });
});

/** A fresh load of the modules (a reload). */
async function page() {
  vi.resetModules();
  const kept = await import("../src/state/kept");
  const secret = await import("../src/state/secretConversation");
  // The page's own Solid: a reset loads another instance, whose signals this file's would not track.
  const { createMemo, createRoot } = await import("solid-js");
  return { ...kept, markSecret: secret.markSecret, createMemo, createRoot };
}

const SORTS = ["new", "old"] as const;

describe("keptSignal", () => {
  it("answers the default, keeps a set value under papote.ui.<name>, and removes it at the default", async () => {
    const p = await page();
    const [sort, setSort] = p.keptSignal("activity.sort", "new", p.keptRead.oneOf(SORTS));
    expect(sort()).toBe("new");
    setSort("old");
    expect(sort()).toBe("old");
    expect(store.getItem("papote.ui.activity.sort")).toBe('"old"');
    const again = await page();
    expect(again.keptSignal("activity.sort", "new", again.keptRead.oneOf(SORTS))[0]()).toBe("old");
    again.keptSignal("activity.sort", "new", again.keptRead.oneOf(SORTS))[1]("new");
    expect(store.keys()).toEqual([]);
  });

  it("gives the default for what the reader refuses, what is no JSON, and a reader that throws", async () => {
    store.setItem("papote.ui.a", '"sideways"');
    store.setItem("papote.ui.b", "{not json");
    store.setItem("papote.ui.c", "12");
    const p = await page();
    expect(p.keptSignal("a", "new", p.keptRead.oneOf(SORTS))[0]()).toBe("new");
    expect(p.keptSignal("b", true, p.keptRead.boolean)[0]()).toBe(true);
    expect(p.keptSignal("c", 3, () => { throw new Error("bad"); })[0]()).toBe(3);
  });

  it("is reactive, and keeps the value in memory when the storage refuses it", async () => {
    const p = await page();
    const [width, setWidth] = p.keptSignal("panel.width", 300, p.keptRead.number(100, 900));
    p.createRoot((dispose) => {
      const shown = p.createMemo(() => width());
      store.refuse = true;
      setWidth(420);
      expect(shown()).toBe(420);
      dispose();
    });
    expect(store.keys()).toEqual([]);
  });

  it("writes a draft 300 ms after the last keystroke, at pagehide, and removes it at once when cleared", async () => {
    vi.useFakeTimers();
    const p = await page();
    const [text, setText] = p.keptSignal("search.draft", "", p.keptRead.text(100), { draft: true });
    setText("hel");
    vi.advanceTimersByTime(200);
    setText("hello");
    vi.advanceTimersByTime(299);
    expect(store.getItem("papote.ui.search.draft")).toBeNull();
    vi.advanceTimersByTime(1);
    expect(store.getItem("papote.ui.search.draft")).toBe('"hello"');
    setText("hello there");
    window.dispatchEvent(new Event("pagehide"));
    expect(store.getItem("papote.ui.search.draft")).toBe('"hello there"');
    setText("hello again");
    setText("");
    expect(text()).toBe("");
    expect(store.keys()).toEqual([]);
    vi.advanceTimersByTime(1000);
    expect(store.keys()).toEqual([]);
  });
});

describe("keptStore", () => {
  it("keeps one value per id, reactive per id, and forgets one", async () => {
    const p = await page();
    const folded = p.keptStore("settings.folded", false, p.keptRead.boolean, { scope: "window" });
    p.createRoot((dispose) => {
      const a = p.createMemo(() => folded.get("a"));
      folded.set("a", true);
      folded.set("b", true);
      expect(a()).toBe(true);
      dispose();
    });
    expect(store.keys()).toEqual(["papote.ui.settings.folded:a", "papote.ui.settings.folded:b"]);
    expect(JSON.parse(store.getItem("papote.ui.settings.folded:a") ?? "null")).toMatchObject({ v: true });
    folded.forget("a");
    expect(folded.get("a")).toBe(false);
    expect(store.keys()).toEqual(["papote.ui.settings.folded:b"]);
    const again = await page();
    const reread = again.keptStore("settings.folded", false, again.keptRead.boolean, { scope: "window" });
    expect(reread.get("b")).toBe(true);
    expect(reread.get("a")).toBe(false);
  });

  it("keeps at most max ids, the least recently written dropped first, across a reload", async () => {
    vi.useFakeTimers();
    const p = await page();
    const widths = p.keptStore("pane.width", 0, p.keptRead.number(0, 5000), { scope: "window", max: 2 });
    for (const [i, id] of ["a", "b", "c"].entries()) {
      vi.setSystemTime(1000 + i);
      widths.set(id, 10);
    }
    expect(store.keys()).toEqual(["papote.ui.pane.width:b", "papote.ui.pane.width:c"]);
    const again = await page();
    const reread = again.keptStore("pane.width", 0, again.keptRead.number(0, 5000), { scope: "window", max: 2 });
    vi.setSystemTime(2000);
    reread.set("b", 20);
    reread.set("d", 30);
    expect(store.keys()).toEqual(["papote.ui.pane.width:b", "papote.ui.pane.width:d"]);
  });

  it("prunes with a predicate, stored and in memory", async () => {
    const p = await page();
    const s = p.keptStore("x", "", p.keptRead.text(10), { scope: "window" });
    s.set("keep", "1");
    s.set("drop", "2");
    store.setItem("papote.ui.x:old", '{"t":1,"v":"3"}');
    s.prune((id) => id === "keep");
    expect(store.keys()).toEqual(["papote.ui.x:keep"]);
    expect(s.get("drop")).toBe("");
  });

  it("keeps each server's values apart: the key is computed at each use", async () => {
    const p = await page();
    const mode = p.keptStore("ws.mode", "list", p.keptRead.oneOf(["list", "grid"]), { scope: "workspace" });
    mode.set("dev", "grid");
    Object.assign(place, { address: "papote.example.com:8443", remote: true });
    expect(mode.get("dev")).toBe("list");
    mode.set("dev", "grid");
    expect(store.keys()).toEqual(["papote.@papote.example.com:8443/ui.ws.mode:dev", "papote.ui.ws.mode:dev"]);
    mode.forget("dev");
    Object.assign(place, { address: null, remote: false });
    expect(mode.get("dev")).toBe("grid");
  });

  it("writes nothing of a secret conversation, composite ids included, and keeps it in memory", async () => {
    vi.useFakeTimers();
    const p = await page();
    const notes = p.keptStore("conv.note", "", p.keptRead.text(100), { scope: "conversation", draft: true });
    p.markSecret("c_secret");
    notes.set("c_secret", "psst");
    notes.set("c_secret/pane", "psst");
    notes.set("c_open", "hi");
    vi.advanceTimersByTime(300);
    expect(notes.get("c_secret")).toBe("psst");
    expect(store.keys()).toEqual(["papote.ui.conv.note:c_open"]);
    // Found secret between the keystroke and the write: still nothing.
    notes.set("c_late", "typed");
    p.markSecret("c_late");
    notes.flush();
    expect(store.keys()).toEqual(["papote.ui.conv.note:c_open"]);
  });

  it("keeps the value in memory when the storage refuses it", async () => {
    const p = await page();
    const s = p.keptStore("y", 0, p.keptRead.number(0, 10), { scope: "window" });
    store.refuse = true;
    s.set("a", 4);
    expect(s.get("a")).toBe(4);
    expect(store.keys()).toEqual([]);
  });
});

describe("pruning and the registry", () => {
  it("prunes conversation stores with the list, and forgets a workspace everywhere, composite ids too", async () => {
    const p = await page();
    const conv = p.keptStore("c.tab", "", p.keptRead.text(20), { scope: "conversation" });
    const ws = p.keptStore("w.tab", "", p.keptRead.text(20), { scope: "workspace" });
    const win = p.keptStore("o.tab", "", p.keptRead.text(20), { scope: "window" });
    conv.set("c_1", "a");
    conv.set("c_2/files", "b");
    ws.set("dev", "c");
    ws.set("dev/files/tree", "d");
    ws.set("ops", "e");
    win.set("dev", "f");
    p.pruneKeptConversations((id) => id === "c_1");
    expect(conv.get("c_2/files")).toBe("");
    p.forgetKeptWorkspace("dev");
    expect(store.keys()).toEqual(["papote.ui.c.tab:c_1", "papote.ui.o.tab:dev", "papote.ui.w.tab:ops"]);
    p.pruneKeptWorkspaces(() => false);
    expect(store.keys()).toEqual(["papote.ui.c.tab:c_1", "papote.ui.o.tab:dev"]);
  });

  it("drops, with the list, what was written before a conversation was known secret", async () => {
    const p = await page();
    const notes = p.keptStore("conv.note", "", p.keptRead.text(100), { scope: "conversation" });
    notes.set("c_late", "typed");
    notes.set("c_late/pane", "typed");
    notes.set("c_open", "hi");
    expect(store.keys()).toHaveLength(3);
    // The list says it is secret: it stays listed, and nothing of it stays stored.
    p.markSecret("c_late");
    p.pruneKeptConversations(() => true);
    expect(store.keys()).toEqual(["papote.ui.conv.note:c_open"]);
  });

  it("lists the names declared, and warns when one is declared twice with another scope or is no name", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    const p = await page();
    p.keptSignal("b.one", 0, p.keptRead.number(0, 1));
    p.keptStore("a.two", 0, p.keptRead.number(0, 1), { scope: "workspace" });
    expect(p.keptNames()).toEqual([
      { name: "a.two", scope: "workspace", kind: "store" },
      { name: "b.one", scope: "window", kind: "signal" },
    ]);
    const ours = () => warn.mock.calls.filter(([m]) => String(m).startsWith("Papote:"));
    expect(ours()).toEqual([]);
    p.keptStore("a.two", 0, p.keptRead.number(0, 1), { scope: "conversation" });
    expect(warn).toHaveBeenCalledWith(expect.stringContaining('"a.two" is declared twice'));
    p.keptSignal("no:name", 0, p.keptRead.number(0, 1));
    expect(warn).toHaveBeenCalledWith(expect.stringContaining('"no:name" is no name'));
  });
});
