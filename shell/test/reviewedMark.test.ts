// @vitest-environment jsdom
// The "Reviewed by Papote" mark and the publisher line, drawn: on a Marketplace card's head, in
// the install view's header and in its confirmation; shown only when the listing says `reviewed`.

import type { InstallPlan } from "@bindings/InstallPlan";
import type { PlanSource } from "@bindings/PlanSource";
import type { RemotePlugin } from "@bindings/RemotePlugin";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

/** What `plugin.remoteList` answers, set by each test. */
const listing = vi.hoisted(() => ({ plugins: [] as unknown[] }));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request: () => Promise.resolve({ plugins: listing.plugins }) });
  return real;
});

import { foundFacts, listedFacts, type RemoteFacts } from "../src/state/marketRemote";
import { listedItem, withRemote, type MarketItem } from "../src/state/marketplace";
import { loadRemote, reviewedOf } from "../src/state/remotePlugins";
import { InstallConfirmDialog, type InstallConfirm } from "../src/ui/settings/InstallConfirmDialog";
import { MarketplaceCard } from "../src/ui/settings/MarketplaceCard";
import { CardHead } from "../src/ui/settings/MarketplaceCardHead";
import { MarketplaceRemoteCard } from "../src/ui/settings/MarketplaceRemoteCard";
import { SourceHero } from "../src/ui/settings/SourceInstallParts";

const remote = (over: Partial<RemotePlugin> = {}): RemotePlugin => ({
  id: "acme",
  version: "1.0.0",
  published: null,
  security: false,
  papote: null,
  compatible: true,
  source: "papote",
  offers: [],
  hasLogo: false,
  stale: false,
  localCopy: false,
  installed: null,
  name: "Acme",
  description: "d",
  category: null,
  publisher: "Acme Inc",
  keywords: [],
  ...over,
});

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
});

function mount(draw: () => JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw, host);
  return host;
}

const mark = (host: ParentNode) => host.querySelector('[data-part="reviewed"]');

describe("the reviewed flag of the listing", () => {
  it("is read into a card's facts and defaults to false", () => {
    expect(listedFacts(remote({ reviewed: true })).reviewed).toBe(true);
    expect(listedFacts(remote()).reviewed).toBe(false);
    expect(foundFacts(undefined, remote({ reviewed: true })).reviewed).toBe(true);
  });

  it("reaches a found and a listed card", () => {
    const item = listedItem(remote({ reviewed: true }));
    expect(item.remote?.reviewed).toBe(true);
    expect(item.publisher).toBe("Acme Inc");
    const merged = withRemote([{ ...item, kind: "found", remote: null }], [remote({ reviewed: true })]);
    expect(merged[0]?.remote?.reviewed).toBe(true);
  });

  it("is asked of the source that lists the plugin only", async () => {
    listing.plugins = [remote({ reviewed: true })];
    await loadRemote();
    expect(reviewedOf("acme", "papote")).toBe(true);
    expect(reviewedOf("acme", "other")).toBe(false);
    expect(reviewedOf("nobody", "papote")).toBe(false);
    listing.plugins = [remote()];
    await loadRemote();
    expect(reviewedOf("acme", "papote")).toBe(false);
  });
});

describe("a Marketplace card's head", () => {
  const head = (reviewed: boolean | undefined, publisher: string | null) =>
    mount(() =>
      createComponent(CardHead, { plugin: "acme", name: "Acme", publisher, href: "/x", action: "open", logo: null, icon: null, mark: null, reviewed, children: "badge" }),
    );

  it("shows the publisher and the mark when reviewed", () => {
    const host = head(true, "Acme Inc");
    expect(host.textContent).toContain("by Acme Inc");
    const m = mark(host);
    expect(m?.textContent).toContain("Reviewed by Papote");
    expect(m?.querySelector("strong")?.getAttribute("title")).toContain("read this plugin's code");
  });

  it("shows no mark when not reviewed", () => {
    const host = head(false, "Acme Inc");
    expect(host.textContent).toContain("by Acme Inc");
    expect(mark(host)).toBeNull();
    dispose?.();
    expect(mark(head(undefined, null))).toBeNull();
  });
});

