// @vitest-environment jsdom
// A plugin settings page, drawn (second half): a folder of this computer, whose Save asks for a grant,
// and a list of text. The first half is pluginSettingsPage.test.ts; both share the same setup.
// (ui/settings/PluginSettings.tsx)

import type { SettingSchema } from "@bindings/SettingSchema";
import type { SettingsPage } from "@bindings/SettingsPage";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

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

/** What the plugins topic says of the plugin, set by each test. */
const topic = vi.hoisted(() => { const holder: { view: unknown } = { view: null }; return holder; });
vi.mock("../src/state/plugins", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/plugins")>();
  return { ...real, usePlugins: () => () => ({ status: "ready", data: { plugins: { demo: topic.view } }, error: null }) };
});

// The page's neighbours have their own tests: each is a marker here.
vi.mock("../src/ui/settings/PluginPageHead", () => ({ PluginPageHead: () => null }));
vi.mock("../src/ui/settings/PluginUsers", () => ({ PluginUsers: () => null }));
vi.mock("../src/ui/settings/PluginLends", () => ({ PluginLends: () => null, PluginLog: () => null }));
vi.mock("../src/ui/settings/SecretSetting", () => {
  const marker = (name: string) => { const el = document.createElement("i"); el.dataset.stub = name; return el; };
  return { SecretSetting: (p: { setting: string }) => marker(`secret:${p.setting}`) };
});
vi.mock("../src/ui/settings/PluginGrants", async () => {
  const { createRenderEffect } = await import("solid-js");
  return {
    PluginGrants: (p: { refresh: number }) => {
      const el = document.createElement("i");
      el.dataset.stub = "grants";
      createRenderEffect(() => { el.dataset.refresh = String(p.refresh); });
      return el;
    },
  };
});
vi.mock("../src/ui/InvestigateButton", () => ({ InvestigateError: () => null }));

import { RpcFailure, codes } from "../src/api/rpc";
import { st } from "../src/ui/settings/pluginSettingsStrings";
import { PluginSettingsPage } from "../src/ui/settings/PluginSettings";

const snapshot = { workspace: { slug: "w1", name: "Docs", folder: "/work/docs" } } as unknown as WorkspaceSnapshot;
const SCHEMA: Record<string, SettingSchema> = {
  title: { type: "string", title: "Page title", description: "Shown on **top**." },
  limit: { type: "integer", title: "Limit", minimum: 1 },
  mode: { type: "string", title: "Mode", enum: ["fast", "slow"] },
  deep: { type: "string", title: "Deep one", advanced: true },
};

interface PageOver { schema?: Record<string, SettingSchema>; values?: Record<string, unknown>; overridden?: string[]; issues?: unknown[]; readOnly?: string | null; fileError?: string | null }
function page(over: PageOver = {}): SettingsPage {
  const schema = over.schema ?? SCHEMA;
  return {
    plugin: "demo", schema, order: Object.keys(schema),
    settings: {
      file: ".papote/settings/demo.json", values: over.values ?? { title: "Hello", limit: 5, mode: "fast" }, overridden: over.overridden ?? [],
      fileError: over.fileError ?? null, issues: over.issues ?? [], readOnly: over.readOnly ?? null,
    },
  } as unknown as SettingsPage;
}
const sent = (method: string) => request.mock.calls.filter(([m]) => m === method).map(([, p]) => p);

let dispose: (() => void) | undefined;
beforeAll(() => {
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
  }
  if (typeof HTMLDialogElement.prototype.close !== "function") {
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
beforeEach(() => {
  topic.view = { name: "Demo", added: { permissions: { secrets: [] } }, requiredBy: [] };
  handlers.set("plugin.settings", () => page());
  handlers.set("fs.stat", (p) => ({ path: p.path, kind: "folder", access: "write" }));
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  handlers.clear();
  request.mockClear();
});

function open(plugin: () => string = () => "demo"): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(PluginSettingsPage, { get plugin() { return plugin(); }, snapshot }), host);
  return host;
}
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element it expects
function q<T extends HTMLElement = HTMLElement>(host: ParentNode, sel: string): T {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el as T;
}
const text = (host: ParentNode, sel: string) => q(host, sel).textContent;
const input = (host: ParentNode, key: string) => q<HTMLInputElement>(host, `[data-setting="${key}"] input`);
function type(el: HTMLInputElement, value: string): void {
  el.value = value;
  el.dispatchEvent(new InputEvent("input", { bubbles: true }));
}
const saveButton = (host: ParentNode) => q<HTMLButtonElement>(host, '[data-action="save-plugin-settings"]');
const form = (host: ParentNode) => q<HTMLFormElement>(host, "#plugin-settings");
async function loaded(host: HTMLElement): Promise<void> {
  await vi.waitFor(() => { expect(host.querySelector("#plugin-settings")).not.toBeNull(); });
}
const said = (host: ParentNode) => q(host, ".block.text-xs.text-muted").textContent;

const needsGrant = () => new RpcFailure({
  code: codes.conflict, message: "needs grant", data: { reason: "needs-grant", item: "files.write:/home/me/repos", size: "large" },
});
const FOLDER: Record<string, SettingSchema> = { repos: { type: "string", format: "path", pathScope: "absolute", pathAccess: "write", title: "Repos" } };
/** The grant question, while it is open: the dialog's shell stays in the page when it is shut. */
const dialog = () => (document.querySelector("[data-grant-item]") === null ? null : document.querySelector('[data-dialog="folder-grant"]'));

