// @vitest-environment jsdom
// Who an install says the plugin is by: the source's signed record (`PlanSource.publisher`), never
// the package's own plugin.json, which can claim any name. Drawn through each way to the shared
// confirmation (a source's install view, Update, an add-plugin card), the install view's header,
// the header while the package downloads, and a file's install view, whose claim is said unverified.
// The "Reviewed by Papote" mark likewise comes from the plan's source (`PlanSource.reviewed`), never
// from the listing, which may review another version than the one planned.

import type { InstallPlan } from "@bindings/InstallPlan";
import type { PlanSource } from "@bindings/PlanSource";
import type { PluginDetails } from "@bindings/PluginDetails";
import type { PluginInstallPlanResult } from "@bindings/PluginInstallPlanResult";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginSourcePlanResult } from "@bindings/PluginSourcePlanResult";
import type { RemotePlugin } from "@bindings/RemotePlugin";
import type { UpdateOffer } from "@bindings/UpdateOffer";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

/** What the server answers, set by each test; a method it has no answer for never answers. */
const fake = vi.hoisted((): { plan: unknown; listing: unknown[]; offer: unknown } => ({ plan: null, listing: [], offer: null }));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, {
    request: (method: string) => {
      if (method === "plugin.sourcePlan" && fake.plan !== null) return Promise.resolve(fake.plan);
      if (method === "plugin.remoteList") return Promise.resolve({ plugins: fake.listing });
      return new Promise(() => undefined);
    },
  });
  return real;
});
vi.mock("../src/state/pluginUpdates", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/pluginUpdates")>();
  return { ...real, offerFor: (plugin: string) => { const o = fake.offer as UpdateOffer | null; return o !== null && o.plugin === plugin ? o : null; } };
});
// What the views show under their header is not this file's: its sections need a whole package.
vi.mock("../src/ui/settings/InstallBody", () => ({ InstallBody: () => null }));

const { SourceInstallView } = await import("../src/ui/settings/SourceInstallView");
const { SourceInstallPage } = await import("../src/ui/settings/SourceInstallPage");
const { InstallView } = await import("../src/ui/settings/InstallView");
const { UpdateAction } = await import("../src/ui/settings/UpdateAction");
const { createCardInstall } = await import("../src/ui/cards/AddPluginInstall");
const { loadRemote, remoteOf } = await import("../src/state/remotePlugins");

const perms = (): PluginPermissions => ({ files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: [], embed: [], secrets: [], host: [] });
const plan = (kind: "new" | "update"): InstallPlan => ({
  plugin: "acme", name: "Acme", version: "1.1.0", kind, replaces: kind === "update" ? "1.0.0" : null, checksum: "c",
  permissions: { added: perms(), removed: perms(), addedItems: [], removedItems: [] },
  powers: {} as InstallPlan["powers"], conflicts: [], shadowedByLocal: false, problems: [],
});
/** The package's plugin.json: it claims to be by Papote. */
const details = { id: "acme", name: "Acme", version: "1.1.0", api: 1, description: "d", publisher: { name: "Papote", url: "https://papote.dev" }, permissions: perms() } as unknown as PluginDetails;
const source = (publisher: string | null, reviewed = false): PlanSource => ({ id: "market", name: "Acme Market", badge: null, keyFingerprint: "ab".repeat(32), publisher, reviewed });
const sourcePlan = (publisher: string | null, kind: "new" | "update" = "new", reviewed = false): PluginSourcePlanResult => ({
  source: source(publisher, reviewed), replacesOrigin: null, planId: "p1", expiresAt: 0, expiresInMs: 600_000, plan: plan(kind), details, logo: null,
  origin: { kind: "source", id: "market", keyFingerprint: "k" },
});
/** A plugin as `plugin.remoteList` lists it: by default Papote's catalogue's, reviewed. */
const listed = (over: Partial<RemotePlugin>): RemotePlugin => ({
  id: "acme", version: "1.0.0", published: null, security: false, papote: null, compatible: true, source: "papote", offers: [],
  hasLogo: false, stale: false, localCopy: false, installed: null, name: "Acme", description: "d", category: null, publisher: "Acme Inc",
  keywords: [], reviewed: true, ...over,
});
const snapshot = { workspace: { slug: "w", name: "W", settings: {} } } as unknown as WorkspaceSnapshot;

