// The dock, when what a plugin or the core lists is hostile or huge: ten thousand conversations
// and tool calls, titles and tags full of markup, bidirectional and control characters, a plugin
// that floods a view with updates, and a view that answers garbage. The dock draws from these
// pure readers (state/conversationFilter, state/conversationGroups, state/toolGroups,
// ui/plugins/slotState, ui/plugins/focusedTab); the view tree's own limits are in
// viewTree.hostile.test.ts.

import type { Conversation } from "@bindings/Conversation";
import { describe, expect, it } from "vitest";
import { ViewTree } from "../src/plugins/tree";
import { parseRecord } from "../src/plugins/protocol";
import { filterByStates, foldText, queryWords, searchGroups, stateCounts } from "../src/state/conversationFilter";
import { groupConversations } from "../src/state/conversationGroups";
import { layoutTools, summarize, toolsText, type Unit } from "../src/state/toolGroups";
import { focusedTabOf } from "../src/ui/plugins/focusedTab";
import { slotState } from "../src/ui/plugins/slotState";

const BIDI = "\u202E\u2066\u2069\u200F\u061C";
const CONTROLS = "\u0000\u0007\u001b[31m\u007f\u0085  ";
const PROTO_KEYS = ["__proto__", "constructor", "prototype", "toString", "hasOwnProperty"];

function conversation(i: number, over: Partial<Conversation> = {}): Conversation {
  const id = `01H${String(i).padStart(23, "0")}`;
  return {
    id, title: `Title ${i}`, tags: [], agent: "assistant", model: "m", provider: "p", workspace: "dev", state: "done", updatedAt: i,
    ...over,
  } as unknown as Conversation;
}

describe("the conversation list: ten thousand rows", () => {
  const all = Object.fromEntries(Array.from({ length: 10_000 }, (_, i) => { const c = conversation(i, { state: (["needs-you", "done", "ended"] as const)[i % 3] ?? "done" }); return [c.id, c]; }));

  it("groups, sorts, searches and counts them in a blink", () => {
    const started = performance.now();
    const groups = groupConversations(all, [{ slug: "dev", name: "Dev" }]);
    expect(groups).toHaveLength(1);
    expect(groups[0]?.rows).toHaveLength(10_000);
    expect(groups[0]?.rows[0]?.updatedAt).toBe(9_999);
    const found = searchGroups(groups, "title 77", () => "Assistant");
    expect(found[0]?.rows.length).toBeGreaterThan(0);
    const counts = stateCounts(groups[0]?.rows ?? []);
    expect(counts.all).toBe(10_000);
    expect(counts["needs-you"] + counts.done + counts.ended).toBe(10_000);
    expect(filterByStates(groups, ["ended"])[0]?.rows.every((c) => c.state === "ended")).toBe(true);
    expect(searchGroups(groups, "*7 status:done,ended", () => "Assistant")[0]?.rows.length).toBeGreaterThan(0);
    expect(performance.now() - started).toBeLessThan(3000);
  });

  it("skips deleted (null) entries and a group named like Object's properties", () => {
    const map: Record<string, Conversation | null> = { a: null, b: conversation(1, { workspace: "__proto__" }), c: conversation(2, { workspace: "constructor" }) };
    const groups = groupConversations(map, [{ slug: "__proto__", name: "<b>x</b>" }]);
    expect(groups.map((g) => g.slug)).toEqual(["__proto__", "constructor"]);
    expect(groups[0]?.name).toBe("<b>x</b>");
  });

  it("searches hostile titles as plain words, never as a pattern", () => {
    const titles = ["(", "[", "\\", ".*", "(a+)+$", "<script>alert(1)</script>", `${BIDI}${CONTROLS}`, "x".repeat(200_000), "💥".repeat(50_000), ...PROTO_KEYS];
    const rows = titles.map((t, i) => conversation(i, { title: t }));
    const groups = [{ slug: "dev", name: "Dev", rows }];
    for (const query of titles) {
      const started = performance.now();
      const found = searchGroups(groups, query, () => "x");
      expect(performance.now() - started).toBeLessThan(2000);
      for (const g of found) for (const row of g.rows) expect(typeof row.title).toBe("string");
    }
    expect(searchGroups(groups, "   ", () => "x")[0]?.rows).toHaveLength(titles.length);
    expect(searchGroups(groups, "(a+)+$", () => "x")[0]?.rows.map((r) => r.title)).toContain("(a+)+$");
  });

  it("folds a query of a million words and a text of combining marks", () => {
    const started = performance.now();
    expect(queryWords("w ".repeat(500_000))).toHaveLength(500_000);
    expect(foldText(`e${"́".repeat(200_000)}`)).toBe("e");
    expect(queryWords("# ## ###")).toEqual([]);
    expect(performance.now() - started).toBeLessThan(3000);
  });

  it("counts a state it does not know in `all` only", () => {
    const rows = [conversation(1, { state: "__proto__" as Conversation["state"] }), conversation(2, { state: "weird" as Conversation["state"] })];
    expect(stateCounts(rows)).toEqual({ all: 2, "needs-you": 0, "your-turn": 0, working: 0, done: 0, ended: 0 });
  });
});

