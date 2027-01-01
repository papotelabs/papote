// @vitest-environment jsdom
// A pane's badge on the rail (Panes.tsx `usePaneBadge`): asked when its button appears and when its
// plugin's state or its workspace's folder changes, but not when the plugin stops for being idle, for a handler call would
// restart it (wiki: Plugin runtime, "The idle stop"; Plugin manifest, `shell.pane` `badge`).

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginState } from "@bindings/PluginState";
import type { PluginView } from "@bindings/PluginView";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PluginPane } from "../src/plugins/contributions";

const fakes = vi.hoisted(() => ({
  call: vi.fn<(workspace: string, plugin: string, handler: string, args: unknown) => Promise<unknown>>(),
}));

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  callPlugin: fakes.call,
}));

const folder = vi.hoisted((): { bump: () => void } => ({ bump: () => undefined }));
vi.mock("../src/state/folderEpoch", async () => {
  const { createSignal: signal } = await import("solid-js");
  const [n, setN] = signal(0);
  folder.bump = () => { setN((x) => x + 1); };
  return { folderEpoch: () => n() };
});

const { PaneRail } = await import("../src/ui/plugins/Panes");

const grant = { plugin: "mail" } as unknown as PluginGrant;
function paneOf(state: PluginState): PluginPane {
  const pane = { id: "inbox", title: "Inbox", bar: "tab:mail" as const, view: "views/inbox.js", badge: { handler: "unread" } };
  const plugin: PluginView = {
    id: "mail", name: "Mail", version: "0.1.0", description: "", added: grant, state, keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [pane],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
  };
  return { plugin, pane, key: "mail:inbox" };
}

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; fakes.call.mockReset(); });

const flush = async () => { for (let i = 0; i < 3; i++) await new Promise((r) => setTimeout(r, 0)); };

describe("a pane's badge", () => {
  it("is not asked again when its plugin stops for being idle, and keeps its last value", async () => {
    fakes.call.mockResolvedValue({ text: "3", tone: "primary" });
    const [panes, setPanes] = createSignal([paneOf("running")]);
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(PaneRail, {
      workspace: "w", owner: "mail", open: null, onPick: () => undefined,
      get panes() { return panes(); },
    }), host);
    await flush();
    expect(fakes.call).toHaveBeenCalledTimes(1);
    expect(host.textContent).toContain("3");

    setPanes([paneOf("stopped-idle")]);
    await flush();
    expect(fakes.call).toHaveBeenCalledTimes(1);
    expect(host.textContent).toContain("3");

    // Started again by something else: asked again.
    setPanes([paneOf("running")]);
    await flush();
    expect(fakes.call).toHaveBeenCalledTimes(2);
  });

  it("is asked again when the workspace's folder changes to another, idle or not", async () => {
    fakes.call.mockResolvedValue({ text: "3", tone: "primary" });
    const [panes, setPanes] = createSignal([paneOf("running")]);
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(PaneRail, {
      workspace: "w", owner: "mail", open: null, onPick: () => undefined,
      get panes() { return panes(); },
    }), host);
    await flush();
    expect(fakes.call).toHaveBeenCalledTimes(1);
    fakes.call.mockResolvedValue({ text: "7", tone: "primary" });
    folder.bump();
    await flush();
    expect(fakes.call).toHaveBeenCalledTimes(2);
    expect(host.textContent).toContain("7");
    setPanes([paneOf("stopped-idle")]);
    await flush();
    folder.bump();
    await flush();
    expect(fakes.call).toHaveBeenCalledTimes(3);
  });

  // QA: viewing a conversation's worktree, the Changes badge still counted the main checkout's files.
  it("counts the worktree the tab views, asked again when it changes, no count kept from the other folder", async () => {
    const { navigate } = await import("../src/state/router");
    navigate("/w/w/mail", { exact: true });
    fakes.call.mockResolvedValue({ text: "2", tone: "primary" });
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(PaneRail, { workspace: "w", owner: "mail", open: null, onPick: () => undefined, panes: [paneOf("running")] }), host);
    await vi.waitFor(() => { expect(host.textContent).toContain("2"); });
    expect(fakes.call).toHaveBeenLastCalledWith("w", "mail", "unread", { pane: "inbox" });
    let answer: (v: unknown) => void = () => undefined;
    fakes.call.mockReturnValue(new Promise((resolve) => { answer = resolve; }));
    navigate("/w/w/mail?wt=hello-2", { exact: true });
    expect(fakes.call).toHaveBeenLastCalledWith("w", "mail", "unread", { pane: "inbox", folder: "hello-2" });
    expect(host.textContent).not.toContain("2");
    answer({ text: "" });
    navigate("/w/w/mail", { exact: true });
    expect(fakes.call).toHaveBeenLastCalledWith("w", "mail", "unread", { pane: "inbox" });
  });
});
