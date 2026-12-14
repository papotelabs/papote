import type { Adds } from "@bindings/Adds";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { WorkspaceEntry } from "@bindings/WorkspaceEntry";
import { describe, expect, it } from "vitest";
import { GRANTS_ANCHOR, lentRows, pluginGrantsHref, untouched, workspacesUsing } from "../src/state/pluginPage";

const NOTHING: PluginPermissions = {
  files: { read: [], write: [], cache: [] },
  programs: { always: [], detect: [] },
  network: [],
  embed: [],
  secrets: [],
  host: [],
};

function entry(slug: string, plugins: string[]): WorkspaceEntry {
  return {
    slug,
    name: slug.toUpperCase(),
    plugins: plugins.map((id) => ({ id, name: id })),
    settings: {} as WorkspaceEntry["settings"],
    folder: null,
    avatar: null,
  };
}

describe("the address of What it may touch", () => {
  it("is the plugin's settings page in the workspace, at the grants' anchor", () => {
    expect(pluginGrantsHref("runner", "dev")).toBe(`/settings/plugins/plugin/runner?ws=dev#${GRANTS_ANCHOR}`);
  });
  it("encodes the id and leaves out an absent workspace", () => {
    expect(pluginGrantsHref("a b", null)).toBe("/settings/plugins/plugin/a%20b#plugin-grants");
  });
});

describe("What it may touch: the kinds it holds none of", () => {
  it("names every kind for an empty grant", () => {
    expect(untouched(NOTHING)).toEqual(["files", "network", "programs", "secrets"]);
  });
  it("leaves out a kind with any entry, a cache root or a detected program counting", () => {
    const p: PluginPermissions = {
      ...NOTHING,
      files: { read: [], write: [], cache: ["${cache}"] },
      programs: { always: [], detect: ["git"] },
    };
    expect(untouched(p)).toEqual(["network", "secrets"]);
  });
  it("is empty when it holds some of each", () => {
    const p: PluginPermissions = {
      ...NOTHING,
      files: { read: ["${workspace}"], write: [], cache: [] },
      programs: { always: ["rg"], detect: [] },
      network: ["api.github.com"],
      secrets: [{ id: "token", label: "Token", description: "" }],
    };
    expect(untouched(p)).toEqual([]);
  });
});

describe("Who uses it", () => {
  it("keeps the workspaces the plugin is added to, in the list's order", () => {
    const list = [entry("dev", ["files", "wiki"]), entry("diet", ["files"]), entry("mkt", ["wiki"])];
    expect(workspacesUsing(list, "wiki").map((w) => w.slug)).toEqual(["dev", "mkt"]);
    expect(workspacesUsing(list, "git")).toEqual([]);
  });
});

describe("What it lends", () => {
  it("is the store page's rows without its settings, which are the page itself", () => {
    const adds: Adds = {
      slots: [{ slot: "shell.tab", count: 1, names: ["Wiki"] }],
      tools: ["wiki.list"],
      agents: [],
      settings: 3,
      offers: [],
    };
    expect(lentRows(adds).map((r) => r.key)).toEqual(["slot:shell.tab", "tools"]);
  });
});
