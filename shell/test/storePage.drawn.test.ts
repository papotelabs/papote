// @vitest-environment jsdom
// A plugin's store page (ui/settings/StorePage.tsx), drawn: the loading line, each way `plugin.details`
// fails, and the loaded page's header (state, Open, Settings, Add, Remove), what sits beside it
// and where its links lead. The parts the page hands on to (sections, details, buttons) are stubs
// that show what they were given.

import type { PluginDetails } from "@bindings/PluginDetails";
import type { PluginOrigin } from "@bindings/PluginOrigin";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent } from "solid-js";
import { insert, render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { DetailsState } from "../src/state/pluginDetails";

const hoisted = vi.hoisted(() => {
  const s: { state: { value: unknown }; plugins: unknown; items: unknown[]; remote: unknown } = { state: { value: { status: "loading" } }, plugins: undefined, items: [], remote: null };
  return s;
});
const retry = vi.hoisted(() => vi.fn());

vi.mock("../src/state/pluginDetails", () => ({
  usePluginDetails: () => ({ state: () => hoisted.state.value, retry }),
}));
vi.mock("../src/state/plugins", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/plugins")>();
  return { ...real, usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: hoisted.plugins }) };
});
vi.mock("../src/state/marketplace", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/marketplace")>();
  return { ...real, marketItems: () => hoisted.items };
});
vi.mock("../src/state/remotePlugins", () => ({ watchRemote: () => () => undefined, remoteOf: () => hoisted.remote }));
vi.mock("../src/state/pluginSources", () => ({ watchSources: () => () => undefined }));
vi.mock("../src/state/marketRemote", () => ({ foundFacts: (origin: unknown, remote: unknown, version: string) => ({ origin, remote, version }) }));
vi.mock("../src/ui/InvestigateButton", () => ({ InvestigateError: (p: { message: string }) => { const e = document.createElement("i"); e.dataset.investigate = p.message; return e; } }));

/** A stub for a part of the page: an element named `part` showing the props it was given. */
function stub(part: string, show: (p: Record<string, unknown>) => Record<string, string | undefined> = () => ({})) {
  return (p: Record<string, unknown>) => {
    const el = document.createElement("div");
    el.dataset.part = part;
    for (const [k, v] of Object.entries(show(p))) if (v !== undefined) el.dataset[k] = v;
    return el;
  };
}
vi.mock("../src/ui/settings/StoreSections", () => ({
  AboutSection: stub("about"),
  DependenciesSection: stub("dependencies"),
  AddsSection: stub("adds"),
  PermissionsSection: (p: { unusable: unknown[]; children?: Node }) => {
    const el = document.createElement("div");
    el.dataset.part = "permissions";
    el.dataset.unusable = String(p.unusable.length);
    insert(el, () => p.children);
    return el;
  },
}));
vi.mock("../src/ui/settings/StoreDetails", () => ({
  DetailsSection: (p: { local: boolean; source?: Node; sourceRows?: Node }) => {
    const el = document.createElement("div");
    el.dataset.part = "details";
    el.dataset.local = String(p.local);
    const source = document.createElement("div");
    source.dataset.part = "source";
    insert(source, () => p.source);
    el.append(source);
    return el;
  },
}));
vi.mock("../src/ui/settings/StorePrograms", () => ({ StorePrograms: stub("programs", (p) => ({ optional: JSON.stringify(p.optional) })) }));
vi.mock("../src/ui/settings/StoreUsage", () => ({ StoreUsage: stub("usage", (p) => ({ plugin: String(p.plugin) })) }));
vi.mock("../src/ui/settings/StoreSourceRows", () => ({ SourceValue: stub("source-value", (p) => ({ source: String(p.source) })), StoreSourceRows: stub("source-rows") }));
vi.mock("../src/ui/settings/RemoteLines", () => ({ AlsoLines: stub("also"), StateExtras: stub("extras", (p) => ({ ownSource: String(p.ownSource) })) }));
vi.mock("../src/ui/settings/UpdateAction", () => ({ UpdateAction: stub("update", (p) => ({ plugin: String(p.plugin) })) }));
vi.mock("../src/ui/settings/UninstallButton", () => ({ UninstallButton: stub("uninstall", (p) => ({ version: String(p.version) })) }));
vi.mock("../src/ui/settings/PluginChangeButton", () => ({
  PluginChangeButton: (p: { change: { mode: string; plugin: string; workspace: string; nameOf: (id: string) => string }; blockedBy?: unknown[] }) => {
    const el = document.createElement("button");
    el.dataset.part = "change";
    el.dataset.mode = p.change.mode;
    el.dataset.workspace = p.change.workspace;
    el.dataset.blockedBy = String(p.blockedBy?.length ?? 0);
    return el;
  },
}));
vi.mock("../src/ui/settings/StorePublisher", () => ({ StorePublisher: stub("publisher") }));
vi.mock("../src/ui/settings/PluginLogo", () => ({ PluginLogo: stub("logo") }));
vi.mock("../src/ui/settings/OriginBadge", () => ({
  OriginBadge: stub("origin", (p) => ({ kind: (p.origin as PluginOrigin | undefined)?.kind })),
  ShadowNotice: stub("shadow"),
}));
vi.mock("../src/ui/settings/ProcessLine", () => ({ ProcessLine: stub("process", (p) => ({ idle: String(p.idleMinutes) })) }));
vi.mock("../src/ui/settings/FailedReason", () => ({ FailedReason: stub("failed-reason", (p) => ({ error: String(p.error) })) }));
vi.mock("../src/ui/settings/RequiredByNote", () => ({ RequiredByNote: stub("required-by", (p) => ({ count: String((p.by as unknown[]).length) })) }));

