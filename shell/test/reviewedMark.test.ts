// @vitest-environment jsdom
// The "Reviewed by Papote" mark and the signed publisher, drawn: on a Marketplace card's head, in
// the install view's header and in its confirmation. A found copy carries the mark only when it is
// the very version its own source signed and Papote reviewed; the catalogue's offer beside any other
// copy keeps its own mark, on its own line.

import type { InstallPlan } from "@bindings/InstallPlan";
import type { PlanSource } from "@bindings/PlanSource";
import type { PluginOrigin } from "@bindings/PluginOrigin";
import type { RemoteInstalled } from "@bindings/RemoteInstalled";
import type { RemotePlugin } from "@bindings/RemotePlugin";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it } from "vitest";

import { foundFacts, groupOf, listedFacts, signedCopy } from "../src/state/marketRemote";
import { listedItem, withRemote, type MarketItem } from "../src/state/marketplace";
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

const fromSource = (id: string): PluginOrigin => ({ kind: "installed", origin: { kind: "source", id, keyFingerprint: "k" }, installedAt: 0, previous: null });
const fromFile: PluginOrigin = { kind: "installed", origin: { kind: "file", path: "C:/x/acme.zip" }, installedAt: 0, previous: null };
const recovered: PluginOrigin = { kind: "installed", origin: { kind: "recovered" }, installedAt: 0, previous: null };
const local: PluginOrigin = { kind: "local", shadows: null };
const hiding: PluginOrigin = { kind: "local", shadows: { version: "1.0.0", origin: { kind: "source", id: "papote", keyFingerprint: "k" } } };
/** What is installed, from source `id`: reviewed there and signed by "Acme Inc" unless said. */
const installedFrom = (id: string, version: string, over: Partial<RemoteInstalled> = {}): RemoteInstalled => ({
  version, origin: { kind: "source", id, keyFingerprint: "k" }, update: null, publisher: "Acme Inc", reviewed: true, ...over,
});
const unsignedInstall = (kind: "file" | "recovered"): RemoteInstalled => ({
  version: "1.0.0", origin: kind === "file" ? { kind: "file", path: "C:/x/acme.zip" } : { kind: "recovered" }, update: null, publisher: null,
});
/** A copy this Papote found, whose manifest claims to be by "Papote". */
const found = (origin: PluginOrigin, version = "1.0.0"): MarketItem => ({
  ...listedItem(remote()), kind: "found", remote: null, origin, version, publisher: "Papote", source: groupOf(origin),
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

const OFFER_LINES = '[data-part="also-in"], [data-part="available-from"]';
/** A mark on the copy itself (its head), not on an offer's line. */
const mark = (host: ParentNode) => [...host.querySelectorAll('[data-part="reviewed"]')].find((m) => m.closest(OFFER_LINES) === null) ?? null;
/** A mark on an offer's line. */
const offerMark = (host: ParentNode) => host.querySelector(`:is(${OFFER_LINES}) [data-part="reviewed"]`);

const foundCard = (item: MarketItem) =>
  mount(() => createComponent(MarketplaceCard, { item, workspace: "w", workspaceName: "W", query: null, nameOf: (id: string) => id }));

describe("the reviewed flag of the listing", () => {
  it("is read into a listed card's facts and defaults to false", () => {
    expect(listedFacts(remote({ reviewed: true })).reviewed).toBe(true);
    expect(listedFacts(remote()).reviewed).toBe(false);
    const item = listedItem(remote({ reviewed: true }));
    expect(item.remote?.reviewed).toBe(true);
    expect(item.publisher).toBe("Acme Inc");
  });

  it("is never a found copy's for an unknown origin: that is a local folder", () => {
    expect(foundFacts(undefined, remote({ reviewed: true }), "1.0.0").reviewed).toBe(false);
  });
});

/** Found copies that are not the version Papote reviewed, though the catalogue lists one that is. */
const notReviewed: { name: string; origin: PluginOrigin; r: RemotePlugin; version: string; offer: boolean }[] = [
  { name: "a local folder's copy", origin: local, r: remote({ reviewed: true }), version: "1.0.0", offer: true },
  {
    name: "a local folder's copy hiding an installed reviewed one",
    origin: hiding,
    r: remote({ reviewed: true, localCopy: true, installed: installedFrom("papote", "1.0.0") }),
    version: "1.0.0",
    offer: true,
  },
  { name: "a copy from a file", origin: fromFile, r: remote({ reviewed: true, installed: unsignedInstall("file") }), version: "1.0.0", offer: true },
  { name: "a recovered copy", origin: recovered, r: remote({ reviewed: true, installed: unsignedInstall("recovered") }), version: "1.0.0", offer: true },
  {
    name: "its own source's copy at another version",
    origin: fromSource("papote"),
    r: remote({ reviewed: true, installed: installedFrom("papote", "1.0.0") }),
    version: "0.9.0",
    offer: false,
  },
  {
    name: "a copy from another source",
    origin: fromSource("mirror"),
    r: remote({ reviewed: true, installed: installedFrom("papote", "1.0.0") }),
    version: "1.0.0",
    offer: true,
  },
];

describe("a found copy", () => {
  for (const c of notReviewed) {
    it(`${c.name}: no mark, the manifest's publisher, the catalogue's offer keeps its mark`, () => {
      expect(signedCopy(c.origin, c.r, c.version)).toBeNull();
      const facts = foundFacts(c.origin, c.r, c.version);
      expect(facts.reviewed).toBe(false);
      expect(facts.signedPublisher).toBeNull();
      const item = withRemote([found(c.origin, c.version)], [c.r])[0];
      if (item === undefined) throw new Error("the card is kept");
      expect(item.remote?.reviewed).toBe(false);
      const host = foundCard(item);
      expect(mark(host)).toBeNull();
      expect(host.textContent).toMatch(/(?<!Reviewed )by Papote/);
      expect(offerMark(host) !== null).toBe(c.offer);
    });
  }

  it("its own source's reviewed version: the mark and the signed publisher, not the manifest's", () => {
    const r = remote({ reviewed: true, installed: installedFrom("papote", "1.0.0") });
    expect(signedCopy(fromSource("papote"), r, "1.0.0")).toBe(r.installed);
    const facts = foundFacts(fromSource("papote"), r, "1.0.0");
    expect(facts).toMatchObject({ reviewed: true, signedPublisher: "Acme Inc" });
    const item = withRemote([found(fromSource("papote"))], [r])[0];
    if (item === undefined) throw new Error("the card is kept");
    const host = foundCard(item);
    expect(mark(host)).not.toBeNull();
    expect(host.textContent).toContain("by Acme Inc");
    // "Reviewed by Papote" is the mark's own words, not a publisher.
    expect(host.textContent).not.toMatch(/(?<!Reviewed )by Papote/);
  });

  it("keeps the mark while its source lists a newer update", () => {
    const r = remote({ version: "1.1.0", reviewed: true, installed: installedFrom("papote", "1.0.0", { update: "1.1.0" }) });
    expect(foundFacts(fromSource("papote"), r, "1.0.0")).toMatchObject({ reviewed: true, update: "1.1.0", signedPublisher: "Acme Inc" });
    const item = withRemote([found(fromSource("papote"))], [r])[0];
    if (item === undefined) throw new Error("the card is kept");
    expect(mark(foundCard(item))).not.toBeNull();
  });

  it("from a source that reviews nothing: its signed publisher, no mark", () => {
    const r = remote({ source: "acme", installed: installedFrom("acme", "1.0.0", { reviewed: false }) });
    expect(foundFacts(fromSource("acme"), r, "1.0.0")).toMatchObject({ reviewed: false, signedPublisher: "Acme Inc" });
    // A record naming no one, or a blank name: the manifest's, as before.
    const none = remote({ source: "acme", installed: installedFrom("acme", "1.0.0", { reviewed: false, publisher: " " }) });
    expect(foundFacts(fromSource("acme"), none, "1.0.0").signedPublisher).toBeNull();
    const item = withRemote([found(fromSource("acme"))], [r])[0];
    if (item === undefined) throw new Error("the card is kept");
    const host = foundCard(item);
    expect(mark(host)).toBeNull();
    expect(host.textContent).toContain("by Acme Inc");
  });

  it("marks only the reviewed one of several offers, inside the one sentence", () => {
    const r = remote({ reviewed: true, offers: [{ source: "mirror", version: "0.8.0", compatible: true }] });
    const item = withRemote([found(local)], [r])[0];
    if (item === undefined) throw new Error("the card is kept");
    const line = foundCard(item).querySelector('[data-part="also-in"]');
    expect(line?.textContent).toMatch(/^\s*Also in papote 1\.0\.0\s*Reviewed by Papote and mirror 0\.8\.0$/);
    const offers = line?.querySelectorAll('[data-part="offer"]') ?? [];
    expect([...offers].map((o) => [o.getAttribute("data-source"), o.querySelector('[data-part="reviewed"]') !== null])).toEqual([["papote", true], ["mirror", false]]);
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

describe("a card only a source lists", () => {
  it("carries the mark when reviewed", () => {
    const remoteCard = (reviewed: boolean) => {
      const item = listedItem(remote({ reviewed }));
      if (item.remote === null) throw new Error("a listed item has its remote facts");
      const facts = item.remote;
      return mount(() => createComponent(MarketplaceRemoteCard, { item, workspace: "w", workspaceName: "W", query: null, remote: facts }));
    };
    expect(mark(remoteCard(true))).not.toBeNull();
    dispose?.();
    expect(mark(remoteCard(false))).toBeNull();
  });
});

describe("the install view's header", () => {
  const hero = (reviewed: boolean, publisher: string | null = "Acme Inc", checked = true) =>
    mount(() =>
      createComponent(SourceHero, {
        facts: { plugin: "acme", name: "Acme", publisher, category: null, version: "1.0.0", license: null, api: null, published: null, description: null, logo: null, reviewed },
        source: "papote",
        checked,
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

  it("says the publisher is not verified when the checked package's source names none, and nothing while downloading", () => {
    expect(hero(false, null).querySelector('[data-part="publisher"]')?.textContent).toBe("Publisher not verified: papote names no publisher for this version.");
    dispose?.();
    expect(hero(false, null, false).querySelector('[data-part="publisher"]')).toBeNull();
  });
});

describe("the install confirmation", () => {
  const plan = { plugin: "acme", name: "Acme", version: "1.0.0", kind: "new", replaces: null, problems: [], shadowedByLocal: false, permissions: {} } as unknown as InstallPlan;
  const dialog = (over: Partial<PlanSource>) => {
    const source: PlanSource = { id: "papote", name: "Papote", keyFingerprint: "aa".repeat(32), badge: "Papote", publisher: null, reviewed: false, ...over };
    const confirm: InstallConfirm = {
      planId: "p1",
      plan,
      from: { kind: "source", source, replacesOrigin: null },
      permissions: { files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: [], embed: [], secrets: [], host: [] },
      workspace: { slug: "w", name: "W" },
    };
    return mount(() => createComponent(InstallConfirmDialog, { confirm, onDone: () => undefined, onExpired: () => undefined, onClose: () => undefined }));
  };

  it("says by <signed publisher> and carries the mark when the source says reviewed", () => {
    const host = dialog({ publisher: "Acme Inc", reviewed: true });
    expect(host.querySelector('[data-part="publisher"]')?.textContent).toContain("by Acme Inc");
    expect(mark(host)).not.toBeNull();
  });

  it("shows the publisher alone when not reviewed, and says not verified when the source names none", () => {
    const host = dialog({ publisher: "Acme Inc" });
    expect(host.querySelector('[data-part="publisher"]')?.textContent).toBe("by Acme Inc");
    expect(mark(host)).toBeNull();
    dispose?.();
    expect(dialog({}).querySelector('[data-part="publisher"]')?.textContent).toBe("Publisher not verified: Papote names no publisher for this version.");
    dispose?.();
    expect(dialog({ publisher: "  " }).querySelector('[data-part="publisher"]')?.textContent).toBe("Publisher not verified: Papote names no publisher for this version.");
  });
});
