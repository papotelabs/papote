// The sources' listing laid over the Marketplace's cards: one card per id, what a found card gains
// by where its copy came from, the source filter (saved and not-saved groups, an option off while
// its source has a problem), Recently updated, the count line's groups, the notices and the empty
// line's sources; and the install view's address.

import type { PluginOrigin } from "@bindings/PluginOrigin";
import type { RemotePlugin } from "@bindings/RemotePlugin";
import { describe, expect, it } from "vitest";
import { filterItems, indexItems, withRemote, type MarketFilter, type MarketItem } from "../src/state/marketplace";
import {
  FILE_GROUP,
  LOCAL_GROUP,
  foundFacts,
  groupCounts,
  groupName,
  groupOf,
  problemSources,
  searchedSources,
  sourceChoices,
  validSource,
} from "../src/state/marketRemote";
import { parseRoute, settingsRouteHref, sourceInstallHref } from "../src/state/routes";
import { source } from "./sourceFixtures";

function remote(id: string, over: Partial<RemotePlugin> = {}): RemotePlugin {
  return {
    id, version: "1.0.0", published: null, security: false, papote: null, compatible: true, source: "papote", offers: [],
    hasLogo: false, stale: false, localCopy: false, installed: null, name: id, description: null, category: null, publisher: null,
    keywords: [], ...over,
  };
}

const fromSource = (id: string): PluginOrigin => ({ kind: "installed", origin: { kind: "source", id, keyFingerprint: "4f9a" }, installedAt: 1, previous: null });
const fromFile: PluginOrigin = { kind: "installed", origin: { kind: "file", path: "C:\\x\\focus.zip" }, installedAt: 1, previous: null };
const local: PluginOrigin = { kind: "local", shadows: null };

function found(id: string, origin: PluginOrigin, over: Partial<MarketItem> = {}): MarketItem {
  return {
    id, name: id, description: "", version: "1.0.0", category: null, publisher: null, logo: null, keywords: [], source: groupOf(origin),
    kind: "found", remote: null, origin, added: false, state: "idle", error: null, refused: false, requiredBy: [], unusable: [], tab: null, ...over,
  };
}

const ALL: MarketFilter = { query: "", category: null, source: "all", sort: "relevance" };

describe("withRemote", () => {
  it("keeps one card per id: a found plugin's own, a listed one's new, in id order", () => {
    const cards = withRemote([found("git", local)], [remote("git"), remote("acme-jira", { source: "acme", name: "Jira for Acme", category: " Connectors " })]);
    expect(cards.map((c) => [c.id, c.kind])).toEqual([["acme-jira", "remote"], ["git", "found"]]);
    expect(cards[0]).toMatchObject({ name: "Jira for Acme", category: "Connectors", source: "acme", added: false, logo: null });
    expect(cards[1]?.source).toBe(LOCAL_GROUP);
  });

  it("names a listed plugin by its id when its card has no name", () => {
    expect(withRemote([], [remote("x", { name: null })])[0]?.name).toBe("x");
  });
});

describe("foundFacts", () => {
  it("installed from a source that lists it: its card, the others as Also in, its update", () => {
    const r = remote("git", { source: "papote", offers: [{ source: "acme", version: "2.4.0", compatible: true }], installed: { version: "2.4.1", origin: { kind: "source", id: "papote", keyFingerprint: "4f9a" }, update: "2.5.0", publisher: null } });
    const f = foundFacts(fromSource("papote"), r, "2.4.1");
    expect(f.also.map((o) => o.source)).toEqual(["acme"]);
    expect(f.update).toBe("2.5.0");
    expect(f.availableFrom).toBeNull();
  });

  it("installed from a source that no longer lists it: the winner is only Also in, never an update", () => {
    const r = remote("git", { source: "papote", installed: { version: "1.0.0", origin: { kind: "source", id: "acme", keyFingerprint: "x" }, update: "9.9.9", publisher: null } });
    const f = foundFacts(fromSource("acme"), r, "1.0.0");
    expect(f.also.map((o) => o.source)).toEqual(["papote"]);
    expect(f.update).toBeNull();
  });

  it("installed from a file: Also available from the winner, no Also in, no update (row 202 D4)", () => {
    const f = foundFacts(fromFile, remote("focus", { version: "1.1.0", offers: [{ source: "acme", version: "1.0.0", compatible: true }] }), "1.0.0");
    expect(f.availableFrom).toEqual({ source: "papote", version: "1.1.0", compatible: true });
    expect(f.also).toEqual([]);
    expect(f.update).toBeNull();
  });

  it("a local copy: every offer is Also in", () => {
    const f = foundFacts(local, remote("git", { localCopy: true, offers: [{ source: "acme", version: "1.0.0", compatible: false }] }), "1.0.0");
    expect(f.also.map((o) => o.source)).toEqual(["papote", "acme"]);
  });

  it("a stale source's own listing is stale, and offers nothing new", () => {
    const f = foundFacts(fromSource("opr"), remote("chef", { source: "opr", stale: true, installed: { version: "0.5.0", origin: { kind: "source", id: "opr", keyFingerprint: "x" }, update: null, publisher: null } }), "0.5.0");
    expect(f.stale).toBe(true);
    expect(f.also).toEqual([]);
  });
});