/** A page with a machine folder, its path typed and checked, ready for Save. */
async function typedFolder(over: PageOver = {}): Promise<HTMLElement> {
  handlers.set("plugin.settings", () => page({ schema: FOLDER, values: {}, ...over }));
  const host = open();
  await loaded(host);
  const field = input(host, "repos");
  type(field, "/home/me/repos");
  field.dispatchEvent(new FocusEvent("blur"));
  // The path is committed, as the draft, once the check ends.
  expect(host.querySelector("[data-path-field] > output")).not.toBeNull();
  await vi.waitFor(() => { expect(host.querySelector("[data-path-field] > output")).toBeNull(); });
  expect(sent("fs.stat")).toHaveLength(1);
  return host;
}

describe("a folder of this computer", () => {
  it("says it is kept in Papote, not in the file", async () => {
    handlers.set("plugin.settings", () => page({ schema: FOLDER, values: {} }));
    const host = open();
    await loaded(host);
    expect(text(host, '[data-setting="repos"]')).toContain(st("field.machine", { file: ".papote/settings/demo.json" }));
  });

  it("asks for the grant, then saves again with grant on Grant and save", async () => {
    handlers.set("plugin.settings.set", (p) => {
      if (p.grant !== true) throw needsGrant();
      return page({ schema: FOLDER, values: { repos: p.value } });
    });
    const host = await typedFolder();
    form(host).requestSubmit();
    await vi.waitFor(() => { expect(dialog()).not.toBeNull(); });
    expect(dialog()?.querySelector("[data-grant-item]")?.textContent).toBe("files.write:/home/me/repos");
    expect(dialog()?.textContent).toContain(st("grant.write", { plugin: "Demo", folder: "/home/me/repos" }));
    expect(sent("plugin.settings.set")).toHaveLength(1);

    q(document.body, '[data-action="folder-grant-confirm"]').click();
    await vi.waitFor(() => { expect(said(host)).toBe(st("page.saved")); });
    expect(sent("plugin.settings.set")[1]).toEqual({ workspace: "w1", plugin: "demo", key: "repos", value: "/home/me/repos", grant: true });
    expect(q(host, '[data-stub="grants"]').dataset.refresh).toBe("1");
    await vi.waitFor(() => { expect(dialog()).toBeNull(); });
  });

  it("saves nothing and says so when the grant is cancelled", async () => {
    handlers.set("plugin.settings.set", () => { throw needsGrant(); });
    const host = await typedFolder();
    form(host).requestSubmit();
    await vi.waitFor(() => { expect(dialog()).not.toBeNull(); });
    q(document.body, '[data-action="folder-grant-cancel"]').click();
    await vi.waitFor(() => { expect(text(host, '[data-setting="repos"] [role="alert"]')).toBe(st("grant.declined")); });
    expect(said(host)).toBe(st("page.fix"));
    expect(sent("plugin.settings.set")).toHaveLength(1);
    expect(q(host, '[data-stub="grants"]').dataset.refresh).toBe("0");
  });

  it("names the blocked folder on the field when its item is blocked", async () => {
    handlers.set("plugin.settings.set", () => { throw new RpcFailure({ code: codes.conflict, message: "blocked", data: { reason: "blocked" } }); });
    const host = await typedFolder();
    form(host).requestSubmit();
    await vi.waitFor(() => { expect(text(host, '[data-setting="repos"] [role="alert"]')).toBe(st("field.blocked", { folder: "/home/me/repos", plugin: "Demo" })); });
    expect(dialog()).toBeNull();
  });

  it("stays editable and saveable when the file cannot be written", async () => {
    handlers.set("plugin.settings.set", (p) => page({ schema: FOLDER, values: { repos: p.value } }));
    const host = await typedFolder({ readOnly: "noFolder" });
    expect(saveButton(host).disabled).toBe(false);
    form(host).requestSubmit();
    await vi.waitFor(() => { expect(said(host)).toBe(st("page.saved")); });
  });

  it("drops a grant question left open when the page is left", async () => {
    handlers.set("plugin.settings.set", () => { throw needsGrant(); });
    const host = await typedFolder();
    form(host).requestSubmit();
    await vi.waitFor(() => { expect(dialog()).not.toBeNull(); });
    dispose?.();
    dispose = undefined;
    expect(host.querySelector("#plugin-settings")).toBeNull();
    await vi.waitFor(() => { expect(dialog()).toBeNull(); });
  });
});

describe("a list of text on the page", () => {
  const LIST: Record<string, SettingSchema> = { tags: { type: "array", title: "Tags", items: { type: "string" } } };

  it("sends the list with the entry added", async () => {
    handlers.set("plugin.settings", () => page({ schema: LIST, values: { tags: ["a"] } }));
    handlers.set("plugin.settings.set", (p) => page({ schema: LIST, values: { tags: p.value } }));
    const host = open();
    await loaded(host);
    type(q<HTMLInputElement>(host, '[data-part="add-entry"]'), "b");
    q(host, '[data-action="add-entry"]').click();
    form(host).requestSubmit();
    await vi.waitFor(() => { expect(said(host)).toBe(st("page.saved")); });
    expect(sent("plugin.settings.set")).toEqual([{ workspace: "w1", plugin: "demo", key: "tags", value: ["a", "b"] }]);
    expect([...host.querySelectorAll("[data-entry]")].map((e) => e.getAttribute("data-entry"))).toEqual(["a", "b"]);
  });
});




