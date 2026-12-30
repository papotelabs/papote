// The items plugins lend a conversation's menus (state/conversationPluginItems.ts; `shell.menu`,
// place `conversation/item`): which show, with which facts, from which workspace's plugins, and
// what picking one sends and follows. The shell holds nothing of any plugin: a fake one lends
// them here. Drawn in the menus: conversationPluginItemsDrawn.test.ts.

import type { Conversation } from "@bindings/Conversation";
import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createRoot } from "solid-js";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MenuEntry } from "../src/ui/lib/contextMenu";

interface Fakes {
  request: ReturnType<typeof vi.fn<(method: string, params: unknown) => Promise<unknown>>>;
  navigate: ReturnType<typeof vi.fn<(to: string) => void>>;
  /** The address as it stands. */
  place: { pathname: string; search: string };
  route: Record<string, unknown>;
  /** Every topic a caller subscribed to. */
  topics: (string | null)[];
  snapshots: Record<string, unknown>;
  toasts: { from: string; text: string }[];
}
const fakes = vi.hoisted((): Fakes => ({
  request: vi.fn<(method: string, params: unknown) => Promise<unknown>>(),
  navigate: vi.fn<(to: string) => void>(),
  place: { pathname: "/", search: "" },
  route: { name: "home" },
  topics: [],
  snapshots: {},
  toasts: [],
}));

vi.mock("../src/state/client", () => ({
  connection: { request: fakes.request, onPluginEvent: () => () => undefined, onPluginReloaded: () => () => undefined },
  messageOf: (error: unknown) => (error instanceof Error ? error.message : String(error)),
  workspaces: { list: [] },
  useTopic: (name: () => string | null) => () => {
    const topic = name();
    fakes.topics.push(topic);
    return { status: "ready", data: topic === null ? undefined : fakes.snapshots[topic] };
  },
}));
vi.mock("../src/state/router", () => ({
  navigate: fakes.navigate,
  currentPlace: () => fakes.place,
  route: () => fakes.route,
}));
vi.mock("../src/state/toasts", () => ({
  toasts: { pushView: (_o: unknown, _v: unknown, from: string, t: { text: string }) => { fakes.toasts.push({ from, text: t.text }); } },
}));

const { conversationFacts, pluginItemsOf, usePluginItems } = await import("../src/state/conversationPluginItems");
const { headEntries } = await import("../src/ui/dock/dockMenus");
const { conversationOffers } = await import("../src/state/conversationMenu");
const { SEPARATOR, tidy } = await import("../src/ui/lib/contextMenu");

function grant(id: string, addedAt: number): PluginGrant {
  return { plugin: id, version: "0.1.0", permissions: {} as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt, allowedTools: [], power: false };
}
type Menus = PluginView["menus"];
function plugin(id: string, menus: unknown[], over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: `${id} plugin`, version: "0.1.0", description: "", added: grant(id, id === "git" ? 1 : 2), state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: menus as Menus, viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}
const snapshot = (...plugins: PluginView[]): PluginsSnapshot => ({ plugins: Object.fromEntries(plugins.map((p) => [p.id, p])) });
const entry = (id: string, over: Record<string, unknown> = {}) => ({ id, place: "conversation/item", title: id, handler: `menu_${id}`, priority: 0, danger: false, ...over });

const FOLDER = { plugin: "git", path: ".papote/work/fix-x", label: "worktree fix-x" };
const conversation = (over: Record<string, unknown> = {}) => ({ id: "c_1", title: "Fix x", workspace: "dev", ...over }) as unknown as Conversation;
const ids = (groups: readonly (readonly { id: string }[])[]) => groups.map((g) => g.map((i) => i.id));

/** The route a handler answers once the core wrote it: its pane first. */
const REVIEW = "/w/dev/git/src/a.ts?pane=git%3Areview&view=review&kind=branches&base=dev&head=papote%2Fx&uncommitted=1&folder=x";
const SEE_DIFF = snapshot(plugin("git", [entry("see-diff", { title: "See diff", icon: "git-compare" })]));