import { formatDay } from "../src/state/format";
import { currentLocale } from "../src/state/locale";
import { navigate } from "../src/state/router";
import { mp } from "../src/ui/settings/storeStrings";
import { StorePage } from "../src/ui/settings/StorePage";
import { details, grantOf, pluginView, snapshotOf } from "./storeFixtures";

const snapshot = { workspace: { slug: "acme", name: "Acme", settings: { pluginIdleMinutes: 15 } } } as unknown as WorkspaceSnapshot;
const scrolled = vi.fn();
let dispose: (() => void) | undefined;

beforeEach(() => {
  hoisted.state.value = { status: "loading" };
  hoisted.plugins = undefined;
  hoisted.items = [];
  hoisted.remote = null;
  retry.mockClear();
  scrolled.mockClear();
  Element.prototype.scrollIntoView = scrolled;
  navigate("/settings/plugins/marketplace/demo?ws=acme", { replace: true });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function ready(d: PluginDetails = details()): void {
  hoisted.state.value = { status: "ready", details: d } satisfies DetailsState;
}
function failed(failure: "not-found" | "refused" | "other", message = "boom"): void {
  hoisted.state.value = { status: "error", failure, message } satisfies DetailsState;
}
function open(): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(StorePage, { plugin: "demo", snapshot }), host);
  return host;
}
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element it expects
function q<T extends HTMLElement = HTMLElement>(host: ParentNode, sel: string): T {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el as T;
}
const part = (host: ParentNode, name: string) => q(host, `[data-part="${name}"]`);
const has = (host: ParentNode, name: string) => host.querySelector(`[data-part="${name}"]`) !== null;
const here = () => location.pathname + location.search;

/** An item as the Marketplace lists it. */
function item(over: Record<string, unknown> = {}) {
  return { id: "demo", added: true, state: "running", error: null, requiredBy: [], tab: "demo", ...over };
}
/** The workspace's snapshot with `demo` in it, as `over` says. */
function listed(over: Parameters<typeof pluginView>[1] = {}): void {
  hoisted.plugins = snapshotOf(pluginView("demo", over));
}

