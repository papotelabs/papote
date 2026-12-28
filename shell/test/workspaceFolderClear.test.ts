// @vitest-environment jsdom
// Settings › This workspace › Folder, drawn: Clear asks first, naming the workspace and the folder,
// and sends the clearing `settings.set` only once the person confirms; Cancel sends nothing. A save
// shows the new folder as current at once.

import type { Workspace } from "@bindings/Workspace";
import { createComponent } from "solid-js";
import { createStore } from "solid-js/store";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const setSettings = vi.hoisted(() => vi.fn(() => Promise.resolve({})));
vi.mock("../src/state/client", async (real) => ({ ...await real<object>(), setSettings }));

const { WorkspaceFolder } = await import("../src/ui/settings/WorkspaceFolder");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  setSettings.mockClear();
  document.body.innerHTML = "";
});

function mount(): void {
  const workspace = { slug: "dev", name: "Dev", folder: "C:\\work\\dev" } as unknown as Workspace;
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(WorkspaceFolder, { workspace }), host);
}

const clear = () => document.querySelector<HTMLButtonElement>('[data-action="clear-workspace-folder"]');
const dialog = () => document.querySelector<HTMLElement>('[data-node="clear-workspace-folder"]');
const answer = (label: string) =>
  [...(dialog()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent.trim() === label);

describe("clearing the workspace folder", () => {
  it("asks first, naming the workspace and the folder, and Cancel sends nothing", () => {
    mount();
    expect(clear()?.getAttribute("aria-haspopup")).toBe("dialog");
    clear()?.click();
    expect(dialog()?.textContent).toContain("Clear the folder of Dev?");
    expect(dialog()?.textContent).toContain("C:\\work\\dev");
    expect(dialog()?.textContent).toContain("not touched");
    answer("Cancel")?.click();
    expect(setSettings).not.toHaveBeenCalled();
  });

  it("sends the clearing save once confirmed", async () => {
    mount();
    clear()?.click();
    answer("Clear")?.click();
    await vi.waitFor(() => { expect(setSettings).toHaveBeenCalledTimes(1); });
  });
});

describe("saving another folder", () => {
  it("shows the new folder as current, before and after the topic's patch, with no reload", async () => {
    const [workspace, setWorkspace] = createStore({ slug: "dev", name: "Dev", folder: "C:\\work\\one" } as unknown as Workspace);
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(WorkspaceFolder, { workspace }), host);
    const now = () => document.querySelector("[data-folder-current]")?.textContent;
    expect(now()).toBe("C:\\work\\one");
    const input = document.querySelector<HTMLInputElement>("#folder-input");
    if (input === null) throw new Error("no folder field");
    input.value = "C:\\work\\two";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    document.querySelector<HTMLButtonElement>('[data-action="save-workspace-folder"]')?.click();
    await vi.waitFor(() => { expect(now()).toBe("C:\\work\\two"); });
    setWorkspace("folder", "C:\\work\\two");
    expect(now()).toBe("C:\\work\\two");
  });
});