beforeEach(() => {
  fakes.request.mockReset();
  fakes.navigate.mockReset();
  fakes.place = { pathname: "/", search: "" };
  fakes.route = { name: "home" };
  fakes.topics = [];
  fakes.snapshots = {};
  fakes.toasts = [];
});

describe("a conversation's facts", () => {
  it("names its id, its title and where it works; the folder only when it exists", () => {
    expect(conversationFacts(conversation({ workingFolder: FOLDER, ownWorkingFolder: true }))).toEqual({
      conversation: "c_1", title: "Fix x", workPlace: "own", folder: ".papote/work/fix-x",
    });
    expect(conversationFacts(conversation({ workingFolder: FOLDER }))).toEqual({
      conversation: "c_1", title: "Fix x", workPlace: "shared", folder: ".papote/work/fix-x",
    });
    expect(conversationFacts(conversation({ ownWorkingFolder: true }))).toEqual({ conversation: "c_1", title: "Fix x", workPlace: "own-pending" });
    expect(conversationFacts(conversation())).toEqual({ conversation: "c_1", title: "Fix x", workPlace: "workspace" });
  });
});

describe("the items plugins lend a conversation", () => {
  it("takes the entry's title, icon, danger and key, under a stable id", () => {
    const lent = pluginItemsOf(conversation(), snapshot(plugin("git", [
      entry("see-diff", { title: "See diff", icon: "git-compare", keys: "Mod+D" }),
      entry("drop", { title: "Drop its branch…", danger: true }),
    ])));
    expect(lent).toHaveLength(1);
    expect(lent[0]?.map((item) => ({ ...item, run: undefined }))).toEqual([
      { id: "plugin.git.see-diff", label: "See diff", icon: "git-compare", keys: "Ctrl D", danger: false, run: undefined },
      { id: "plugin.git.drop", label: "Drop its branch…", danger: true, run: undefined },
    ]);
    expect(lent[0]?.every((item) => typeof item.run === "function")).toBe(true);
  });

  it("lists each plugin's groups apart, in plugin order, and a command item by its command", () => {
    const notes = plugin("notes", [entry("pin", { command: "pin", handler: undefined, title: undefined })], {
      commands: [{ id: "pin", title: "Pin it", icon: "pin", keys: ["Mod+P"], handler: "cmd_pin" }] as unknown as PluginView["commands"],
    });
    const git = plugin("git", [entry("see-diff"), entry("push", { group: "remote" }), entry("log")]);
    const lent = pluginItemsOf(conversation(), snapshot(notes, git));
    expect(ids(lent)).toEqual([["plugin.git.see-diff", "plugin.git.log"], ["plugin.git.push"], ["plugin.notes.pin"]]);
    expect(lent[2]?.[0]).toMatchObject({ label: "Pin it", icon: "pin", keys: "Ctrl P" });
  });

  it("gives none outside any workspace, from a failed plugin, one not added, or for another place", () => {
    expect(pluginItemsOf(conversation({ workspace: null }), SEE_DIFF)).toEqual([]);
    expect(pluginItemsOf(conversation(), undefined)).toEqual([]);
    expect(pluginItemsOf(conversation(), snapshot(plugin("git", [entry("see-diff")], { state: "failed" })))).toEqual([]);
    expect(pluginItemsOf(conversation(), snapshot(plugin("git", [entry("see-diff")], { added: null })))).toEqual([]);
    expect(pluginItemsOf(conversation(), snapshot(plugin("git", [entry("see-diff", { place: "conversation/message" })])))).toEqual([]);
  });

  it("leaves out a submenu and a preset, which these menus do not draw", () => {
    const lent = pluginItemsOf(conversation(), snapshot(plugin("git", [
      entry("more", { handler: undefined, submenu: "menu_more" }),
      entry("ask", { handler: undefined, prepared: { prompt: "Look at {title}" } }),
    ])));
    expect(lent).toEqual([]);
  });

  it("shows an item only where its `when` holds for the conversation's facts", () => {
    const git = snapshot(plugin("git", [
      entry("see-diff", { when: { context: { workPlace: "{own,shared}" } } }),
      entry("anywhere"),
    ]));
    expect(ids(pluginItemsOf(conversation({ workingFolder: FOLDER, ownWorkingFolder: true }), git))).toEqual([["plugin.git.see-diff", "plugin.git.anywhere"]]);
    expect(ids(pluginItemsOf(conversation({ workingFolder: FOLDER }), git))).toEqual([["plugin.git.see-diff", "plugin.git.anywhere"]]);
    expect(ids(pluginItemsOf(conversation({ ownWorkingFolder: true }), git))).toEqual([["plugin.git.anywhere"]]);
    expect(ids(pluginItemsOf(conversation(), git))).toEqual([["plugin.git.anywhere"]]);
  });
});

