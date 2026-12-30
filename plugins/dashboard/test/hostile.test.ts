// Hostile input to the Dashboard: answers of another shape, `__proto__` and other prototype names
// as ids, NaN and infinite numbers, and huge lists, through the checks, the model and the tab.

import { describe, expect, it, vi } from "vitest";
import { emptySlots, placePanel, placed, rowsOf, widthInSlot } from "../shared/layout.ts";
import {
  asDashboard, asReadAnswer, asSlotList, configBytes, entrySize, isHeight, noteText, todoItems,
  type DashboardData, type PanelData,
} from "../shared/types.ts";
import { chooserGroups, newId, panelState, pluginName, reordered, removeAsks } from "../views/model.ts";
import { words } from "../views/strings.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadDashboard.ts";

const json = (text: string): unknown => JSON.parse(text);
const panel = (over: Record<string, unknown> = {}): Record<string, unknown> => ({
  id: "p1", plugin: "dashboard", panel: "note", title: "Note", width: 1, height: "fit", column: 1, row: 1, config: {}, ...over,
});
const dashWith = (over: Record<string, unknown>) => asDashboard({ id: "d", name: "n", icon: "i", panels: [panel(over)] });

describe("the checks on the backend's answers", () => {
  it("refuses panels with NaN, infinite, fractional or out-of-range numbers", () => {
    for (const bad of [Number.NaN, Infinity, -Infinity, 1.5, 0, 5, -1, "2", null]) {
      expect(dashWith({ width: bad })).toBeNull();
      expect(dashWith({ column: bad })).toBeNull();
    }
    for (const bad of [Number.NaN, Infinity, 0, 9, 2.5, "tall", null, {}]) {
      expect(dashWith({ height: bad })).toBeNull();
      expect(isHeight(bad)).toBe(false);
    }
    expect(dashWith({ row: 1001 })).toBeNull();
  });

  it("keeps a `__proto__` id and config as plain data, without touching the prototype", () => {
    const answer = json('{"state":"ok","version":"v","dashboards":[{"id":"__proto__","name":"constructor","icon":"toString","panels":[{"id":"__proto__","plugin":"__proto__","panel":"constructor","title":"t","width":1,"height":1,"column":1,"row":1,"config":{"__proto__":{"polluted":true}}}]}]}');
    const read = asReadAnswer(answer);
    expect(read?.dashboards[0]?.id).toBe("__proto__");
    expect(({} as Record<string, unknown>).polluted).toBeUndefined();
    expect(Object.getPrototypeOf(read?.dashboards[0]?.panels[0]?.config)).toBe(Object.prototype);
  });

  it("refuses a read answer of the wrong shape, and falls back on limits that are not numbers", () => {
    for (const bad of [null, 1, "x", [], {}, { dashboards: {}, version: "v", state: "ok" }, { dashboards: [], version: 1, state: "ok" }, { dashboards: [], version: "v", state: "weird" }]) {
      expect(asReadAnswer(bad)).toBeNull();
    }
    const read = asReadAnswer({ state: "ok", version: "v", dashboards: [], limits: { maxDashboards: Number.NaN, maxPanels: -3, maxConfigKB: "9" }, reason: 5 });
    expect(read?.limits).toEqual({ maxDashboards: 9, maxPanels: 12, maxConfigKB: 16 });
    expect(read).not.toHaveProperty("reason");
    expect(asReadAnswer({ state: "ok", version: "v", dashboards: [{}] })).toBeNull();
  });

  it("reads a slot list of garbage entries without throwing, and never prints [object Object]", () => {
    const list = asSlotList({
      contributions: [null, 3, { plugin: "a" }, { plugin: "a", id: "x", title: "  ", icon: 5, priority: "high", entry: [] }, { plugin: "a", id: "y", title: "Y", priority: Number.NaN, entry: { width: Number.NaN } }],
      unavailable: [{ plugin: "p", reason: { a: 1 }, message: { b: 2 } }, { plugin: "q", reason: 7, message: true }, { reason: "no plugin" }],
      errors: [{ plugin: "p", contribution: [], message: {} }],
      plugins: [{ id: "p", name: "  " }, { id: "q", name: { x: 1 } }, { name: "no id" }, "str"],
      withheld: [{ plugin: "p", id: "i", reason: {} }, { plugin: "p" }],
      notAdded: "nope",
    });
    expect(list?.contributions.map((c) => c.id)).toEqual(["x", "y"]);
    expect(list?.contributions[0]).toMatchObject({ priority: 0, entry: {} });
    expect(list?.contributions[0]).not.toHaveProperty("title");
    expect(list?.unavailable).toEqual([{ plugin: "p", reason: "failed", message: "" }, { plugin: "q", reason: "7", message: "true" }]);
    expect(list?.errors).toEqual([{ plugin: "p", contribution: "", message: "" }]);
    expect(list?.plugins).toEqual([{ id: "p", name: "p" }, { id: "q", name: "q" }]);
    expect(list?.withheld).toEqual([{ plugin: "p", id: "i", reason: "when" }]);
    expect(list?.notAdded).toEqual([]);
    expect(JSON.stringify(list)).not.toContain("[object Object]");
    expect(asSlotList(null)).toBeNull();
    expect(asSlotList({ contributions: "x" })).toBeNull();
  });

  it("fits a contributor's long or odd title to what the backend stores, as backend/src/model.rs does", () => {
    const title = (t: unknown) => asSlotList({ contributions: [{ plugin: "a", id: "x", title: t }] })?.contributions[0]?.title;
    expect(title("R".repeat(300))).toHaveLength(200);
    expect(title("Runs\u0007\nnow")).toBe("Runs  now");
    expect(title(" \u001b ")).toBeUndefined();
    expect(title(`${"é".repeat(199)}  x`)).toBe("é".repeat(199));
  });

  it("checks todo items and note text", () => {
    expect(todoItems({ items: "x" })).toBeNull();
    expect(todoItems({ items: [{ id: "a", text: "t", done: "yes" }] })).toBeNull();
    expect(todoItems({ items: [null] })).toBeNull();
    expect(todoItems({})).toEqual([]);
    expect(todoItems({ items: [{ id: "a", text: "t", done: true, extra: 1 }] })).toEqual([{ id: "a", text: "t", done: true }]);
    expect(noteText({ text: 5 })).toBe("");
    expect(noteText({ text: "hi" })).toBe("hi");
  });

  it("sizes an entry safely, and counts a config's bytes in UTF-8", () => {
    expect(entrySize({ width: Number.NaN, height: Number.NaN })).toEqual({ width: 2, height: "fit" });
    expect(entrySize({ width: 4, height: 8 })).toEqual({ width: 4, height: 8 });
    expect(configBytes({ t: "é" })).toBe(JSON.stringify({ t: "é" }).length + 1);
  });
});

