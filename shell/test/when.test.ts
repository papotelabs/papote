import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { describe, expect, it } from "vitest";
import { globMatch } from "../src/plugins/glob";
import { pluginTabs, statusItems } from "../src/plugins/slots";
import { NO_FACTS, jsonEqual, whenHolds } from "../src/plugins/when";

function plugin(id: string, over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: id, version: "0.1.0", description: "", added: null, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}
const snapshot = (...plugins: PluginView[]): PluginsSnapshot => ({ plugins: Object.fromEntries(plugins.map((p) => [p.id, p])) });

describe("globMatch", () => {
  it("reads **, *, ?, braces and sets on / paths", () => {
    expect(globMatch("**/*.rs", "server/src/main.rs")).toBe(true);
    expect(globMatch("**/*.rs", "main.rs")).toBe(true);
    expect(globMatch("src/*.rs", "src/a/b.rs")).toBe(false);
    expect(globMatch("src/**", "src/a/b.rs")).toBe(true);
    expect(globMatch("*.{md,txt}", "notes/a.txt")).toBe(true);
    expect(globMatch("file?.c", "file1.c")).toBe(true);
    expect(globMatch("[!a]*.c", "b.c")).toBe(true);
    expect(globMatch("[!a]*.c", "a.c")).toBe(false);
  });

  it("matches a pattern without / against the name, as .gitignore does", () => {
    expect(globMatch("*.csv", "data/x.csv")).toBe(true);
    expect(globMatch("*.csv", "data.csv/x.txt")).toBe(false);
  });

  it("takes regular expression characters as text, and refuses what it cannot read", () => {
    expect(globMatch("a+b(1).ts", "a+b(1).ts")).toBe(true);
    expect(globMatch("a.ts", "abts")).toBe(false);
    expect(globMatch("{a,b", "a")).toBe(false);
    expect(globMatch("[abc", "a")).toBe(false);
    expect(globMatch("", "")).toBe(false);
    expect(globMatch("x".repeat(600), "x".repeat(600))).toBe(false);
  });
});

describe("whenHolds", () => {
  const p = plugin("p", { workspaceHas: { "docs/wiki": true, "Cargo.toml": false } });

  it("holds with no when, and ANDs every fact", () => {
    expect(whenHolds(undefined, p, NO_FACTS)).toBe(true);
    expect(whenHolds({ file: "**/*.md", workspaceHas: ["docs/wiki"] }, p, { file: "a/b.md" })).toBe(true);
    expect(whenHolds({ file: "**/*.md", workspaceHas: ["Cargo.toml"] }, p, { file: "a/b.md" })).toBe(false);
  });

  it("needs an open file for `file`", () => {
    expect(whenHolds({ file: "**" }, p, NO_FACTS)).toBe(false);
    expect(whenHolds({ file: "**/*.rs" }, p, { file: "a.md" })).toBe(false);
  });

  it("reads workspaceHas from the plugin's own map: an unknown path is false, Object's names too", () => {
    expect(whenHolds({ workspaceHas: ["missing"] }, p, NO_FACTS)).toBe(false);
    expect(whenHolds({ workspaceHas: ["constructor"] }, p, NO_FACTS)).toBe(false);
  });

  it("reads `setting` from the plugin's settings values: equal JSON holds, a missing key or value does not", () => {
    expect(whenHolds({ setting: { linkLimit: 50 } }, p, NO_FACTS)).toBe(false); // not added: settings null
    const withSettings = plugin("s", {
      settings: {
        file: ".papote/settings/s.json", overridden: [], fileError: null, issues: [], readOnly: null,
        values: { linkLimit: 50, mode: "fast", globs: ["*.md"], nested: { a: 1, b: [true] } },
      },
    });
    expect(whenHolds({ setting: { linkLimit: 50, mode: "fast" } }, withSettings, NO_FACTS)).toBe(true);
    expect(whenHolds({ setting: { globs: ["*.md"], nested: { b: [true], a: 1 } } }, withSettings, NO_FACTS)).toBe(true);
    expect(whenHolds({ setting: { linkLimit: 51 } }, withSettings, NO_FACTS)).toBe(false);
    expect(whenHolds({ setting: { linkLimit: "50" } }, withSettings, NO_FACTS)).toBe(false);
    expect(whenHolds({ setting: { missing: null } }, withSettings, NO_FACTS)).toBe(false);
    expect(whenHolds({ setting: { constructor: {} } }, withSettings, NO_FACTS)).toBe(false);
  });

  it("compares JSON by value", () => {
    expect(jsonEqual([1, [2]], [1, [2]])).toBe(true);
    expect(jsonEqual([1], [1, 2])).toBe(false);
    expect(jsonEqual({ a: 1 }, { a: 1, b: 2 })).toBe(false);
    expect(jsonEqual({ a: undefined }, { b: undefined })).toBe(false);
    expect(jsonEqual(null, {})).toBe(false);
    expect(jsonEqual([], {})).toBe(false);
  });

  it("matches `context`: a string is a glob, a boolean must be equal", () => {
    const facts = { file: null, context: { path: "src/a.rs", dir: false } };
    expect(whenHolds({ context: { path: "**/*.rs", dir: false } }, p, facts)).toBe(true);
    expect(whenHolds({ context: { dir: true } }, p, facts)).toBe(false);
    expect(whenHolds({ context: { path: "**/*.md" } }, p, facts)).toBe(false);
    expect(whenHolds({ context: { dir: false } }, p, { file: null, context: { dir: "false" } })).toBe(false);
    expect(whenHolds({ context: { link: "*" } }, p, facts)).toBe(false);
    expect(whenHolds({ context: { dir: false } }, p, NO_FACTS)).toBe(false);
  });
});

describe("when on tabs and status items", () => {
  const p = plugin("p", {
    workspaceHas: { wiki: true },
    tabs: [
      { id: "always", title: "A", view: "a.js" },
      { id: "rs", title: "R", view: "r.js", when: { file: "**/*.rs" } },
      { id: "wiki", title: "W", view: "w.js", when: { workspaceHas: ["wiki"] } },
    ],
    status: [
      { id: "s1", side: "left", area: "status", value: null, when: { setting: { x: 1 } } },
      { id: "s2", side: "left", area: "status", value: null, when: { file: "*.md" } },
      { id: "s3", side: "left", area: "status", value: null },
    ],
  });

  it("leaves out a tab whose when fails, and lists every tab with null facts", () => {
    expect(pluginTabs(snapshot(p)).map((t) => t.segment)).toEqual(["always", "wiki"]);
    expect(pluginTabs(snapshot(p), { file: "a/b.rs" }).map((t) => t.segment)).toEqual(["always", "rs", "wiki"]);
    expect(pluginTabs(snapshot(p), null).map((t) => t.segment)).toEqual(["always", "rs", "wiki"]);
  });

  it("keeps a hidden tab's id from another plugin", () => {
    const q = plugin("q", { tabs: [{ id: "rs", title: "Q", view: "q.js" }] });
    expect(pluginTabs(snapshot(p, q)).map((t) => `${t.plugin.id}:${t.segment}`)).toEqual(["p:always", "p:wiki"]);
  });

  it("shows only the status items whose when holds", () => {
    expect(statusItems(snapshot(p), "left").map((s) => s.item.id)).toEqual(["s3"]);
    expect(statusItems(snapshot(p), "left", { file: "README.md" }).map((s) => s.item.id)).toEqual(["s2", "s3"]);
  });
});
