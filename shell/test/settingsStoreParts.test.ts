// @vitest-environment jsdom
// Parts of the Marketplace and Settings pages, drawn: the Usage tiles stay while another window
// loads; a source notice's "unreachable since" moves on with the clock; the Details' local-folder
// note is shown only for a plugin from the local folder; the Tiers card asks for the tiers once
// when the page opens; and the secret store counts its secrets and plugins in their plural forms.

import type { PluginDetails } from "@bindings/PluginDetails";
import type { SecretStoreStatus } from "@bindings/SecretStoreStatus";
import type { SourceView } from "@bindings/SourceView";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent, createSignal, type JSX } from "solid-js";
import { createStore } from "solid-js/store";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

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

/** The saved sources the notices read, set by each test. */
const sources = vi.hoisted(() => {
  const holder: { set: ((list: SourceView[]) => void) | null } = { set: null };
  return holder;
});
vi.mock("../src/state/pluginSources", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/pluginSources")>();
  const [state, setState] = createStore({ ...real.sourcesState, sources: [] as SourceView[] });
  sources.set = (list) => { setState("sources", list); };
  return { ...real, sourcesState: state };
});

/** The secrets topic, as the page reads it. */
const secrets = vi.hoisted(() => {
  const holder: { value: unknown } = { value: null };
  return holder;
});
vi.mock("../src/state/secrets", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/secrets")>();
  return { ...real, useSecrets: () => () => secrets.value };
});

import { Secrets } from "../src/ui/settings/Secrets";
import { SourceNotices } from "../src/ui/settings/SourceNotices";
import { DetailsSection } from "../src/ui/settings/StoreDetails";
import { StoreUsage } from "../src/ui/settings/StoreUsage";
import { Tiers } from "../src/ui/settings/Tiers";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  handlers.clear();
  request.mockClear();
  vi.useRealTimers();
});

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i += 1) await Promise.resolve();
}

function mount(draw: () => JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw, host);
  return host;
}

function q(host: ParentNode, sel: string): HTMLElement {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el;
}

const tally = (count: number) => ({ count, bytes: 0 });

describe("the store page's Usage", () => {
  it("keeps the tiles while another window loads", async () => {
    let answer7d: (() => void) | undefined;
    handlers.set("activity.usage", (p) => {
      const usage = { plugin: "git", network: tally(3), proxy: tally(0), programs: tally(1), secrets: tally(0), files: tally(0), refusals: tally(0), failures: tally(0) };
      if (p.window === "7d") return new Promise((resolve) => { answer7d = () => { resolve({ plugins: [{ ...usage, network: tally(9) }] }); }; });
      return { plugins: [usage] };
    });
    const host = mount(() => createComponent(StoreUsage, { plugin: "git", name: "Git", workspace: "w1", workspaceName: "Docs" }));
    await settle();
    const tiles = () => host.querySelectorAll("[data-usage]").length;
    expect(tiles()).toBeGreaterThan(0);
    const before = tiles();

    q(host, '[data-field="usage-window"] [data-value="7d"]').click();
    await settle();
    expect(tiles()).toBe(before);
    expect(q(host, '[data-usage="network"]').textContent).toContain("3");

    answer7d?.();
    await settle();
    expect(q(host, '[data-usage="network"]').textContent).toContain("9");
  });
});

describe("a source's notice", () => {
  it("moves on from today's time to the date once the day is over", async () => {
    vi.useFakeTimers();
    const evening = new Date(2026, 11, 7, 23, 50).getTime();
    vi.setSystemTime(evening);
    sources.set?.([{
      id: "s1", kind: "https", name: "Acme", address: "https://acme.example", channel: "stable", enabled: true, builtIn: false, derived: false,
      badge: null, rootFingerprint: null, state: "unreachable", since: evening - 5 * 60_000, lastChecked: evening, pluginCount: 0, message: null,
    } as unknown as SourceView]);
    const host = mount(() => createComponent(SourceNotices, { onOpenSources: () => { /* none */ } }));
    const line = () => q(host, '[data-source-problem="unreachable"]').textContent;
    expect(line()).toContain("today");

    await vi.advanceTimersByTimeAsync(20 * 60_000);
    expect(line()).not.toContain("today");
  });
});

describe("the Details column", () => {
  const details = {
    id: "git", name: "Git", version: "1.2.0", api: 1, releaseNotes: null, homepage: null, repository: null, support: null, license: null, warnings: [],
  } as unknown as PluginDetails;

  it("says local folders are unsigned only for a plugin from the local folder", () => {
    const host = mount(() => createComponent(DetailsSection, { details, workspace: "w1", local: true }));
    expect(host.querySelector('[data-part="local-note"]')).not.toBeNull();
    expect(q(host, '[data-part="source"]').textContent).toContain("unsigned");
  });

  it("leaves it out for one installed from a source, whose row says where from", () => {
    const host = mount(() => createComponent(DetailsSection, { details, workspace: "w1", local: false, source: "Acme · signed" }));
    expect(host.querySelector('[data-part="local-note"]')).toBeNull();
    expect(q(host, '[data-part="source"]').textContent).toContain("Acme · signed");
  });
});

describe("the Tiers card", () => {
  it("asks for the tiers once when the page opens, and again when the providers change", async () => {
    handlers.set("providers.tiers", () => ({ providers: [] }));
    const [stamp, setStamp] = createSignal<string | null>(null);
    mount(() => createComponent(Tiers, { get stamp() { return stamp(); } }));
    await settle();
    // The provider list's first answer is no change.
    setStamp('[["anthropic","available",["opus"]]]');
    await settle();
    const asked = () => request.mock.calls.filter(([m]) => m === "providers.tiers").length;
    expect(asked()).toBe(1);

    setStamp('[["anthropic","available",["opus","sonnet"]]]');
    await settle();
    expect(asked()).toBe(2);
  });
});

describe("the secret store", () => {
  const status = { mode: "vault", locked: false, vaultAvailable: true, exists: true, problem: null } as unknown as SecretStoreStatus;
  const snapshot = { workspace: { slug: "w1", name: "Docs" } } as unknown as WorkspaceSnapshot;

  it.each([
    [{ git: ["token"] }, "1 secret, of 1 plugin"],
    [{ git: ["token", "key", "other"] }, "3 secrets, of 1 plugin"],
    [{ git: ["token"], acme: ["key"] }, "2 secrets, of 2 plugins"],
  ])("counts %j as %s", (set, words) => {
    handlers.set("secrets.list", (p) => ({ plugin: p.plugin, secrets: [] }));
    secrets.value = { status: "ready", data: { status, set }, error: null };
    const host = mount(() => createComponent(Secrets, { snapshot }));
    expect(q(host, "[data-held]").textContent).toBe(words);
  });
});
