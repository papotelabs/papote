// @vitest-environment jsdom
// A conversation's pills (ui/dock/MetaPills.tsx, state/conversationMeta.ts) and their right-click
// menu (ui/dock/metaMenu.ts): the pill and its tone by state, the "+N" cap, a click that opens the
// address and does not reach the row, the menu with and without an address and actions, and an
// action that runs the plugin's command with the item.

import type { Conversation } from "@bindings/Conversation";
import type { MetaItem } from "@bindings/MetaItem";
import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent } from "solid-js";
import { delegateEvents, render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { MenuAction, MenuEntry, MenuFacts } from "../src/ui/lib/contextMenu";

const world = vi.hoisted(() => ({ snapshot: undefined as PluginsSnapshot | undefined, workspaces: [] as (string | null)[] }));
const calls = vi.hoisted(() => ({ opened: [] as unknown[][], copied: [] as string[], events: [] as unknown[][] }));

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: (slug: () => string | null) => () => {
    world.workspaces.push(slug());
    return { status: "ready", error: null, errorCode: null, data: slug() === null ? undefined : world.snapshot };
  },
  deliverViewEvent: (...args: unknown[]) => { calls.events.push(args); },
}));
vi.mock("../src/state/external", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/external")>()),
  openExternal: (...args: unknown[]) => { calls.opened.push(args); return Promise.resolve("browser"); },
}));
vi.mock("../src/ui/lib/textMenu", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/ui/lib/textMenu")>()),
  copyText: (text: string) => { calls.copied.push(text); return Promise.resolve(true); },
}));

const { connection } = await import("../src/state/client");
const { MetaPills } = await import("../src/ui/dock/MetaPills");
const { metaEntries } = await import("../src/ui/dock/metaMenu");
const { metaTone, metaTooltip, metaName, metaSplit } = await import("../src/state/conversationMeta");
const { providerOf } = await import("../src/ui/lib/contextMenu");
const { SelectList } = await import("../src/ui/lib/SelectList");
const { setMenuOpener } = await import("../src/ui/lib/contextMenuListener");
const { commandViewEvent, runCommand } = await import("../src/state/shellMenu");

function plugin(id: string, commands: string[]): PluginView {
  const added: PluginGrant = { plugin: id, version: "0.1.0", permissions: {} as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt: 1, allowedTools: [], power: false };
  return {
    id, name: id, version: "0.1.0", description: "", added, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: commands.map((c) => ({ id: c, title: c, keys: [], handler: `cmd_${c}`, global: false })),
    menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
  };
}
const snapshot = (...plugins: PluginView[]): PluginsSnapshot => ({ plugins: Object.fromEntries(plugins.map((p) => [p.id, p])) });

const PR: MetaItem = {
  plugin: "git", key: "pr:o/r#123", kind: "pull-request", label: "#123", state: "open",
  url: "https://github.com/o/r/pull/123", title: "Add the pills", data: { number: 123 },
  actions: [{ id: "show-changes", label: "Show changes", command: "show-pr-changes" }],
};
const item = (over: Partial<MetaItem> = {}): MetaItem => ({ ...PR, ...over });
const conversation = (meta?: MetaItem[], workspace: string | null = "dev") =>
  ({ id: "c_1", workspace, ...(meta === undefined ? {} : { meta }) }) as unknown as Pick<Conversation, "id" | "workspace" | "meta">;

const request = vi.spyOn(connection, "request");
let dispose: (() => void) | undefined;
let selected = 0;

/** Draws the pills inside a "row" that counts the clicks reaching it. */
function draw(meta?: MetaItem[], workspace: string | null = "dev"): HTMLElement {
  // The row's click is delegated as the list's is (Solid's own), so a pill's stopPropagation stops it.
  const row = document.createElement("div") as HTMLElement & { $$click?: () => void };
  row.$$click = () => { selected += 1; };
  delegateEvents(["click"]);
  document.body.append(row);
  dispose = render(() => createComponent(MetaPills, { conversation: conversation(meta, workspace), class: "line" }), row);
  return row;
}
const pills = () => [...document.querySelectorAll<HTMLElement>("[data-meta-item]")];
const entriesOf = (el: HTMLElement): MenuEntry[] => {
  const facts: MenuFacts = { target: el, via: "mouse", at: { x: 1, y: 1 }, selection: "" };
  return [...(providerOf(el)?.(facts) ?? [])];
};
const ids = (entries: readonly MenuEntry[]) => entries.map((e) => (e === "separator" ? "|" : e.id));
const action = (entries: readonly MenuEntry[], id: string) => entries.find((e): e is MenuAction => e !== "separator" && e.id === id);

