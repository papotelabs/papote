// @vitest-environment jsdom
// The exact text a reply's model call was sent (state/promptText.ts), opened from its Instructions
// popover (ui/dock/PromptSourcesButton.tsx): a button beside each file's fingerprint and one on the
// "Whole text sent" line, only when the Files plugin is added to the conversation's workspace. A
// press closes the popover, reads the text (`conversation.promptText`), hands it to Files
// (`sent.keep`, a null one too), then goes to the Files tab; a failed call is a toast, and nothing moves.

import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { PromptSource } from "@bindings/PromptSource";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { connection } from "../src/state/client";
import type { PromptView } from "../src/state/promptSources";
import { KEEP_HANDLER, openSentText, sentHref, sentTab } from "../src/state/promptText";
import { navigate } from "../src/state/router";
import { toasts } from "../src/state/toasts";
import { PromptSourcesButton } from "../src/ui/dock/PromptSourcesButton";
import { LinkScopeContext, type LinkScope } from "../src/ui/links/linkContext";
import { powerPlugin, snapshotOf } from "./powerFixtures";

const fp = (c: string) => c.repeat(40);
const RULES: PromptSource = { kind: "rules", origin: { kind: "papote" }, path: "crates/papote-core/src/rules.md", fingerprint: fp("a") };
const PERMS: PromptSource = { kind: "permissions", origin: { kind: "papote" }, path: "crates/papote-core/src/permissions.md", fingerprint: fp("b") };
const WS: PromptSource = { kind: "workspaceInstructions", origin: { kind: "workspace" }, path: ".papote/instructions.md", fingerprint: fp("c") };
const WHOLE = fp("2");
/** A reply made at 5000 ms, the call before at 3000 ms: PERMS was removed, WS added. */
const VIEW: PromptView = {
  sources: { fingerprint: WHOLE, sources: [RULES, WS] },
  at: 5000,
  beforeAt: 3000,
  changes: [{ change: "removed", source: PERMS }, { change: "added", source: WS }],
};

/** A plugin with one tab named as its id; `added` false: found, not added to the workspace. */
function plugin(id: string, added = true): PluginView {
  return { ...powerPlugin(id, {}, { power: false, added }), tabs: [{ id, title: id, view: "views/tab.js" }] };
}
const WITH_FILES = snapshotOf(plugin("git"), plugin("files"));
const WITHOUT_FILES = snapshotOf(plugin("git"), plugin("files", false));

const request = vi.fn<(method: string, params: Record<string, unknown>) => Promise<unknown>>();
vi.spyOn(connection, "request").mockImplementation(((method: string, params: Record<string, unknown>) => request(method, params)));

const HERE = "/w/dev/git?c=c_1";
const here = () => location.pathname + location.search;
/** The address as its path and its parameters. */
const there = () => ({ path: location.pathname, query: Object.fromEntries(new URLSearchParams(location.search)) });

let dispose: (() => void) | undefined;
let host: HTMLElement;

beforeEach(() => {
  vi.stubGlobal("ResizeObserver", class { observe() { /* nothing to measure */ } disconnect() { /* nothing held */ } });
  navigate(HERE, { exact: true });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  request.mockReset();
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
  vi.unstubAllGlobals();
});

/** Draws the button in a conversation's scope and opens its popover. */
function openPopover(plugins: PluginsSnapshot | undefined, workspace: string | null = "dev"): HTMLButtonElement {
  const scope: LinkScope = { workspace: () => workspace, conversation: () => "c_1", plugins: () => plugins };
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(
    () => createComponent(LinkScopeContext.Provider, { value: scope, get children() { return createComponent(PromptSourcesButton, { message: "m_1", view: VIEW }); } }),
    host,
  );
  const button = host.querySelector<HTMLButtonElement>('button[data-action="prompt-sources"]');
  if (!button) throw new Error("no button");
  button.click();
  return button;
}
const panel = () => document.querySelector<HTMLElement>("[data-prompt-sources]");
const seeButtons = () => [...(panel()?.querySelectorAll<HTMLButtonElement>('button[data-action^="see-sent"]') ?? [])];
/** The button of the file at `path`, in the list of files (`changes`: in the changed ones). */
function seeOf(path: string, changes = false): HTMLButtonElement {
  const rows = [...(panel()?.querySelectorAll<HTMLElement>(`[data-prompt-source="${path}"]`) ?? [])];
  const button = rows.find((r) => (r.closest("[data-prompt-changes]") !== null) === changes)?.querySelector<HTMLButtonElement>('button[data-action="see-sent"]');
  if (!button) throw new Error(`no button for ${path}`);
  return button;
}
const seeWhole = () => panel()?.querySelector<HTMLButtonElement>('button[data-action="see-sent-whole"]');
/** Papote kept `text` (null: none) and Files takes it. */
function answering(text: string | null): void {
  request.mockImplementation((method) => Promise.resolve(method === "conversation.promptText" ? { text } : { value: { stored: text !== null } }));
}

