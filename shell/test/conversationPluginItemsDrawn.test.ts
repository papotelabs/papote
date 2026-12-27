// @vitest-environment jsdom
// The items plugins lend a conversation (state/conversationPluginItems.ts), drawn in its three
// menus: the ⋯ menu (ui/dock/ConversationMenu.tsx), the list row's right-click (RowMenu.tsx) and
// the header's right-click (dockMenus.ts). A fake plugin lends "See diff"; picking it calls
// `plugin.runMenuItem` and the real router follows the route it answers. Several selected rows
// get none, nor does a conversation outside any workspace.

import type { Conversation } from "@bindings/Conversation";
import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { MenuAction, MenuEntry, MenuFacts } from "../src/ui/lib/contextMenu";

interface World {
  /** The plugins of each workspace, by slug. */
  snapshots: Record<string, PluginsSnapshot>;
  /** Every workspace whose plugins a menu read. */
  asked: (string | null)[];
}
const world = vi.hoisted((): World => ({ snapshots: {}, asked: [] }));

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: (slug: () => string | null) => () => {
    const s = slug();
    world.asked.push(s);
    return { status: "ready", error: null, errorCode: null, data: s === null ? undefined : world.snapshots[s] };
  },
}));

const { connection } = await import("../src/state/client");
const { ConversationMenu } = await import("../src/ui/dock/ConversationMenu");
const { createRowMenu } = await import("../src/ui/dock/RowMenu");
const { providerOf } = await import("../src/ui/lib/contextMenu");
const router = await import("../src/state/router");

function plugin(id: string, menus: unknown[]): PluginView {
  const added: PluginGrant = { plugin: id, version: "0.1.0", permissions: {} as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt: 1, allowedTools: [], power: false };
  return {
    id, name: id, version: "0.1.0", description: "", added, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: menus as PluginView["menus"], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
  };
}
const snapshot = (...plugins: PluginView[]): PluginsSnapshot => ({ plugins: Object.fromEntries(plugins.map((p) => [p.id, p])) });
const entry = (id: string, over: Record<string, unknown> = {}) => ({ id, place: "conversation/item", title: id, handler: `menu_${id}`, priority: 0, danger: false, ...over });

const GIT = snapshot(plugin("git", [entry("see-diff", { title: "See diff", icon: "git-compare" }), entry("push", { title: "Push its branch", group: "remote" })]));
const OPS = snapshot(plugin("ops-tools", [entry("deploy", { title: "Deploy" })]));
/** The route the handler answers, as the core writes it: its pane first. */
const REVIEW = "/w/dev/git/src/a.ts?pane=git%3Areview&view=review&kind=branches&base=dev&head=papote%2Fx&uncommitted=1&folder=x";
const SEE_DIFF = "plugin.git.see-diff";

const conversation = (over: Record<string, unknown> = {}) => ({
  id: "c_1", title: "Fix x", workspace: "dev", state: "your-turn", provider: "demo", model: "default", tags: [],
  workingFolder: { plugin: "git", path: ".papote/work/fix-x", label: "worktree fix-x" }, ownWorkingFolder: true,
  ...over,
}) as unknown as Conversation;

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

const request = vi.spyOn(connection, "request");
let dispose: (() => void) | undefined;

beforeEach(() => {
  world.snapshots = { dev: GIT, ops: OPS };
  world.asked = [];
  // Only the item's call answers: nothing else these menus ask is under test.
  request.mockImplementation((method: string) =>
    (method === "plugin.runMenuItem" ? Promise.resolve({ value: null, route: REVIEW }) : new Promise(() => undefined)));
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  request.mockReset();
});

const here = () => window.location.pathname + window.location.search;
const item = (action: string) => document.querySelector<HTMLElement>(`[role="menu"] [data-action="${action}"]`);
const actions = () => [...document.querySelectorAll<HTMLElement>('[role="menu"] [data-action]')].map((el) => el.dataset.action);
const lines = () => document.querySelectorAll('[role="menu"] hr').length;
const menuItemCalls = () => request.mock.calls.filter(([method]) => method === "plugin.runMenuItem").map(([, params]) => params);

/** Opens the ⋯ menu of `c`; `head`: the header whose right-click menu it also declares. */
async function openMore(c: Conversation, frame: string | null, head?: HTMLElement) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationMenu, { conversation: c, frame, full: false, onBack: () => undefined, onError: () => undefined, head }), host);
  host.querySelector<HTMLElement>('[data-action="conversation-menu"]')?.click();
  await vi.waitFor(() => { expect(item("rename")).not.toBeNull(); });
}

/** Opens the list's menu on the first of `rows`, with `selected` as the list's selection. */
async function openRow(rows: Conversation[], frame: string | null, selected: string[] = []) {
  const host = document.createElement("div");
  const row = document.createElement("div");
  document.body.append(host, row);
  let show: ReturnType<typeof createRowMenu>["show"] | undefined;
  dispose = render(() => {
    const menu = createRowMenu({ conversations: () => rows, frame: () => frame, full: () => false, selected: () => selected, setSelected: () => undefined });
    show = menu.show;
    return menu.view;
  }, host);
  show?.(rows[0]?.id ?? "", { x: 4, y: 4 }, row);
  await vi.waitFor(() => { expect(document.querySelector("#cv-row-menu")).not.toBeNull(); });
}