describe("tool groups: ten thousand calls and hostile names", () => {
  const call = (i: number): Unit => ({ message: `m${i}`, block: 0, kind: "call" });

  it("folds ten thousand calls in a row into one group, keeping each", () => {
    const units = Array.from({ length: 10_000 }, (_, i) => call(i));
    const started = performance.now();
    const layout = layoutTools(units);
    expect(layout.groups.size).toBe(1);
    expect([...layout.groups.values()][0]).toHaveLength(10_000);
    expect(layout.hidden.size).toBe(9_999);
    expect(performance.now() - started).toBeLessThan(2000);
  });

  it("copes with ten thousand alternations, a message named like Object's properties and empty input", () => {
    const units: Unit[] = [];
    for (let i = 0; i < 10_000; i++) units.push(i % 2 === 0 ? call(i) : { message: null, block: 0, kind: "other" });
    expect(layoutTools(units).groups.size).toBe(0);
    expect(layoutTools([]).groups.size).toBe(0);
    const layout = layoutTools(PROTO_KEYS.map((m) => ({ message: m, block: 0, kind: "call" as const })));
    expect(layout.groups.size).toBe(1);
    expect([...layout.groups.values()][0]?.map((m) => m.message)).toEqual(PROTO_KEYS);
    expect(Object.getPrototypeOf(layout.parts)).toBe(Map.prototype);
  });

  it("counts calls by tool name, whatever the name is, in order of first call", () => {
    const names = [...PROTO_KEYS, `${BIDI}x`, "a".repeat(100_000), "", CONTROLS];
    const calls = names.flatMap((name) => [{ name, state: "done" as const }, { name, state: "failed" as const }]);
    const summary = summarize(calls);
    expect(summary.total).toBe(names.length * 2);
    expect(summary.failed).toBe(names.length);
    expect(summary.tools.map((t) => t.name)).toEqual(names);
    expect(toolsText(summary).startsWith("__proto__ ×2, constructor ×2")).toBe(true);
    expect(summarize(Array.from({ length: 10_000 }, () => ({ name: "a.b", state: "waiting" as const }))).tools).toEqual([{ name: "a.b", count: 10_000 }]);
  });
});

describe("a lent slot's state", () => {
  it("is failed for a heavy contribution, hosted for a light one, and loading or empty while none is found", () => {
    expect(slotState(true, true, true)).toBe("failed");
    expect(slotState(true, false, true)).toBe("hosted");
    expect(slotState(false, false, true)).toBe("loading");
    expect(slotState(false, true, false)).toBe("empty");
  });
});

