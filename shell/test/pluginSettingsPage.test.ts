// @vitest-environment jsdom
// A plugin's settings page, drawn (ui/settings/PluginSettings.tsx): what it shows while the page
// loads, when it cannot, for a plugin not added, without settings, with a file that cannot be read
// or written; what Reset to default and Approve send, and where a failure is shown. What a typed
// setting sends as it is left is pluginSettingsPageSaves.test.ts.

import type { SettingSchema } from "@bindings/SettingSchema";
import type { SettingsPage } from "@bindings/SettingsPage";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent, createSignal } from "solid-js";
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
import { leave } from "./fieldKeys";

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
const form = (host: ParentNode) => q<HTMLFormElement>(host, "#plugin-settings");
async function loaded(host: HTMLElement): Promise<void> {
  await vi.waitFor(() => { expect(host.querySelector("#plugin-settings")).not.toBeNull(); });
}

describe("the page before its settings are known", () => {
  it("says the settings are loading, naming the plugin", () => {
    handlers.set("plugin.settings", () => new Promise(() => { /* never */ }));
    const host = open();
    expect(host.textContent).toContain(st("page.loading", { plugin: "Demo" }));
    expect(host.querySelector("#plugin-settings")).toBeNull();
  });

  it("asks for the page of the workspace and plugin", async () => {
    const host = open();
    await loaded(host);
    expect(sent("plugin.settings")).toEqual([{ workspace: "w1", plugin: "demo" }]);
  });

  it("says why it failed and reads again on Retry", async () => {
    handlers.set("plugin.settings", () => { throw new Error("the core is busy"); });
    const host = open();
    await vi.waitFor(() => { expect(text(host, '[data-view-error="plugin-settings"]')).toContain(st("page.failed", { plugin: "Demo", message: "the core is busy" })); });

    handlers.set("plugin.settings", () => page());
    q(host, '[data-action="retry-plugin-settings"]').click();
    await loaded(host);
    expect(sent("plugin.settings")).toHaveLength(2);
    expect(host.querySelector('[data-view-error="plugin-settings"]')).toBeNull();
  });

  it("says a plugin not added to the workspace has no settings there, and links its store page", () => {
    topic.view = { name: "Demo", added: null, requiredBy: [] };
    const host = open();
    expect(text(host, '[data-view-error="plugin-not-added"]')).toContain(st("page.notAdded", { plugin: "Demo", workspace: "Docs" }));
    expect(q<HTMLAnchorElement>(host, '[data-view-error="plugin-not-added"] a').getAttribute("href")).toContain("demo");
    expect(host.querySelector("[data-stub]")).toBeNull();
  });

  it("says a plugin without settings has none", async () => {
    handlers.set("plugin.settings", () => page({ schema: {}, values: {} }));
    const host = open();
    await vi.waitFor(() => { expect(host.textContent).toContain(st("page.none", { plugin: "Demo" })); });
    expect(host.querySelector("#plugin-settings")).toBeNull();
  });
});

