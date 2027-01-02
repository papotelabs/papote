// @vitest-environment jsdom
// A plugin's settings page, drawn (ui/settings/PluginSettings.tsx): each setting saves at once, on
// its own: typed text when the field is left or on Enter (Escape putting the value in use back), a
// choice as it changes; the status under the form (Saving…, Saved.), a refusal of the form's own
// check or the core's on its field, any other failure under the form. The rest of the page is
// pluginSettingsPage.test.ts.

import type { SettingSchema } from "@bindings/SettingSchema";
import type { SettingsPage } from "@bindings/SettingsPage";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { deferred, leave, press, typeIn } from "./fieldKeys";

type Handler = (params: Record<string, unknown>) => unknown;
const handlers = vi.hoisted(() => new Map<string, Handler>());
const request = vi.hoisted(() => vi.fn((method: string, params: Record<string, unknown>) => {
  const h = handlers.get(method);
  return h ? Promise.resolve().then(() => h(params)) : Promise.reject(new Error(`no ${method}`));
}));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return real;
});

vi.mock("../src/state/plugins", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/plugins")>();
  return {
    ...real,
    usePlugins: () => () => ({ status: "ready", data: { plugins: { demo: { name: "Demo", added: { permissions: { secrets: [] } }, requiredBy: [] } } }, error: null }),
  };
});

// The page's neighbours have their own tests.
vi.mock("../src/ui/settings/PluginPageHead", () => ({ PluginPageHead: () => null }));
vi.mock("../src/ui/settings/PluginUsers", () => ({ PluginUsers: () => null }));
vi.mock("../src/ui/settings/PluginLends", () => ({ PluginLends: () => null, PluginLog: () => null }));
vi.mock("../src/ui/settings/SecretSetting", () => ({ SecretSetting: () => null }));
vi.mock("../src/ui/settings/PluginGrants", () => ({ PluginGrants: () => null }));
vi.mock("../src/ui/InvestigateButton", () => ({ InvestigateError: () => null }));

import { RpcFailure, codes } from "../src/api/rpc";
import { PluginSettingsPage } from "../src/ui/settings/PluginSettings";
import { sst } from "../src/ui/settings/saveStatusStrings";

const snapshot = { workspace: { slug: "w1", name: "Docs", folder: "/work/docs" } } as unknown as WorkspaceSnapshot;
const SCHEMA: Record<string, SettingSchema> = {
  title: { type: "string", title: "Page title" },
  limit: { type: "integer", title: "Limit", minimum: 1 },
  mode: { type: "string", title: "Mode", enum: ["fast", "slow"] },
};

function page(values: Record<string, unknown> = { title: "Hello", limit: 5, mode: "fast" }, overridden: string[] = []): SettingsPage {
  return {
    plugin: "demo", schema: SCHEMA, order: Object.keys(SCHEMA),
    settings: { file: ".papote/settings/demo.json", values, overridden, fileError: null, issues: [], readOnly: null },
  };
}
const sent = (method: string) => request.mock.calls.filter(([m]) => m === method).map(([, p]) => p);
const invalid = (message: string) => new RpcFailure({ code: codes.invalidParams, message });

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
beforeEach(() => {
  handlers.set("plugin.settings", () => page());
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  handlers.clear();
  request.mockClear();
});

async function open(): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(PluginSettingsPage, { plugin: "demo", snapshot }), host);
  await vi.waitFor(() => { expect(host.querySelector("#plugin-settings")).not.toBeNull(); });
  return host;
}
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element it expects
function q<T extends HTMLElement = HTMLElement>(host: ParentNode, sel: string): T {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el as T;
}
const input = (host: ParentNode, key: string) => q<HTMLInputElement>(host, `[data-setting="${key}"] input`);
const status = (host: ParentNode) => q(host, 'output[data-save-status="plugin-settings"]').textContent;
const alertOf = (host: ParentNode, key: string) => host.querySelector(`[data-setting="${key}"] [role="alert"]`)?.textContent;
/** Types into a field and leaves it. */
function edit(host: ParentNode, key: string, value: string): void {
  typeIn(input(host, key), value);
  leave(input(host, key));
}