describe("the tab that shows a text sent", () => {
  it("is the Files plugin's, when it is added to the workspace", () => {
    expect(sentTab(WITH_FILES)).toBe("files");
    expect(sentTab(WITHOUT_FILES)).toBeNull();
    expect(sentTab(snapshotOf(plugin("git")))).toBeNull();
    expect(sentTab(undefined)).toBeNull();
  });

  it("is addressed by the fingerprint, the file's name and the reply's time, the name left out for the whole set", () => {
    const sent = { workspace: "dev", conversation: "c_1", fingerprint: fp("c"), name: WS.path, at: 5000.7 };
    expect(sentHref("files", sent)).toBe(`/w/dev/files?sent=${fp("c")}&name=.papote%2Finstructions.md&at=5000`);
    expect(sentHref("files", { ...sent, name: null })).toBe(`/w/dev/files?sent=${fp("c")}&at=5000`);
  });
});

describe("the buttons that show a text sent", () => {
  it("are not drawn without the Files plugin, nor outside a workspace", () => {
    openPopover(WITHOUT_FILES);
    expect(panel()?.querySelectorAll("[data-prompt-source]").length).toBe(4);
    expect(seeButtons()).toEqual([]);
    dispose?.();
    openPopover(undefined);
    expect(seeButtons()).toEqual([]);
    dispose?.();
    openPopover(WITH_FILES, null);
    expect(seeButtons()).toEqual([]);
  });

  it("stand beside each file's fingerprint, the changed ones too, and on the whole text's line", () => {
    openPopover(WITH_FILES);
    expect(seeButtons().map((b) => b.getAttribute("aria-label"))).toEqual([
      "See the text sent", "See the text sent", "See the text sent", "See the text sent", "See the whole instructions sent",
    ]);
    expect(seeButtons().every((b) => b.title === b.getAttribute("aria-label") && b.type === "button" && b.tabIndex === 0)).toBe(true);
    // After the fingerprint's copy button, in the same group.
    expect(seeOf(RULES.path).previousElementSibling?.previousElementSibling?.getAttribute("aria-label")).toBe("Copy the fingerprint");
    expect(seeWhole()?.closest("p")?.textContent).toContain("Whole text sent");
  });

  it("read the file's text, hand it to Files, then open the Files tab, the popover closed", async () => {
    const seen: string[] = [];
    request.mockImplementation((method) => {
      // Nothing has moved while the text is read and kept.
      seen.push(`${method} ${here()}`);
      return Promise.resolve(method === "conversation.promptText" ? { text: "Be brief.\r\n" } : { value: { stored: true } });
    });
    openPopover(WITH_FILES);
    seeOf(WS.path).click();
    expect(panel()).toBeNull();
    await vi.waitFor(() => { expect(there().path).toBe("/w/dev/files"); });
    expect(request.mock.calls).toEqual([
      ["conversation.promptText", { conversation: "c_1", fingerprint: fp("c") }],
      ["plugin.call", { workspace: "dev", plugin: "files", handler: KEEP_HANDLER, args: { fingerprint: fp("c"), text: "Be brief.\r\n" } }],
    ]);
    expect(seen).toEqual([`conversation.promptText ${HERE}`, `plugin.call ${HERE}`]);
    // The open conversation stays.
    expect(there().query).toEqual({ sent: fp("c"), name: WS.path, at: "5000", c: "c_1" });
  });

  it("open the whole instruction set without a name", async () => {
    answering("You are Papote.");
    openPopover(WITH_FILES);
    seeWhole()?.click();
    expect(panel()).toBeNull();
    await vi.waitFor(() => { expect(there().path).toBe("/w/dev/files"); });
    expect(request.mock.calls[0]).toEqual(["conversation.promptText", { conversation: "c_1", fingerprint: WHOLE }]);
    expect(request.mock.calls[1]?.[1].args).toEqual({ fingerprint: WHOLE, text: "You are Papote." });
    expect(there().query).toEqual({ sent: WHOLE, at: "5000", c: "c_1" });
  });

  it("open a removed file as the call before was sent it", async () => {
    answering("May read.");
    openPopover(WITH_FILES);
    seeOf(PERMS.path, true).click();
    await vi.waitFor(() => { expect(there().path).toBe("/w/dev/files"); });
    expect(there().query).toEqual({ sent: fp("b"), name: PERMS.path, at: "3000", c: "c_1" });
  });

  it("still open a text Papote did not keep, the null handed to Files", async () => {
    answering(null);
    openPopover(WITH_FILES);
    seeOf(RULES.path).click();
    await vi.waitFor(() => { expect(there().path).toBe("/w/dev/files"); });
    expect(request.mock.calls[1]).toEqual(["plugin.call", { workspace: "dev", plugin: "files", handler: KEEP_HANDLER, args: { fingerprint: fp("a"), text: null } }]);
    expect(there().query).toEqual({ sent: fp("a"), name: RULES.path, at: "5000", c: "c_1" });
    expect(toasts.list).toEqual([]);
  });

  it("say a failed read in a toast, and go nowhere", async () => {
    request.mockRejectedValue(new RpcFailure({ code: codes.disconnected, message: "socket closed" }));
    openPopover(WITH_FILES);
    seeOf(RULES.path).click();
    expect(panel()).toBeNull();
    await vi.waitFor(() => { expect(toasts.list.length).toBe(1); });
    const toast = toasts.list[0];
    expect(toast?.kind === "view" && toast.view).toMatchObject({ tone: "danger", from: "Papote", text: "The text sent could not be opened: Not connected to Papote's backend. Try again once it is back." });
    expect(request).toHaveBeenCalledTimes(1);
    expect(here()).toBe(HERE);
  });

  it("say a refusal of Files in a toast too, one toast for one text", async () => {
    request.mockImplementation((method) => (method === "conversation.promptText" ? Promise.resolve({ text: "x" }) : Promise.reject(new Error("the plugin is not running"))));
    const sent = { workspace: "dev", conversation: "c_1", fingerprint: fp("a"), name: RULES.path, at: 1 };
    await openSentText(sent, "files");
    await openSentText(sent, "files");
    expect(toasts.list.map((t) => t.kind === "view" && t.view.text)).toEqual(["The text sent could not be opened: the plugin is not running"]);
    expect(here()).toBe(HERE);
  });
});

