// Hosting `shell.widget` in a `ui-slot`: which widget a contribution names (plugins/slotViews.ts)
// and the checking of the props against its declaration (plugins/widgetProps.ts).

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { SlotViewEntry } from "@bindings/SlotViewEntry";
import { describe, expect, it } from "vitest";
import { widgetOf } from "../src/plugins/slotViews";
import { checkWidgetProps, droppedPropWarning } from "../src/plugins/widgetProps";

const grant = { plugin: "x" } as unknown as PluginGrant;

function plugin(id: string, over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: id, version: "0.1.0", description: "", added: grant, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}
const snapshot = (...plugins: PluginView[]): PluginsSnapshot => ({ plugins: Object.fromEntries(plugins.map((p) => [p.id, p])) });

const clock: SlotViewEntry = { slot: "shell.widget", id: "clock", title: "Clock", view: "widgets/clock.js", props: { zone: "string", size: "integer" } };
const host = plugin("clocks", { slotViews: [clock, { slot: "dashboard.panel", id: "clock", view: "p.js" }] });

describe("which widget a ui-slot runs", () => {
  it("finds a widget of any added plugin, by its slot and id", () => {
    expect(widgetOf(snapshot(host), "clocks.clock")).toEqual({ kind: "found", plugin: host, entry: clock });
  });

  it("finds nothing for a plugin not added, an unknown id, a lent panel or a malformed name", () => {
    const missing = { kind: "missing" };
    expect(widgetOf(snapshot({ ...host, added: null }), "clocks.clock")).toEqual(missing);
    expect(widgetOf(snapshot(host), "clocks.other")).toEqual(missing);
    expect(widgetOf(snapshot(plugin("p", { slotViews: [{ slot: "dashboard.panel", id: "w", view: "p.js" }] })), "p.w")).toEqual(missing);
    for (const bad of ["", "clocks", ".clock", "clocks.", "constructor.clock"]) expect(widgetOf(snapshot(host), bad)).toEqual(missing);
    expect(widgetOf(undefined, "clocks.clock")).toEqual(missing);
  });
});

describe("the props a widget gets", () => {
  const declared = clock.props;

  it("keeps declared props of the right type", () => {
    expect(checkWidgetProps(declared, { zone: "UTC", size: 3 })).toEqual({ props: { zone: "UTC", size: 3 }, dropped: [] });
  });

  it("drops an unknown key and a value of the wrong type", () => {
    const { props, dropped } = checkWidgetProps(declared, { zone: 5, size: 1.5, extra: "x" });
    expect(props).toEqual({});
    expect(dropped).toEqual([{ key: "zone", why: "type" }, { key: "size", why: "type" }, { key: "extra", why: "unknown" }]);
  });

  it("checks each declared type", () => {
    const all = { s: "string", n: "number", i: "integer", b: "boolean", o: "object", a: "array" } as const;
    const good = { s: "", n: 1.5, i: -2, b: false, o: {}, a: [] };
    expect(checkWidgetProps(all, good).dropped).toEqual([]);
    const bad = { s: 1, n: "1", i: "1", b: 0, o: [], a: {} };
    expect(checkWidgetProps(all, bad).props).toEqual({});
    expect(checkWidgetProps(all, { n: Number.NaN, i: Number.POSITIVE_INFINITY, o: null }).props).toEqual({});
  });

  it("gives nothing when the context is no object or the widget declares nothing", () => {
    expect(checkWidgetProps(declared, "zone").props).toEqual({});
    expect(checkWidgetProps(declared, [1]).props).toEqual({});
    expect(checkWidgetProps({}, { zone: "UTC" })).toEqual({ props: {}, dropped: [{ key: "zone", why: "unknown" }] });
    expect(checkWidgetProps(undefined, { zone: "UTC" }).props).toEqual({});
  });

  it("does not take Object's own names for declared props", () => {
    expect(checkWidgetProps(declared, { constructor: "x", toString: 1 }).props).toEqual({});
  });

  it("warns with the plugin, the widget and the prop name, never the value", () => {
    const line = droppedPropWarning("clocks", "clock", { key: "zone", why: "type" });
    expect(line).toContain("clocks");
    expect(line).toContain("clock");
    expect(line).toContain("zone");
  });
});