describe("before the plugin is read", () => {
  it("says it is loading, under the back link and the breadcrumb, and scrolls to the top", () => {
    const host = open();
    expect(q(host, "output").textContent).toBe(mp("loading"));
    expect(q(host, '[data-action="back-to-marketplace"]').textContent).toContain(mp("crumbs.marketplace"));
    expect(host.textContent).toContain("demo");
    expect(scrolled).toHaveBeenCalledWith({ block: "start" });
  });
});

describe("when the plugin cannot be shown", () => {
  it("says no plugin has the id and leads back to the Marketplace", () => {
    failed("not-found");
    const host = open();
    const empty = q(host, '[data-empty="plugin-not-found"]');
    expect(empty.querySelector("h2")?.textContent).toBe(mp("notFound.title", { plugin: "demo" }));
    const back = q<HTMLAnchorElement>(empty, "a");
    expect(back.textContent).toContain(mp("back.marketplace"));
    back.click();
    expect(here()).toBe("/settings/plugins/marketplace?ws=acme");
  });

  it("says the manifest was refused with the reason, and offers an investigation", () => {
    failed("refused", "api is 9");
    const host = open();
    const alert = q(host, '[data-view-error="plugin-refused"]');
    expect(alert.textContent).toContain(mp("refused.lead"));
    expect(alert.textContent).toContain("api is 9");
    expect(alert.querySelector("[data-investigate]")).not.toBeNull();
    q(alert, "a").click();
    expect(here()).toBe("/settings/plugins/marketplace?ws=acme");
  });

  it("says any other failure and asks for the details again on Retry", () => {
    failed("other", "socket closed");
    const host = open();
    const alert = q(host, '[data-view-error="plugin-details"]');
    expect(alert.textContent).toContain(mp("failed", { message: "socket closed" }));
    q(alert, "button").click();
    expect(retry).toHaveBeenCalledOnce();
  });
});

describe("the way back", () => {
  it("restores the search the page was opened from", () => {
    navigate("/settings/plugins/marketplace/demo?ws=acme&q=dice", { replace: true });
    failed("not-found");
    const host = open();
    q(host, '[data-empty="plugin-not-found"] a').click();
    expect(here()).toBe("/settings/plugins/marketplace?ws=acme&q=dice");
  });

  it("goes back to this workspace's plugins when it was opened from them, naming them in the crumbs", () => {
    navigate("/settings/plugins/marketplace/demo?ws=acme&show=added", { replace: true });
    ready();
    const host = open();
    const back = q(host, '[data-action="back-to-marketplace"]');
    expect(back.textContent).toContain(mp("crumbs.added"));
    expect(q(host, '[aria-label="' + mp("crumbs.label") + '"]').textContent).toContain(mp("crumbs.marketplace"));
    back.click();
    expect(here()).toBe("/settings/plugins/marketplace?ws=acme&show=added");
  });

  it("names the plugin in the crumbs once it is read", () => {
    ready(details({ name: "Dice Roller" }));
    expect(open().textContent).toContain("Dice Roller");
  });
});

