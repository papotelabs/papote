// The core's `noFolder` (a `${workspace}` root of a wasm plugin while the workspace has no folder):
// noted beside its root with the folder link, dropped from a frozen verdict once the folder is set,
// taken on the store page from the PluginView; and the roots the core reports matched by text to
// what the shell draws.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginView } from "@bindings/PluginView";
import type { UnusableRoot } from "@bindings/UnusableRoot";
import { describe, expect, it } from "vitest";
import { marketItems } from "../src/state/marketplace";
import { grantRows } from "../src/state/pluginAdmin";
import { permissionRows } from "../src/state/storePage";
import {
  NO_FOLDER_TEXT,
  blockingRoots,
  folderLine,
  folderOf,
  liveUnusable,
  needsFolder,
  pluginLine,
  rootNote,
  storePageUnusable,
  unmatched,
  unusableList,
  unusableText,
} from "../src/state/unusable";
import { folderPlaceholder } from "../src/state/workspaceFolder";

const perms = (read: string[], write: string[] = [], cache: string[] = []): PluginPermissions => ({
  files: { read, write, cache },
  programs: { always: [], detect: [] },
  network: [],
  embed: [],
  secrets: [],
  host: [],
});

const NF = (root: string): UnusableRoot => ({ root, reason: "noFolder" });

describe("a root the core flags noFolder", () => {
  it("is read from unusableHere like the other reasons", () => {
    expect(unusableList([{ root: "${workspace}", reason: "noFolder" }, { root: "/x", reason: "folder" }])).toEqual([
      NF("${workspace}"),
    ]);
    expect(unusableText("noFolder", "Windows")).toBe(NO_FOLDER_TEXT);
    expect(NO_FOLDER_TEXT).toBe("Set this workspace's folder first: the plugin can't start without it");
  });

  it("is noted beside the root written exactly so, ${workspace} and ${workspace}/out alike", () => {
    const roots = [NF("${workspace}"), NF("${workspace}/out")];
    expect(rootNote(roots, "${workspace}", "Windows")).toEqual({ kind: "folder", text: NO_FOLDER_TEXT });
    expect(rootNote(roots, "${workspace}/out", "Windows")).toEqual({ kind: "folder", text: NO_FOLDER_TEXT });
    expect(rootNote(roots, "${workspace}/out/", "Windows")).toBeNull();
    expect(rootNote(roots, "${workspace}/src", "Windows")).toBeNull();
    expect(rootNote(roots, "${workspace}x", "Windows")).toBeNull();
  });

  it("is never guessed by the shell: a ${workspace} root the core does not flag has no note", () => {
    // A native plugin's, or one in a workspace with a folder: the core sends nothing.
    expect(rootNote([], "${workspace}", "Windows")).toBeNull();
    expect(rootNote([], "${workspace}/out", "Windows")).toBeNull();
  });

  it("follows the core's precedence (os > appData > noFolder): its one reason per root is the one drawn", () => {
    const roots = unusableList([
      { root: "${workspace}", reason: "appData" },
      { root: "${workspace}", reason: "noFolder" },
      { root: "${workspace}/out", reason: "noFolder" },
    ]);
    expect(rootNote(roots, "${workspace}", "Windows")).toEqual({
      kind: "unusable",
      text: "Refused: it would reach Papote's own data",
    });
    expect(rootNote(roots, "${workspace}/out", "Windows")).toEqual({ kind: "folder", text: NO_FOLDER_TEXT });
    // Setting the folder does not clear what a folder does not fix.
    expect(liveUnusable(roots, "C:/p")).toEqual([{ root: "${workspace}", reason: "appData" }]);
  });

  it("is not what the cannot-start line and the plugin line are about", () => {
    const roots: UnusableRoot[] = [{ root: "/opt/tool", reason: "os" }, NF("${workspace}")];
    expect(blockingRoots(roots)).toEqual([{ root: "/opt/tool", reason: "os" }]);
    expect(blockingRoots([NF("${workspace}")])).toEqual([]);
    expect(pluginLine([NF("${workspace}")], true, "Windows")).toBeNull();
    expect(pluginLine(roots, true, "Windows")).toBe("Won't start: it asks for /opt/tool, which can't be used on Windows.");
    expect(needsFolder(roots)).toBe(true);
    expect(needsFolder(blockingRoots(roots))).toBe(false);
    expect(folderLine(true)).toBe("Won't start: it uses this workspace's folder, which is not set.");
    expect(folderLine(false)).toBe("Would not start here: it uses this workspace's folder, which is not set.");
  });
});

describe("a verdict written once, against the live folder", () => {
  const card: UnusableRoot[] = [NF("${workspace}"), { root: "/opt/tool", reason: "os" }];

  it("drops noFolder once the folder is set, and keeps the rest", () => {
    expect(liveUnusable(card, "C:/p")).toEqual([{ root: "/opt/tool", reason: "os" }]);
  });

  it("stands while the folder is not set or not known, and adds nothing", () => {
    expect(liveUnusable(card, null)).toEqual(card);
    expect(liveUnusable(card, undefined)).toEqual(card);
    expect(liveUnusable([], null)).toEqual([]);
  });

  it("reads the folder from the snapshot, absent as not set", () => {
    expect(folderOf(undefined)).toBeUndefined();
    expect(folderOf({ workspace: { folder: null } })).toBeNull();
    expect(folderOf({ workspace: {} })).toBeNull();
    expect(folderOf({ workspace: { folder: "/p" } })).toBe("/p");
  });
});

