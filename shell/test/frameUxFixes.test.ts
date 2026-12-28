// @vitest-environment jsdom
// The frame's smaller behaviours: a rail item's tooltip (after a delay under the pointer, at once
// with the keyboard, not after a press), a plugin view that fails in the top bar (one automatic
// retry, then one warning icon with a menu per view), a status item without a value (its plain
// title), and the pane bar's "needs you" name.

import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent, createRoot, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>(() => Promise.resolve("c_new")));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

import type { ViewState } from "../src/plugins/runtimeTypes";
import { railNeedsYouName } from "../src/state/conversationListStrings";
import { Rail, RAIL_TIP_DELAY_MS } from "../src/ui/lib/Rail";
import { RAN_WELL_MS, createAutoRetry } from "../src/ui/plugins/barFailure";
import { PluginStatusItems } from "../src/ui/plugins/StatusItems";
import { ViewFailed } from "../src/ui/plugins/ViewFailed";

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  startConversation.mockReset();
  startConversation.mockImplementation(() => Promise.resolve("c_new"));
  vi.useRealTimers();
});

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw as () => Element, host);
  return host;
}

describe("a rail item's tooltip", () => {
  function rail() {
    vi.useFakeTimers();
    const host = mount(() => createComponent(Rail, {
      label: "Panes",
      items: [{ key: "files", label: "Files", detail: "Shown" }, { key: "chat", label: "Conversations" }],
    }));
    const button = (key: string) => host.querySelector<HTMLButtonElement>(`button[data-key="${key}"]`) as HTMLButtonElement;
    const shown = () => [...host.querySelectorAll<HTMLElement>(".ui-rail-tip[data-shown]")].map((t) => t.closest<HTMLElement>("button")?.dataset.key);
    const point = (key: string, type: "pointerenter" | "pointerleave" | "pointerdown") => button(key).dispatchEvent(new Event(type, { bubbles: type === "pointerdown" }));
    return { host, button, shown, point };
  }

  it("waits under the pointer, and leaves with it", () => {
    const r = rail();
    r.point("files", "pointerenter");
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS - 1);
    expect(r.shown()).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(r.shown()).toEqual(["files"]);
    r.point("files", "pointerleave");
    expect(r.shown()).toEqual([]);
    // A pointer that only passes over shows none.
    r.point("chat", "pointerenter");
    r.point("chat", "pointerleave");
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS);
    expect(r.shown()).toEqual([]);
  });

  it("stays away after a press until the pointer has left", () => {
    const r = rail();
    r.point("files", "pointerenter");
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS);
    r.point("files", "pointerdown");
    expect(r.shown()).toEqual([]);
    r.point("files", "pointerenter");
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS);
    expect(r.shown()).toEqual([]);
    r.point("files", "pointerleave");
    r.point("files", "pointerenter");
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS);
    expect(r.shown()).toEqual(["files"]);
  });

  it("comes at once with keyboard focus, follows the arrows, and Escape or a blur hides it", () => {
    const r = rail();
    const keyboard = vi.spyOn(Element.prototype, "matches").mockImplementation((selector) => selector === ":focus-visible");
    r.button("files").focus();
    expect(r.shown()).toEqual(["files"]);
    r.button("files").dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true, cancelable: true }));
    expect(r.shown()).toEqual(["chat"]);
    r.button("chat").dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(r.shown()).toEqual([]);
    r.button("files").focus();
    r.button("files").blur();
    expect(r.shown()).toEqual([]);
    // A pointer's press focuses the button too: no tooltip for it.
    keyboard.mockImplementation(() => false);
    r.button("chat").focus();
    expect(r.shown()).toEqual([]);
    keyboard.mockRestore();
  });
});

