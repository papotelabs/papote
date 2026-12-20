import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { TabEntry } from "@bindings/TabEntry";
import { describe, expect, it } from "vitest";
import { cardViewOf, pluginTabs, statusItems, tabAt } from "../src/plugins/slots";
import { parseRoute, workspaceHref } from "../src/state/routes";

function plugin(id: string, over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: id, version: "0.1.0", description: "", added: null, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}

const snapshot = (...plugins: PluginView[]): PluginsSnapshot => ({ plugins: Object.fromEntries(plugins.map((p) => [p.id, p])) });

describe("plugin slots", () => {
  const demo = plugin("demo", {
    tabs: [{ id: "dice", title: "Dice", icon: "dices", view: "views/tab.js" }],
    status: [
      { id: "rolls", title: "Dice rolls", side: "right", area: "status", value: { text: "0 rolls", tone: "neutral" } },
      { id: "left", side: "left", area: "status", value: null },
    ],
    cards: [{ kind: "dice", view: "cards/dice.js" }],
  });

  it("lists tabs by plugin id, addressed by their bare id, first claim wins", () => {
    const other = plugin("another", { tabs: [{ id: "dice", title: "Other dice", view: "v.js" }, { id: "settings", title: "S", view: "s.js" }] });
    const tabs = pluginTabs(snapshot(demo, other));
    expect(tabs.map((t) => [t.plugin.id, t.segment])).toEqual([["another", "dice"]]);
    expect(pluginTabs(snapshot(demo)).map((t) => t.segment)).toEqual(["dice"]);
  });

  it("keeps the provider plugins' tabs together, at the first one's place", () => {
    const tabbed = (id: string) => plugin(id, { tabs: [{ id, title: id, view: "v.js" }] });
    const ids = ["wiki", "gemini", "openai", "files", "claude", "git", "mistral", "browser", "mammouth", "dashboard"];
    const tabs = pluginTabs(snapshot(...ids.map(tabbed)));
    expect(tabs.map((t) => t.segment)).toEqual(["browser", "claude", "gemini", "mammouth", "mistral", "openai", "dashboard", "files", "git", "wiki"]);
    expect(pluginTabs(snapshot(tabbed("git"), tabbed("gemini"), tabbed("files"))).map((t) => t.segment)).toEqual(["files", "gemini", "git"]);
    expect(pluginTabs(snapshot(tabbed("git"), tabbed("files"))).map((t) => t.segment)).toEqual(["files", "git"]);
  });

  it("finds the tab an address names; the workspace alone is its first tab", () => {
    const tabs = pluginTabs(snapshot(demo));
    expect(tabAt(tabs, null)?.tab.id).toBe("dice");
    expect(tabAt(tabs, "dice")?.tab.id).toBe("dice");
    expect(tabAt(tabs, "wiki")).toBeNull();
    expect(tabAt([], null)).toBeNull();
    expect(workspaceHref("dev", "c_1", "dice")).toBe("/w/dev/dice?c=c_1");
    expect(parseRoute("/w/dev/dice")).toEqual({ name: "workspace", slug: "dev", tab: "dice", path: [] });
  });

  it("puts status items on their side and leaves out a failed plugin's", () => {
    const snap = snapshot(demo);
    expect(statusItems(snap, "right").map((s) => [s.item.id, s.index])).toEqual([["rolls", 0]]);
    expect(statusItems(snap, "left").map((s) => s.item.id)).toEqual(["left"]);
    expect(statusItems(snapshot({ ...demo, state: "failed" }), "right")).toEqual([]);
  });

  it("draws a header item in the top bar only, whatever its side", () => {
    const shot = plugin("screenshot", {
      status: [
        { id: "camera", title: "Screenshot", icon: "camera", side: "left", area: "header", view: "views/camera.js", value: null },
        { id: "count", side: "right", area: "status", value: null },
      ],
    });
    const snap = snapshot(demo, shot);
    expect(statusItems(snap, "header").map((s) => [s.plugin.id, s.item.id, s.index])).toEqual([["screenshot", "camera", 0]]);
    expect(statusItems(snap, "left").map((s) => s.item.id)).toEqual(["left"]);
    expect(statusItems(snap, "right").map((s) => s.item.id)).toEqual(["rolls", "count"]);
    expect(statusItems(snapshot({ ...shot, state: "failed" }), "header")).toEqual([]);
  });

  it("draws a workspace item after the workspace switcher only, whatever its side", () => {
    const git = plugin("git", {
      status: [
        { id: "branch", title: "Branch", icon: "git-branch", side: "right", area: "workspace", view: "views/branch.js", value: null },
        { id: "cam", side: "left", area: "header", value: null },
      ],
    });
    const snap = snapshot(demo, git);
    expect(statusItems(snap, "workspace").map((s) => [s.plugin.id, s.item.id, s.index])).toEqual([["git", "branch", 0]]);
    expect(statusItems(snap, "header").map((s) => s.item.id)).toEqual(["cam"]);
    expect(statusItems(snap, "right").map((s) => s.item.id)).toEqual(["rolls"]);
    expect(statusItems(snap, "left").map((s) => s.item.id)).toEqual(["left"]);
    expect(statusItems(snapshot({ ...git, state: "failed" }), "workspace")).toEqual([]);
  });

  it("finds a card's view within its owner only", () => {
    const snap = snapshot(demo);
    expect(cardViewOf(snap, "demo", "dice")).toBe("cards/dice.js");
    expect(cardViewOf(snap, "demo", "coin")).toBeNull();
    expect(cardViewOf(snap, "git", "dice")).toBeNull();
    expect(cardViewOf(undefined, "demo", "dice")).toBeNull();
  });
});

