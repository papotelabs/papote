// @vitest-environment jsdom
// Settings' side list, its top (ui/settings/SettingsNav.tsx): the search box, whose text puts the
// pages found in place of the categories (SettingsSearch.tsx), with its keys, and "Ask the
// Settings agent" (AskSettingsAgent.tsx), which starts a conversation of the workspace with
// `papote.settings`, nothing written in its composer.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "ready", data: undefined, error: null }),
  pluginList: () => [{ id: "git", name: "Git", added: {} }, { id: "files", name: "Files", added: null }],
}));

const ring = vi.hoisted(() => vi.fn<(selector: string, root?: string | null) => void>());
vi.mock("../src/state/links", async (importOriginal) => ({ ...(await importOriginal<object>()), ring }));

const startPrepared = vi.hoisted(() => vi.fn<(preset: PresetToStart, request: PlaceRequest) => Promise<PreparedOutcome>>());
vi.mock("../src/state/preparedStart", async (importOriginal) => ({ ...(await importOriginal<object>()), startPrepared }));

import type { AgentOption } from "@bindings/AgentOption";
import { takeFlags } from "../src/state/experimental";
import { runPrepared, type PlaceRequest, type PreparedDeps, type PreparedOutcome, type PresetToStart } from "../src/state/preparedFlow";
import { SETTINGS_AGENT, askSettingsAgent } from "../src/state/settingsAgent";
import { AskSettingsAgent } from "../src/ui/settings/AskSettingsAgent";
import { SettingsNav, type NavPlace } from "../src/ui/settings/SettingsNav";

const snapshot = { workspace: { slug: "dev", name: "Dev" } } as unknown as WorkspaceSnapshot;
const HERE: NavPlace = { category: "workspace", page: "workspace/folder", plugin: null, under: false };

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  takeFlags({ remoteMarketplace: false, updates: false });
  window.history.replaceState(null, "", "/");
  startPrepared.mockReset();
  ring.mockReset();
  vi.unstubAllGlobals();
});

function mount(place: NavPlace = HERE) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(SettingsNav, { place, snapshot }), host);
  const nav = host.querySelector("nav");
  const box = host.querySelector<HTMLInputElement>("input[data-part=settings-search]");
  if (nav === null || box === null) throw new Error("no nav or no search box");
  return { nav, box };
}

function type(box: HTMLInputElement, text: string) {
  box.value = text;
  box.dispatchEvent(new InputEvent("input", { bubbles: true }));
}
const key = (el: Element, name: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true }));
const hits = (nav: Element) => [...nav.querySelectorAll<HTMLAnchorElement>("a[data-search-hit]")];
const pagesFound = (nav: Element) => hits(nav).map((a) => a.dataset.settingsLink ?? `plugin:${a.dataset.pluginSettingsLink ?? ""}`);
const groups = (nav: Element) => [...nav.querySelectorAll("[data-found-category]")].map((g) => g.getAttribute("data-found-category"));
const status = (nav: Element) => nav.querySelector("[data-part=settings-search-status]");
const here = () => `${window.location.pathname}${window.location.search}${window.location.hash}`;

