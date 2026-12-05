// Reload on a local folder's row (row 203 step 14): `plugin.sourceReload` answers the plugins read
// and the folders refused; what is new beyond the grants waits for `plugin.grantNew`; the derived
// rows are listed without move, remove or off; the shell's own folder row gives way to them.

import type { PluginSourceReloadResult } from "@bindings/PluginSourceReloadResult";
import type { SourceView } from "@bindings/SourceView";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { source } from "./sourceFixtures";

const fake = vi.hoisted(() => ({ reload: vi.fn<(id: string) => Promise<unknown>>() }));

vi.mock("../src/state/plugins", () => ({ reloadPlugin: () => Promise.reject(new Error("not used")) }));
vi.mock("../src/state/pluginSources", () => ({ reloadSourceFolder: (id: string) => fake.reload(id) }));

const { createFolderReload } = await import("../src/ui/settings/sourceReload");
const { sourceReloadOutcomes, sourceReloadSummary, newGrantsOf } = await import("../src/state/pluginReload");
const { listsCommandLineFolder, moveTarget } = await import("../src/state/sourceRows");

const granted = { files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: ["api.x.org"], embed: [], secrets: [], host: [] };

const result = (over: Partial<PluginSourceReloadResult> = {}): PluginSourceReloadResult => ({
  plugins: [
    { plugin: "git", version: "1.2.0", ungranted: [] },
    { plugin: "files", version: "2.0.0", ungranted: [{ workspace: "work", permissions: granted }] },
  ],
  refused: [],
  ...over,
});

beforeEach(() => { fake.reload.mockReset(); });

describe("Reload of a local folder row", () => {
  it("calls plugin.sourceReload for the row's id and opens the confirmation for what is new", async () => {
    fake.reload.mockResolvedValue(result());
    const row = createFolderReload(() => "command-line", () => "plugins");
    await row.reload();
    expect(fake.reload).toHaveBeenCalledWith("command-line");
    expect(row.summary()).toBe("2 plugins reloaded.");
    expect(row.errors()).toEqual([]);
    expect(row.grants()).toEqual([{ plugin: "files", version: "2.0.0", workspace: "work", permissions: granted }]);
    expect(row.asking()).toBe(true);
    expect(row.busy()).toBe(false);
    row.answered([]);
    expect(row.asking()).toBe(false);
  });

  it("lists the folders the server refused and keeps the plugins it read", async () => {
    fake.reload.mockResolvedValue(result({ plugins: [{ plugin: "git", version: "1.2.0", ungranted: [] }], refused: ["broken: plugin.json does not read"] }));
    const row = createFolderReload(() => "dev", () => "dev");
    await row.reload();
    expect(row.summary()).toBe("1 plugin reloaded.");
    expect(row.errors()).toEqual([{ key: "broken: plugin.json does not read", text: "broken: plugin.json does not read" }]);
    expect(row.asking()).toBe(false);
  });

  it("says a refused call (the source is off or gone) on the row", async () => {
    fake.reload.mockRejectedValue(new RpcFailure({ code: codes.invalidParams, message: "not a local folder" }));
    const row = createFolderReload(() => "acme", () => "Acme");
    await row.reload();
    expect(row.errors()).toEqual([{ key: "acme", text: "Acme: not a local folder" }]);
    expect(row.grants()).toEqual([]);
  });

  it("ignores a second press while it is reading", async () => {
    let done: (r: PluginSourceReloadResult) => void = () => {};
    fake.reload.mockReturnValue(new Promise<PluginSourceReloadResult>((r) => { done = r; }));
    const row = createFolderReload(() => "dev", () => "dev");
    const first = row.reload();
    expect(row.busy()).toBe(true);
    await row.reload();
    expect(fake.reload).toHaveBeenCalledTimes(1);
    done(result({ plugins: [] }));
    await first;
    expect(row.summary()).toBe("No plugin to reload.");
  });
});

describe("the outcomes of plugin.sourceReload", () => {
  it("makes one outcome per plugin read and per folder refused", () => {
    const outcomes = sourceReloadOutcomes(result({ refused: ["x"] }));
    expect(outcomes.map((o) => [o.key, o.ok])).toEqual([["git", true], ["files", true], ["x", false]]);
    expect(newGrantsOf(outcomes).map((g) => g.plugin)).toEqual(["files"]);
    expect(sourceReloadSummary(outcomes)).toBe("2 plugins reloaded.");
  });
});

describe("derived rows", () => {
  const derived = (id: string): SourceView => ({ ...source(id), kind: "local-folder", derived: true, builtIn: false });

  it("are told apart from the saved ones, which the shell's own row stands in for", () => {
    expect(listsCommandLineFolder([source("acme")])).toBe(false);
    expect(listsCommandLineFolder([source("acme"), derived("command-line")])).toBe(true);
  });

  it("are never moved, and block no move of the saved ones above them", () => {
    const rows = [source("a"), source("b"), derived("command-line")];
    expect(moveTarget(rows, "command-line", "up")).toBeUndefined();
    expect(moveTarget(rows, "b", "down")).toBeUndefined();
    expect(moveTarget(rows, "b", "up")).toBe("a");
  });
});
