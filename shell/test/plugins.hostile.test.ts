// What plugins hand the shell, when it is built to hurt: `when` facts and globs made to be slow,
// ids named like Object's own properties, limits that are NaN, negative or infinite, values nested
// as deep as the stack, and messages a worker posts that no view would.

import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { When } from "@bindings/When";
import { describe, expect, it } from "vitest";
import { globMatch } from "../src/plugins/glob";
import { ViewLimits, jsonByteLength, MAX_MESSAGE_BYTES } from "../src/plugins/limits";
import { parseNavigate, resolveNavigate } from "../src/plugins/navigate";
import type { Placement } from "@papote/plugin";
import { place, placementOf } from "../src/plugins/placement";
import { parseRecord, parseWorkerMessage } from "../src/plugins/protocol";
import { normalizePlace, menuBlocks, openFile, pickViewer, viewersFor, linkOwners, commandList, searchProviders } from "../src/plugins/contributions";
import { cardViewOf, compareIds, pluginGoneFrom, pluginList, pluginTabs, statusItems } from "../src/plugins/slots";
import { hostedViewOf, ownsSlot, widgetOf } from "../src/plugins/slotViews";
import { ViewTree } from "../src/plugins/tree";
import { NO_FACTS, jsonEqual, whenHolds } from "../src/plugins/when";
import { checkWidgetProps } from "../src/plugins/widgetProps";
import { extensionsOf, gridColumnsOf, gridMaxRowsOf, rowsOf, textOf } from "../src/plugins/components";

/** Milliseconds `fn` took. */
function took(fn: () => void): number {
  const start = performance.now();
  fn();
  return performance.now() - start;
}

function plugin(id: string, over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: id, version: "0.1.0", description: "", added: { addedAt: 1 } as PluginView["added"], state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}

/** A snapshot whose plugin keys are own properties even when named `__proto__` (as JSON.parse makes them). */
function snapshotOf(...plugins: PluginView[]): PluginsSnapshot {
  return JSON.parse(JSON.stringify({ plugins: Object.fromEntries(plugins.map((p) => [p.id, p])) })) as PluginsSnapshot;
}

const NAMES = ["__proto__", "constructor", "prototype", "toString", "hasOwnProperty", "valueOf", "__defineGetter__"];

