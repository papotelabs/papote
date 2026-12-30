// @vitest-environment jsdom
// A store page's "by <publisher>" and "Reviewed by Papote" (StorePublisher): the signed publisher
// and the mark only for the very version its own source signed; the manifest's link dropped when
// the signed name is another.

import type { PluginOrigin } from "@bindings/PluginOrigin";
import type { RemoteInstalled } from "@bindings/RemoteInstalled";
import type { RemotePlugin } from "@bindings/RemotePlugin";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";

import { foundFacts } from "../src/state/marketRemote";
import { shownPublisher } from "../src/state/storePage";
import { StorePublisher } from "../src/ui/settings/StorePublisher";

const remote = (over: Partial<RemotePlugin> = {}): RemotePlugin => ({
  id: "acme", version: "1.0.0", published: null, security: false, papote: null, compatible: true, source: "papote", offers: [],
  hasLogo: false, stale: false, localCopy: false, installed: null, name: "Acme", description: "d", category: null, publisher: "Acme Inc",
  keywords: [], reviewed: true, ...over,
});
const fromSource = (id: string): PluginOrigin => ({ kind: "installed", origin: { kind: "source", id, keyFingerprint: "k" }, installedAt: 0, previous: null });
const installedFrom = (id: string, version: string, over: Partial<RemoteInstalled> = {}): RemoteInstalled => ({
  version, origin: { kind: "source", id, keyFingerprint: "k" }, update: null, publisher: "Acme Inc", reviewed: true, ...over,
});
/** The manifest's claim: Papote, with its address. */
const manifest = { name: "Papote", url: "https://papote.dev" };

let dispose: (() => void) | undefined;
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
const page = (origin: PluginOrigin | undefined, r: RemotePlugin, version: string, publisher: { name: string; url?: string } | null = manifest) => {
  const remoteFacts = foundFacts(origin, r, version);
  return mount(() => createComponent(StorePublisher, { publisher: publisher ?? undefined, remote: remoteFacts }));
};
const mark = (host: ParentNode) => host.querySelector('[data-part="reviewed"]');
const link = (host: ParentNode) => host.querySelector('a[data-link="publisher"]');

describe("the publisher a store page shows", () => {
  it("is the signed name, its link kept only when the manifest names the same", () => {
    expect(shownPublisher(manifest, null)).toEqual({ name: "Papote", url: "https://papote.dev/" });
    expect(shownPublisher(manifest, "Acme Inc")).toEqual({ name: "Acme Inc", url: null });
    expect(shownPublisher(manifest, "Papote")).toEqual({ name: "Papote", url: "https://papote.dev/" });
    expect(shownPublisher(undefined, "Acme Inc")).toEqual({ name: "Acme Inc", url: null });
    expect(shownPublisher(undefined, null)).toBeNull();
    expect(shownPublisher({ name: "Papote", url: "javascript:alert(1)" }, null)).toEqual({ name: "Papote", url: null });
  });
});

describe("a store page's header", () => {
  it("its own source's reviewed version: the signed name without the manifest's link, and the mark", () => {
    const host = page(fromSource("papote"), remote({ installed: installedFrom("papote", "1.0.0") }), "1.0.0");
    expect(host.textContent).toContain("by Acme Inc");
    // "Reviewed by Papote" is the mark's own words, not a publisher.
    expect(host.textContent).not.toMatch(/(?<!Reviewed )by Papote/);
    expect(link(host)).toBeNull();
    expect(mark(host)).not.toBeNull();
  });

  it("keeps the mark while a newer update is listed", () => {
    const r = remote({ version: "1.1.0", installed: installedFrom("papote", "1.0.0", { update: "1.1.0" }) });
    expect(mark(page(fromSource("papote"), r, "1.0.0"))).not.toBeNull();
  });

  it("a signed name equal to the manifest's keeps its link", () => {
    const host = page(fromSource("papote"), remote({ installed: installedFrom("papote", "1.0.0", { publisher: "Papote" }) }), "1.0.0");
    expect(link(host)?.textContent).toBe("Papote");
  });

  const others: [string, PluginOrigin | undefined, RemotePlugin, string][] = [
    ["a local folder", { kind: "local", shadows: null }, remote(), "1.0.0"],
    [
      "a local folder hiding an installed reviewed copy",
      { kind: "local", shadows: { version: "1.0.0", origin: { kind: "source", id: "papote", keyFingerprint: "k" } } },
      remote({ localCopy: true, installed: installedFrom("papote", "1.0.0") }),
      "1.0.0",
    ],
    [
      "a file",
      { kind: "installed", origin: { kind: "file", path: "C:/x/acme.zip" }, installedAt: 0, previous: null },
      remote({ installed: { version: "1.0.0", origin: { kind: "file", path: "C:/x/acme.zip" }, update: null, publisher: null } }),
      "1.0.0",
    ],
    ["its own source at another version", fromSource("papote"), remote({ installed: installedFrom("papote", "1.0.0") }), "0.9.0"],
    ["another source", fromSource("mirror"), remote({ installed: installedFrom("papote", "1.0.0") }), "1.0.0"],
  ];
  for (const [name, origin, r, version] of others) {
    it(`${name}: the manifest's name and link, no mark`, () => {
      const host = page(origin, r, version);
      expect(host.textContent).toContain("by Papote");
      expect(host.textContent).not.toContain("Acme Inc");
      expect(link(host)?.getAttribute("href")).toBe("https://papote.dev/");
      expect(mark(host)).toBeNull();
    });
  }

  it("shows nothing when neither the manifest nor a signed record names a publisher", () => {
    const host = page({ kind: "local", shadows: null }, remote(), "1.0.0", null);
    expect(host.textContent).toBe("");
  });
});