describe("a view that fails in the top bar", () => {
  const FAILED: ViewState = { kind: "failed", reason: "boom" };
  const DRAWN: ViewState = { kind: "running", drawn: true };
  const LOADING: ViewState = { kind: "loading" };

  function retrying(enabled: boolean) {
    vi.useFakeTimers();
    return createRoot((stop) => {
      const [state, setState] = createSignal<ViewState>(DRAWN);
      // A reload replaces the view's runtime: it loads again.
      const reload = vi.fn<() => void>(() => { setState(LOADING); });
      const retry = createAutoRetry({ enabled: () => enabled, state, reload });
      return { retry, reload, setState, stop };
    });
  }

  it("is started again once by itself, then shows its failure: never a loop", () => {
    const t = retrying(true);
    t.setState(FAILED);
    expect(t.reload).toHaveBeenCalledTimes(1);
    expect(t.retry.failed()).toBeNull();
    t.setState(FAILED);
    expect(t.reload).toHaveBeenCalledTimes(1);
    expect(t.retry.failed()).toEqual(FAILED);
    t.stop();
  });

  it("has its retry back once it stayed drawn, or when the person reloads", () => {
    const t = retrying(true);
    t.setState(FAILED);
    // Drawn, then failed before it ran well: no second retry.
    t.setState(DRAWN);
    vi.advanceTimersByTime(RAN_WELL_MS - 1);
    t.setState(FAILED);
    vi.advanceTimersByTime(RAN_WELL_MS);
    expect(t.reload).toHaveBeenCalledTimes(1);
    expect(t.retry.failed()).toEqual(FAILED);
    // The person's Reload: one more automatic retry for the next failure.
    t.retry.reload();
    expect(t.reload).toHaveBeenCalledTimes(2);
    t.setState(DRAWN);
    t.setState(FAILED);
    expect(t.reload).toHaveBeenCalledTimes(3);
    // It ran well: the retry is back by itself.
    t.setState(DRAWN);
    vi.advanceTimersByTime(RAN_WELL_MS);
    t.setState(FAILED);
    expect(t.reload).toHaveBeenCalledTimes(4);
    t.stop();
  });

  it("is not retried in another slot: its failure shows at once", () => {
    const t = retrying(false);
    t.setState(FAILED);
    expect(t.reload).not.toHaveBeenCalled();
    expect(t.retry.failed()).toEqual(FAILED);
    t.retry.reload();
    expect(t.reload).toHaveBeenCalledTimes(1);
    t.stop();
  });

  function bar() {
    const reloads = [vi.fn<() => void>(), vi.fn<() => void>(), vi.fn<() => void>()] as const;
    const failed = (plugin: string, path: string, onReload: () => void) =>
      createComponent(ViewFailed, { pluginName: plugin, plugin, path, view: "shell.status", reason: "boom", compact: true, inBar: true, onReload });
    const host = mount(() => [failed("git", "chip.js", reloads[0]), failed("git", "chip.js", reloads[1]), failed("shot", "cam.js", reloads[2])]);
    const buttons = () => [...host.querySelectorAll<HTMLButtonElement>('[data-action="view-failed-menu"]')];
    const item = (action: string) => document.querySelector<HTMLElement>(`[data-menu="view-failed"] [data-action="${action}"]`);
    return { host, reloads, buttons, item };
  }

  it("shows one warning icon per plugin view, said once, whose Reload starts every one of them again", () => {
    const b = bar();
    expect(b.buttons().map((x) => x.getAttribute("aria-label"))).toEqual(["git's view failed: boom", "shot's view failed: boom"]);
    expect([...b.host.querySelectorAll('[role="alert"]')].map((a) => a.textContent)).toEqual(["git's view failed: boom", "shot's view failed: boom"]);
    // The line of the other slots is not drawn in the bar.
    expect(b.host.textContent).not.toContain("Reload");
    b.buttons()[0]?.click();
    expect(b.buttons()[0]?.getAttribute("aria-expanded")).toBe("true");
    b.item("reload-view")?.click();
    expect(b.reloads.map((r) => r.mock.calls.length)).toEqual([1, 1, 0]);
  });

  it("investigates from its menu, and says why when that could not start", async () => {
    const b = bar();
    b.buttons()[1]?.click();
    b.item("investigate")?.click();
    await vi.waitFor(() => { expect(startConversation).toHaveBeenCalledTimes(1); });
    expect(startConversation.mock.calls[0]?.[1]).toContain("shot's view failed: boom");
    startConversation.mockImplementation(() => Promise.reject(new Error("the server is gone")));
    b.buttons()[1]?.click();
    b.item("investigate")?.click();
    await vi.waitFor(() => { expect(b.buttons()[1]?.title).toContain("the server is gone"); });
    expect(b.buttons()[1]?.getAttribute("aria-label")).toBe("shot's view failed: boom");
  });

  it("keeps its line, with Reload and Investigate, in the other slots", () => {
    const onReload = vi.fn<() => void>();
    const host = mount(() => createComponent(ViewFailed, { pluginName: "git", reason: "boom", compact: true, onReload }));
    expect(host.querySelector('[data-action="view-failed-menu"]')).toBeNull();
    host.querySelector<HTMLButtonElement>('[data-action="reload-view"]')?.click();
    expect(onReload).toHaveBeenCalledTimes(1);
    expect(host.querySelector('[data-action="investigate"]')).not.toBeNull();
  });
});

describe("a status item without a value", () => {
  function plugin(state: PluginView["state"]): PluginView {
    return {
      id: "sync", name: "Sync", version: "0.1.0", description: "", added: null, state, keepAlive: false, error: null,
      keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], cards: [], panes: [],
      status: [{ id: "state", title: "Sync state", side: "right" } as unknown as PluginView["status"][number]],
      commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
    };
  }
  const item = (state: PluginView["state"]) => {
    const snapshot: PluginsSnapshot = { plugins: { sync: plugin(state) } };
    const host = mount(() => createComponent(PluginStatusItems, { workspace: "dev", snapshot, place: "right" }));
    return { host, status: host.querySelector<HTMLElement>('[data-status="sync.state"]') as HTMLElement };
  };

  it("shows its plain title, busy only while its plugin starts", () => {
    const running = item("running");
    expect(running.status.textContent.trim()).toBe("Sync state");
    expect(running.status.hasAttribute("aria-busy")).toBe(false);
    expect(running.host.querySelector("[data-plugin-idle]")).toBeNull();
    dispose?.();
    expect(item("starting").status.getAttribute("aria-busy")).toBe("true");
  });

  it("is muted, never faded, while its plugin is stopped for being idle", () => {
    const idle = item("stopped-idle");
    const wrap = idle.host.querySelector<HTMLElement>("[data-plugin-idle]") as HTMLElement;
    expect(wrap.className).toContain("text-muted");
    expect(wrap.className).not.toContain("opacity");
    expect(wrap.textContent).toContain("Sync state");
    expect(wrap.querySelector(".sr-only")?.textContent).toContain("Sync");
  });
});

describe("the pane bar's Conversations button", () => {
  it("is named for how many conversations need the person, in the singular and the plural", () => {
    expect(railNeedsYouName(1)).toBe("Conversations: 1 needs you");
    expect(railNeedsYouName(3)).toBe("Conversations: 3 need you");
  });
});