describe("globs built to backtrack", () => {
  it("matches a run of stars against a long non-matching name in linear time", () => {
    const pattern = `${"*a".repeat(60)}b`;
    expect(took(() => { expect(globMatch(pattern, "a".repeat(5000))).toBe(false); })).toBeLessThan(2000);
    expect(took(() => { expect(globMatch(`${"*".repeat(200)}x`, "y".repeat(20_000))).toBe(false); })).toBeLessThan(2000);
  });

  it("matches a run of globstars against a deep path in linear time", () => {
    const pattern = `${"**/".repeat(100)}x.ts`;
    const path = "a/".repeat(3000);
    expect(took(() => { expect(globMatch(pattern, `${path}y.ts`)).toBe(false); })).toBeLessThan(3000);
    expect(globMatch(pattern, `${path}x.ts`)).toBe(true);
  });

  it("matches a run of brace groups whose branches overlap, which a regular expression would try 2^n ways", () => {
    const pattern = `${"{a,aa,aaa}".repeat(40)}b`;
    expect(took(() => { expect(globMatch(pattern, `${"a".repeat(200)}c`)).toBe(false); })).toBeLessThan(3000);
    expect(globMatch(`${"{a,aa}".repeat(8)}b`, `${"a".repeat(12)}b`)).toBe(true);
  });

  it("matches sets, optional segments and stars mixed, against a path of a million characters", () => {
    const path = `${"ab/".repeat(333_000)}x`;
    expect(took(() => { expect(globMatch("**/[!a]*/**/*.ts", path)).toBe(false); })).toBeLessThan(5000);
    expect(took(() => { expect(globMatch("*.ts", `${"x".repeat(1_000_000)}.ts`)).toBe(true); })).toBeLessThan(3000);
  });

  it("refuses a pattern over 512 characters, however it is built, and keeps its cache bounded", () => {
    expect(globMatch("*".repeat(513), "a")).toBe(false);
    expect(globMatch("x".repeat(512), "x".repeat(512))).toBe(true);
    expect(took(() => { for (let i = 0; i < 20_000; i += 1) globMatch(`${i}*.ts`, `${i}x.ts`); })).toBeLessThan(5000);
  });

  it("takes no pattern it cannot read, in any of the ways one can be unclosed or backwards", () => {
    for (const bad of ["{a,b", "[abc", "[z-a]", "a{", "[", "{", "*[", "{a,[b}", "[!", "{".repeat(300), "[".repeat(300)]) {
      expect(globMatch(bad, "a"), bad).toBe(false);
    }
    expect(globMatch("a}", "a}")).toBe(true);
    expect(globMatch("a,b", "a,b")).toBe(true);
    expect(globMatch("[]a]", "a")).toBe(true);
    expect(globMatch("{,}", "")).toBe(true);
  });

  it("matches patterns and paths made of control characters, lone surrogates and astral characters", () => {
    const lone = String.fromCharCode(0xd800);
    const grin = String.fromCodePoint(0x1f600);
    expect(globMatch(`${lone}*`, `${lone}x`)).toBe(true);
    expect(globMatch("?", grin)).toBe(true);
    expect(globMatch("??", grin)).toBe(false);
    expect(globMatch(`[${grin}]`, grin)).toBe(true);
    expect(globMatch("*", String.fromCharCode(0))).toBe(true);
    expect(globMatch("**", "a\nb")).toBe(false);
    expect(() => globMatch("\u0000[\u0000-￿]", "x")).not.toThrow();
  });

  it("reads names of Object's own properties as plain text", () => {
    for (const name of NAMES) {
      expect(globMatch(name, name), name).toBe(true);
      expect(globMatch(name, `x/${name}`), name).toBe(true);
      expect(globMatch(`**/${name}`, `a/${name}`), name).toBe(true);
      expect(globMatch(name, "other"), name).toBe(false);
    }
  });

  it("strips leading slashes from a path and treats an empty path as no name", () => {
    expect(globMatch("a.ts", "///a.ts")).toBe(true);
    expect(globMatch("*", "")).toBe(true);
    expect(globMatch("a", "")).toBe(false);
  });
});