let dispose: (() => void) | undefined;
beforeAll(() => {
  // jsdom has no modal dialog.
  Object.assign(HTMLDialogElement.prototype, {
    showModal(this: HTMLDialogElement) { this.setAttribute("open", ""); },
    close(this: HTMLDialogElement) { this.removeAttribute("open"); },
  });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  fake.plan = null;
  fake.listing = [];
  fake.offer = null;
});
function mount(draw: () => JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw, host);
  return host;
}
const press = (host: ParentNode, action: string) => {
  const button = host.querySelector<HTMLElement>(`[data-action="${action}"]`);
  if (button === null) throw new Error(`no ${action} button`);
  button.click();
};
const dialog = () => document.querySelector('[data-dialog="plugin-install"]');
/** The confirmation's publisher line, once it is open. */
async function confirmedBy(): Promise<string> {
  let text = "";
  await vi.waitFor(() => {
    text = dialog()?.querySelector('[data-part="publisher"]')?.textContent ?? "";
    expect(text).not.toBe("");
  });
  return text;
}

describe("a source's install view", () => {
  it("says by <the signed publisher> in its header and its confirmation, never the manifest's", async () => {
    const host = mount(() => createComponent(SourceInstallView, { result: sourcePlan("Acme"), snapshot }));
    const hero = host.querySelector('[data-part="hero"]');
    expect(hero?.textContent).toContain("by Acme");
    expect(hero?.textContent).not.toContain("Papote");
    press(host, "install-plugin");
    expect(await confirmedBy()).toBe("by Acme");
    expect(dialog()?.textContent).not.toContain("by Papote");
  });

  it("says the publisher is not verified when the source names none, never the manifest's claim", async () => {
    const host = mount(() => createComponent(SourceInstallView, { result: sourcePlan(null), snapshot }));
    const hero = host.querySelector('[data-part="hero"]');
    expect(hero?.querySelector('[data-part="publisher"]')?.textContent).toBe("Publisher not verified: Acme Market names no publisher for this version.");
    expect(hero?.textContent).not.toContain("Papote");
    press(host, "install-plugin");
    expect(await confirmedBy()).toBe("Publisher not verified: Acme Market names no publisher for this version.");
    expect(dialog()?.textContent).not.toContain("by Papote");
  });
});

describe("Update", () => {
  it("confirms with the signed publisher of the version offered", async () => {
    fake.offer = { plugin: "acme", installed: "1.0.0", offered: "1.1.0", source: "market", security: false, change: "minor", activeYanked: false, automatic: false } satisfies UpdateOffer;
    fake.plan = sourcePlan("Acme", "update");
    const host = mount(() => createComponent(UpdateAction, { plugin: "acme", name: "Acme", workspace: { slug: "w", name: "W" } }));
    press(host, "update-plugin");
    expect(await confirmedBy()).toBe("by Acme");
    expect(dialog()?.textContent).not.toContain("by Papote");
  });
});

describe("an add-plugin card's install", () => {
  it("confirms with the signed publisher, which it showed nowhere before", async () => {
    fake.plan = sourcePlan("Acme");
    let start: (() => void) | undefined;
    mount(() => {
      const card = createCardInstall({
        plugin: () => "acme", name: () => "Acme", install: () => ({ source: "market", sourceName: "Acme Market" }), workspace: () => "w",
        workspaceName: () => "W", installed: () => false, send: () => Promise.resolve(),
      });
      start = card.start;
      return card.view();
    });
    start?.();
    expect(await confirmedBy()).toBe("by Acme");
    expect(dialog()?.textContent).not.toContain("by Papote");
  });
});

describe("a file's install view", () => {
  it("says the package's publisher is its own claim, not verified", () => {
    const result: PluginInstallPlanResult = { planId: "p2", expiresAt: 0, expiresInMs: 600_000, plan: plan("new"), details, logo: null, origin: { kind: "file", path: "C:/x/acme" } };
    const host = mount(() => createComponent(InstallView, { result, path: "C:/x/acme", picked: "folder", readAt: Date.now(), snapshot }));
    expect(host.querySelector('[data-part="publisher"]')?.textContent).toBe("says it is by Papote · not verified");
    expect(host.textContent).not.toMatch(/(^|[^ ])by Papote/);
  });
});

