// @vitest-environment jsdom
// A tab's pane above the page at a narrow width (Panes.tsx's TabPane): one whose view sizes itself
// is as tall as its content up to a share of the page; one whose view `fills` (a list sized by its
// box, Git's Changes) takes half the page, its content scrolling inside, rather than shrink to
// its head. Container queries and `:has()` are not laid out here: the classes are what is checked.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { PluginPane } from "../src/plugins/contributions";

vi.mock("../src/ui/plugins/RemoteView", () => ({ RemoteView: () => null }));

const { TabPane } = await import("../src/ui/plugins/Panes");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function changesPane(): PluginPane {
  const pane = { id: "changes", title: "Changes", bar: "tab:git" as const, view: "views/pane.js" };
  const plugin = {
    id: "git", name: "Git", version: "0.1.0", description: "", added: { plugin: "git" } as unknown as PluginGrant, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [pane],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
  } as PluginView;
  return { plugin, pane, key: "git:changes" };
}

describe("a tab's pane above a narrow page", () => {
  it("is capped at its share, and takes half the page when its view fills", () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(TabPane, { workspace: "w", snapshot: undefined, entry: changesPane(), route: { tab: "git", path: [], query: {} } }), host);
    const classes = host.querySelector("#tab-pane")?.className.split(/\s+/) ?? [];
    expect(classes).toContain("@max-regular:max-block-[38%]");
    expect(classes).toContain("@max-regular:fills:block-[50%]");
    expect(classes).toContain("@max-regular:fills:max-block-[50%]");
    // Beside the page (wide), no height of its own.
    expect(classes.filter((c) => c.startsWith("block-") || c.startsWith("fills:"))).toEqual([]);
  });
});