beforeEach(() => {
  world.snapshot = snapshot(plugin("git", ["show-pr-changes"]));
  world.workspaces = [];
  calls.opened = [];
  calls.copied = [];
  calls.events = [];
  selected = 0;
  request.mockImplementation(() => Promise.resolve({ value: null }));
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  request.mockReset();
});

describe("the pills", () => {
  it("draws one pill for each item, named by its label, kind and state, with the title as its tooltip", () => {
    draw([PR, item({ key: "k2", label: "#9", state: "merged", title: undefined })]);
    const [first, second] = pills();
    expect(first?.textContent).toBe("#123");
    expect(first?.getAttribute("aria-label")).toBe("#123, pull-request, open");
    expect(first?.title).toBe("Add the pills");
    expect(second?.title).toBe("#9 · merged");
    expect(document.querySelector("[data-meta]")?.className).toBe("line");
  });

  it("draws nothing, and listens to no plugin, for a conversation without items", () => {
    draw(undefined);
    draw([]);
    expect(document.querySelector("[data-meta]")).toBeNull();
    expect(world.workspaces).toEqual([]);
  });

  it("colours a pill by its state: open green, merged accent, closed and failed red, the rest neutral", () => {
    const states = ["open", "merged", "closed", "failed", "draft", "weird", undefined];
    draw(states.map((state, i) => item({ key: `k${String(i)}`, state })).slice(0, 3));
    expect(pills().map((p) => p.className.match(/(ok|accent|bad)-text|text-muted/)?.[0])).toEqual(["ok-text", "accent-text", "bad-text"]);
    expect(states.map((s) => metaTone(s))).toEqual(["ok", "accent", "bad", "bad", "neutral", "neutral", "neutral"]);
  });

  it("gives the neutral tone to a state named like an inherited property", () => {
    expect(["constructor", "toString", "__proto__", "hasOwnProperty"].map((s) => metaTone(s))).toEqual(["neutral", "neutral", "neutral", "neutral"]);
    draw([item({ state: "constructor" })]);
    expect(pills()[0]?.className).toContain("text-muted");
  });

  it("keeps three pills and says the rest as +N, naming them in its tooltip", () => {
    draw(["a", "b", "c", "d", "e"].map((label) => item({ key: label, label })));
    expect(pills()).toHaveLength(3);
    const more = document.querySelector<HTMLElement>("[data-meta-more]");
    expect(more?.textContent).toBe("+2");
    expect(more?.title).toBe("2 more: d, e");
    expect(metaSplit([PR]).rest).toEqual([]);
  });

  it("cuts a long label with an ellipsis rather than overflow", () => {
    draw([item({ label: "x".repeat(40), title: "y".repeat(200) })]);
    expect(pills()[0]?.querySelector(".truncate")?.textContent).toHaveLength(40);
  });

  it("words the tooltip and name without a title or a state", () => {
    expect(metaTooltip(item({ title: undefined, state: undefined }))).toBe("#123");
    expect(metaTooltip(item({ title: "" }))).toBe("#123 · open");
    expect(metaName(item({ state: undefined }))).toBe("#123, pull-request");
  });
});

describe("a click on a pill", () => {
  it("opens its address and does not reach the row", () => {
    draw([PR]);
    pills()[0]?.click();
    expect(calls.opened).toEqual([[PR.url, { http: true }]]);
    expect(selected).toBe(0);
    pills()[0]?.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    expect(calls.opened).toHaveLength(1);
    expect(selected).toBe(0);
  });

  it("asks for the system browser on a Ctrl or Shift click", () => {
    draw([PR]);
    pills()[0]?.dispatchEvent(new MouseEvent("click", { bubbles: true, ctrlKey: true }));
    pills()[0]?.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: true }));
    expect(calls.opened).toEqual([[PR.url, { http: true, system: true }], [PR.url, { http: true, system: true }]]);
  });

  it("opens with Enter, a link the keyboard reaches; another key does nothing", () => {
    draw([PR]);
    const pill = pills()[0];
    expect(pill?.getAttribute("role")).toBe("link");
    expect(pill?.tabIndex).toBe(0);
    pill?.dispatchEvent(new KeyboardEvent("keydown", { key: "a", bubbles: true }));
    expect(calls.opened).toEqual([]);
    pill?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(calls.opened).toHaveLength(1);
  });

  it("does nothing for a pill with neither an address nor actions, and the row still gets the click", () => {
    draw([item({ url: undefined, actions: undefined })]);
    const pill = pills()[0];
    expect(pill?.getAttribute("role")).toBe("note");
    expect(pill?.hasAttribute("tabindex")).toBe(false);
    pill?.click();
    pill?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(calls.opened).toEqual([]);
    expect(selected).toBe(1);
  });
});

