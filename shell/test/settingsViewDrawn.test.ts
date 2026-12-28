// @vitest-environment jsdom
// Settings, drawn in its frame: an address naming no page, in a known category or an unknown one,
// says so in place of the page with the side list kept; another page opens at its top; a place
// open inside the page (the preset editor) ends the crumb while it is open.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent, createRoot, createSignal, type JSX } from "solid-js";
import { insert, render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { workspace } from "./runningFixtures";

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "loading", data: undefined, error: null }),
}));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined }));
// The frame around the page: a scroller holding what the page draws.
vi.mock("../src/ui/frame/WorkspaceView", async () => {
  const { workspace: ws } = await import("./runningFixtures");
  return {
    WorkspaceView: (p: { page: { render: (s: WorkspaceSnapshot) => JSX.Element } }) => {
      const box = document.createElement("div");
      box.style.overflowY = "auto";
      box.dataset.scroller = "";
      insert(box, () => p.page.render({ workspace: ws("dev") } as unknown as WorkspaceSnapshot));
      return box;
    },
  };
});

vi.stubGlobal("CSS", { escape: (s: string) => s });
const { SettingsView } = await import("../src/ui/settings/SettingsView");
const { useSubPlace } = await import("../src/ui/settings/SettingsCrumbs");

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount(category: string, page: string) {
  const [at, setAt] = createSignal({ category, page });
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(SettingsView, {
    get category() { return at().category; },
    get page() { return at().page; },
    plugin: null, install: false, installFrom: null, mcp: null, workspace: workspace("dev").slug,
  }), host);
  return { host, go: (c: string, p: string) => { setAt({ category: c, page: p }); } };
}

describe("Settings at an address naming no page", () => {
  it.each([["workspace", "nope"], ["nope", "folder"]])("%s/%s says so in place, the side list kept", (category, page) => {
    const { host } = mount(category, page);
    const missing = host.querySelector('[data-empty="not-found-settings-page"]');
    expect(missing?.textContent).toContain("This settings page does not exist");
    expect(missing?.querySelector('[data-action="not-found-back"]')?.getAttribute("href")).toContain("/settings/workspace/folder");
    expect(host.querySelectorAll('main#settings [data-part="settings-categories"] a').length).toBeGreaterThan(3);
    expect(host.querySelector('[data-part="settings-crumb"]')).toBeNull();
  });
});

describe("Settings' crumb with a place open inside the page", () => {
  it("ends with that place, the page a step back to it, and loses it when the place closes", () => {
    const { host } = mount("workspace", "folder");
    const crumb = () => host.querySelector('[data-part="settings-crumb"]');
    const here = () => crumb()?.querySelector('[aria-current="page"]')?.textContent;
    const folder = here();
    expect(crumb()?.querySelectorAll("a").length).toBe(1);
    const back = vi.fn();
    const close = createRoot((d) => { useSubPlace(() => ({ here: "Draft", back, action: "preset-back" })); return d; });
    expect(here()).toBe("Draft");
    const step = crumb()?.querySelector<HTMLAnchorElement>('a[data-action="preset-back"]');
    expect(step?.textContent).toBe(folder);
    step?.click();
    expect(back).toHaveBeenCalledTimes(1);
    close();
    expect(here()).toBe(folder);
    expect(crumb()?.querySelector('[data-action="preset-back"]')).toBeNull();
  });
});

describe("Settings moving to another page", () => {
  it("opens it at its top", () => {
    const { host, go } = mount("workspace", "nope");
    const box = host.querySelector<HTMLElement>("[data-scroller]");
    if (box === null) throw new Error("no scroller");
    box.scrollTop = 300;
    go("workspace", "gone");
    expect(box.scrollTop).toBe(0);
  });
});