describe("picking an item", () => {
  it("runs its handler in the conversation's workspace with the facts, and follows the route with its pane", async () => {
    fakes.place = { pathname: "/w/dev/files", search: "?c=c_7&pane=files%3Atree&wt=fix-x" };
    fakes.request.mockResolvedValue({ value: null, route: REVIEW });
    pluginItemsOf(conversation({ workingFolder: FOLDER, ownWorkingFolder: true }), SEE_DIFF)[0]?.[0]?.run();
    await vi.waitFor(() => { expect(fakes.navigate).toHaveBeenCalled(); });
    expect(fakes.request).toHaveBeenCalledWith("plugin.runMenuItem", {
      workspace: "dev",
      plugin: "git",
      item: "see-diff",
      place: "conversation/item",
      context: { conversation: "c_1", title: "Fix x", workPlace: "own", folder: ".papote/work/fix-x" },
    });
    // The open conversation (c_7, not the one clicked) and the worktree of this workspace stay; the route's pane wins.
    expect(fakes.navigate).toHaveBeenCalledWith(`${REVIEW}&c=c_7&wt=fix-x`);
    expect(fakes.toasts).toEqual([]);
  });

  it("drops the worktree of the workspace it leaves, from another workspace and from Home", async () => {
    fakes.request.mockResolvedValue({ value: null, route: REVIEW });
    fakes.place = { pathname: "/w/ops/files", search: "?c=c_9&wt=fix-y&rpane=activity" };
    pluginItemsOf(conversation(), SEE_DIFF)[0]?.[0]?.run();
    await vi.waitFor(() => { expect(fakes.navigate).toHaveBeenCalledWith(`${REVIEW}&c=c_9&rpane=activity`); });
    fakes.place = { pathname: "/", search: "?c=c_9" };
    pluginItemsOf(conversation(), SEE_DIFF)[0]?.[0]?.run();
    await vi.waitFor(() => { expect(fakes.navigate).toHaveBeenLastCalledWith(`${REVIEW}&c=c_9`); });
  });

  it("says a failing handler in a toast signed by the plugin, and stays put", async () => {
    fakes.request.mockRejectedValue(new Error("the worktree is gone"));
    pluginItemsOf(conversation(), SEE_DIFF)[0]?.[0]?.run();
    await vi.waitFor(() => { expect(fakes.toasts).toEqual([{ from: "git plugin", text: "the worktree is gone" }]); });
    expect(fakes.navigate).not.toHaveBeenCalled();
  });

  it("runs with the facts it was drawn with", async () => {
    fakes.request.mockResolvedValue({ value: null });
    const c = { id: "c_1", title: "Before", workspace: "dev" } as unknown as Conversation;
    const item = pluginItemsOf(c, SEE_DIFF)[0]?.[0];
    (c as { title: string }).title = "After";
    item?.run();
    await vi.waitFor(() => { expect(fakes.request).toHaveBeenCalled(); });
    expect(fakes.request.mock.calls[0]?.[1]).toMatchObject({ context: { title: "Before" } });
  });
});