describe("a pill with actions but no address", () => {
  let opened: { target: Element; via: string }[] = [];
  let unset: (() => void) | undefined;
  beforeEach(() => {
    opened = [];
    unset = setMenuOpener((target, via) => { opened.push({ target, via }); });
  });
  afterEach(() => { unset?.(); });

  it("is a menu button the keyboard reaches, whose Enter, Space and click open its own menu", () => {
    draw([item({ url: undefined })]);
    const pill = pills()[0] as HTMLElement;
    expect(pill.getAttribute("role")).toBe("button");
    expect(pill.getAttribute("aria-haspopup")).toBe("menu");
    pill.focus();
    expect(document.activeElement).toBe(pill);
    pill.dispatchEvent(new KeyboardEvent("keydown", { key: "a", bubbles: true }));
    expect(opened).toEqual([]);
    for (const key of ["Enter", " "]) pill.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
    pill.click();
    pill.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    expect(opened).toEqual([{ target: pill, via: "key" }, { target: pill, via: "key" }, { target: pill, via: "mouse" }]);
    expect(calls.opened).toEqual([]);
    expect(selected).toBe(0);
  });

  it("keeps Space to the row on a link pill", () => {
    draw([PR]);
    pills()[0]?.dispatchEvent(new KeyboardEvent("keydown", { key: " ", bubbles: true }));
    expect(calls.opened).toEqual([]);
    expect(opened).toEqual([]);
  });
});

describe("a pill inside a list row that has a menu of its own", () => {
  function drawList(meta: MetaItem[]) {
    const host = document.createElement("div");
    document.body.append(host);
    const onMenu = vi.fn();
    const onSelectionChange = vi.fn();
    dispose = render(() => createComponent(SelectList<string>, {
      label: "Conversations", items: ["c_1"], itemKey: (i) => i, onMenu, onSelectionChange,
      children: () => [createComponent(MetaPills, { conversation: conversation(meta) }), "row text"],
    }), host);
    return { host, onMenu, onSelectionChange };
  }
  const contextmenu = (el: Element | null) => el?.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));

  it("leaves a right-click on the pill's label to the pill, and one elsewhere on the row to the row", () => {
    const { host, onMenu } = drawList([PR]);
    const label = host.querySelector("[data-meta-item] .truncate");
    expect(contextmenu(label)).toBe(true);
    expect(onMenu).not.toHaveBeenCalled();
    contextmenu(host.querySelector("[role=option]"));
    expect(onMenu).toHaveBeenCalledTimes(1);
  });

  it("leaves the Menu key and Shift+F10 on a focused pill to the pill's menu, and on the row to the row's", () => {
    const { host, onMenu } = drawList([PR, item({ key: "k2", url: undefined })]);
    for (const pill of host.querySelectorAll<HTMLElement>("[data-meta-item]")) {
      for (const init of [{ key: "F10", shiftKey: true }, { key: "ContextMenu" }]) {
        pill.focus();
        const e = new KeyboardEvent("keydown", { ...init, bubbles: true, cancelable: true });
        pill.dispatchEvent(e);
        // Not taken: the shell's listener opens the menu the pill declared.
        expect(e.defaultPrevented).toBe(false);
        expect(document.activeElement).toBe(pill);
      }
    }
    expect(onMenu).not.toHaveBeenCalled();
    const row = host.querySelector<HTMLElement>("[role=option]");
    row?.focus();
    row?.dispatchEvent(new KeyboardEvent("keydown", { key: "F10", shiftKey: true, bubbles: true, cancelable: true }));
    expect(onMenu).toHaveBeenCalledTimes(1);
  });

  it("leaves a right-click on a pill with nothing to offer to the row", () => {
    const { host, onMenu } = drawList([item({ url: undefined, actions: undefined })]);
    contextmenu(host.querySelector("[data-meta-item] .truncate"));
    expect(onMenu).toHaveBeenCalledTimes(1);
  });

  it("opens the address on a left click without selecting the row", () => {
    const { host, onSelectionChange } = drawList([PR]);
    host.querySelector<HTMLElement>("[data-meta-item] .truncate")?.click();
    expect(calls.opened).toEqual([[PR.url, { http: true }]]);
    expect(onSelectionChange).not.toHaveBeenCalled();
  });
});