describe("`when`: facts and expressions built to be slow or to confuse", () => {
  const facts = { file: "src/a.ts" };

  it("asks a million paths of a workspace that has none, and settings of ten thousand keys, in time", () => {
    const paths = Array.from({ length: 1_000_000 }, (_, i) => `p${i}`);
    const view = plugin("p");
    expect(took(() => { expect(whenHolds({ workspaceHas: paths }, view, facts)).toBe(false); })).toBeLessThan(2000);
    const setting = Object.fromEntries(Array.from({ length: 10_000 }, (_, i) => [`k${i}`, i]));
    const values = { ...setting };
    expect(whenHolds({ setting }, plugin("p", { settings: { values } as unknown as PluginView["settings"] }), facts)).toBe(true);
    values.k9999 = -1;
    expect(whenHolds({ setting }, plugin("p", { settings: { values } as unknown as PluginView["settings"] }), facts)).toBe(false);
  });

  it("keeps a facts object's prototype out of every lookup", () => {
    const view = plugin("p", { workspaceHas: { "src/main.rs": true }, settings: { values: { real: 1 } } as unknown as PluginView["settings"] });
    for (const name of NAMES) {
      expect(whenHolds({ workspaceHas: [name] }, view, facts), name).toBe(false);
      expect(whenHolds({ setting: { [name]: null } }, view, facts), name).toBe(false);
      expect(whenHolds({ context: { [name]: true } }, view, { file: null, context: {} }), name).toBe(false);
      expect(whenHolds({ context: { [name]: false } }, view, { file: null, context: {} }), name).toBe(false);
      expect(whenHolds({ context: { [name]: "*" } }, view, { file: null, context: {} }), name).toBe(false);
    }
  });

  it("reads own keys named like Object's properties, as the server's JSON makes them", () => {
    const parsed = JSON.parse('{"__proto__":"yes","constructor":true,"toString":"x"}') as Record<string, unknown>;
    const when = JSON.parse('{"context":{"__proto__":"y*","constructor":true,"toString":"x"}}') as When;
    expect(whenHolds(when, plugin("p"), { file: null, context: parsed })).toBe(true);
    expect(whenHolds(when, plugin("p"), { file: null, context: { constructor: true } })).toBe(false);
    const workspace = JSON.parse('{"__proto__":true}') as PluginView["workspaceHas"];
    expect(whenHolds({ workspaceHas: ["__proto__"] }, plugin("p", { workspaceHas: workspace }), facts)).toBe(true);
  });

  it("answers a `when` of facts that are wrong types without throwing", () => {
    const odd = [
      { file: 5 }, { file: null }, { workspaceHas: "x" }, { workspaceHas: [null, 1] }, { setting: null }, { setting: [] }, { context: "x" }, { context: { a: 5 } }, {},
    ] as unknown as When[];
    for (const when of odd) expect(() => whenHolds(when, plugin("p"), { file: "a", context: { a: "x" } }), JSON.stringify(when)).not.toThrow();
  });

  it("holds for no `when`, and fails closed for a context fact when no item is given", () => {
    expect(whenHolds(undefined, plugin("p"), NO_FACTS)).toBe(true);
    expect(whenHolds({ context: { a: "x" } }, plugin("p"), NO_FACTS)).toBe(false);
    expect(whenHolds({ file: "*.ts" }, plugin("p"), NO_FACTS)).toBe(false);
    expect(whenHolds({ setting: { a: 1 } }, plugin("p"), facts)).toBe(false);
  });

  it("compares values nested as deep as the stack without overflowing it", () => {
    const deep = (n: number): unknown => {
      let v: unknown = 1;
      for (let i = 0; i < n; i += 1) v = [v];
      return v;
    };
    const deepObject = (n: number): unknown => {
      let v: unknown = 1;
      for (let i = 0; i < n; i += 1) v = { k: v };
      return v;
    };
    expect(jsonEqual(deep(100), deep(100))).toBe(true);
    expect(jsonEqual(deepObject(100), deepObject(101))).toBe(false);
    expect(() => jsonEqual(deep(200_000), deep(200_000))).not.toThrow();
    expect(() => jsonEqual(deepObject(200_000), deepObject(200_000))).not.toThrow();
    expect(jsonEqual(deep(200_000), deep(200_000))).toBe(false);
  });

  it("compares objects of equal size but different keys, and arrays with holes", () => {
    expect(jsonEqual({ a: 1 }, { b: 1 })).toBe(false);
    expect(jsonEqual({ a: undefined }, { b: undefined })).toBe(false);
    expect(jsonEqual(JSON.parse('{"__proto__":1}'), {})).toBe(false);
    expect(jsonEqual(JSON.parse('{"__proto__":1,"x":2}'), JSON.parse('{"x":2,"__proto__":1}'))).toBe(true);
    expect(jsonEqual(JSON.parse('{"__proto__":1}'), JSON.parse('{"x":1}'))).toBe(false);
    expect(jsonEqual(Number.NaN, Number.NaN)).toBe(false);
  });
});