describe("filtering and sorting", () => {
  const cards = withRemote(
    [found("git", fromSource("papote")), found("focus", fromFile), found("weather", local)],
    [
      remote("git", { published: 100, offers: [{ source: "acme", version: "2.0.0", compatible: true }], installed: { version: "1.0.0", origin: { kind: "source", id: "papote", keyFingerprint: "x" }, update: null, publisher: null } }),
      remote("focus", { published: null }),
      remote("jira", { source: "acme", published: 300 }),
      remote("github", { published: 200 }),
    ],
  );
  const ids = (f: Partial<MarketFilter>) => filterItems(indexItems(cards), { ...ALL, ...f }).map((i) => i.id);

  it("a source filter keeps its own cards and those it also offers", () => {
    expect(ids({ source: "acme" }).sort()).toEqual(["git", "jira"]);
    expect(ids({ source: "papote" }).sort()).toEqual(["focus", "git", "github"]);
    expect(ids({ source: LOCAL_GROUP })).toEqual(["weather"]);
    expect(ids({ source: FILE_GROUP })).toEqual(["focus"]);
  });

  it("Recently updated puts the newest first and the undated last, by name", () => {
    expect(ids({ sort: "recent" })).toEqual(["jira", "github", "git", "focus", "weather"]);
  });

  it("the count line's groups follow the sources' priority, then local folders and files", () => {
    const sources = [source("acme", { name: "Acme internal" }), source("papote", { name: "Papote catalogue" })];
    expect(groupCounts(cards, sources)).toEqual([
      { group: "acme", count: 1 },
      { group: "papote", count: 2 },
      { group: LOCAL_GROUP, count: 1 },
      { group: FILE_GROUP, count: 1 },
    ]);
    expect(groupName("acme", sources)).toBe("Acme internal");
    expect(groupName(LOCAL_GROUP, sources)).toBe("local folders");
    expect(groupName("gone", sources)).toBe("gone");
  });
});

describe("the source filter's options", () => {
  const sources = [
    source("acme", { name: "Acme internal" }),
    source("opr", { name: "Open Plugin Registry", state: "unreachable" }),
    source("oct", { name: "October export", kind: "offline-export", enabled: false, state: "off" }),
    source("papote", { name: "Papote catalogue", kind: "papote-catalogue", builtIn: true, state: "not-configured" }),
    source("mine", { name: "My plugins", kind: "local-folder", derived: true }),
  ];

  it("lists the saved sources, off with why when they list nothing new, then the groups without a source", () => {
    const choices = sourceChoices(sources);
    expect(choices.map((c) => [c.value, c.label, c.disabled === true, c.group ?? null])).toEqual([
      ["all", "All sources", false, null],
      ["acme", "Acme internal", false, "Saved sources"],
      ["opr", "Open Plugin Registry (unreachable)", true, "Saved sources"],
      ["oct", "October export (off)", true, "Saved sources"],
      ["papote", "Papote catalogue (not configured)", true, "Saved sources"],
      ["local", "Local folders", false, "Not saved: where a plugin came from"],
      ["file", "From a file", false, "Not saved: where a plugin came from"],
    ]);
  });

  it("falls back to All when the source picked can no longer be", () => {
    const choices = sourceChoices(sources);
    expect(validSource("acme", choices)).toBe("acme");
    expect(validSource("opr", choices)).toBe("all");
    expect(validSource("removed", choices)).toBe("all");
  });

  it("raises a notice for each enabled source with a problem, and says which were not searched", () => {
    const more = [...sources, source("bad", { state: "untrusted" }), source("old", { state: "expired" })];
    expect(problemSources(more).map((s) => s.id)).toEqual(["opr", "bad", "old"]);
    expect(searchedSources(more)).toEqual({
      searched: ["Acme internal"],
      skipped: [
        { name: "Open Plugin Registry", why: "unreachable" },
        { name: "October export", why: "off" },
        { name: "bad", why: "untrusted" },
        { name: "old", why: "expired" },
      ],
    });
  });
});

describe("the install view of a source's plugin", () => {
  it("reads and writes /settings/plugins/marketplace/install/<source>/<plugin>", () => {
    expect(parseRoute("/settings/plugins/marketplace/install/acme/acme-jira")).toEqual({
      name: "settings", category: "plugins", page: "marketplace", plugin: null, install: true, from: { source: "acme", plugin: "acme-jira" },
    });
    expect(sourceInstallHref({ source: "acme", plugin: "acme-jira" }, "dev")).toBe("/settings/plugins/marketplace/install/acme/acme-jira?ws=dev");
    expect(settingsRouteHref({ category: "plugins", page: "marketplace", plugin: null, install: true, from: { source: "acme", plugin: "x" } }, "papote/general", "ops"))
      .toBe("/settings/plugins/marketplace/install/acme/x?ws=ops");
  });

  it("refuses `file` as a source, a source that is not an id, and a segment more", () => {
    expect(parseRoute("/settings/plugins/marketplace/install/file/x").name).toBe("not-found");
    expect(parseRoute("/settings/plugins/marketplace/install/Acme%20Inc/x").name).toBe("not-found");
    expect(parseRoute("/settings/plugins/marketplace/install/acme/x/y").name).toBe("not-found");
  });

  it("leads the earlier address to it, and nowhere when it was not one", () => {
    expect(parseRoute("/settings/marketplace/install/acme/acme-jira")).toEqual({ name: "redirect", to: "/settings/plugins/marketplace/install/acme/acme-jira", keep: true });
    expect(parseRoute("/settings/marketplace/install/file/x").name).toBe("not-found");
  });
});