describe("a ui-tabs key event from a hostile target", () => {
  const strip = { contains: () => true } as unknown as Element;

  it("names no tab for a target that is not an element, or whose closest is not a function", () => {
    for (const target of [null, undefined, 5, "x", {}, { closest: 1 }, { closest: null }, []]) {
      expect(focusedTabOf(strip, target as EventTarget | null)).toEqual({});
    }
  });

  it("reads a key from the data-key of the tab, and names none without one", () => {
    const tab = (dataset: Record<string, string>) => ({ dataset, closest() { return this; } });
    const keyed = tab({ key: "__proto__" });
    expect(focusedTabOf(strip, keyed as unknown as EventTarget)).toEqual({ key: "__proto__" });
    expect(focusedTabOf(strip, tab({}) as unknown as EventTarget)).toEqual({});
  });
});

describe("a plugin that floods a view, and a view that answers garbage", () => {
  const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = []) => ({ id, kind: "element", tag, props, events: [], children });
  const text = (id: string, data: string) => ({ id, kind: "text", data });
  const insert = (parent: string, index: number, node: unknown) => ({ op: "insert", parent, index, node });

  it("refuses ten thousand rows of two nodes each as past the node cap, and stays usable", () => {
    const tree = new ViewTree();
    const items = Array.from({ length: 10_000 }, (_, i) => el(`i${i}`, "ui-text", {}, [text(`t${i}`, `row ${i}`)]));
    expect(tree.apply([insert("~", 0, el("list", "ui-stack", {}, items))])[0]).toMatchObject({ code: "bad-node" });
    expect(tree.apply([insert("~", 0, el("after", "ui-text"))])).toEqual([]);
  });

  it("takes nine thousand list items in one batch, then a hundred thousand prop updates, in a blink", () => {
    const tree = new ViewTree();
    const items = Array.from({ length: 9_000 }, (_, i) => el(`i${i}`, "ui-text", {}, [text(`t${i}`, `row ${i}`)]));
    const started = performance.now();
    expect(tree.apply([insert("~", 0, el("list", "ui-stack", {}, items))])).toEqual([]);
    const updates = Array.from({ length: 100_000 }, (_, i) => ({ op: "prop", id: `i${i % 9_000}`, name: "emphasis", value: i % 2 === 0 ? "low" : "high" }));
    const refused = tree.apply(updates);
    expect(refused.length).toBeLessThan(updates.length);
    expect(performance.now() - started).toBeLessThan(5000);
  });

  it("refuses garbage records one by one and keeps the tree whole", () => {
    const tree = new ViewTree();
    expect(tree.apply([insert("~", 0, el("a", "ui-text", {}, [text("at", "x")]))])).toEqual([]);
    const garbage: unknown[] = [null, undefined, 0, "x", [], {}, { op: 5 }, { op: "insert" }, { op: "prop", id: 1 }, { op: "remove", id: {} }, { op: "__proto__" }, { op: "insert", parent: "~", index: "0", node: {} },
      { op: "insert", parent: "~", index: Number.NaN, node: el("n", "ui-text") }, { op: "insert", parent: "~", index: -1, node: el("n2", "ui-text") }];
    const started = performance.now();
    for (let round = 0; round < 500; round++) expect(() => tree.apply(garbage)).not.toThrow();
    expect(performance.now() - started).toBeLessThan(3000);
    expect(tree.apply([{ op: "prop", id: "a", name: "emphasis", value: "low" }])).toEqual([]);
  });

  it("parses no record of the wrong shape, however deep or large", () => {
    for (const value of [null, 1, "x", [], {}, { op: "insert" }, { op: "insert", parent: "~", index: 0, node: "x" }, JSON.parse('{"__proto__":{"op":"insert"}}')]) {
      expect(() => parseRecord(value)).not.toThrow();
    }
    let deep: unknown = { id: "x", kind: "text", data: "d" };
    for (let i = 0; i < 5_000; i++) deep = { id: `d${i}`, kind: "element", tag: "ui-stack", props: {}, events: [], children: [deep] };
    expect(() => parseRecord({ op: "insert", parent: "~", index: 0, node: deep })).not.toThrow();
  });
});