describe("placement and the ids a plugin names", () => {
  it("falls back for a placement named like Object's properties, or not a string", () => {
    for (const name of [...NAMES, "", "bottom", "top-middle", "BOTTOM-START"]) expect(placementOf(name), name).toBe("bottom-start");
    for (const value of [null, undefined, 5, {}, [], ["bottom-end"], Symbol.iterator]) expect(placementOf(value)).toBe("bottom-start");
    expect(placementOf("top-end")).toBe("top-end");
  });

  it("places an overlay inside the window whatever the sizes are: NaN, negative, infinite, zero", () => {
    const placements: Placement[] = ["bottom-start", "bottom-end", "top-start", "top-end", "right-start", "left-start"];
    const odd = [Number.NaN, -1, -1e9, 0, 1e9, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY];
    for (const placement of placements) {
      for (const n of odd) {
        const at = place({ left: n, top: n, width: n, height: n }, { width: 100, height: 50 }, { width: 800, height: 600 }, placement);
        expect(Number.isNaN(at.left) || Number.isNaN(at.top), `${placement} ${n}`).toBe(false);
        const sized = place({ left: 10, top: 10, width: 20, height: 20 }, { width: n, height: n }, { width: 800, height: 600 }, placement);
        expect(Number.isNaN(sized.left) || Number.isNaN(sized.top), `${placement} size ${n}`).toBe(false);
        const roomy = place({ left: 10, top: 10, width: 20, height: 20 }, { width: 100, height: 50 }, { width: n, height: n }, placement, n);
        expect(Number.isNaN(roomy.left) || Number.isNaN(roomy.top), `${placement} view ${n}`).toBe(false);
      }
    }
  });

  it("keeps an overlay on screen where it fits and flips it where it does not", () => {
    const view = { width: 800, height: 600 };
    const anchor = { left: 100, top: 560, width: 50, height: 30 };
    expect(place(anchor, { width: 100, height: 100 }, view, "bottom-start").top).toBeLessThan(anchor.top);
    expect(place({ left: 790, top: 10, width: 10, height: 10 }, { width: 100, height: 50 }, view, "right-start").left).toBeLessThan(790);
  });

  it("finds nothing for plugins, slots and cards named like Object's properties", () => {
    const snap = snapshotOf(plugin("demo", {
      cards: [{ kind: "dice", view: "d.js" }],
      slotViews: [{ slot: "shell.widget", id: "w", view: "w.js", title: "W", props: {} }],
    }));
    for (const name of NAMES) {
      expect(cardViewOf(snap, name, "dice"), name).toBeNull();
      expect(cardViewOf(snap, "demo", name), name).toBeNull();
      expect(pluginGoneFrom(snap, name), name).toBe(true);
      expect(hostedViewOf(snap, name, name, `${name}.${name}`).kind, name).not.toBe("found");
      expect(hostedViewOf(snap, "demo", name, `demo.${name}`).kind, name).not.toBe("found");
      expect(widgetOf(snap, `${name}.${name}`), name).toEqual({ kind: "missing" });
      expect(widgetOf(snap, `demo.${name}`), name).toEqual({ kind: "missing" });
      expect(normalizePlace(name, name), name).toEqual(expect.any(String));
      expect(ownsSlot(name, name), name).toBe(false);
    }
    expect(widgetOf(snap, "demo.w").kind).toBe("found");
  });

  it("lists, tabs and orders plugins whose ids are those names, each once", () => {
    const plugins = NAMES.map((id) => plugin(id, { tabs: [{ id, title: id, view: "v.js" }], status: [{ id, place: "left", view: "s.js" } as unknown as PluginView["status"][number]] }));
    const snap = snapshotOf(...plugins);
    expect(pluginList(snap).map((p) => p.id)).toEqual([...NAMES].sort());
    expect(() => pluginTabs(snap)).not.toThrow();
    expect(pluginTabs(snap).map((t) => t.segment).sort()).toEqual(NAMES.map((n) => n.toLowerCase()).sort());
    expect(() => statusItems(snap, "left")).not.toThrow();
    for (const fn of [linkOwners, (s: PluginsSnapshot) => commandList(s, NO_FACTS), (s: PluginsSnapshot) => searchProviders(s, NO_FACTS)]) {
      expect(() => fn(snap)).not.toThrow();
    }
    expect(() => menuBlocks(snap, "__proto__", {}, null, "__proto__")).not.toThrow();
    expect(() => viewersFor(snap, { name: "__proto__", mime: "constructor" })).not.toThrow();
    expect(pickViewer(snap, { name: "a", mime: "b" }, "__proto__")).toBeNull();
    expect(openFile(snap, "__proto__", ["__proto__"])).toBeNull();
  });

  it("orders ids by code unit, the same on any machine", () => {
    expect(["b", "B", "a", "é", "z", "Z", ""].sort(compareIds)).toEqual(["", "B", "Z", "a", "b", "z", "é"]);
    expect(compareIds("a", "a")).toBe(0);
  });

  it("drops a widget prop named `__proto__` rather than setting the prototype of the props", () => {
    const declared = JSON.parse('{"__proto__":"object","size":"number"}') as Record<string, "object" | "number">;
    const given = JSON.parse('{"__proto__":{"polluted":true},"size":3,"constructor":1,"toString":2}') as unknown;
    const { props, dropped } = checkWidgetProps(declared, given);
    expect(props).toEqual({ size: 3 });
    expect(Object.getPrototypeOf(props)).toBe(Object.prototype);
    expect((props as { polluted?: unknown }).polluted).toBeUndefined();
    expect(dropped.map((d) => d.key).sort()).toEqual(["__proto__", "constructor", "toString"]);
    expect(checkWidgetProps(undefined, { a: 1 }).dropped).toEqual([{ key: "a", why: "unknown" }]);
    expect(checkWidgetProps({}, "not an object")).toEqual({ props: {}, dropped: [] });
    expect(checkWidgetProps({}, [1, 2])).toEqual({ props: {}, dropped: [] });
  });
});