describe("the page with its settings", () => {
  it("draws each row with its value, the advanced ones in their own section, and the file's name", async () => {
    const host = open();
    await loaded(host);
    expect(text(host, '[data-setting="title"]')).toContain("Page title");
    expect(text(host, '[data-setting="title"]')).toContain("Shown on top.");
    expect(input(host, "title").value).toBe("Hello");
    expect(input(host, "limit").value).toBe("5");
    expect(q<HTMLSelectElement>(host, '[data-setting="mode"] select').value).toBe('"fast"');
    expect(q(host, "#plugin-advanced").textContent).toContain("1 setting");
    expect(q(host, "#plugin-advanced [data-setting='deep']").textContent).toContain("Deep one");
    expect(host.textContent).toContain(".papote/settings/demo.json");
    expect(host.querySelector('[data-stub="grants"]')).not.toBeNull();
  });

  it("keeps the rows in the manifest's order", async () => {
    handlers.set("plugin.settings", () => ({ ...page(), order: ["mode", "limit", "title", "deep"] }));
    const host = open();
    await loaded(host);
    const keys = [...host.querySelectorAll("#ps-h ~ div [data-setting]")].map((r) => r.getAttribute("data-setting"));
    expect(keys).toEqual(["mode", "limit", "title"]);
  });

  it("hands a secret to its own row", async () => {
    handlers.set("plugin.settings", () => page({ schema: { token: { type: "secret", title: "Token" } }, values: {} }));
    const host = open();
    await loaded(host);
    expect(host.querySelector('[data-stub="secret:token"]')).not.toBeNull();
  });

  it("names a key of the file that is no setting, and a file that cannot be read", async () => {
    handlers.set("plugin.settings", () => page({
      fileError: "Not JSON.", issues: [{ key: "old", kind: "unknown", reason: "x", value: 1 }],
    }));
    const host = open();
    await loaded(host);
    expect(text(host, "[data-file-error]")).toBe(st("page.fileError", { file: ".papote/settings/demo.json", reason: "Not JSON." }));
    expect(text(host, '[data-issue="unknown"]')).toBe(st("field.unknown", { key: "old" }));
  });

  it.each([
    ["noFolder", "page.noFolder"],
    ["folderGone", "page.folderGone"],
  ] as const)("says why and turns the fields off when the file is read-only (%s)", async (readOnly, key) => {
    handlers.set("plugin.settings", () => page({ readOnly }));
    const host = open();
    await loaded(host);
    expect(text(host, `[data-read-only="${readOnly}"]`)).toBe(st(key));
    expect(host.querySelector('[data-action="save-plugin-settings"]')).toBeNull();
    expect(input(host, "title").disabled).toBe(true);
    expect(q<HTMLSelectElement>(host, '[data-setting="mode"] select').disabled).toBe(true);
  });

  it("does not submit the form around the fields", async () => {
    const host = open();
    await loaded(host);
    const submit = new Event("submit", { bubbles: true, cancelable: true });
    form(host).dispatchEvent(submit);
    expect(submit.defaultPrevented).toBe(true);
    expect(sent("plugin.settings.set")).toHaveLength(0);
  });

  it("reads another plugin's page, and forgets what was typed, when the plugin changes", async () => {
    const [plugin, setPlugin] = createSignal("demo");
    topic.view = { name: "Demo", added: { permissions: { secrets: [] } }, requiredBy: [] };
    const host = open(plugin);
    await loaded(host);
    type(input(host, "title"), "typed");
    setPlugin("other");
    await vi.waitFor(() => { expect(sent("plugin.settings")).toHaveLength(2); });
    expect(sent("plugin.settings")[1]).toEqual({ workspace: "w1", plugin: "other" });
    await loaded(host);
    expect(input(host, "title").value).toBe("Hello");
  });
});

