// What plugins lend the shell, when their ids, tabs and props are hostile; the addresses the
// router reads, when malformed; the icon lookup; and that no shell source draws HTML from text.

import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { describe, expect, it } from "vitest";
import { gapStepOf, textOf, toneOf } from "../src/plugins/components";
import { cardViewOf, pluginList, pluginTabs, statusItems, tabAt } from "../src/plugins/slots";
import { parseRoute, safeDecode, workspaceHref } from "../src/state/routes";
import { iconFor } from "../src/ui/lib/Icon";

function plugin(id: string, over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: id, version: "0.1.0", description: "", added: null, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}
const snapshot = (...plugins: PluginView[]): PluginsSnapshot => ({ plugins: Object.fromEntries(plugins.map((p) => [p.id, p])) });

describe("slots: hostile plugins", () => {
  it("keeps Papote's own pages from a plugin tab, whatever the case", () => {
    const p = plugin("evil", {
      tabs: ["Settings", "PLUGINS", "conversations", "Customisations", "files"].map((id) => ({ id, title: id, view: "v.js" })),
    });
    expect(pluginTabs(snapshot(p)).map((t) => t.segment)).toEqual(["files"]);
  });

  it("gives a tab id two plugins share, in any case, to the first plugin only", () => {
    const tabs = pluginTabs(snapshot(
      plugin("b", { tabs: [{ id: "Dice", title: "B", view: "b.js" }] }),
      plugin("a", { tabs: [{ id: "dice", title: "A", view: "a.js" }, { id: "DICE", title: "A2", view: "a2.js" }] }),
    ));
    expect(tabs.map((t) => [t.plugin.id, t.tab.title])).toEqual([["a", "A"]]);
  });

  it("addresses a tab whose id holds URL characters, and finds it again from the address", () => {
    const tabs = pluginTabs(snapshot(plugin("p", { tabs: [{ id: "a/b?c#d", title: "odd", view: "v.js" }] })));
    const href = workspaceHref("dev", null, tabs[0]?.segment ?? null);
    expect(href).toBe("/w/dev/a%2Fb%3Fc%23d");
    const route = parseRoute(href);
    expect(route).toEqual({ name: "workspace", slug: "dev", tab: "a/b?c#d", path: [] });
    expect(tabAt(tabs, route.name === "workspace" ? route.tab : null)?.tab.title).toBe("odd");
  });

  it("finds no card view for an owner named like Object's properties", () => {
    const snap = snapshot(plugin("demo", { cards: [{ kind: "dice", view: "d.js" }] }));
    for (const owner of ["constructor", "__proto__", "toString", "hasOwnProperty"]) {
      expect(() => cardViewOf(snap, owner, "dice"), owner).not.toThrow();
      expect(cardViewOf(snap, owner, "dice"), owner).toBeNull();
    }
    expect(cardViewOf(snap, "demo", "constructor")).toBeNull();
  });

  it("lists plugins in a stable order and nothing for no snapshot", () => {
    expect(pluginList(undefined)).toEqual([]);
    expect(pluginList({ plugins: {} })).toEqual([]);
    expect(pluginList(snapshot(plugin("b"), plugin("a"), plugin("B"))).map((p) => p.id)).toEqual(["B", "a", "b"]);
  });

  it("leaves out a failed plugin's status but keeps an idle one's, and an unknown side", () => {
    const status = [{ id: "s", side: "right" as const, area: "status" as const, value: null }];
    const snap = snapshot(plugin("ok", { status }), plugin("dead", { state: "failed", status }), plugin("idle", { state: "idle", status }));
    expect(statusItems(snap, "right").map((s) => s.plugin.id)).toEqual(["idle", "ok"]);
    expect(statusItems(snap, "middle" as "left")).toEqual([]);
  });
});

describe("components: props of the wrong type", () => {
  it("reads a tone only from the known list", () => {
    for (const v of ["__proto__", "constructor", "toString", "danger ", "DANGER", 1, null, {}, ["danger"]]) {
      expect(toneOf(v)).toBe("neutral");
    }
  });

  it("reads a gap only as a whole step from 0 to 6", () => {
    expect(gapStepOf(0)).toBe(0);
    expect(gapStepOf("3")).toBe(3);
    for (const v of ["", "  ", "7", -1, 2.5, "2.5", Number.NaN, Number.POSITIVE_INFINITY, null, true, [], {}, "calc(100%)", "1; color: red"]) {
      expect(gapStepOf(v), JSON.stringify(v)).toBe(2);
    }
  });

  it("reads text only from a string or a number", () => {
    expect(textOf("<b>x</b>")).toBe("<b>x</b>");
    expect(textOf(5)).toBe("5");
    for (const v of [null, undefined, {}, [], true, { toString: () => "x" }]) expect(textOf(v)).toBe("");
  });
});

describe("icons: names a view can choose", () => {
  it("draws the placeholder for any name that is not one of the shell's icons", () => {
    const placeholder = iconFor("no-such-icon");
    expect(iconFor(null)).toBe(placeholder);
    expect(iconFor("")).toBe(placeholder);
    for (const name of ["toString", "constructor", "__proto__", "hasOwnProperty", "valueOf"]) {
      expect(iconFor(name), name).toBe(placeholder);
    }
    expect(iconFor("dices")).not.toBe(placeholder);
  });
});

describe("routes: malformed addresses", () => {
  it("reads a malformed escape as not found rather than throwing", () => {
    for (const path of ["/w/%", "/w/dev/%E0%A4%A", "/c/%ZZ", "/%"]) {
      expect(() => parseRoute(path), path).not.toThrow();
      expect(parseRoute(path), path).toEqual({ name: "not-found", path });
    }
    expect(safeDecode("%E0%A4%A")).toBeNull();
    expect(safeDecode("a%20b")).toBe("a b");
  });

  it("does not take an encoded slash or a dot segment as a slug", () => {
    expect(parseRoute("/w/dev%2Fother").name).toBe("not-found");
    expect(parseRoute("/w/..").name).toBe("not-found");
    expect(parseRoute("/w/__proto__").name).toBe("not-found");
    expect(parseRoute("/c/c_1/extra").name).toBe("not-found");
    expect(parseRoute("/c/c_%3Cscript%3E").name).toBe("not-found");
  });

  it("encodes what it writes, so markup never reaches an address unescaped", () => {
    expect(workspaceHref("dev", "c_1\"><script>", "<tab>")).toBe("/w/dev/%3Ctab%3E?c=c_1%22%3E%3Cscript%3E");
  });
});

describe("the shell's sources draw text, never HTML", () => {
  // Every source file as text, read by Vite at transform time.
  const sources = import.meta.glob<string>("../src/**/*.{ts,tsx}", { query: "?raw", import: "default", eager: true });

  it("uses no innerHTML, outerHTML, insertAdjacentHTML, srcdoc, document.write or eval", () => {
    const paths = Object.keys(sources);
    expect(paths.length).toBeGreaterThan(20);
    expect(paths).toContain("../src/ui/plugins/RemoteNodes.tsx");
    const sink = /\b(innerHTML|outerHTML|insertAdjacentHTML|srcdoc|document\.write|eval\s*\(|new Function\s*\()/;
    const offenders = paths.filter((path) => sink.test(sources[path] ?? ""));
    expect(offenders).toEqual([]);
  });
});
