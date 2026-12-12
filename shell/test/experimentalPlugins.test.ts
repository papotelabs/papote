// Settings › Experimental's "Experimental plugins": the wire reads the newer flag (absent from an
// older server reads as off), and the Marketplace lists a plugin its manifest marks experimental
// only while the flag is on, unless it is added to the workspace.

import { describe, expect, it } from "vitest";
import { EXPERIMENTAL_FLAGS, experimentalFlagsOf } from "../src/api/experimentalWire";
import { changedFlags } from "../src/state/experimental";
import type { RemotePlugin } from "@bindings/RemotePlugin";
import { withoutExperimental, withRemote, type MarketItem } from "../src/state/marketplace";

const item = (id: string, over: Partial<MarketItem> = {}): MarketItem => ({
  id,
  name: id,
  description: "",
  version: "0.1.0",
  category: null,
  publisher: null,
  logo: null,
  keywords: [],
  source: "local",
  kind: "found",
  remote: null,
  added: false,
  state: "idle",
  error: null,
  refused: false,
  requiredBy: [],
  unusable: [],
  tab: null,
  ...over,
});

describe("the experimentalPlugins flag", () => {
  it("is listed and read, absent reading as off, a wrong type refusing the whole object", () => {
    expect(EXPERIMENTAL_FLAGS).toContain("experimentalPlugins");
    expect(experimentalFlagsOf({ remoteMarketplace: false, updates: false, experimentalPlugins: true })).toEqual({
      remoteMarketplace: false,
      updates: false,
      experimentalPlugins: true,
    });
    expect(experimentalFlagsOf({ remoteMarketplace: false, updates: false })).toEqual({ remoteMarketplace: false, updates: false });
    expect(experimentalFlagsOf({ remoteMarketplace: false, updates: false, experimentalPlugins: "yes" })).toBeNull();
  });

  it("does not count absent and off as a change", () => {
    const off = { remoteMarketplace: false, updates: false };
    expect(changedFlags(off, { ...off, experimentalPlugins: false })).toEqual([]);
    expect(changedFlags(off, { ...off, experimentalPlugins: true })).toEqual(["experimentalPlugins"]);
  });
});

describe("the Marketplace's experimental plugins", () => {
  const items = [item("files"), item("browser", { experimental: true }), item("lab", { experimental: true, added: true })];

  it("hides them while the flag is off, but never one added to the workspace", () => {
    expect(withoutExperimental(items, false).map((i) => i.id)).toEqual(["files", "lab"]);
  });

  it("lists them all while it is on", () => {
    expect(withoutExperimental(items, true).map((i) => i.id)).toEqual(["files", "browser", "lab"]);
  });

  it("drops a plugin only a source lists and marks experimental while the flag is off, keeps it while on", () => {
    const listed = (id: string, experimental?: boolean): RemotePlugin => ({
      id, version: "1.0.0", published: null, security: false, papote: null, compatible: true, source: "main", offers: [],
      hasLogo: false, stale: false, localCopy: false, installed: null, name: id, description: null, category: null,
      publisher: null, keywords: [], ...(experimental === undefined ? {} : { experimental }),
    });
    const all = withRemote([], [listed("lab-remote", true), listed("plain-remote")]);
    expect(withoutExperimental(all, false).map((i) => i.id)).toEqual(["plain-remote"]);
    const on = withoutExperimental(all, true);
    expect(on.map((i) => i.id)).toEqual(["lab-remote", "plain-remote"]);
    expect(on.find((i) => i.id === "lab-remote")?.experimental).toBe(true);
    expect(on.find((i) => i.id === "plain-remote")?.experimental).toBe(false);
  });
});
