// @vitest-environment jsdom
// A message's right-click (ui/dock/MessageView.tsx with messageLends.ts; place
// `conversation/message`): the three copy items first, unchanged, then the items plugins lend the
// place and its prepared conversations, each block after a line; a preset starts with the message's
// facts, a plugin item runs with them; a preset naming a fact the message lacks is greyed; none
// outside a workspace. The plugins and the presets are fakes; the menu is read from the message's
// declared provider, as ContextMenuHost reads it.

import type { Message } from "@bindings/Message";
import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { MenuAction, MenuEntry } from "../src/ui/lib/contextMenu";
import type { TurnView } from "../src/ui/dock/TurnLines";
import { presetFixture } from "./preparedFixtures";

interface Held {
  snapshots: Record<string, unknown>;
  calls: [string, Record<string, unknown>][];
  presets: unknown[];
}
const h = vi.hoisted((): Held => ({ snapshots: {}, calls: [], presets: [] }));

vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  const topic = (name: () => string | null) => () => {
    const t = name();
    return { status: "ready", data: t === null ? undefined : h.snapshots[t] };
  };
  return { ...real, useTopic: topic, useWorkspace: (slug: () => string | null) => topic(() => { const s = slug(); return s === null ? null : `workspace/${s}`; }) };
});
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined }));

const { connection } = await import("../src/state/client");
const { MessageView } = await import("../src/ui/dock/MessageView");
const { useMessageLends } = await import("../src/ui/dock/messageLends");
const { providerOf, SEPARATOR } = await import("../src/ui/lib/contextMenu");
const { closeStartDialog, startDialog } = await import("../src/state/preparedDialog");

function grant(id: string): PluginGrant {
  return { plugin: id, version: "0.1.0", permissions: {} as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt: 1, allowedTools: [], power: false };
}
function plugin(id: string, menus: unknown[]): PluginView {
  return {
    id, name: `${id} plugin`, version: "0.1.0", description: "", added: grant(id), state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: menus as PluginView["menus"], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
  };
}
const SNAPSHOT: PluginsSnapshot = { plugins: { quote: plugin("quote", [
  { id: "quote", place: "conversation/message", title: "Quote in a new note", handler: "menu_quote", priority: 0, danger: false },
  { id: "elsewhere", place: "conversation/item", title: "Not here", handler: "menu_x", priority: 0, danger: false },
]) } };

const EXPLAIN = presetFixture("own.1", { title: "Explain this message", place: "conversation/message", places: ["conversation/message"], uses: { env: [], papote: [], fact: ["message", "role"], input: [] } });
const ASK = presetFixture("own.2", { title: "Ask about it", place: "conversation/message", places: ["conversation/message"], inputs: [{ name: "q", type: "text" }], needsDialog: true, uses: { env: [], papote: [], fact: ["message"], input: ["q"] } });
const HIDDEN = presetFixture("own.3", { title: "Hidden one", place: "conversation/message", places: ["conversation/message"], hidden: true });
const OTHER = presetFixture("own.4", { title: "At the New menu", place: "new-menu", places: ["new-menu"] });

const message = (blocks: Message["blocks"], role: Message["role"] = "assistant"): Message =>
  ({ id: "m_1", conversationId: "c_1", turnId: "t_1", role, status: "complete", createdAt: "2026-01-01T00:00:00Z", blocks }) as unknown as Message;
const turn = { isHead: () => false, author: () => "Agent", live: () => ({ kind: "idle" }) } as unknown as TurnView;

let dispose: (() => void) | undefined;
beforeEach(() => {
  h.snapshots = { "workspace/dev/plugins": SNAPSHOT, "workspace/dev": { prepared: null } };
  h.calls = [];
  h.presets = [EXPLAIN, ASK, HIDDEN, OTHER];
  vi.spyOn(connection, "request").mockImplementation((method: string, params: Record<string, unknown>) => {
    h.calls.push([method, params]);
    if (method === "prepared.list") return Promise.resolve({ presets: h.presets, gone: [], wandHidden: [] });
    if (method === "prepared.render") return Promise.resolve({ status: "rendered", text: "Explain", env: [], papote: {}, inputs: [], parts: [], at: "t", missingInputs: [] });
    if (method === "conversation.choices") return Promise.resolve({ agents: [], providers: [] });
    if (method === "conversation.create") return Promise.resolve({ conversation: { id: "c_new" } });
    return Promise.resolve({});
  });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  closeStartDialog();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

function draw(m: Message, workspace: string | null = "dev"): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => {
    const lends = useMessageLends(() => workspace);
    return createComponent(MessageView, { message: m, resultOf: () => undefined, turn, lends });
  }, host);
  const el = host.querySelector<HTMLElement>("[data-message]");
  if (el === null) throw new Error("no message drawn");
  return el;
}

