// The header tabs' own order and hidden tabs (state/tabOrder.ts), per workspace in localStorage.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  NO_PREFS, arrangeTabs, movedBefore, movedTo, parseTabPrefs, resetOrder, steppedTo, tabPrefsKey, visibleTabs, withHidden, type TabPrefs,
} from "../src/state/tabOrder";

class MemoryStorage implements Storage {
  private items = new Map<string, string>();
  get length() { return this.items.size; }
  clear() { this.items.clear(); }
  getItem(key: string) { return this.items.get(key) ?? null; }
  key(i: number) { return [...this.items.keys()][i] ?? null; }
  removeItem(key: string) { this.items.delete(key); }
  setItem(key: string, value: string) { this.items.set(key, value); }
}

/** Tabs as pluginTabs gives them: only their segments matter here. */
const tabs = (...segments: string[]) => segments.map((segment) => ({ segment }));
const segs = (list: readonly { segment: string }[]) => list.map((t) => t.segment);
const prefs = (order: string[], hidden: string[] = []): TabPrefs => ({ order, hidden });

describe("parsing what was stored", () => {
  it("keeps the text entries, once each", () => {
    expect(parseTabPrefs({ order: ["a", 3, "b", "a"], hidden: ["c", null] })).toEqual({ order: ["a", "b"], hidden: ["c"] });
  });

  it("takes anything else as nothing stored", () => {
    for (const bad of [undefined, null, "a", 3, ["a"], { order: "a" }]) {
      const p = parseTabPrefs(bad);
      expect(p.order).toEqual([]);
      expect(p.hidden).toEqual([]);
    }
  });
});

describe("arranging the tabs", () => {
  it("keeps pluginTabs' order when nothing is stored", () => {
    expect(segs(arrangeTabs(tabs("files", "dice", "wiki"), NO_PREFS))).toEqual(["files", "dice", "wiki"]);
  });

  it("follows the stored order, puts a tab it lacks (a plugin added later) after its default predecessor, and ignores gone ones", () => {
    const p = prefs(["wiki", "gone", "files"]);
    expect(segs(arrangeTabs(tabs("files", "dice", "wiki"), p))).toEqual(["wiki", "files", "dice"]);
  });

  it("puts a provider added later right after Claude's tab wherever the person moved it", () => {
    // pluginTabs' order with OpenAI added: browser, claude, openai, openai-2, runner, wiki.
    const all = tabs("browser", "claude", "openai", "openai-2", "runner", "wiki");
    const p = prefs(["wiki", "claude", "runner", "browser"]);
    expect(segs(arrangeTabs(all, p))).toEqual(["wiki", "claude", "openai", "openai-2", "runner", "browser"]);
    // After a hidden Claude too; the hidden tab stays out of the strip.
    expect(segs(visibleTabs(all, prefs([...p.order], ["claude"])))).toEqual(["wiki", "openai", "openai-2", "runner", "browser"]);
  });

  it("puts a new first tab at the start, and the ones after it after it", () => {
    const p = prefs(["wiki", "files"]);
    expect(segs(arrangeTabs(tabs("agents", "agents-2", "files", "wiki"), p))).toEqual(["agents", "agents-2", "wiki", "files"]);
  });

  it("leaves the hidden tabs out of the strip only; a new tab shows", () => {
    const p = prefs(["wiki", "files"], ["files", "gone"]);
    expect(segs(visibleTabs(tabs("files", "dice", "wiki"), p))).toEqual(["wiki", "dice"]);
  });
});

describe("moving a tab", () => {
  const all = ["a", "b", "c", "d"];

  it("moves before a tab, or after the last shown one, keeping gone segments after the order", () => {
    const p = prefs(["a", "b", "c", "d", "gone"]);
    expect(movedBefore(p, all, "d", "b", all).order).toEqual(["a", "d", "b", "c", "gone"]);
    expect(movedBefore(p, all, "a", null, all).order).toEqual(["b", "c", "d", "a", "gone"]);
  });

  it("drops after the last shown tab, not after the hidden ones behind it", () => {
    const p = prefs([], ["d"]);
    expect(movedBefore(p, all, "a", null, ["a", "b", "c"]).order).toEqual(["b", "c", "a", "d"]);
  });

  it("steps past the shown neighbour, over hidden tabs, and stops at the strip's edges", () => {
    const p = prefs([], ["b"]);
    const shown = ["a", "c", "d"];
    expect(steppedTo(p, all, "c", -1, shown)?.order).toEqual(["c", "a", "b", "d"]);
    expect(steppedTo(p, all, "a", 1, shown)?.order).toEqual(["b", "c", "a", "d"]);
    expect(steppedTo(p, all, "c", 1, shown)?.order).toEqual(["a", "b", "d", "c"]);
    expect(steppedTo(p, all, "a", -1, shown)).toBeNull();
    expect(steppedTo(p, all, "d", 1, shown)).toBeNull();
    expect(steppedTo(p, all, "b", 1, shown)).toBeNull();
  });

  it("moves within the whole list (the All tabs list's drag and Alt+↑/↓)", () => {
    expect(movedTo(NO_PREFS, all, "d", { group: 0, index: 0, before: "a" }).order).toEqual(["d", "a", "b", "c"]);
  });

  it("goes back to the plugins' order on Reset, the hidden tabs staying hidden", () => {
    expect(resetOrder(prefs(["c", "a"], ["b"]))).toEqual({ order: [], hidden: ["b"] });
  });
});

describe("hiding a tab", () => {
  it("hides and shows again, once each", () => {
    const hidden = withHidden(withHidden(NO_PREFS, "a", true), "a", true);
    expect(hidden.hidden).toEqual(["a"]);
    expect(withHidden(hidden, "a", false).hidden).toEqual([]);
  });
});

describe("the stored prefs", () => {
  let store: MemoryStorage;
  beforeEach(() => {
    store = new MemoryStorage();
    vi.stubGlobal("localStorage", store);
    vi.resetModules();
  });
  afterEach(() => { vi.unstubAllGlobals(); });

  const load = () => import("../src/state/tabOrder");

  it("are kept per workspace and read back after a reload", async () => {
    const m = await load();
    expect(m.tabPrefs("dev")).toEqual(NO_PREFS);
    m.saveTabPrefs("dev", prefs(["wiki", "files"], ["dice"]));
    expect(JSON.parse(store.getItem(tabPrefsKey("dev")) ?? "")).toEqual({ order: ["wiki", "files"], hidden: ["dice"] });
    expect(m.tabPrefs("other")).toEqual(NO_PREFS);
    vi.resetModules();
    const again = await load();
    expect(again.tabPrefs("dev")).toEqual({ order: ["wiki", "files"], hidden: ["dice"] });
  });

  it("clear the key once back to the defaults, and survive bad JSON", async () => {
    store.setItem(tabPrefsKey("dev"), "{oops");
    const m = await load();
    expect(m.tabPrefs("dev")).toEqual(NO_PREFS);
    m.saveTabPrefs("dev", prefs(["a"]));
    m.saveTabPrefs("dev", NO_PREFS);
    expect(store.getItem(tabPrefsKey("dev"))).toBeNull();
  });
});