describe("the header while a source's package downloads", () => {
  const page = (from: string) =>
    mount(() => createComponent(SourceInstallPage, { from: { source: from, plugin: "acme" }, snapshot }));
  const hero = (host: ParentNode) => host.querySelector('[data-part="hero"]');

  it("shows the listing's publisher and mark for that source's own card", async () => {
    fake.listing = [listed({})];
    const host = page("papote");
    await vi.waitFor(() => { expect(hero(host)?.textContent).toContain("by Acme Inc"); });
    expect(hero(host)?.querySelector('[data-part="reviewed"]')).not.toBeNull();
  });

  it("shows neither from another source's card: the offer's own review only", async () => {
    fake.listing = [listed({ offers: [{ source: "mirror", version: "0.9.0", compatible: true }] })];
    const host = page("mirror");
    await vi.waitFor(() => { expect(hero(host)?.textContent).toContain("0.9.0"); });
    expect(hero(host)?.textContent).not.toContain("Acme Inc");
    expect(hero(host)?.querySelector('[data-part="reviewed"]')).toBeNull();
    dispose?.();
    fake.listing = [listed({ reviewed: false, offers: [{ source: "mirror", version: "0.9.0", compatible: true, reviewed: true }] })];
    const again = page("mirror");
    await vi.waitFor(() => { expect(hero(again)?.querySelector('[data-part="reviewed"]')).not.toBeNull(); });
    expect(hero(again)?.textContent).not.toContain("Acme Inc");
  });
});

describe("the \"Reviewed by Papote\" mark of a source's install", () => {
  const mark = (root: ParentNode | null | undefined) => root?.querySelector('[data-part="reviewed"]') ?? null;
  /** Each way to the shared confirmation, opened on a plan whose source says `reviewed`; answers the view's header if it has one. */
  const ways: { name: string; open: (reviewed: boolean) => Element | null }[] = [
    {
      name: "a source's install view",
      open: (reviewed) => {
        const host = mount(() => createComponent(SourceInstallView, { result: sourcePlan("Acme", "new", reviewed), snapshot }));
        press(host, "install-plugin");
        return host.querySelector('[data-part="hero"]');
      },
    },
    {
      name: "Update",
      open: (reviewed) => {
        fake.offer = { plugin: "acme", installed: "1.0.0", offered: "1.1.0", source: "market", security: false, change: "minor", activeYanked: false, automatic: false } satisfies UpdateOffer;
        fake.plan = sourcePlan("Acme", "update", reviewed);
        press(mount(() => createComponent(UpdateAction, { plugin: "acme", name: "Acme", workspace: { slug: "w", name: "W" } })), "update-plugin");
        return null;
      },
    },
    {
      name: "an add-plugin card",
      open: (reviewed) => {
        fake.plan = sourcePlan("Acme", "new", reviewed);
        let start: (() => void) | undefined;
        mount(() => {
          const card = createCardInstall({
            plugin: () => "acme", name: () => "Acme", install: () => ({ source: "market", sourceName: "Acme Market" }), workspace: () => "w",
            workspaceName: () => "W", installed: () => false, send: () => Promise.resolve(),
          });
          start = card.start;
          return card.view();
        });
        start?.();
        return null;
      },
    },
  ];
  afterEach(async () => {
    fake.listing = [];
    await loadRemote();
  });

  for (const way of ways) {
    it(`${way.name}: the confirmation carries it when the plan's source says reviewed`, async () => {
      const hero = way.open(true);
      // The mark sits on the publisher's line.
      expect(await confirmedBy()).toBe("by AcmeReviewed by Papote");
      expect(mark(dialog())).not.toBeNull();
      if (hero !== null) expect(mark(hero)).not.toBeNull();
    });

    it(`${way.name}: neither header nor confirmation carries it when the listing says reviewed but the plan does not`, async () => {
      // The same source's listing reviews 1.0.0; 1.1.0 was planned, which its signed record does not.
      fake.listing = [listed({ source: "market", reviewed: true })];
      await loadRemote();
      expect(remoteOf("acme")).toMatchObject({ source: "market", reviewed: true });
      const hero = way.open(false);
      expect(await confirmedBy()).toBe("by Acme");
      expect(mark(dialog())).toBeNull();
      if (hero !== null) expect(mark(hero)).toBeNull();
    });
  }
});