describe("Settings' search box", () => {
  it("is a labelled search field above the categories, which stay until a text is typed", () => {
    const { nav, box } = mount();
    expect(box.type).toBe("search");
    expect(box.getAttribute("aria-label")).toBe("Search the settings");
    expect(nav.querySelectorAll("a[data-category]")).toHaveLength(6);
    expect(box.compareDocumentPosition(nav.querySelector("a[data-category]") as Node) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(hits(nav)).toEqual([]);
    expect(status(nav)?.textContent).toBe("");

    type(box, "   ");
    expect(nav.querySelectorAll("a[data-category]")).toHaveLength(6);
  });

  it("puts the pages found in place of the categories, each under its category", () => {
    const { nav, box } = mount();
    type(box, "limits");
    expect(nav.querySelectorAll("a[data-category]")).toHaveLength(0);
    expect(pagesFound(nav)).toEqual(["workspace/limits"]);
    expect(groups(nav)).toEqual(["workspace"]);
    expect(nav.querySelector("[data-found-category=workspace]")?.getAttribute("aria-label")).toBe("Workspace");
    expect(hits(nav)[0]?.getAttribute("href")).toBe("/settings/workspace/limits?ws=dev");
    expect(hits(nav)[0]?.querySelector("[data-part=found-card]")).toBeNull();
    expect(status(nav)?.textContent).toBe("1 page matches");
    expect(status(nav)?.className).toBe("sr-only");

    // A category's name: every page of it, closed or not.
    type(box, "security");
    expect(groups(nav)).toEqual(["security"]);
    expect(pagesFound(nav)).toEqual(["security/secrets"]);
    expect(status(nav)?.textContent).toBe("1 page matches");
  });

  it("names the card a page was found by, and leads to it", () => {
    const { nav, box } = mount();
    type(box, "idle stop");
    expect(pagesFound(nav)).toEqual(["workspace/limits"]);
    expect(hits(nav)[0]?.querySelector("[data-part=found-card]")?.textContent).toBe("Idle stop");
    expect(hits(nav)[0]?.getAttribute("href")).toBe("/settings/workspace/limits?ws=dev#idle-stop");
  });

  it("marks the page shown among the pages found", () => {
    const { nav, box } = mount();
    type(box, "workspace");
    expect(nav.querySelector("a[data-search-hit][aria-current]")?.getAttribute("data-settings-link")).toBe("workspace/folder");
  });

  it("finds a plugin added to the workspace, under Plugins", () => {
    const { nav, box } = mount();
    type(box, "git");
    expect(pagesFound(nav)).toContain("plugin:git");
    expect(nav.querySelector("a[data-plugin-settings-link=git]")?.getAttribute("href")).toBe("/settings/plugins/plugin/git?ws=dev");
    // Files is installed, not added: it has no page here.
    type(box, "files");
    expect(pagesFound(nav)).not.toContain("plugin:files");
  });

  it("says when no setting matches", () => {
    const { nav, box } = mount();
    type(box, "zzzz");
    expect(hits(nav)).toEqual([]);
    expect(nav.querySelectorAll("a[data-category]")).toHaveLength(0);
    expect(status(nav)?.textContent).toBe("No setting matches");
    expect(status(nav)?.className).not.toContain("sr-only");
    expect(status(nav)?.tagName).toBe("OUTPUT");
  });

  it("never finds MCP servers while its flag is off", () => {
    const { nav, box } = mount();
    type(box, "mcp servers");
    expect(pagesFound(nav)).not.toContain("experimental/mcp-servers");
    takeFlags({ remoteMarketplace: false, updates: false, mcpServers: true });
    expect(pagesFound(nav)).toContain("experimental/mcp-servers");
  });

  it("empties on Escape, the categories back and the key kept from what is around", () => {
    const { nav, box } = mount();
    const outside = vi.fn();
    window.addEventListener("keydown", outside);
    type(box, "limits");
    key(box, "Escape");
    expect(box.value).toBe("");
    expect(nav.querySelectorAll("a[data-category]")).toHaveLength(6);
    expect(outside).not.toHaveBeenCalled();
    // Empty already: Escape is the frame's.
    key(box, "Escape");
    expect(outside).toHaveBeenCalledTimes(1);
    window.removeEventListener("keydown", outside);
  });

  it("opens the first page found on Enter, and empties", () => {
    const { nav, box } = mount();
    type(box, "notification sounds");
    key(box, "Enter");
    expect(here()).toBe("/settings/papote/notifications?ws=dev#notifications-sounds");
    expect(box.value).toBe("");
    expect(nav.querySelectorAll("a[data-category]")).toHaveLength(6);

    // Nothing found: Enter opens nothing.
    type(box, "zzzz");
    key(box, "Enter");
    expect(here()).toBe("/settings/papote/notifications?ws=dev#notifications-sounds");
    expect(box.value).toBe("zzzz");
  });

  it("opens the page clicked, and empties", () => {
    const { nav, box } = mount();
    type(box, "security");
    hits(nav)[0]?.click();
    expect(here()).toBe("/settings/security/secrets?ws=dev");
    expect(box.value).toBe("");
    expect(hits(nav)).toEqual([]);
  });

  it("brings the card found into view again when the address already names it, by Enter or a click", () => {
    // jsdom has no CSS.escape; an anchor's charset needs none.
    vi.stubGlobal("CSS", { escape: (s: string) => s });
    const card = '[data-anchor="idle-stop"], [id="idle-stop"]';
    window.history.replaceState(null, "", "/settings/workspace/limits?ws=dev#idle-stop");
    const { nav, box } = mount();
    type(box, "idle stop");
    hits(nav)[0]?.click();
    expect(here()).toBe("/settings/workspace/limits?ws=dev#idle-stop");
    expect(ring).toHaveBeenCalledWith(card, "settings");
    expect(box.value).toBe("");

    type(box, "idle stop");
    key(box, "Enter");
    expect(ring).toHaveBeenCalledTimes(2);
    expect(ring).toHaveBeenLastCalledWith(card, "settings");

    // Another address: it moves, and the page rings what its fragment names (SettingsView).
    type(box, "notification sounds");
    key(box, "Enter");
    expect(here()).toBe("/settings/papote/notifications?ws=dev#notifications-sounds");
    expect(ring).toHaveBeenCalledTimes(2);
  });

  it("leaves a modified click to the browser, the search kept", () => {
    const { nav, box } = mount();
    type(box, "security");
    const click = new MouseEvent("click", { bubbles: true, cancelable: true, ctrlKey: true });
    const hit = hits(nav)[0];
    expect(hit).toBeDefined();
    expect(hit?.dispatchEvent(click)).toBe(true);
    expect(here()).toBe("/");
    expect(box.value).toBe("security");
    expect(ring).not.toHaveBeenCalled();
  });

  it("moves through the pages found with the arrows, and back to the box", () => {
    const { nav, box } = mount();
    type(box, "agents");
    box.focus();
    key(box, "ArrowDown");
    expect(document.activeElement).toBe(hits(nav)[0]);
    key(hits(nav)[0] as Element, "ArrowDown");
    expect(document.activeElement).toBe(hits(nav)[1]);
    key(hits(nav)[1] as Element, "ArrowUp");
    key(hits(nav)[0] as Element, "ArrowUp");
    expect(document.activeElement).toBe(box);
    // Escape on a page found empties the box and goes back to it.
    key(box, "ArrowDown");
    key(hits(nav)[0] as Element, "Escape");
    expect(box.value).toBe("");
    expect(document.activeElement).toBe(box);
  });
});

describe("Ask the Settings agent", () => {
  const chip = (root: ParentNode) => root.querySelector<HTMLButtonElement>("button[data-part=ask-settings-agent]");

  it("is a button above the categories that starts a conversation of the workspace with the Settings agent, no prompt", async () => {
    startPrepared.mockResolvedValue({ ok: true, conversation: "c_1", replaced: [], cut: false });
    const { nav } = mount();
    const button = chip(nav);
    expect(button?.textContent).toBe("Ask the Settings agent");
    expect((button as Node).compareDocumentPosition(nav.querySelector("a[data-category]") as Node) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    button?.click();
    expect(startPrepared).toHaveBeenCalledTimes(1);
    expect(startPrepared).toHaveBeenCalledWith({ plugin: "papote", choice: { agent: "papote.settings" } }, { workspace: "dev", context: {} });
    // One conversation a click: off until the first is started.
    expect(button?.disabled).toBe(true);
    await vi.waitFor(() => { expect(button?.disabled).toBe(false); });
  });

  it("stays while a text is searched", () => {
    const { nav, box } = mount();
    type(box, "zzzz");
    expect(chip(nav)).not.toBeNull();
  });

  it("is not drawn outside a workspace", () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(AskSettingsAgent, { workspace: null }), host);
    expect(chip(host)).toBeNull();
    expect(host.textContent).toBe("");
  });

  it("creates the conversation with the agent, leaves its composer empty and opens it", async () => {
    // The flow startPrepared runs (state/preparedFlow.ts), with the effects in hand.
    const create = vi.fn<PreparedDeps["create"]>().mockResolvedValue("c_9");
    const setDraft = vi.fn<PreparedDeps["setDraft"]>();
    const setNote = vi.fn<PreparedDeps["setNote"]>();
    const open = vi.fn<PreparedDeps["open"]>();
    const agents = [{ name: "assistant" }, { name: SETTINGS_AGENT }] as unknown as AgentOption[];
    const render = vi.fn<PreparedDeps["render"]>();
    const deps: PreparedDeps = { options: () => Promise.resolve({ agents, providers: undefined }), render, create, setDraft, setNote, open };
    startPrepared.mockImplementation((preset, request) => runPrepared(preset, request, deps));
    const outcome = await askSettingsAgent("dev");
    expect(outcome).toMatchObject({ ok: true, conversation: "c_9", replaced: [] });
    // No stored preset: nothing to render.
    expect(render).not.toHaveBeenCalled();
    expect(create).toHaveBeenCalledWith("dev", { agent: "papote.settings" });
    expect(setDraft).toHaveBeenCalledWith("c_9", "");
    expect(setNote).not.toHaveBeenCalled();
    expect(open).toHaveBeenCalledWith("c_9", "dev");
  });
});
