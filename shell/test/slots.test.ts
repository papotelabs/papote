import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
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

  it("puts the model providers' tabs right after Claude's by default", () => {
    const tab = (id: string) => plugin(id, { tabs: [{ id, title: id, view: "v.js" }, { id: `${id}-2`, title: id, view: "v.js" }] });
    const tabs = pluginTabs(snapshot(tab("runner"), tab("openai"), tab("monitor"), tab("claude"), tab("browser"), tab("mistral")));
    expect(tabs.map((t) => t.segment)).toEqual([
      "browser", "browser-2", "claude", "claude-2", "openai", "openai-2", "mistral", "mistral-2", "monitor", "monitor-2", "runner", "runner-2",
    ]);
    // Without Claude the group keeps Claude's place.
    expect(pluginTabs(snapshot(tab("runner"), tab("openai"), tab("browser"))).map((t) => t.segment)).toEqual([
      "browser", "browser-2", "openai", "openai-2", "runner", "runner-2",
    ]);
  });

  it("finds the tab an address names; the workspace alone is its first tab", () => {
    const tabs = pluginTabs(snapshot(demo));
    expect(tabAt(tabs, null)?.tab.id).toBe("dice");
    expect(tabAt(tabs, "dice")?.tab.id).toBe("dice");
    expect(tabAt(tabs, "wiki")).toBeNull();
    expect(tabAt([], null)).toBeNull();
    // The workspace alone opens the first plugin by id, not the group TAB_GROUPS moved first.
    const two = (id: string) => plugin(id, { tabs: [{ id, title: id, view: "v.js" }, { id: `${id}-2`, title: id, view: "v.js" }] });
    const grouped = pluginTabs(snapshot(two("openai"), two("dashboard"), two("wiki")));
    expect(grouped[0]?.segment).toBe("openai");
    expect(tabAt(grouped, null)?.segment).toBe("dashboard");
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