describe("a setting saved as its field is left", () => {
  it("sends nothing while nothing was edited, and when a value is typed back to what it was", async () => {
    const host = await open();
    leave(input(host, "title"));
    typeIn(input(host, "title"), "other");
    typeIn(input(host, "title"), "Hello");
    leave(input(host, "title"));
    await vi.waitFor(() => { expect(input(host, "title").value).toBe("Hello"); });
    expect(sent("plugin.settings.set")).toHaveLength(0);
    expect(status(host)).toBe("");
  });

  it("sends each changed setting alone, and shows Saved. with the page it answers", async () => {
    let values: Record<string, unknown> = { title: "Hello", limit: 5, mode: "fast" };
    handlers.set("plugin.settings.set", (p) => { values = { ...values, [String(p.key)]: p.value }; return page(values, [String(p.key)]); });
    const host = await open();
    edit(host, "title", "New title");
    edit(host, "limit", "7");
    await vi.waitFor(() => { expect(status(host)).toBe(sst("saved")); });
    expect(sent("plugin.settings.set")).toEqual([
      { workspace: "w1", plugin: "demo", key: "title", value: "New title" },
      { workspace: "w1", plugin: "demo", key: "limit", value: 7 },
    ]);
    expect(input(host, "title").value).toBe("New title");
    expect(host.querySelector('[data-action="reset-setting"]')).not.toBeNull();
  });

  it("draws Saved. in the row last saved, the form's status left to screen readers", async () => {
    let values: Record<string, unknown> = { title: "Hello", limit: 5, mode: "fast" };
    handlers.set("plugin.settings.set", (p) => { values = { ...values, [String(p.key)]: p.value }; return page(values, [String(p.key)]); });
    const host = await open();
    const rowSave = (key: string) => host.querySelector(`[data-setting="${key}"] [data-row-save]`)?.textContent;
    edit(host, "title", "New title");
    await vi.waitFor(() => { expect(rowSave("title")).toBe(sst("saved")); });
    edit(host, "limit", "7");
    await vi.waitFor(() => { expect(rowSave("limit")).toBe(sst("saved")); });
    expect(rowSave("title")).toBeUndefined();
    const output = q(host, 'output[data-save-status="plugin-settings"]');
    expect(output.classList.contains("sr-only")).toBe(true);
    expect(output.closest("[data-quiet]")).not.toBeNull();
  });

  it("saves on Enter, and Escape puts the value in use back without sending", async () => {
    handlers.set("plugin.settings.set", (p) => page({ title: p.value, limit: 5, mode: "fast" }, ["title"]));
    const host = await open();
    typeIn(input(host, "title"), "draft");
    press(input(host, "title"), "Escape");
    await vi.waitFor(() => { expect(input(host, "title").value).toBe("Hello"); });
    expect(sent("plugin.settings.set")).toHaveLength(0);

    typeIn(input(host, "title"), "entered");
    press(input(host, "title"), "Enter");
    await vi.waitFor(() => { expect(status(host)).toBe(sst("saved")); });
    expect(sent("plugin.settings.set")).toEqual([{ workspace: "w1", plugin: "demo", key: "title", value: "entered" }]);
  });

  it("sends a choice at once, as the value it stands for", async () => {
    handlers.set("plugin.settings.set", () => page({ title: "Hello", limit: 5, mode: "slow" }, ["mode"]));
    const host = await open();
    const select = q<HTMLSelectElement>(host, '[data-setting="mode"] select');
    select.value = '"slow"';
    select.dispatchEvent(new Event("change", { bubbles: true }));
    await vi.waitFor(() => { expect(sent("plugin.settings.set")).toHaveLength(1); });
    expect(sent("plugin.settings.set")[0]).toMatchObject({ key: "mode", value: "slow" });
    await vi.waitFor(() => { expect(status(host)).toBe(sst("saved")); });
  });

  it("says Saving… while it sends, and sends the next save only after the answer", async () => {
    const first = deferred<SettingsPage>();
    handlers.set("plugin.settings.set", (p) => (p.key === "title" ? first.promise : page()));
    const host = await open();
    edit(host, "title", "New title");
    await vi.waitFor(() => { expect(status(host)).toBe(sst("saving")); });
    expect(input(host, "title").disabled).toBe(false);
    edit(host, "limit", "9");
    await vi.waitFor(() => { expect(sent("plugin.settings.set")).toHaveLength(1); });
    first.resolve(page({ title: "New title", limit: 5, mode: "fast" }, ["title"]));
    await vi.waitFor(() => { expect(sent("plugin.settings.set")).toHaveLength(2); });
    await vi.waitFor(() => { expect(status(host)).toBe(sst("saved")); });
  });
});

describe("a setting refused or failed", () => {
  it("refuses a number that is no whole number on its field without sending", async () => {
    const host = await open();
    edit(host, "limit", "");
    await vi.waitFor(() => { expect(alertOf(host, "limit")).toBe("Type a number."); });
    expect(sent("plugin.settings.set")).toHaveLength(0);
    expect(status(host)).toBe("");
  });

  it("clears the field's error once it is edited again", async () => {
    const host = await open();
    edit(host, "limit", "");
    await vi.waitFor(() => { expect(alertOf(host, "limit")).toBeDefined(); });
    typeIn(input(host, "limit"), "3");
    expect(alertOf(host, "limit")).toBeUndefined();
  });

  it("shows the core's refusal of a value on its field, what was typed kept, and saves the others", async () => {
    handlers.set("plugin.settings.set", (p) => {
      if (p.key === "limit") throw invalid("limit must be 1 or more");
      return page({ title: "New title", limit: 5, mode: "fast" }, ["title"]);
    });
    const host = await open();
    edit(host, "limit", "0");
    edit(host, "title", "New title");
    await vi.waitFor(() => { expect(status(host)).toBe(sst("saved")); });
    expect(alertOf(host, "limit")).toBe("limit must be 1 or more");
    expect(input(host, "limit").value).toBe("0");
    expect(sent("plugin.settings.set").map((p) => p.key)).toEqual(["limit", "title"]);
    expect(host.querySelector("[data-save-error]")).toBeNull();
  });

  it("shows any other failure under the form, what was typed kept, and Saved. is not said", async () => {
    handlers.set("plugin.settings.set", () => { throw new Error("disk full"); });
    const host = await open();
    edit(host, "title", "a");
    await vi.waitFor(() => { expect(q(host, "[data-save-error]").textContent).toBe("disk full"); });
    expect(input(host, "title").value).toBe("a");
    expect(status(host)).toBe("");
    typeIn(input(host, "title"), "ab");
    expect(host.querySelector("[data-save-error]")).toBeNull();
  });
});