describe("a tab's after", () => {
  const tab = (id: string, after?: string, over: Partial<TabEntry> = {}): TabEntry =>
    ({ id, title: id, view: "v.js", ...(after === undefined ? {} : { after }), ...over });
  const order = (...plugins: PluginView[]) => pluginTabs(snapshot(...plugins), null).map((t) => t.segment);

  it("moves a tab behind the last tab of the plugin it names", () => {
    const anthropic = plugin("anthropic", { tabs: [tab("api", "claude")] });
    const claude = plugin("claude", { tabs: [tab("claude"), tab("usage")] });
    expect(order(anthropic, claude, plugin("docker", { tabs: [tab("docker")] }))).toEqual(["claude", "usage", "api", "docker"]);
  });

  it("keeps the id order among the tabs following one plugin; a tab following a moved one goes just behind it", () => {
    const a = plugin("a", { tabs: [tab("a1", "z")] });
    const b = plugin("b", { tabs: [tab("b1", "z")] });
    const c = plugin("c", { tabs: [tab("c1", "a")] });
    const z = plugin("z", { tabs: [tab("z1")] });
    expect(order(a, b, c, z, plugin("m", { tabs: [tab("m1")] }))).toEqual(["m1", "z1", "a1", "c1", "b1"]);
  });

  it("leaves the tab in its id place when the plugin is absent, has no tab, or is its own", () => {
    const a = plugin("a", { tabs: [tab("a1", "gone")] });
    const b = plugin("b", { tabs: [tab("b1", "empty")] });
    const c = plugin("c", { tabs: [tab("c1"), tab("c2", "c")] });
    expect(order(a, b, c, plugin("empty"), plugin("d", { tabs: [tab("d1")] }))).toEqual(["a1", "b1", "c1", "c2", "d1"]);
  });

  it("leaves the tabs of a cycle in their id places, and a tab following one of them still moves", () => {
    const a = plugin("a", { tabs: [tab("a1", "c")] });
    const b = plugin("b", { tabs: [tab("b1", "d")] });
    const c = plugin("c", { tabs: [tab("c1", "d")] });
    const d = plugin("d", { tabs: [tab("d1", "c")] });
    expect(order(a, b, c, d, plugin("e", { tabs: [tab("e1")] }))).toEqual(["c1", "a1", "d1", "b1", "e1"]);
  });

  it("places a tab before its when hides it", () => {
    const anthropic = plugin("anthropic", { tabs: [tab("api", "claude", { when: { setting: { showTab: true } } })] });
    const claude = plugin("claude", { tabs: [tab("claude", undefined, { when: { setting: { showTab: true } } })] });
    expect(pluginTabs(snapshot(anthropic, claude)).map((t) => t.segment)).toEqual([]);
    expect(order(anthropic, claude)).toEqual(["claude", "api"]);
  });
});