describe("Reset to default and Approve", () => {
  it("sends Reset to default for the setting and shows the page it answers", async () => {
    handlers.set("plugin.settings", () => page({ overridden: ["title"] }));
    handlers.set("plugin.settings.reset", () => page({ values: { title: "Default", limit: 5, mode: "fast" } }));
    const host = open();
    await loaded(host);
    type(input(host, "title"), "draft");
    q(host, '[data-setting="title"] [data-action="reset-setting"]').click();
    await vi.waitFor(() => { expect(sent("plugin.settings.reset")).toHaveLength(1); });
    await vi.waitFor(() => { expect(input(host, "title").value).toBe("Default"); });
    expect(sent("plugin.settings.reset")).toEqual([{ workspace: "w1", plugin: "demo", key: "title" }]);
    expect(host.querySelector('[data-action="reset-setting"]')).toBeNull();
  });

  it("shows a failed reset under Save", async () => {
    handlers.set("plugin.settings", () => page({ overridden: ["title"] }));
    handlers.set("plugin.settings.reset", () => { throw new Error("no file"); });
    const host = open();
    await loaded(host);
    q(host, '[data-action="reset-setting"]').click();
    await vi.waitFor(() => { expect(text(host, "[data-save-error]")).toBe("no file"); });
  });

  it("sends the value the file holds when it is approved", async () => {
    handlers.set("plugin.settings", () => page({ issues: [{ key: "title", kind: "needsApproval", reason: "r", value: "rm -rf" }] }));
    handlers.set("plugin.settings.approve", () => page());
    const host = open();
    await loaded(host);
    expect(text(host, '[data-setting="title"] [data-issue="needsApproval"]')).toContain("rm -rf");
    q(host, '[data-action="approve-setting"]').click();
    await vi.waitFor(() => { expect(sent("plugin.settings.approve")).toHaveLength(1); });
    expect(sent("plugin.settings.approve")[0]).toEqual({ workspace: "w1", plugin: "demo", key: "title", value: "rm -rf" });
    await vi.waitFor(() => { expect(host.querySelector('[data-action="approve-setting"]')).toBeNull(); });
  });

  it("locks a field whose file value waits for approval, and Discard resets it", async () => {
    handlers.set("plugin.settings", () => page({ issues: [{ key: "title", kind: "needsApproval", reason: "r", value: "rm -rf" }] }));
    handlers.set("plugin.settings.reset", () => page({ values: { limit: 5, mode: "fast" } }));
    const host = open();
    await loaded(host);
    expect(input(host, "title").disabled).toBe(true);
    expect(input(host, "limit").disabled).toBe(false);
    q(host, '[data-setting="title"] [data-action="discard-setting"]').click();
    await vi.waitFor(() => { expect(sent("plugin.settings.reset")).toHaveLength(1); });
    expect(sent("plugin.settings.reset")[0]).toEqual({ workspace: "w1", plugin: "demo", key: "title" });
    expect(sent("plugin.settings.approve")).toHaveLength(0);
    await vi.waitFor(() => { expect(input(host, "title").disabled).toBe(false); });
  });

  it("says on the field that the core refused to save over a value waiting for approval", async () => {
    handlers.set("plugin.settings.set", () => {
      throw new RpcFailure({ code: codes.conflict, message: "waits", data: { reason: "awaiting-approval" } });
    });
    const host = open();
    await loaded(host);
    type(input(host, "title"), "Mine");
    leave(input(host, "title"));
    await vi.waitFor(() => { expect(text(host, '[data-setting="title"] [role="alert"]')).toBe(st("field.awaitingApproval")); });
    expect(sent("plugin.settings.set")).toHaveLength(1);
  });

  it("draws a list as saved: an entry the core refuses is no chip, and its text goes back to the add field", async () => {
    const hosts: SettingSchema = { type: "array", title: "Allowed hosts", items: { type: "string", format: "host" } } as unknown as SettingSchema;
    const saved = (list: string[]) => page({ schema: { hosts }, values: { hosts: list } });
    handlers.set("plugin.settings", () => saved(["docs.rs"]));
    handlers.set("plugin.settings.set", (p) => {
      const list = p.value as string[];
      if (list.some((entry) => entry === "https://x.com/a")) throw new RpcFailure({ code: codes.invalidParams, message: "Allowed hosts: \"https://x.com/a\" is not a host." });
      return saved(list);
    });
    const host = open();
    await loaded(host);
    const chips = () => [...host.querySelectorAll('[data-list="hosts"] [data-entry]')].map((e) => e.getAttribute("data-entry"));
    const field = () => q<HTMLInputElement>(host, '[data-setting="hosts"] [data-part="add-entry"]');
    const enter = () => { field().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })); };
    type(field(), "https://x.com/a");
    enter();
    await vi.waitFor(() => { expect(text(host, '[data-setting="hosts"] [role="alert"]')).toContain("is not a host"); });
    expect(chips()).toEqual(["docs.rs"]);
    expect(field().value).toBe("https://x.com/a");
    // Refused again, it is put back again; the entry put right is saved and drawn.
    enter();
    await vi.waitFor(() => { expect(sent("plugin.settings.set")).toHaveLength(2); });
    await vi.waitFor(() => { expect(field().value).toBe("https://x.com/a"); });
    expect(chips()).toEqual(["docs.rs"]);
    type(field(), "x.com");
    enter();
    await vi.waitFor(() => { expect(chips()).toEqual(["docs.rs", "x.com"]); });
    expect(host.querySelector('[data-setting="hosts"] [role="alert"]')).toBeNull();
    expect(field().value).toBe("");
  });

  it("gives back every entry refused together, one after the other in the add field", async () => {
    const hosts: SettingSchema = { type: "array", title: "Allowed hosts", items: { type: "string", format: "host" } } as unknown as SettingSchema;
    const saved = (list: string[]) => page({ schema: { hosts }, values: { hosts: list } });
    const url = "https://x.com/a";
    let release: () => void = () => { /* set below */ };
    const gate = new Promise<void>((resolve) => { release = resolve; });
    handlers.set("plugin.settings", () => saved(["docs.rs"]));
    handlers.set("plugin.settings.set", async (p) => {
      await gate;
      const list = p.value as string[];
      if (list.some((entry) => entry === url)) throw new RpcFailure({ code: codes.invalidParams, message: "Allowed hosts: refused." });
      return saved(list);
    });
    const host = open();
    await loaded(host);
    const chips = () => [...host.querySelectorAll('[data-list="hosts"] [data-entry]')].map((e) => e.getAttribute("data-entry"));
    const field = () => q<HTMLInputElement>(host, '[data-setting="hosts"] [data-part="add-entry"]');
    const enter = () => { field().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })); };
    type(field(), url);
    enter();
    type(field(), "example.org");
    enter();
    release();
    await vi.waitFor(() => { expect(host.querySelector('[data-setting="hosts"] [role="alert"]')).not.toBeNull(); });
    expect(chips()).toEqual(["docs.rs"]);
    await vi.waitFor(() => { expect(field().value).toBe(url); });
    enter();
    await vi.waitFor(() => { expect(field().value).toBe("example.org"); });
  });

  it("says why a value of the file is ignored", async () => {
    handlers.set("plugin.settings", () => page({ issues: [{ key: "limit", kind: "invalid", reason: "must be 1 or more", value: 0 }] }));
    const host = open();
    await loaded(host);
    expect(text(host, '[data-setting="limit"] [data-issue="invalid"]')).toBe(st("field.issue", { value: "0", reason: "must be 1 or more" }));
  });
});