describe("usePluginItems", () => {
  const read = (c: Conversation) => createRoot((dispose) => {
    const lent = usePluginItems(() => c)();
    dispose();
    return lent;
  });

  it("reads the plugins of the conversation's workspace, never those of the workspace on screen", () => {
    fakes.route = { name: "workspace", slug: "ops", tab: "files", path: [] };
    fakes.snapshots = {
      "workspace/dev/plugins": SEE_DIFF,
      "workspace/ops/plugins": snapshot(plugin("ops-tools", [entry("deploy")])),
    };
    expect(ids(read(conversation()))).toEqual([["plugin.git.see-diff"]]);
    expect(fakes.topics.every((t) => t === "workspace/dev/plugins")).toBe(true);
    expect(ids(read(conversation({ workspace: "ops" })))).toEqual([["plugin.ops-tools.deploy"]]);
  });

  it("subscribes to nothing and lends nothing outside any workspace", () => {
    fakes.snapshots = { "workspace/dev/plugins": SEE_DIFF };
    expect(read(conversation({ workspace: null }))).toEqual([]);
    expect(fakes.topics.every((t) => t === null)).toBe(true);
  });

  it("matches `when.file` against the open file only where the page shows the conversation's workspace", () => {
    const files = plugin("files", [], {
      tabs: [{ id: "files", title: "Files", view: "tree" }] as unknown as PluginView["tabs"],
      links: [{ scheme: "file", handler: "open" }] as unknown as PluginView["links"],
    });
    fakes.snapshots = { "workspace/dev/plugins": snapshot(files, plugin("git", [entry("blame", { when: { file: "*.ts" } })])) };
    fakes.route = { name: "workspace", slug: "dev", tab: "files", path: ["a.ts"] };
    expect(ids(read(conversation()))).toEqual([["plugin.git.blame"]]);
    fakes.route = { name: "workspace", slug: "ops", tab: "files", path: ["a.ts"] };
    expect(read(conversation())).toEqual([]);
  });
});

describe("the header's menu", () => {
  const act = { resume: () => undefined, fullView: () => undefined, worktree: () => undefined, move: () => undefined, compact: () => undefined, compactWith: () => undefined, learn: () => undefined, exportFile: () => undefined, setState: () => undefined, end: () => undefined, rename: () => undefined, editTags: () => undefined, remove: () => undefined };
  const shown = (entries: readonly MenuEntry[]) => tidy(entries).map((e) => (e === SEPARATOR ? "|" : e.id));

  it("holds the plugins' items in a block of their own, after the items that lead somewhere and before Rename", () => {
    const offers = conversationOffers({ workspace: "dev", state: "your-turn", workingFolder: FOLDER, ownWorkingFolder: true }, { frame: null, full: false });
    const lent = pluginItemsOf(conversation(), snapshot(plugin("git", [entry("see-diff", { danger: true }), entry("push", { group: "remote" })])));
    const entries = headEntries(offers, act, "l", "c_1", () => undefined, lent);
    expect(shown(entries).slice(0, 9)).toEqual(["open-full-view", "worktree", "|", "plugin.git.see-diff", "|", "plugin.git.push", "|", "rename", "edit-tags"]);
    expect(entries.find((e) => e !== SEPARATOR && e.id === "plugin.git.see-diff")).toMatchObject({ label: "see-diff", danger: true });
  });

  it("adds no line when no plugin lends anything, and starts with the plugins' items when nothing leads anywhere", () => {
    const offers = conversationOffers({ workspace: "dev", state: "your-turn" }, { frame: "dev", full: false });
    const bare = headEntries(offers, act, "l", "c_1", () => undefined, []);
    expect(bare.map((e) => (e === SEPARATOR ? "|" : e.id)).slice(0, 3)).toEqual(["|", "rename", "edit-tags"]);
    expect(bare).toHaveLength(headEntries(offers, act, "l", "c_1", () => undefined).length);
    expect(shown(headEntries(offers, act, "l", "c_1", () => undefined, pluginItemsOf(conversation(), SEE_DIFF))).slice(0, 3)).toEqual(["plugin.git.see-diff", "|", "rename"]);
  });
});