describe("the header of a loaded plugin", () => {
  it("shows the name, the version, the license, the category and the description", () => {
    ready(details({ name: "Dice Roller", version: "2.0.1", license: "MIT", category: "Games", description: "Rolls dice." }));
    const host = open();
    expect(q(host, "h1").textContent).toBe("Dice Roller");
    const facts = host.textContent;
    expect(facts).toContain(mp("version", { version: "2.0.1" }));
    expect(facts).toContain("MIT");
    expect(facts).toContain("Games");
    expect(facts).toContain("Rolls dice.");
    expect(has(host, "logo")).toBe(true);
    expect(has(host, "publisher")).toBe(true);
  });

  it("leaves out the license and its separator when it has none", () => {
    ready();
    const host = open();
    const marks = [...q(host, "header").querySelectorAll('[aria-hidden="true"]')].map((e) => e.textContent);
    expect(marks).not.toContain("·");
  });

  it("offers Add with the workspace when it is listed and not added, and says it is not added", () => {
    ready();
    hoisted.items = [item({ added: false, state: "idle", tab: null })];
    const host = open();
    expect(q(host, '[data-added="false"]')).not.toBeNull();
    const add = part(host, "change");
    expect(add.dataset.mode).toBe("add");
    expect(add.dataset.workspace).toBe("acme");
    expect(host.querySelector('[data-action="open-plugin"]')).toBeNull();
    expect(q(host, "[data-state]").dataset.state).toBe("available");
    expect(host.textContent).toContain(mp("state.notAdded", { workspace: "Acme" }));
  });

  it("says the state is unknown in the workspace when the plugin is not listed there", () => {
    ready();
    hoisted.items = [];
    const host = open();
    expect(q(host, "[data-state]").dataset.state).toBe("unknown");
    expect(host.textContent).toContain(mp("state.unknown", { workspace: "Acme" }));
    expect(has(host, "change")).toBe(false);
  });

  it("offers Open, Settings and Remove for an added plugin, and says since when it was added", () => {
    ready();
    hoisted.items = [item()];
    listed({ added: grantOf("demo", Date.UTC(2026, 0, 15, 12)) });
    const host = open();
    const openLink = q<HTMLAnchorElement>(host, '[data-action="open-plugin"]');
    expect(openLink.getAttribute("aria-label")).toBe(mp("open.label", { name: "Demo" }));
    openLink.click();
    expect(here()).toBe("/w/acme/demo");
    const settings = q<HTMLAnchorElement>(host, '[data-action="plugin-settings"]');
    expect(settings.getAttribute("aria-label")).toBe(mp("settings.label", { name: "Demo", workspace: "Acme" }));
    settings.click();
    expect(here()).toBe("/settings/plugins/plugin/demo?ws=acme");
    expect(part(host, "change").dataset.mode).toBe("remove");
    expect(q(host, "[data-added]").dataset.added).toBe("true");
    expect(q(host, "[data-state]").dataset.state).toBe("running");
    expect(q(host, "[data-state]").textContent).toContain(mp("state.since", { date: formatDay(Date.UTC(2026, 0, 15, 12), currentLocale()) }));
    expect(has(host, "update")).toBe(true);
  });

  it("leaves out Open for an added plugin with no tab", () => {
    ready();
    hoisted.items = [item({ tab: null })];
    listed({ added: grantOf("demo") });
    const host = open();
    expect(host.querySelector('[data-action="open-plugin"]')).toBeNull();
    expect(host.querySelector('[data-action="plugin-settings"]')).not.toBeNull();
  });

  it("gives Remove the plugins that need it, and says so under the header", () => {
    ready();
    hoisted.items = [item({ requiredBy: [{ id: "board", name: "Board" }] })];
    listed({ added: grantOf("demo") });
    const host = open();
    expect(part(host, "change").dataset.blockedBy).toBe("1");
    expect(part(host, "required-by").dataset.count).toBe("1");
  });

  it("says it is added but failed, with its reason on its own line", () => {
    ready();
    hoisted.items = [item({ state: "failed", error: "no program" })];
    listed({ added: grantOf("demo") });
    const host = open();
    expect(q(host, "[data-state]").textContent).toContain(mp("state.added"));
    expect(q(host, "[data-state]").textContent).toContain(mp("state.failedIn", { workspace: "Acme" }));
    expect(part(host, "failed-reason").dataset.error).toBe("no program");
  });

  it("says a plugin stopped for being idle with its process line and the idle delay", () => {
    ready();
    hoisted.items = [item({ state: "stopped-idle" })];
    listed({ added: grantOf("demo"), state: "stopped-idle" });
    const host = open();
    expect(part(host, "process").dataset.idle).toBe("15");
  });

  it("draws no process line for a plugin that is running", () => {
    ready();
    hoisted.items = [item()];
    listed({ added: grantOf("demo"), state: "running" });
    expect(has(open(), "process")).toBe(false);
  });
});

