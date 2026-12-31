// @vitest-environment jsdom
// More of Settings saving at once: the idle stop's Never saved as it is ticked; a command limit
// refused for a rule across two fields saved once the other field makes it pass; New workspaces'
// folder saved once committed, Use default at once, a refusal kept in the field; and the queue
// that sends one save after another.

import type { GeneralSettingsView } from "@bindings/GeneralSettingsView";
import type { Workspace } from "@bindings/Workspace";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { deferred, leave, typeIn } from "./fieldKeys";

const setSettings = vi.hoisted(() => vi.fn<(workspace: string, patch: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), setSettings }));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "loading", data: undefined, error: null }),
}));
const general = vi.hoisted(() => ({
  view: { newWorkspacesFolder: null, defaultNewWorkspacesFolder: "C:/Users/me/Papote" } as unknown as GeneralSettingsView,
  set: vi.fn<(folder: string | null) => Promise<GeneralSettingsView>>(),
}));
vi.mock("../src/state/generalSettings", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  generalLoad: () => ({ status: "ready", view: general.view }),
  generalView: () => general.view,
  startGeneral: () => undefined,
  setNewWorkspacesFolder: general.set,
}));

const { IdleStop } = await import("../src/ui/settings/IdleStop");
const { CommandAdvanced } = await import("../src/ui/settings/CommandSettings");
const { NewWorkspaces } = await import("../src/ui/settings/NewWorkspaces");
const { createSaveQueue } = await import("../src/state/saveQueue");

const workspace = (settings: Record<string, number>) => ({ slug: "a", name: "A", settings }) as unknown as Workspace;

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setSettings.mockReset();
  setSettings.mockImplementation(() => Promise.resolve());
  general.set.mockReset();
});

function mount(draw: () => ReturnType<typeof createComponent>) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw, host);
  const input = (sel: string) => {
    const el = host.querySelector(sel);
    if (!(el instanceof HTMLInputElement)) throw new Error(`no field ${sel}`);
    return el;
  };
  return { host, input, status: () => host.querySelector("output[data-save-status]")?.textContent };
}

describe("the idle stop", () => {
  it("saves Never as it is ticked, and the minutes once left", async () => {
    const { input, status } = mount(() => createComponent(IdleStop, { workspace: workspace({ pluginIdleMinutes: 10 }) }));
    input('[data-setting="pluginIdleNever"] input, input[data-setting="pluginIdleNever"]').click();
    await vi.waitFor(() => { expect(status()).toBe("Saved."); });
    expect(setSettings.mock.calls).toEqual([["a", { pluginIdleMinutes: 0 }]]);
    expect(input('input[data-setting="pluginIdleMinutes"]').disabled).toBe(true);
  });

  it("saves the minutes typed once the field is left", async () => {
    const { input } = mount(() => createComponent(IdleStop, { workspace: workspace({ pluginIdleMinutes: 10 }) }));
    typeIn(input('input[data-setting="pluginIdleMinutes"]'), "25");
    leave(input('input[data-setting="pluginIdleMinutes"]'));
    await vi.waitFor(() => { expect(setSettings.mock.calls).toEqual([["a", { pluginIdleMinutes: 25 }]]); });
  });
});

describe("a rule across two command limits", () => {
  it("refuses the head at the result lines, then saves it once the result lines make room", async () => {
    const { host, input } = mount(() => createComponent(CommandAdvanced, {
      workspace: workspace({ commandHeadLines: 60, commandResultLines: 200, commandMaxOutputKib: 4096, commandResultChars: 30_000, commandReadLines: 400, commandTrimLines: 100 }),
    }));
    const head = input('input[data-setting="commandHeadLines"]');
    typeIn(head, "300");
    leave(head);
    await vi.waitFor(() => { expect(host.querySelector("#command-limits-commandHeadLines-error")?.textContent).toContain("must be below the result lines (200)"); });
    expect(setSettings).not.toHaveBeenCalled();
    const lines = input('input[data-setting="commandResultLines"]');
    typeIn(lines, "400");
    leave(lines);
    await vi.waitFor(() => { expect(setSettings.mock.calls).toEqual([["a", { commandResultLines: 400 }], ["a", { commandHeadLines: 300 }]]); });
    expect(host.querySelector("#command-limits-commandHeadLines-error")).toBeNull();
  });
});

describe("New workspaces", () => {
  it("saves the folder once committed, and the default at once", async () => {
    general.set.mockImplementation(() => Promise.resolve(general.view));
    const { host, input, status } = mount(() => createComponent(NewWorkspaces, {}));
    expect(host.querySelector('[data-action="save-new-workspaces"]')).toBeNull();
    const field = input("#new-workspaces-input");
    typeIn(field, "D:/work");
    expect(general.set).not.toHaveBeenCalled();
    leave(field);
    await vi.waitFor(() => { expect(status()).toBe("Saved."); });
    expect(general.set.mock.calls).toEqual([["D:/work"]]);
    // The folder just saved shows; Use default sends null at once.
    expect(field.value).toBe("D:/work");
    host.querySelector<HTMLButtonElement>('[data-action="default-new-workspaces"]')?.click();
    await vi.waitFor(() => { expect(general.set.mock.calls).toEqual([["D:/work"], [null]]); });
  });

  it("keeps a refused folder in the field with the server's words", async () => {
    general.set.mockImplementation(() => Promise.reject(new Error("D:/nope is not a folder")));
    const { host, input } = mount(() => createComponent(NewWorkspaces, {}));
    typeIn(input("#new-workspaces-input"), "D:/nope");
    leave(input("#new-workspaces-input"));
    await vi.waitFor(() => { expect(host.querySelector("#nw-error")?.textContent).toBe("D:/nope is not a folder"); });
    expect(input("#new-workspaces-input").value).toBe("D:/nope");
  });
});

describe("the save queue", () => {
  it("runs saves one after another, a failed one not stopping the next", async () => {
    const queue = createSaveQueue();
    const first = deferred();
    const order: string[] = [];
    const one = queue.run(() => { order.push("one"); return first.promise; });
    const two = queue.run(() => { order.push("two"); return Promise.reject(new Error("refused")); });
    const three = queue.run(() => { order.push("three"); return Promise.resolve(3); });
    await vi.waitFor(() => { expect(order).toEqual(["one"]); });
    expect(queue.busy()).toBe(true);
    first.resolve();
    await one;
    await expect(two).rejects.toThrow("refused");
    expect(await three).toBe(3);
    expect(order).toEqual(["one", "two", "three"]);
    await vi.waitFor(() => { expect(queue.busy()).toBe(false); });
  });
});