describe("a pill's menu", () => {
  it("offers Open in browser, Copy link, then each action, and the first two act on the address", () => {
    draw([PR]);
    const entries = entriesOf(pills()[0] as HTMLElement);
    expect(ids(entries)).toEqual(["meta-open", "meta-copy", "|", "meta-action-show-changes"]);
    expect(action(entries, "meta-action-show-changes")?.label).toBe("Show changes");
    action(entries, "meta-open")?.run();
    action(entries, "meta-copy")?.run();
    expect(calls.opened).toEqual([[PR.url, { http: true }]]);
    expect(calls.copied).toEqual([PR.url]);
  });

  it("offers only the actions without an address, and only the address without actions", () => {
    draw([item({ url: undefined, key: "a" }), item({ actions: undefined, key: "b" }), item({ url: undefined, actions: undefined, key: "c" })]);
    const [a, b, c] = pills().map(entriesOf);
    expect(ids(a ?? [])).toEqual(["meta-action-show-changes"]);
    expect(ids(b ?? [])).toEqual(["meta-open", "meta-copy"]);
    // Nothing to offer: the row's own menu answers.
    expect(c).toEqual([]);
  });

  it("runs the action's command of the item's plugin with the item as its argument", async () => {
    draw([PR]);
    action(entriesOf(pills()[0] as HTMLElement), "meta-action-show-changes")?.run();
    await vi.waitFor(() => { expect(request).toHaveBeenCalled(); });
    expect(request.mock.calls).toEqual([["plugin.runCommand", { workspace: "dev", plugin: "git", command: "show-pr-changes", context: { item: PR } }]]);
  });

  it("sends the item in the notice of an action backed by an event, and only there", async () => {
    const git = plugin("git", []);
    git.commands = [{ id: "show-pr-changes", title: "Show", keys: [], event: "show-pr", global: false }];
    world.snapshot = snapshot(git);
    draw([PR]);
    action(entriesOf(pills()[0] as HTMLElement), "meta-action-show-changes")?.run();
    expect(calls.events).toEqual([["dev", "git", "show-pr", { item: PR, source: "palette" }]]);
    // Another event command gets its notice as before, whatever context it runs with.
    const command = git.commands[0];
    if (command) await runCommand("dev", git, command, { item: PR }, "key");
    expect(calls.events.at(-1)).toEqual(["dev", "git", "show-pr", { source: "key" }]);
    expect(commandViewEvent("global", "cap", { source: "x", capture: "y", item: 1 })).toEqual({ item: 1, source: "global", capture: "cap" });
    expect(request).not.toHaveBeenCalled();
  });

  it("disables an action its plugin does not offer, and running it calls nothing", () => {
    world.snapshot = snapshot(plugin("git", []));
    draw([PR]);
    const entry = action(entriesOf(pills()[0] as HTMLElement), "meta-action-show-changes");
    expect(entry).toMatchObject({ disabled: true, detail: "git does not offer this now" });
    entry?.run();
    expect(request).not.toHaveBeenCalled();
  });

  it("disables every action for a conversation outside any workspace", () => {
    draw([PR], null);
    expect(action(entriesOf(pills()[0] as HTMLElement), "meta-action-show-changes")?.disabled).toBe(true);
  });

  it("builds its entries from the handlers it is given", () => {
    const run = vi.fn();
    const entries = metaEntries(PR, { open: vi.fn(), copy: vi.fn(), offered: () => true, run });
    action(entries, "meta-action-show-changes")?.run();
    expect(run).toHaveBeenCalledWith("show-pr-changes");
  });
});
