// @vitest-environment jsdom
// A plugin's settings page (PluginSettings.tsx) saves each setting at once: a switch as it flips,
// a number once its field is left or on Enter and only when it changed, a list's entry as it is
// added; a value the form or the core refuses stays in its field with its error; Reset after typing
// wins; a machine folder whose grant is declined stays unsaved, said on its field; and what was
// typed goes to the workspace it was typed for when the page moves to another.

import type { SettingSchema } from "@bindings/SettingSchema";
import type { SettingsPage } from "@bindings/SettingsPage";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { deferred, leave, press, typeIn } from "./fieldKeys";

type Save = (workspace: string, plugin: string, key: string, value: unknown, grant?: boolean) => Promise<SettingsPage>;
const api = vi.hoisted(() => ({
  load: vi.fn<(workspace: string, plugin: string) => Promise<SettingsPage>>(),
  save: vi.fn<Save>(),
  reset: vi.fn<(workspace: string, plugin: string, key: string) => Promise<SettingsPage>>(),
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "ready", data: { plugins: {} }, error: null }),
  loadPluginSettings: api.load,
  savePluginSetting: api.save,
  resetPluginSetting: api.reset,
}));
vi.mock("../src/state/pluginDetails", () => ({ usePluginDetails: () => ({ state: () => ({ status: "loading" }), retry: () => undefined }) }));
vi.mock("../src/ui/settings/PluginPageHead", () => ({ PluginPageHead: () => null }));
vi.mock("../src/state/fs", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/fs")>();
  const browser = { ...real.shellBrowser(), stat: (path: string) => Promise.resolve({ path, kind: "folder" as const, access: "write" as const }) };
  return { ...real, shellBrowser: () => browser };
});

const { PluginSettingsPage } = await import("../src/ui/settings/PluginSettings");

const SCHEMA: Record<string, SettingSchema> = {
  watch: { type: "boolean", title: "Watch the folder", default: false },
  depth: { type: "integer", title: "Depth", default: 3, minimum: 1 },
  ignore: { type: "array", title: "Ignore", items: { type: "string" }, format: "glob", default: [] },
  repos: { type: "string", title: "Repositories", format: "path", pathMode: "folder", pathScope: "absolute", pathAccess: "read" },
};

function page(values: Record<string, unknown>, overridden: string[] = []): SettingsPage {
  return {
    plugin: "git",
    schema: SCHEMA,
    order: Object.keys(SCHEMA),
    settings: { file: ".papote/plugins/git.json", values, overridden, fileError: null, issues: [], readOnly: null },
  };
}

const BASE = { watch: false, depth: 3, ignore: [], repos: "" };
const snapshotOf = (slug: string) => ({ workspace: { slug, name: slug.toUpperCase(), folder: null } }) as unknown as WorkspaceSnapshot;

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  for (const f of Object.values(api)) f.mockReset();
});

async function mount(values: Record<string, unknown> = BASE, overridden: string[] = []) {
  api.load.mockImplementation(() => Promise.resolve(page(values, overridden)));
  api.save.mockImplementation((_w, _p, key, value) => Promise.resolve(page({ ...values, [key]: value }, [...overridden, key])));
  const [snapshot, setSnapshot] = createSignal(snapshotOf("a"));
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(PluginSettingsPage, { plugin: "git", get snapshot() { return snapshot(); } }), host);
  await vi.waitFor(() => { if (host.querySelector("#plugin-settings") === null) throw new Error("not drawn yet"); });
  const row = (key: string) => {
    const el = host.querySelector<HTMLElement>(`[data-setting="${key}"]`);
    if (el === null) throw new Error(`no row ${key}`);
    return el;
  };
  const input = (key: string, sel = "input") => {
    const el = row(key).querySelector(sel);
    if (!(el instanceof HTMLInputElement)) throw new Error(`no field in ${key}`);
    return el;
  };
  const status = () => host.querySelector("output[data-save-status]")?.textContent;
  const error = (key: string) => host.querySelector(`#ps-${key}-error`)?.textContent ?? row(key).querySelector('[data-part="path-error"]')?.textContent;
  return { host, row, input, status, error, show: (slug: string) => { setSnapshot(snapshotOf(slug)); } };
}