describe("the ⋯ menu", () => {
  it("draws the plugins' items in a block of their own between the worktree item and Rename, and follows the item's route", async () => {
    router.navigate("/w/dev/files?c=c_7&pane=files%3Atree&wt=fix-x", { exact: true });
    await openMore(conversation(), "dev");
    const seeDiff = item(SEE_DIFF);
    expect(seeDiff?.textContent).toBe("See diff");
    const shown = actions();
    expect(shown.slice(shown.indexOf("worktree"), shown.indexOf("rename") + 1)).toEqual(["worktree", SEE_DIFF, "plugin.git.push", "rename"]);

    seeDiff?.click();
    await vi.waitFor(() => { expect(here()).toBe(`${REVIEW}&c=c_7&wt=fix-x`); });
    expect(menuItemCalls()).toEqual([{
      workspace: "dev", plugin: "git", item: "see-diff", place: "conversation/item",
      context: { conversation: "c_1", title: "Fix x", workPlace: "own", folder: ".papote/work/fix-x" },
    }]);
    // The pane the route names shows, in place of the one that did; the open conversation is not the one clicked.
    expect(router.paneParam()).toBe("git:review");
    expect(router.conversationParam()).toBe("c_7");
    expect(router.worktreeParam()).toBe("fix-x");
  });

  it("adds one line per group, and none when no plugin lends anything", async () => {
    await openMore(conversation(), "dev");
    const withItems = lines();
    dispose?.();
    document.body.innerHTML = "";
    world.snapshots = {};
    await openMore(conversation(), "dev");
    expect(item(SEE_DIFF)).toBeNull();
    expect(document.querySelector("[data-plugin-item]")).toBeNull();
    expect(withItems - lines()).toBe(2);
  });

  it("holds none for a conversation outside any workspace, whose plugins are nobody's", async () => {
    await openMore(conversation({ workspace: null, workingFolder: undefined, ownWorkingFolder: undefined }), null);
    expect(item("move")).not.toBeNull();
    expect(document.querySelector("[data-plugin-item]")).toBeNull();
    expect(world.asked.every((slug) => slug === null)).toBe(true);
  });
});

describe("the list row's menu", () => {
  it("takes the plugins of the conversation's workspace, not of the one on screen, and drops that one's worktree", async () => {
    router.navigate("/w/ops/files?c=c_9&wt=fix-y&rpane=activity", { exact: true });
    await openRow([conversation({ workingFolder: undefined, ownWorkingFolder: undefined })], "ops");
    await vi.waitFor(() => { expect(item(SEE_DIFF)).not.toBeNull(); });
    expect(item("plugin.ops-tools.deploy")).toBeNull();
    expect(world.asked).not.toContain("ops");
    const shown = actions();
    expect(shown.slice(0, shown.indexOf("rename") + 1)).toEqual(["open", SEE_DIFF, "plugin.git.push", "rename"]);

    item(SEE_DIFF)?.click();
    await vi.waitFor(() => { expect(here()).toBe(`${REVIEW}&c=c_9&rpane=activity`); });
    expect(menuItemCalls()).toEqual([{
      workspace: "dev", plugin: "git", item: "see-diff", place: "conversation/item",
      context: { conversation: "c_1", title: "Fix x", workPlace: "workspace" },
    }]);
    expect(router.worktreeParam()).toBeNull();
    expect(router.conversationParam()).toBe("c_9");
  });

  it("holds no plugin item for several selected rows: each acts on one conversation", async () => {
    const rows = [conversation(), conversation({ id: "c_2", title: "Other" })];
    await openRow(rows, "dev", ["c_1", "c_2"]);
    expect(document.querySelector("#cv-row-menu")?.getAttribute("data-bulk")).toBe("2");
    expect(item("delete")).not.toBeNull();
    expect(document.querySelector("[data-plugin-item]")).toBeNull();
    expect(actions().filter((a) => a?.startsWith("plugin."))).toEqual([]);
  });
});

describe("the header's right-click menu", () => {
  it("holds the same items, and follows the route from Home with the open conversation kept", async () => {
    router.navigate("/?c=c_1", { exact: true });
    const head = document.createElement("header");
    document.body.append(head);
    await openMore(conversation(), null, head);
    const facts: MenuFacts = { target: head, via: "mouse", at: { x: 1, y: 1 }, selection: "" };
    const entries: readonly MenuEntry[] = providerOf(head)?.(facts) ?? [];
    const ids = entries.map((e) => (e === "separator" ? "|" : e.id));
    expect(ids.slice(ids.indexOf("worktree"), ids.indexOf("rename") + 1)).toEqual(["worktree", "|", SEE_DIFF, "|", "plugin.git.push", "|", "rename"]);
    const seeDiff = entries.find((e): e is MenuAction => e !== "separator" && e.id === SEE_DIFF);
    expect(seeDiff).toMatchObject({ label: "See diff", icon: "git-compare", danger: false });

    seeDiff?.run();
    await vi.waitFor(() => { expect(here()).toBe(`${REVIEW}&c=c_1`); });
    expect(menuItemCalls()).toHaveLength(1);
    expect(router.paneParam()).toBe("git:review");
  });
});