describe("a whole Marketplace card", () => {
  const props = (reviewed: boolean) => ({ item: listedItem(remote({ reviewed })), workspace: "w", workspaceName: "W", query: null });
  const factsOf = (item: MarketItem): RemoteFacts => {
    if (item.remote === null) throw new Error("a listed item has its remote facts");
    return item.remote;
  };

  it("carries the mark on a card only a source lists, when reviewed", () => {
    const remoteCard = (reviewed: boolean) => {
      const p = props(reviewed);
      return mount(() => createComponent(MarketplaceRemoteCard, { ...p, remote: factsOf(p.item) }));
    };
    expect(mark(remoteCard(true))).not.toBeNull();
    dispose?.();
    expect(mark(remoteCard(false))).toBeNull();
  });

  it("carries the mark on a found card whose listing says reviewed", () => {
    const foundCard = (reviewed: boolean) => {
      const p = props(reviewed);
      return mount(() => createComponent(MarketplaceCard, { ...p, item: { ...p.item, kind: "found" as const }, nameOf: (id: string) => id }));
    };
    expect(mark(foundCard(true))).not.toBeNull();
    dispose?.();
    expect(mark(foundCard(false))).toBeNull();
  });
});

describe("the install view's header", () => {
  const hero = (reviewed: boolean) =>
    mount(() =>
      createComponent(SourceHero, {
        facts: { plugin: "acme", name: "Acme", publisher: "Acme Inc", category: null, version: "1.0.0", license: null, api: null, published: null, description: null, logo: null, reviewed },
        source: "papote",
        checked: true,
        switching: false,
        children: "go",
      }),
    );

  it("shows by <publisher> and the mark when reviewed", () => {
    const host = hero(true);
    expect(host.textContent).toContain("by Acme Inc");
    expect(mark(host)).not.toBeNull();
  });

  it("shows no mark when not reviewed", () => {
    expect(mark(hero(false))).toBeNull();
  });
});

describe("the install confirmation", () => {
  const source = { id: "papote", name: "Papote", keyFingerprint: "aa".repeat(32), badge: "Papote" } as unknown as PlanSource;
  const plan = { plugin: "acme", name: "Acme", version: "1.0.0", kind: "new", replaces: null, problems: [], shadowedByLocal: false, permissions: {} } as unknown as InstallPlan;
  const dialog = (extra: Partial<InstallConfirm>) => {
    const confirm = {
      planId: "p1",
      plan,
      from: { kind: "source", source, replacesOrigin: null },
      permissions: { files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: [], embed: [], secrets: [], host: [] },
      workspace: { slug: "w", name: "W" },
      ...extra,
    } as unknown as InstallConfirm;
    return mount(() => createComponent(InstallConfirmDialog, { confirm, onDone: () => undefined, onExpired: () => undefined, onClose: () => undefined }));
  };

  it("says by <publisher> and carries the mark when reviewed", () => {
    const host = dialog({ publisher: "Acme Inc", reviewed: true });
    const line = host.querySelector('[data-part="publisher"]');
    expect(line?.textContent).toContain("by Acme Inc");
    expect(mark(host)).not.toBeNull();
  });

  it("shows the publisher alone when not reviewed, and nothing when there is neither", () => {
    const host = dialog({ publisher: "Acme Inc", reviewed: false });
    expect(host.querySelector('[data-part="publisher"]')?.textContent).toContain("by Acme Inc");
    expect(mark(host)).toBeNull();
    dispose?.();
    expect(dialog({}).querySelector('[data-part="publisher"]')).toBeNull();
  });

  it("says, over a copy already added, that one from another place stops there until added again", () => {
    const text = dialog({ plan: { ...plan, kind: "reinstall" } }).textContent;
    expect(text).toContain("Where it is added, it restarts with this version; anything it asks for beyond the grant there is asked next.");
    expect(text).toContain("If it comes from another folder, file or source than the copy you added, it stops there until you remove it and add it again.");
  });
});