describe("where it came from", () => {
  const installed = (origin: Extract<PluginOrigin, { kind: "installed" }>["origin"]): PluginOrigin => ({ kind: "installed", origin, installedAt: 1, previous: null });

  it("shows no uninstall and calls it local for a plugin read from a folder", () => {
    ready();
    hoisted.items = [item()];
    listed({ added: grantOf("demo"), origin: { kind: "local", shadows: null } });
    const host = open();
    expect(has(host, "uninstall")).toBe(false);
    expect(part(host, "details").dataset.local).toBe("true");
    expect(has(host, "shadow")).toBe(true);
  });

  it("offers Uninstall for an installed plugin, with its version", () => {
    ready(details({ version: "3.1.0" }));
    hoisted.items = [item()];
    listed({ added: grantOf("demo"), origin: installed({ kind: "recovered" }) });
    const host = open();
    expect(part(host, "uninstall").dataset.version).toBe("3.1.0");
    expect(part(host, "details").dataset.local).toBe("true");
  });

  it("names the source a plugin was installed from in its Details", () => {
    ready();
    hoisted.items = [item()];
    listed({ added: grantOf("demo"), origin: installed({ kind: "source", id: "globex", keyFingerprint: "ab" }) });
    const host = open();
    expect(part(host, "source-value").dataset.source).toBe("globex");
    expect(part(host, "details").dataset.local).toBe("false");
    expect(part(host, "extras").dataset.ownSource).toBe("globex");
    expect(has(host, "source-rows")).toBe(false);
  });

  it("shows the path a plugin was installed from, with its origin badge", () => {
    ready();
    hoisted.items = [item()];
    listed({ added: grantOf("demo"), origin: installed({ kind: "file", path: "C:/plugins/demo.zip" }) });
    const source = part(open(), "source");
    expect(source.textContent).toContain("C:/plugins/demo.zip");
    expect(part(source, "origin").dataset.kind).toBe("installed");
  });

  it("shows what the sources say of it above its parts", () => {
    ready();
    hoisted.items = [item()];
    hoisted.remote = { id: "demo" };
    listed({ added: grantOf("demo") });
    expect(has(open(), "also")).toBe(true);
  });

  it("shows nothing from the sources when none lists it", () => {
    ready();
    hoisted.remote = null;
    expect(has(open(), "also")).toBe(false);
  });
});

describe("the parts of a loaded plugin", () => {
  it("draws the legend naming plugin.json and each section", () => {
    ready(details({ name: "Dice Roller" }));
    const host = open();
    expect(host.textContent).toContain("plugin.json");
    for (const name of ["about", "dependencies", "adds", "permissions", "details"]) expect(has(host, name)).toBe(true);
  });

  it("hands the roots it cannot start with here to Permissions", () => {
    ready(details({ unusableHere: [{ root: "/opt/tool", reason: "os" }] }));
    expect(part(open(), "permissions").dataset.unusable).toBe("1");
  });

  it("shows its programs and its usage once added to the workspace, when it names programs", () => {
    ready(details({ permissions: { ...details().permissions, programs: { always: ["git"], detect: ["node"] } } }));
    hoisted.items = [item()];
    listed({ added: grantOf("demo") });
    const host = open();
    expect(JSON.parse(part(host, "programs").dataset.optional ?? "null")).toEqual(["node"]);
    expect(part(host, "usage").dataset.plugin).toBe("demo");
  });

  it("shows usage but no programs when it names none", () => {
    ready();
    hoisted.items = [item()];
    listed({ added: grantOf("demo") });
    const host = open();
    expect(has(host, "programs")).toBe(false);
    expect(has(host, "usage")).toBe(true);
  });

  it("shows neither its programs nor its usage while it is not added", () => {
    ready(details({ permissions: { ...details().permissions, programs: { always: ["git"], detect: [] } } }));
    hoisted.items = [item({ added: false })];
    listed();
    const host = open();
    expect(has(host, "programs")).toBe(false);
    expect(has(host, "usage")).toBe(false);
  });
});
