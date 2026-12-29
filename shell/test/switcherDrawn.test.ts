// @vitest-environment jsdom
// The workspace switcher's list (ui/frame/Topbar.tsx): Home first and apart, marked as the page
// shown on Home; each workspace with its folder on one line, whole in its `title`, and no line for
// one without a folder; then New workspace, which closes the list and opens the dialog Home has,
// the focus back on the switcher's button once it is cancelled.

import type { Workspace } from "@bindings/Workspace";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const h = vi.hoisted(() => ({
  route: { name: "home" },
  list: [
    { slug: "test", name: "Test", folder: String.raw`C:\projects\papote`, avatar: null },
    { slug: "diet", name: "Diet", folder: null, avatar: null },
  ],
}));
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  workspaces: { status: "ready", error: null, list: h.list },
}));
vi.mock("../src/state/router", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/router")>()),
  route: () => h.route,
  navigate: () => undefined,
}));

const { setSwitcherOpen } = await import("../src/state/layout");
const { pathEnds } = await import("../src/state/workspaceMenu");
const { WorkspaceSwitcher } = await import("../src/ui/frame/Topbar");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; this.dispatchEvent(new Event("close")); };
});
afterEach(() => { setSwitcherOpen(false); dispose?.(); dispose = undefined; document.body.innerHTML = ""; h.route = { name: "home" }; });

/** The switcher drawn for `current` (null: Home), its list open. */
function opened(current: Workspace | null): { opener: HTMLElement; pop: HTMLElement } {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(WorkspaceSwitcher, { current }), host);
  const opener = host.querySelector<HTMLElement>(current ? "#workspace-switcher-list" : "#workspace-switcher");
  if (!opener) throw new Error("no switcher button");
  opener.focus();
  opener.click();
  const pop = document.getElementById("ws-pop");
  if (!pop) throw new Error("the list did not open");
  return { opener, pop };
}

describe("the workspace switcher's list", () => {
  it("has Home first, marked as the page shown, then the workspaces, then New workspace", () => {
    const { pop } = opened(null);
    // The popover's own Close (for touch) is not one of the list's items.
    const items = Array.from(pop.querySelectorAll<HTMLElement>("a, button:not([data-overlay-close])"));
    expect(items.map((i) => i.dataset.action ?? i.dataset.workspace)).toEqual(["switcher-home", "test", "diet", "switcher-new-workspace"]);
    expect(items[0]?.textContent.trim()).toBe("Home");
    expect(items[0]?.getAttribute("aria-current")).toBe("page");
    expect(items[0]?.getAttribute("href")).toBe("/");
    expect(items[3]?.textContent.trim()).toBe("New workspace");
    expect(pop.getAttribute("aria-label")).toBe("Switch workspace");
  });

  it("says each workspace's folder under its name, whole in its title; nothing for one without", () => {
    const { pop } = opened(null);
    const folder = pop.querySelector<HTMLElement>('[data-workspace="test"] [data-part="workspace-folder"]');
    expect(folder?.textContent).toBe(String.raw`C:\projects\papote`);
    expect(folder?.title).toBe(String.raw`C:\projects\papote`);
    // Cut in its middle when long: its start and its last name each stay on the one line.
    expect(Array.from(folder?.children ?? [], (c) => c.classList.contains("truncate"))).toEqual([true, true]);
    expect(pop.querySelector('[data-workspace="diet"] [data-part="workspace-folder"]')).toBeNull();
    const name = pop.querySelector('[data-workspace="diet"] b');
    expect([name?.textContent, name?.nextElementSibling]).toEqual(["Diet", null]);
  });

  it("marks the workspace shown, not Home, inside a workspace", () => {
    h.route = { name: "workspace" };
    const { pop } = opened(h.list[0] as unknown as Workspace);
    expect(pop.querySelector('[data-action="switcher-home"]')?.hasAttribute("aria-current")).toBe(false);
    expect(pop.querySelector('[data-workspace="test"]')?.getAttribute("aria-current")).toBe("true");
  });

  it("opens the New workspace dialog from its last entry, and gives the focus back to its button on Cancel", async () => {
    const { opener, pop } = opened(null);
    const dialog = document.querySelector<HTMLDialogElement>('[data-dialog="new-workspace"]');
    expect(dialog?.open).toBe(false);
    pop.querySelector<HTMLElement>('[data-action="switcher-new-workspace"]')?.click();
    await vi.waitFor(() => {
      expect(document.getElementById("ws-pop")).toBeNull();
      expect(dialog?.open).toBe(true);
    });
    dialog?.querySelector<HTMLElement>('[data-action="cancel-new-workspace"]')?.click();
    await vi.waitFor(() => {
      expect(dialog?.open).toBe(false);
      expect(document.activeElement).toBe(opener);
    });
  });
});

describe("a folder's path cut before its last name", () => {
  it("keeps the start and the last name apart, and a path of one name whole", () => {
    expect(pathEnds(String.raw`C:\projects\papote`)).toEqual([String.raw`C:\projects`, String.raw`\papote`]);
    expect(pathEnds("/home/me/site/")).toEqual(["/home/me", "/site"]);
    expect(pathEnds("/srv")).toEqual(["/srv", ""]);
    expect(pathEnds("papote")).toEqual(["papote", ""]);
  });
});
