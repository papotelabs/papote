// @vitest-environment jsdom
// A workspace's page has one level-one heading: a plugin's tab gets the shell's own, read by
// screen readers alone and naming the tab and the workspace (ui/frame/PageHeading.tsx), which steps
// aside while the tab's view draws an h1 of its own and comes back when it goes. The view cannot
// remove it; a failed plugin keeps it; the failed workspace page has one too.

import type { PluginView } from "@bindings/PluginView";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

const view = vi.hoisted(() => ({ heading: undefined as (() => boolean) | undefined }));
// The view draws an h1 of its own while `view.heading` says so; its own tree, as a worker view's.
vi.mock("../src/ui/plugins/RemoteView", async () => {
  const { createMemo } = await import("solid-js");
  const heading = () => {
    const h1 = document.createElement("h1");
    h1.textContent = "A page of the view";
    return h1;
  };
  return { RemoteView: () => createMemo(() => (view.heading?.() === true ? heading() : null)) };
});

const { PluginTabPage } = await import("../src/ui/plugins/PluginTabPage");
const { holdsOwnHeading } = await import("../src/ui/frame/PageHeading");

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; view.heading = undefined; });

function mountTab(state: PluginView["state"]): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  const plugin = { id: "files", name: "Files", state, error: state === "failed" ? "it broke" : null } as PluginView;
  dispose = render(() => createComponent(PluginTabPage, {
    workspace: "dev", workspaceName: "Papote", entry: { plugin, tab: { id: "files", title: "Files", view: "views/files.js" }, segment: "files" }, path: [], query: {},
  }), host);
  return host;
}
/** The level-one headings a screen reader finds: the hidden ones are not read. */
const shownHeadings = (host: HTMLElement) => [...host.querySelectorAll("h1")].filter((h) => !h.hidden).map((h) => h.textContent);

describe("a plugin tab's level-one heading", () => {
  it("is the shell's own, inside the tab's main, naming the tab and the workspace", () => {
    const host = mountTab("running");
    const heading = host.querySelector("main h1[data-page-heading]");
    expect(heading?.classList.contains("sr-only")).toBe(true);
    expect(shownHeadings(host)).toEqual(["Files in Papote"]);
  });

  it("steps aside while the view draws an h1 of its own, and comes back when it goes", async () => {
    const [drawsOne, setDrawsOne] = createSignal(true);
    view.heading = drawsOne;
    const host = mountTab("running");
    expect(shownHeadings(host)).toEqual(["A page of the view"]);
    setDrawsOne(false);
    await vi.waitFor(() => { expect(shownHeadings(host)).toEqual(["Files in Papote"]); });
    setDrawsOne(true);
    await vi.waitFor(() => { expect(shownHeadings(host)).toEqual(["A page of the view"]); });
  });

  it("stays while the plugin failed, its view not drawn", () => {
    expect(shownHeadings(mountTab("failed"))).toEqual(["Files in Papote"]);
  });

  it("counts only a heading of level one that is not the shell's", () => {
    const root = document.createElement("div");
    root.innerHTML = '<h1 data-page-heading="">Shell</h1><h2>Section</h2>';
    expect(holdsOwnHeading(root)).toBe(false);
    root.append(document.createElement("h1"));
    expect(holdsOwnHeading(root)).toBe(true);
  });
});