describe("the model with prototype names", () => {
  const empty = { contributions: [], unavailable: [], errors: [], plugins: [{ id: "__proto__", name: "P" }], withheld: [], notAdded: [] };
  const lent = (plugin: string, id: string): PanelData => ({ id: "x", plugin, panel: id, title: "t", width: 1, height: 1, column: 1, row: 1, config: {} });

  it("treats `__proto__`, `constructor` and `toString` as ordinary plugin and panel ids", () => {
    expect(panelState(lent("constructor", "toString"), empty)).toMatchObject({ kind: "not-added" });
    expect(panelState(lent("__proto__", "toString"), empty)).toMatchObject({ kind: "not-offered", name: "P" });
    expect(pluginName(empty, "__proto__")).toBe("P");
    expect(pluginName(empty, "toString")).toBe("toString");
    const groups = chooserGroups(words("en"), { ...empty, contributions: [{ plugin: "__proto__", id: "__proto__", priority: 0, entry: { description: 4 } }] });
    expect(groups.map((g) => g.plugin)).toEqual(["dashboard", "__proto__"]);
    expect(groups[1]?.choices[0]).toMatchObject({ panel: "__proto__", title: "__proto__", description: "" });
  });

  it("orders ids safely and never moves to an impossible place", () => {
    expect(reordered(["a", "b", "c"], "a", 2)).toEqual(["b", "c", "a"]);
    for (const to of [Number.NaN, -1, 3, 0]) expect(reordered(["a", "b", "c"], "a", to)).toBeNull();
    expect(reordered(["a"], "__proto__", 0)).toBeNull();
  });

  it("asks nothing before removing a panel whose config is garbage", () => {
    expect(removeAsks({ ...lent("dashboard", "todos"), config: { items: "x" } })).toBeNull();
    expect(removeAsks({ ...lent("dashboard", "note"), config: { text: "   " } })).toBeNull();
  });

  it("makes a well-formed id from a hostile clock and random bytes", () => {
    for (const now of [0, Number.MAX_SAFE_INTEGER, Number.NaN, -5]) {
      expect(newId("p", now, new Uint8Array(10))).toMatch(/^p_[0-9A-Z]{26}$/);
    }
    expect(newId("p", 1, new Uint8Array(10).fill(255))).toMatch(/^p_[0-9A-Z]{26}$/);
  });
});