const menuOf = (el: HTMLElement): readonly MenuEntry[] => providerOf(el)?.({ target: el, via: "mouse", at: { x: 0, y: 0 }, selection: "" }) ?? [];
const idsOf = (entries: readonly MenuEntry[]) => entries.map((e) => (e === SEPARATOR ? "|" : e.id));
const action = (entries: readonly MenuEntry[], id: string): MenuAction => {
  const found = entries.find((e): e is MenuAction => e !== SEPARATOR && e.id === id && !("items" in e));
  if (!found) throw new Error(`no ${id}`);
  return found;
};
const TEXT: Message["blocks"] = [{ type: "text", text: "The build **fails** on main." }];

describe("a message's right-click", () => {
  it("keeps its copy items first, then the plugins' items and the presets of the place, each block after a line", async () => {
    const el = draw(message(TEXT));
    await vi.waitFor(() => { expect(idsOf(menuOf(el))).toContain("prepared.own.1"); });
    expect(idsOf(menuOf(el))).toEqual([
      "copy-text", "copy-markdown", "|", "copy-message-link",
      "|", "|", "quote.quote",
      "|", "|", "prepared.own.1", "prepared.own.2",
    ]);
    expect(action(menuOf(el), "quote.quote").label).toBe("Quote in a new note");
    expect(action(menuOf(el), "prepared.own.1").label).toBe("Explain this message");
  });

  it("starts a preset with the message's facts, at the place as the core holds it", async () => {
    const el = draw(message(TEXT));
    await vi.waitFor(() => { expect(idsOf(menuOf(el))).toContain("prepared.own.1"); });
    action(menuOf(el), "prepared.own.1").run();
    await vi.waitFor(() => { expect(h.calls.some(([m]) => m === "conversation.create")).toBe(true); });
    const rendered = h.calls.find(([m]) => m === "prepared.render")?.[1];
    expect(rendered).toMatchObject({
      workspace: "dev", preset: "own.1", place: "conversation/message",
      facts: { conversation: "c_1", message: "The build **fails** on main.", role: "assistant" },
    });
  });

  it("opens the Start dialog for a preset with inputs, with the same facts", async () => {
    const el = draw(message(TEXT, "user"));
    await vi.waitFor(() => { expect(idsOf(menuOf(el))).toContain("prepared.own.2"); });
    action(menuOf(el), "prepared.own.2").run();
    expect(startDialog()?.request).toMatchObject({ workspace: "dev", place: "conversation/message", facts: { conversation: "c_1", role: "user" } });
  });

  it("runs a plugin's item with the message's facts", async () => {
    const el = draw(message(TEXT));
    await vi.waitFor(() => { expect(idsOf(menuOf(el))).toContain("quote.quote"); });
    action(menuOf(el), "quote.quote").run();
    await vi.waitFor(() => { expect(h.calls.some(([m]) => m === "plugin.runMenuItem")).toBe(true); });
    expect(h.calls.find(([m]) => m === "plugin.runMenuItem")?.[1]).toEqual({
      workspace: "dev", plugin: "quote", item: "quote", place: "conversation/message",
      context: { conversation: "c_1", message: "The build **fails** on main.", role: "assistant" },
    });
  });

  it("greys a preset naming the message's text on a message with none", async () => {
    const el = draw(message([{ type: "tool_use", id: "x", name: "read", input: {} }] as unknown as Message["blocks"]));
    await vi.waitFor(() => { expect(idsOf(menuOf(el))).toContain("prepared.own.1"); });
    const explain = action(menuOf(el), "prepared.own.1");
    expect(explain.disabled).toBe(true);
    expect(explain.detail).toContain("message");
    expect(action(menuOf(el), "copy-text").disabled).toBe(true);
  });

  it("has the copy items alone outside any workspace", () => {
    const el = draw(message(TEXT), null);
    expect(idsOf(menuOf(el))).toEqual(["copy-text", "copy-markdown", "|", "copy-message-link"]);
  });
});