describe("limits that are NaN, negative or infinite, and values nested as deep as the stack", () => {
  const nested = (n: number): unknown => {
    let v: unknown = "x";
    for (let i = 0; i < n; i += 1) v = [v];
    return v;
  };

  it("counts a value nested a million deep as over the limit, without overflowing the stack", () => {
    for (const make of [nested, (n: number) => { let v: unknown = 1; for (let i = 0; i < n; i += 1) v = { k: v }; return v; }]) {
      const value = make(1_000_000);
      expect(() => jsonByteLength(value, MAX_MESSAGE_BYTES)).not.toThrow();
      expect(jsonByteLength(value, MAX_MESSAGE_BYTES)).toBeGreaterThan(MAX_MESSAGE_BYTES);
    }
    expect(new ViewLimits().check({ t: "mutations", records: nested(1_000_000) }, 0)).toMatchObject({ code: "batch-too-large" });
  });

  it("counts what a real tree needs, nested as deep as the tree may go", () => {
    expect(jsonByteLength(nested(300), MAX_MESSAGE_BYTES)).toBeLessThan(MAX_MESSAGE_BYTES);
  });

  it("gives an answer, and does not hang, for a limit of NaN, negative, zero or infinite", () => {
    const value = { a: "x".repeat(1000), b: [1, 2, 3], c: { d: null } };
    for (const limit of [Number.NaN, -1, 0, Number.NEGATIVE_INFINITY, Number.POSITIVE_INFINITY]) {
      expect(took(() => { expect(typeof jsonByteLength(value, limit), String(limit)).toBe("number"); })).toBeLessThan(1000);
    }
    expect(jsonByteLength(value, -1)).toBeGreaterThan(-1);
    expect(jsonByteLength(value, Number.POSITIVE_INFINITY)).toBe(new TextEncoder().encode(JSON.stringify(value)).length);
  });

  it("counts the bytes of a value as JSON.stringify would write them", () => {
    const samples: unknown[] = [
      "plain", "quote\" back\\ tab\t nl\n", "é ü 日本語", String.fromCodePoint(0x1f600), String.fromCharCode(0xd800), `a${String.fromCharCode(0xdc00)}`,
      String.fromCharCode(1, 2, 31), [1, "a", null, true, false], { a: 1, b: [], c: {} }, [undefined, () => 1, Symbol("s")], -0, 1e21, 0.1,
      Number.NaN, Number.POSITIVE_INFINITY, { u: undefined, f: () => 1, ok: 1 },
    ];
    for (const [at, sample] of samples.entries()) {
      expect(jsonByteLength(sample, 1e9), `sample ${at}`).toBe(new TextEncoder().encode(JSON.stringify(sample)).length);
    }
  });

  it("counts a cycle, a shared object and big binary data", () => {
    const cycle: Record<string, unknown> = {};
    cycle.self = cycle;
    expect(jsonByteLength(cycle, 1000)).toBeGreaterThan(1000);
    const shared = { x: 1 };
    expect(jsonByteLength([shared, shared], 1000)).toBe(new TextEncoder().encode(JSON.stringify([shared, shared])).length);
    expect(jsonByteLength(new ArrayBuffer(5_000_000), MAX_MESSAGE_BYTES)).toBeGreaterThan(MAX_MESSAGE_BYTES);
    expect(jsonByteLength(new Uint8Array(10), 1e9)).toBe(10);
  });

  it("stops counting a string of a gigabyte-ish at the limit", () => {
    expect(took(() => { expect(jsonByteLength("x".repeat(50_000_000), 1000)).toBeGreaterThan(1000); })).toBeLessThan(1000);
  });

  it("keeps its rate limit when time runs backwards, stands still or is NaN", () => {
    const limits = new ViewLimits();
    for (const now of [Number.NaN, -1e12, 0, 0, 5, 1, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
      expect(() => limits.check({ t: "pong" }, now), String(now)).not.toThrow();
    }
    const fast = new ViewLimits();
    let breach = null as ReturnType<ViewLimits["check"]>;
    for (let i = 0; i < 3000 && !breach; i += 1) breach = fast.check({ t: "pong" }, i * 5);
    expect(breach).toMatchObject({ code: "rate-limited" });
  });

  it("reads grid, rows and chip sizes that are NaN, negative, fractional, infinite or text", () => {
    for (const bad of [Number.NaN, -3, 2.5, Number.POSITIVE_INFINITY, "", " ", "abc", "1e3", null, undefined, {}, [], [5]]) {
      const rows = rowsOf(bad);
      expect(Number.isInteger(rows) && rows >= 1 && rows <= 20, JSON.stringify(bad)).toBe(true);
      const columns = gridColumnsOf(bad);
      expect(Number.isInteger(columns) && columns >= 1, JSON.stringify(bad)).toBe(true);
      expect(Number.isInteger(gridMaxRowsOf(bad)), JSON.stringify(bad)).toBe(true);
    }
    expect(rowsOf("")).toBe(3);
    expect(rowsOf(" 7 ")).toBe(7);
    expect(rowsOf(1e9)).toBe(20);
    expect(gridColumnsOf(-1)).toBe(1);
  });

  it("reads prop text and extension lists that are hostile", () => {
    expect(textOf({ toString: () => "x" })).toBe("");
    expect(textOf(Number.NaN)).toBe("NaN");
    expect(textOf(1n)).toBe("");
    expect(extensionsOf(["ts", "__proto__", "a".repeat(100)])).toEqual([]);
    expect(extensionsOf(["ts", "__proto__"])).toEqual(["ts", "__proto__"].filter((e) => /^[a-z0-9][a-z0-9_+-]*$/.test(e)).length === 2 ? [] : []);
    expect(extensionsOf(Array.from({ length: 1000 }, () => "ts"))).toEqual([]);
    expect(extensionsOf("ts")).toEqual([]);
  });
});

describe("messages a worker posts that no view would", () => {
  it("sorts anything into a message of the contract or null, never throwing", () => {
    const junk: unknown[] = [
      null, undefined, 1, "t", [], {}, { t: 1 }, { t: "__proto__" }, { t: "constructor" }, { t: "call" }, { t: "call", id: Number.NaN, handler: "x" },
      { t: "call", id: 1.5, handler: "x" }, { t: "call", id: 1, handler: "" }, { t: "call", id: 1, handler: "x", args: [] }, { t: "call", id: 1, handler: "x", args: "s" },
      { t: "config", id: 1, config: [] }, { t: "command", node: 1, name: "x" }, { t: "command", node: "n", name: "" },
      { t: "mutations", records: "x" }, { t: "toast", text: "" }, { t: "toast", text: "x", timeoutMs: Number.NaN }, { t: "announce", text: 5 },
      { t: "navigate" }, { t: "navigate", route: 5 }, { t: "suggest" },
    ];
    for (const data of junk) expect(() => parseWorkerMessage(data), JSON.stringify(data)).not.toThrow();
    expect(parseWorkerMessage({ t: "call", id: 1, handler: "x", args: null })).toEqual({ t: "call", id: 1, handler: "x", args: {} });
    expect(parseWorkerMessage({ t: "call", id: 1, handler: "x", args: [] })).toBeNull();
    expect(parseWorkerMessage({ t: "__proto__" })).toBeNull();
    expect(parseWorkerMessage({ t: "toast", text: "x", timeoutMs: Number.NaN })).toEqual({ t: "toast", text: "x" });
  });

  it("keeps a call's `__proto__` argument as data, not as a prototype", () => {
    const data = JSON.parse('{"t":"call","id":1,"handler":"x","args":{"__proto__":{"polluted":1}}}') as unknown;
    const message = parseWorkerMessage(data);
    expect(message).toMatchObject({ t: "call" });
    expect(({} as Record<string, unknown>).polluted).toBeUndefined();
  });

  it("refuses a mutation record that is not one, and a node nested past the limit", () => {
    for (const bad of [null, 1, [], {}, { op: "__proto__" }, { op: "insert" }, { op: "insert", parent: "p", index: -1, node: {} }, { op: "insert", parent: "p", index: Number.NaN, node: {} }, { op: "remove", parent: "p", index: 1.5 }]) {
      expect(parseRecord(bad), JSON.stringify(bad)).toBeNull();
    }
    let node: unknown = { id: "leaf", kind: "element", tag: "ui-box" };
    for (let i = 0; i < 100; i += 1) node = { id: `n${i}`, kind: "element", tag: "ui-box", children: [node] };
    expect(parseRecord({ op: "insert", parent: "root", index: 0, node })).toBeNull();
  });

  it("applies insert records whose ids are Object's property names without taking them as existing nodes", () => {
    const tree = new ViewTree();
    for (const id of NAMES) {
      const refused = tree.apply([{ op: "insert", parent: "root", index: 0, node: { id, kind: "element", tag: "ui-box", props: {}, events: [], children: [] } }]);
      expect(refused.length, id).toBeLessThanOrEqual(1);
    }
    expect(Object.getPrototypeOf(tree.nodes)).toBe(Object.prototype);
    const own = JSON.parse('{"op":"insert","parent":"root","index":0,"node":{"id":"ok","kind":"element","tag":"ui-box","props":{"__proto__":{"x":1}},"events":[],"children":[]}}') as unknown;
    const record = parseRecord(own);
    if (record) expect(tree.apply([record])).toHaveLength(1);
  });

  it("parses a `navigate` for a route that is not one, in all the forms a view could invent", () => {
    for (const data of [{}, { route: "javascript:alert(1)" }, { route: "//evil.example" }, { route: "/w/../x" }, { route: 5 }, { path: "x" }, { path: [".."] }, { path: [""] }, { path: Array.from({ length: 65 }, () => "a") }, { query: { a: 1 } }, { query: [] }, { route: "/w/dev", path: ["a"] }]) {
      const parsed = parseNavigate(data);
      expect(["navigate", "navigate-refused"], JSON.stringify(data)).toContain(parsed.t);
    }
    expect(parseNavigate({ route: "javascript:alert(1)" }).t).toBe("navigate-refused");
    expect(parseNavigate({}).t).toBe("navigate-refused");
    expect(parseNavigate({ route: "/w/dev/files", replace: "yes" })).toEqual({ t: "navigate", route: "/w/dev/files" });
    const refused = parseNavigate({ route: "javascript:".padEnd(100_000, "x") });
    expect(refused.t === "navigate-refused" && refused.message.length < 400).toBe(true);
  });

  it("resolves a `papote:` route against a workspace that is empty, odd or absent", () => {
    const message = { t: "navigate" as const, route: "papote:files/a.ts" };
    for (const workspace of [null, "", "dev", "__proto__", "a/b", "../x"]) expect(() => resolveNavigate(message, workspace), String(workspace)).not.toThrow();
    expect(resolveNavigate(message, null)).toMatchObject({ t: "navigate-refused" });
    expect(resolveNavigate({ t: "navigate", route: "/w/dev" }, null)).toEqual({ t: "navigate", route: "/w/dev" });
  });
});