describe("a plugin's settings page", () => {
  it("has no Save button, and saves a switch as it flips", async () => {
    const { host, row, status } = await mount();
    expect(host.querySelector('[data-action="save-plugin-settings"]')).toBeNull();
    row("watch").querySelector<HTMLElement>('[role="switch"]')?.click();
    await vi.waitFor(() => { expect(status()).toBe("Saved."); });
    expect(api.save.mock.calls).toEqual([["a", "git", "watch", true, false]]);
  });

  it("saves a number once its field is left or on Enter, and only when it changed", async () => {
    const { input, status } = await mount();
    typeIn(input("depth"), "3");
    leave(input("depth"));
    typeIn(input("depth"), "5");
    expect(api.save).not.toHaveBeenCalled();
    press(input("depth"), "Enter");
    await vi.waitFor(() => { expect(status()).toBe("Saved."); });
    expect(api.save.mock.calls).toEqual([["a", "git", "depth", 5, false]]);
    expect(input("depth").value).toBe("5");
  });

  it("keeps a value the form or the core refuses in its field, with its error", async () => {
    const { input, error } = await mount();
    typeIn(input("depth"), "1.5");
    leave(input("depth"));
    await vi.waitFor(() => { expect(error("depth")).toBe("Type a whole number."); });
    expect(api.save).not.toHaveBeenCalled();

    api.save.mockImplementationOnce(() => Promise.reject(new RpcFailure({ code: codes.invalidParams, message: "depth: must be at least 1" })));
    typeIn(input("depth"), "0");
    leave(input("depth"));
    await vi.waitFor(() => { expect(error("depth")).toBe("depth: must be at least 1"); });
    expect(input("depth").value).toBe("0");
    expect(input("depth").getAttribute("aria-invalid")).toBe("true");
  });

  it("puts the value in use back on Escape", async () => {
    const { input } = await mount();
    typeIn(input("depth"), "9");
    press(input("depth"), "Escape");
    expect(input("depth").value).toBe("3");
    leave(input("depth"));
    await Promise.resolve();
    expect(api.save).not.toHaveBeenCalled();
  });

  it("saves a list's entry as it is added", async () => {
    const { input, status } = await mount();
    const add = input("ignore", '[data-part="add-entry"]');
    typeIn(add, "target/");
    press(add, "Enter");
    await vi.waitFor(() => { expect(status()).toBe("Saved."); });
    expect(api.save.mock.calls).toEqual([["a", "git", "ignore", ["target/"], false]]);
  });

  it("lets Reset win over what was typed just before it", async () => {
    const first = deferred<SettingsPage>();
    const { input, row } = await mount({ ...BASE, depth: 7 }, ["depth"]);
    api.save.mockImplementationOnce(() => first.promise);
    api.reset.mockImplementation(() => Promise.resolve(page(BASE)));
    typeIn(input("depth"), "8");
    leave(input("depth"));
    row("depth").querySelector<HTMLButtonElement>('[data-action="reset-setting"]')?.click();
    first.resolve(page({ ...BASE, depth: 8 }, ["depth"]));
    await vi.waitFor(() => { expect(api.reset).toHaveBeenCalledTimes(1); });
    expect(api.save).toHaveBeenCalledTimes(1);
    await vi.waitFor(() => { expect(input("depth").value).toBe("3"); });
  });

  it("leaves a machine folder unsaved, said on its field, when its grant is declined", async () => {
    const { input, error } = await mount();
    const needsGrant = new RpcFailure({ code: codes.conflict, message: "needs a grant", data: { reason: "needs-grant", item: "files.read:C:/repos", size: "small" } });
    api.save.mockImplementationOnce(() => Promise.reject(needsGrant));
    typeIn(input("repos"), "C:/repos");
    press(input("repos"), "Enter");
    const cancel = await vi.waitFor(() => {
      const el = document.querySelector<HTMLButtonElement>('[data-action="folder-grant-cancel"]');
      if (el === null) throw new Error("no grant dialog yet");
      return el;
    });
    cancel.click();
    await vi.waitFor(() => { expect(error("repos")).toBe("Not saved: the folder was not granted."); });
    expect(api.save).toHaveBeenCalledTimes(1);
    expect(input("repos").value).toBe("C:/repos");
  });

  it("saves what was typed to the workspace it was typed for when the page moves to another", async () => {
    const { input, show } = await mount();
    typeIn(input("depth"), "6");
    show("b");
    await vi.waitFor(() => { expect(api.save.mock.calls).toEqual([["a", "git", "depth", 6, false]]); });
    expect(api.load.mock.calls.map((c) => c[0])).toEqual(["a", "b"]);
  });
});