const grant = (permissions: PluginPermissions, backend: "wasm" | "native"): PluginGrant => ({
  plugin: "x",
  version: "1.0.0",
  permissions,
  programPaths: {},
    programChecks: [],
  backend,
  componentSha256: backend === "wasm" ? "00" : null,
  addedAt: 1,
  allowedTools: [],
  power: false,
});
const view = (id: string, over: Partial<PluginView>): PluginView => ({
  id, name: id, version: "1.0.0", description: "", added: null, state: "idle", keepAlive: false, error: null,
  keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
});

describe("the Marketplace card", () => {
  it("takes the folder note from the core only, added or not, never from the grant", () => {
    const items = marketItems({
      plugins: {
        wasm: view("wasm", { added: grant(perms(["${workspace}/src"]), "wasm"), unusableHere: [NF("${workspace}/src")] }),
        // A native plugin naming ${workspace}: the core flags nothing, so neither does the shell.
        native: view("native", { added: grant(perms(["${workspace}"]), "native") }),
        avail: view("avail", { unusableHere: [NF("${workspace}")] }),
        // The folder is set: the core republished it without the entry.
        set: view("set", { added: grant(perms(["${workspace}"]), "wasm") }),
      },
    });
    const needs = Object.fromEntries(items.map((i) => [i.id, needsFolder(i.unusable)]));
    expect(needs).toEqual({ avail: true, native: false, set: false, wasm: true });
  });
});

describe("the store page's verdict", () => {
  const details = [{ root: "/opt/tool", reason: "os" }];

  it("is the PluginView's when the plugin is added here, noFolder included", () => {
    const v = view("x", { added: grant(perms(["${workspace}"]), "wasm"), unusableHere: [NF("${workspace}")] });
    expect(storePageUnusable(details, v)).toEqual([NF("${workspace}")]);
  });

  it("is the PluginView's when the plugin is listed here but not added, as the card says", () => {
    const v = view("x", { unusableHere: [NF("${workspace}")] });
    expect(v.added).toBeNull();
    expect(storePageUnusable(details, v)).toEqual([NF("${workspace}")]);
    expect(needsFolder(storePageUnusable(details, v))).toBe(true);
    // The view says nothing: nothing, even though the details flag a root.
    expect(storePageUnusable(details, view("x", {}))).toEqual([]);
  });

  it("is the details' when there is no view, with no folder note", () => {
    expect(storePageUnusable(details, undefined)).toEqual([{ root: "/opt/tool", reason: "os" }]);
    expect(storePageUnusable([NF("${workspace}")], undefined)).toEqual([]);
    expect(storePageUnusable(undefined, undefined)).toEqual([]);
  });

  it("reads a view without unusableHere (a server older than the field) as nothing flagged", () => {
    const v = view("x", {});
    delete (v as Partial<PluginView>).unusableHere;
    expect(storePageUnusable(details, v)).toEqual([]);
    expect(storePageUnusable(details, {})).toEqual([]);
  });
});

describe("a root the core reports, matched to what is drawn", () => {
  // The forms the core writes `root` in: the manifest's text as it is.
  const forms = ["${home}", "${home}/.cargo", "/opt/tool", "C:/x", "${workspace}", "${workspace}/out"];
  const roots: UnusableRoot[] = forms.map((root) => ({ root, reason: root.startsWith("${workspace}") ? "noFolder" : "os" }));
  const p = perms(["${home}", "/opt/tool", "${workspace}"], ["C:/x", "${workspace}/out"], ["${home}/.cargo"]);

  it("finds every root on a chip of the grant list, none left for the extra line", () => {
    const files = grantRows(p).find((r) => r.key === "files");
    const texts = files?.chips.map((c) => c.text) ?? [];
    for (const form of forms) expect(rootNote(roots, form, "Windows"), form).not.toBeNull();
    expect([...texts].sort()).toEqual([...forms].sort());
    expect(unmatched(roots, texts)).toEqual([]);
  });

  it("finds every root on a value of the store page's Permissions", () => {
    const values = permissionRows(p).filter((r) => r.key.startsWith("files.")).flatMap((r) => r.values);
    expect([...values].sort()).toEqual([...forms].sort());
    expect(unmatched(roots, values)).toEqual([]);
  });
});

describe("the folder field's example", () => {
  it("is a path of the OS the shell runs on, a Unix one when unknown", () => {
    expect(folderPlaceholder("Windows")).toBe(String.raw`C:\Users\you\Projects\my-project`);
    expect(folderPlaceholder("macOS")).toBe("/Users/you/projects/my-project");
    expect(folderPlaceholder("Linux")).toBe("/home/you/projects/my-project");
    expect(folderPlaceholder(null)).toBe("/home/you/projects/my-project");
  });
});
