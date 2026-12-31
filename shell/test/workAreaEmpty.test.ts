// @vitest-environment jsdom
// The work area's empty state (ui/frame/WorkArea.tsx): the `workspace/<slug>/plugins` snapshot lists
// every plugin found, with `added: null` for those not added, so only an added one counts: a
// workspace with plugins found but none added says it has no plugins, not that they lend no tab.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const h = vi.hoisted((): { plugins: Record<string, unknown> } => ({ plugins: {} }));
vi.mock("../src/state/router", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/router")>()),
  route: () => ({ name: "workspace", slug: "pizza", tab: null, path: [] }),
  navigate: () => undefined,
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: { plugins: h.plugins } }),
}));

const { WorkArea } = await import("../src/ui/frame/WorkArea");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  h.plugins = {};
});

/** A plugin as the snapshot lists it: no tab, added or not. */
function plugin(id: string, added: boolean): unknown {
  return {
    id, name: id, version: "1.0.0", description: "", keywords: [], warnings: [], added: added ? { permissions: {} } : null, host: [],
    unusableHere: [], requiredBy: [], state: "idle", keepAlive: false, error: null, tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, ui: null, frames: {},
  };
}

async function emptyTitle(): Promise<string> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(WorkArea, { slug: "pizza", name: "Pizza shop" }), host);
  await vi.waitFor(() => { expect(host.querySelector('[data-empty="work"]')).not.toBeNull(); });
  return host.querySelector('[data-empty="work"] h1, [data-empty="work"] h2')?.textContent ?? "";
}

describe("the work area's empty state", () => {
  it("says the workspace has no plugins while those found are not added", async () => {
    h.plugins = { files: plugin("files", false), git: plugin("git", false), "folder:broken": null };
    expect(await emptyTitle()).toBe("Nobody lives here yet");
  });

  it("says no tab is lent once a plugin is added without one", async () => {
    h.plugins = { files: plugin("files", false), monitor: plugin("monitor", true) };
    expect(await emptyTitle()).toBe("No tab here yet");
  });
});