describe("the placing functions with hostile numbers", () => {
  it("never loops or throws on a huge list of panels", () => {
    const panels = Array.from({ length: 2000 }, (_, i) => ({ id: `p${i}`, width: 1 + (i % 4), height: (i % 3 === 0 ? "fit" : 1 + (i % 8)) as "fit" | number }));
    const start = Date.now();
    const laid = placed(panels);
    expect(laid).toHaveLength(2000);
    expect(Date.now() - start).toBeLessThan(5000);
    expect(emptySlots(laid.slice(0, 20), false).length).toBeGreaterThan(0);
  });

  it("keeps a width inside the slot even for NaN and infinite sizes", () => {
    expect(widthInSlot(Number.NaN, 2)).toBeNaN();
    expect(widthInSlot(Infinity, 2)).toBe(2);
    expect(widthInSlot(-4, null)).toBe(1);
    expect(rowsOf({ height: "fit" })).toBe(1);
  });

  it("places on the same id twice without losing a panel", () => {
    const one = placePanel([], { id: "__proto__", width: 2, height: 1 }, { row: 1, column: 1, columns: 4 });
    const two = placePanel(one, { id: "constructor", width: 2, height: 1 }, { row: 1, column: 1, columns: 4 });
    expect(two.map((p) => p.id).sort((a, b) => a.localeCompare(b))).toEqual(["__proto__", "constructor"]);
  });
});

describe("the words with hostile variables and locales", () => {
  it("fills only own variables", () => {
    const w = words("en");
    expect(w.t("chooserFull", json('{"__proto__":"x","constructor":"y"}') as Record<string, string>)).not.toContain("function");
    expect(w.t("chooserFull", { count: Number.NaN })).toBeTypeOf("string");
  });

  it("falls back to English for a locale that is a prototype name or garbage", () => {
    for (const loc of ["constructor", "__proto__", "toString-XX", "", "x".repeat(10_000), "\u202E\u0000"]) {
      expect(words(loc).locale).toBeTypeOf("string");
      expect(words(loc).t("chooserLoading")).toBeTypeOf("string");
    }
  });

  it("formats NaN and infinite numbers without throwing", () => {
    const w = words("en");
    expect(w.count(Number.NaN)).toBeTypeOf("string");
    expect(w.bytes(Infinity)).toBeTypeOf("string");
    expect(w.plural("columns", Number.NaN)).toBeTypeOf("string");
  });
});

describe("the tab with malformed answers", () => {
  async function start(handlers: Record<string, Handler>): Promise<FakeShell> {
    const shell = new FakeShell(handlers);
    shell.install();
    vi.resetModules();
    await import("../views/dashboard.ts");
    shell.init([], "wide");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    return shell;
  }
  const okList = { contributions: [], unavailable: [], errors: [], plugins: [], withheld: [], notAdded: [] };

  it("does not crash when the backend answers garbage", async () => {
    for (const garbage of [null, "text", 42, [], { state: "ok" }]) {
      const shell = await start({ "dashboards.read": () => garbage, "contributions.list": () => okList });
      expect(shell.text().length).toBeGreaterThan(0);
    }
  });

  it("survives a failing backend and a failing list", async () => {
    const shell = await start({ "dashboards.read": () => { throw new Error("down"); }, "contributions.list": () => { throw new Error("down"); } });
    // Told in toasts, never drawn: the page says what is missing.
    expect(shell.sent("toast").map((t) => [t.id, t.text])).toEqual(expect.arrayContaining([["dashboard-read", expect.stringContaining("down")], ["dashboard-list", expect.stringContaining("down")]]));
    expect(shell.text()).not.toContain("down");
    expect(shell.one("ui-empty").props.title).toBe("Dashboards not loaded");
  });

  it("draws a dashboard named `__proto__` with panels of every state", async () => {
    const dash: DashboardData = {
      id: "__proto__", name: "__proto__", icon: "constructor",
      panels: [
        { id: "a", plugin: "dashboard", panel: "todos", title: "T", width: 1, height: 3, column: 1, row: 1, config: { items: [{ id: "i", text: "x", done: false }] } },
        { id: "b", plugin: "dashboard", panel: "note", title: "N", width: 2, height: "fit", column: 2, row: 1, config: { text: 7 } },
        { id: "c", plugin: "__proto__", panel: "constructor", title: "C", width: 1, height: 1, column: 1, row: 4, config: {} },
      ],
    };
    const shell = await start({
      "dashboards.read": () => ({ state: "ok", version: "v1", dashboards: [dash], limits: {} }),
      "contributions.list": () => okList,
    });
    expect(shell.one("ui-empty", { title: "Not added" }).props.text).toContain("__proto__");
  });

  it("draws a flood of dashboards and panels", async () => {
    const dashboards = Array.from({ length: 300 }, (_, i): DashboardData => ({
      id: `d${i}`, name: `Dashboard ${i}`, icon: "layout-dashboard",
      panels: Array.from({ length: 30 }, (__, j) => ({ id: `p${i}_${j}`, plugin: "dashboard", panel: "note", title: "N", width: 1, height: 1, column: 1 + (j % 4), row: 1 + Math.floor(j / 4), config: { text: "x" } })),
    }));
    const shell = await start({
      "dashboards.read": () => ({ state: "ok", version: "v1", dashboards, limits: {} }),
      "contributions.list": () => okList,
    });
    expect(shell.all("ui-tab").length).toBeGreaterThan(0);
  });
});