describe("a person who moves while the text is read and kept", () => {
  const sent = { workspace: "dev", conversation: "c_1", fingerprint: fp("a"), name: RULES.path, at: 5000 };
  const calls = [
    ["conversation.promptText", { conversation: "c_1", fingerprint: fp("a") }],
    ["plugin.call", { workspace: "dev", plugin: "files", handler: KEEP_HANDLER, args: { fingerprint: fp("a"), text: "x" } }],
  ];

  it("is taken to the Files tab when the address is the one the button was pressed at", async () => {
    answering("x");
    await openSentText(sent, "files");
    expect(request.mock.calls).toEqual(calls);
    expect(there()).toEqual({ path: "/w/dev/files", query: { sent: fp("a"), name: RULES.path, at: "5000", c: "c_1" } });
  });

  it("stays in the other workspace they went to, the text kept in Files all the same", async () => {
    const elsewhere = "/w/other/git?c=c_9";
    request.mockImplementation((method) => {
      // The person opens another workspace's conversation while Files takes the text.
      if (method === "plugin.call") navigate(elsewhere, { exact: true });
      return Promise.resolve(method === "conversation.promptText" ? { text: "x" } : { value: { stored: true } });
    });
    await openSentText(sent, "files");
    expect(request.mock.calls).toEqual(calls);
    expect(here()).toBe(elsewhere);
    expect(toasts.list).toEqual([]);
  });

  it("stays on another conversation of the same workspace too", async () => {
    const elsewhere = "/w/dev/git?c=c_2";
    request.mockImplementation((method) => {
      if (method === "conversation.promptText") navigate(elsewhere, { exact: true });
      return Promise.resolve(method === "conversation.promptText" ? { text: "x" } : { value: { stored: true } });
    });
    await openSentText(sent, "files");
    expect(request.mock.calls).toEqual(calls);
    expect(here()).toBe(elsewhere);
  });
});
