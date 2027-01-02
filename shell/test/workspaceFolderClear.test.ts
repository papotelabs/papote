// @vitest-environment jsdom
// Settings › This workspace › Folder, drawn: Clear asks first, naming the workspace and the folder,
// and sends the clearing `settings.set` only once the person confirms; Cancel sends nothing. A path
// is saved once committed (the field left, Enter), Escape putting the folder in use back, and shows
// as current at once; a refused one stays in the field.

import type { Workspace } from "@bindings/Workspace";
import { createComponent } from "solid-js";
import { createStore } from "solid-js/store";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { leave, press, typeIn } from "./fieldKeys";

const setSettings = vi.hoisted(() => vi.fn<(workspace: string, patch: unknown) => Promise<unknown>>(() => Promise.resolve({})));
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
  setSettings.mockReset();
  setSettings.mockImplementation(() => Promise.resolve({}));
  document.body.innerHTML = "";
});

function mount(): void {
  const workspace = { slug: "dev", name: "Dev", folder: "C:\\work\\dev" } as unknown as Workspace;
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(WorkspaceFolder, { workspace }), host);
}

const field = () => {
  const input = document.querySelector<HTMLInputElement>("#folder-input");
  if (input === null) throw new Error("no folder field");
  return input;
};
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
  it("saves the path on Enter, and shows it as current, before and after the topic's patch", async () => {
    const [workspace, setWorkspace] = createStore({ slug: "dev", name: "Dev", folder: "C:\\work\\one" } as unknown as Workspace);
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(WorkspaceFolder, { workspace }), host);
    const now = () => document.querySelector("[data-folder-current]")?.textContent;
    expect(now()).toBe("C:\\work\\one");
    expect(document.querySelector('button[type="submit"]')).toBeNull();
    const input = field();
    typeIn(input, "C:\\work\\two");
    expect(setSettings).not.toHaveBeenCalled();
    press(input, "Enter");
    await vi.waitFor(() => { expect(now()).toBe("C:\\work\\two"); });
    expect(setSettings).toHaveBeenCalledWith("dev", { folder: "C:\\work\\two" });
    setWorkspace("folder", "C:\\work\\two");
    expect(now()).toBe("C:\\work\\two");
  });

  it("saves on Enter, puts the folder in use back on Escape, and sends nothing unchanged", async () => {
    mount();
    typeIn(field(), "C:\\work\\dev");
    press(field(), "Enter");
    typeIn(field(), "C:\\elsewhere");
    press(field(), "Escape");
    expect(field().value).toBe("C:\\work\\dev");
    leave(field());
    await Promise.resolve();
    expect(setSettings).not.toHaveBeenCalled();
  });

  it("keeps a refused path in the field with the server's words, until Escape puts the folder in use back", async () => {
    setSettings.mockImplementationOnce(() => Promise.reject(new Error("the folder C:\\nope does not exist")));
    mount();
    typeIn(field(), "C:\\nope");
    press(field(), "Enter");
    await vi.waitFor(() => { expect(document.querySelector("#folder-error")?.textContent).toBe("the folder C:\\nope does not exist"); });
    expect(field().value).toBe("C:\\nope");
    expect(field().getAttribute("aria-invalid")).toBe("true");
    // Nothing typed since the refusal: Escape still puts the folder in use back, and stops there.
    const escape = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    field().dispatchEvent(escape);
    expect(escape.defaultPrevented).toBe(true);
    expect(field().value).toBe("C:\\work\\dev");
    expect(document.querySelector("#folder-error")).toBeNull();
    // A second Escape has nothing to put back: it is left to what is around the field.
    const again = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    field().dispatchEvent(again);
    expect(again.defaultPrevented).toBe(false);
  });

  it("clears after a path typed then left for Clear: the path is saved first, then Clear asks about it", async () => {
    mount();
    typeIn(field(), "C:\\work\\new");
    press(field(), "Enter");
    clear()?.click();
    expect(dialog()?.textContent).toContain("C:\\work\\new");
    answer("Clear")?.click();
    await vi.waitFor(() => { expect(setSettings.mock.calls).toEqual([["dev", { folder: "C:\\work\\new" }], ["dev", { folder: null }]]); });
  });
});
