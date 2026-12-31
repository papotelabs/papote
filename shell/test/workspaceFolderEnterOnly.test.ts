// @vitest-environment jsdom
// The workspace folder field saves only on Enter (or a pick): a half-typed path is never sent by
// leaving the field, a click on Browse, a workspace switch or the page unmounting. While the typed
// text differs from the saved folder, a hint says it is not saved. PathField's `enterOnly` is off by
// default: other fields keep committing on blur.

import type { Workspace } from "@bindings/Workspace";
import { batch, createComponent } from "solid-js";
import { render } from "solid-js/web";
import { createStore } from "solid-js/store";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { leave, press, typeIn } from "./fieldKeys";

const setSettings = vi.hoisted(() => vi.fn<(workspace: string, patch: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), setSettings }));

import { shellBrowser } from "../src/state/fs";
import { PathField } from "../src/ui/lib";
import { WorkspaceFolder } from "../src/ui/settings/WorkspaceFolder";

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
  document.body.innerHTML = "";
  setSettings.mockClear();
});

/** Lets the promise chains of a save run: a save reaches `setSettings` after a few microtasks. */
async function drain(): Promise<void> {
  for (let i = 0; i < 20; i += 1) await Promise.resolve();
}

function mount(folder: string | null) {
  const [ws, setWs] = createStore({ slug: "sample", name: "Sample", settings: {}, folder, avatar: null } as unknown as Workspace);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(WorkspaceFolder, { workspace: ws }), host);
  const input = host.querySelector<HTMLInputElement>("#folder-input");
  if (!input) throw new Error("no folder field");
  const hint = () => host.querySelector('[data-part="path-draft"]');
  const status = () => host.querySelector("output[data-save-status]")?.textContent;
  const switchTo = (slug: string) => { batch(() => { setWs("slug", slug); setWs("name", slug.toUpperCase()); setWs("folder", null); }); };
  return { host, input, hint, status, switchTo };
}

describe("the workspace folder field, typed in", () => {
  it("keeps typed text unsaved when the field is left, with a hint that says so", async () => {
    const { input, hint, status } = mount("/work/a");
    typeIn(input, String.raw`C:\Users\\`);
    leave(input);
    await drain();
    expect(setSettings).not.toHaveBeenCalled();
    expect(input.value).toBe(String.raw`C:\Users\\`);
    expect(hint()).not.toBeNull();
    expect(status()).not.toBe("Saved.");
  });

  it("does not save when focus goes to Browse", async () => {
    const { host, input } = mount("/work/a");
    typeIn(input, String.raw`C:\Users\\`);
    const browse = host.querySelector<HTMLButtonElement>('[data-action="browse"]');
    if (!browse) throw new Error("no Browse button");
    browse.focus();
    leave(input);
    browse.click();
    await drain();
    expect(setSettings).not.toHaveBeenCalled();
  });

  it("saves the trimmed text once on Enter", async () => {
    const { input, hint } = mount("/work/a");
    typeIn(input, "  /work/b  ");
    press(input, "Enter");
    await vi.waitFor(() => { expect(setSettings).toHaveBeenCalledTimes(1); });
    expect(setSettings).toHaveBeenCalledWith("sample", { folder: "/work/b" });
    leave(input);
    await drain();
    expect(setSettings).toHaveBeenCalledTimes(1);
    expect(hint()).toBeNull();
  });

  it("sends nothing to either workspace when another one is opened", async () => {
    const { input, switchTo } = mount("/work/a");
    typeIn(input, String.raw`C:\Users\\`);
    switchTo("other");
    await drain();
    expect(setSettings).not.toHaveBeenCalled();
  });

  it("sends nothing when the page unmounts", async () => {
    const { input } = mount("/work/a");
    typeIn(input, String.raw`C:\Users\\`);
    dispose?.();
    dispose = undefined;
    await drain();
    expect(setSettings).not.toHaveBeenCalled();
  });

  it("puts the folder back on Escape, with no hint and nothing sent", async () => {
    const { input, hint } = mount("/work/a");
    typeIn(input, "/work/b");
    expect(hint()).not.toBeNull();
    press(input, "Escape");
    leave(input);
    await drain();
    expect(input.value).toBe("/work/a");
    expect(hint()).toBeNull();
    expect(setSettings).not.toHaveBeenCalled();
  });
});

describe("PathField without enterOnly", () => {
  it("still commits typed text when the field is left", () => {
    const onChange = vi.fn<(pick: { path: string }) => void>();
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(PathField, {
      id: "p", label: "Path", mode: "folder", browser: shellBrowser(), verify: false, value: "/a", onChange,
    }), host);
    const input = host.querySelector<HTMLInputElement>("#p");
    if (!input) throw new Error("no field");
    typeIn(input, "/b");
    leave(input);
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange.mock.calls[0]?.[0].path).toBe("/b");
  });
});
