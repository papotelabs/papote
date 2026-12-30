// @vitest-environment jsdom
// A page loaded when first opened (ui/frame/PageBoundary.tsx), failing: its import rejected (a dev
// server serving a module that lacks an export) shows an alert in the page's place, the frame
// around it (the conversation, the top bar) kept; Reload reloads the window; Rebuild and restart
// asks the dev loop's controller, and only in the dev loop; another address clears it; the error
// reaches the console. And Settings' own frame around it (App.tsx), with and without a workspace.

import type { JSX } from "solid-js";
import { createComponent, createMemo, createSignal } from "solid-js";
import { render } from "solid-js/web";
import type { SetStoreFunction } from "solid-js/store";
import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from "vitest";
import type { DevLoopState } from "../src/state/devLoop";

const IDLE: DevLoopState = { active: false, buildFailedLog: null, phase: "idle", error: null, origin: null };
const stores = vi.hoisted((): { loop: unknown } => ({ loop: null }));
const fake = vi.hoisted(() => ({ request: vi.fn(), reload: vi.fn() }));
vi.mock("../src/state/devLoopStart", async () => {
  const { createStore } = await import("solid-js/store");
  const [state, set] = createStore<DevLoopState>({ active: false, buildFailedLog: null, phase: "idle", error: null, origin: null });
  stores.loop = set;
  return { devLoop: { state, request: fake.request }, reloadWindow: fake.reload };
});
// The workspace's frame: the conversation beside the page it is handed.
vi.mock("../src/ui/frame/WorkspaceView", async () => {
  const { insert } = await import("solid-js/web");
  return {
    WorkspaceView: (p: { slug: string; page: { label: string; render: (s: never) => JSX.Element } }) => {
      const frame = document.createElement("div");
      frame.dataset.frame = p.slug;
      frame.dataset.label = p.page.label;
      const page = document.createElement("div");
      const conversation = document.createElement("aside");
      conversation.dataset.standIn = "conversation";
      conversation.textContent = "The conversation";
      frame.append(page, conversation);
      insert(page, () => p.page.render(undefined as never));
      return frame;
    },
  };
});

const { PageBoundary, PageLoadError, lazyPage } = await import("../src/ui/frame/PageBoundary");
const { settingsFrame } = await import("../src/ui/App");
const { dl } = await import("../src/state/devLoopStrings");
const { et } = await import("../src/state/emptyStrings");

const setLoop = (state: Partial<DevLoopState>) => { (stores.loop as SetStoreFunction<DevLoopState>)(state); };
const STALE = "The requested module '/src/state/remotePlugins.ts' does not provide an export named 'reviewedOf'";

let dispose: (() => void) | undefined;
let logged: MockInstance<typeof console.error>;
beforeEach(() => { logged = vi.spyOn(console, "error").mockImplementation(() => undefined); });
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setLoop(IDLE);
  fake.request.mockClear();
  fake.reload.mockClear();
  logged.mockRestore();
});

/** A page whose module does not load, as Settings' did. */
const failingPage = () => lazyPage<object>(() => Promise.reject(new SyntaxError(STALE)));

/**
 * The window as App draws it: a top bar and a conversation always there, and the address's page:
 * `page` behind the boundary, or another page.
 */
function mount(page: () => JSX.Element, frame?: (failed: () => JSX.Element) => JSX.Element) {
  const [at, setAt] = createSignal<"settings" | "other">("settings");
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => {
    const top = document.createElement("header");
    top.textContent = "Top bar";
    const conversation = document.createElement("aside");
    conversation.dataset.standIn = "conversation";
    // As App's Switch: each address its own page, the last one disposed.
    const shown = createMemo(() => {
      if (at() !== "settings") {
        const other = document.createElement("p");
        other.dataset.page = "other";
        return other;
      }
      return createComponent(PageBoundary, { page: "Settings", ...(frame === undefined ? {} : { frame }), get children() { return page(); } });
    });
    return [top, conversation, shown as unknown as JSX.Element];
  }, host);
  return { host, go: setAt };
}

const alertOf = (host: HTMLElement) => host.querySelector<HTMLElement>('[role="alert"][data-view-error="page"]');
const button = (host: HTMLElement, action: string) => host.querySelector<HTMLButtonElement>(`[data-action="${action}"]`);
const failed = async (host: HTMLElement) => {
  await vi.waitFor(() => { expect(alertOf(host)).not.toBeNull(); });
  return alertOf(host) as HTMLElement;
};

describe("a page that could not be loaded", () => {
  it("says so in its place with the reason, the top bar and the conversation kept, and logs the error", async () => {
    const Page = failingPage();
    const { host } = mount(() => createComponent(Page, {}));
    const alert = await failed(host);
    expect(alert.textContent).toContain(`Settings could not be loaded: ${STALE}.`);
    expect(host.querySelector("header")?.textContent).toBe("Top bar");
    expect(host.querySelector('[data-stand-in="conversation"]')).not.toBeNull();
    expect(logged).toHaveBeenCalledWith("Settings could not be shown:", expect.any(PageLoadError));
    const error = logged.mock.calls[0]?.[1] as Error;
    expect(error.cause).toBeInstanceOf(SyntaxError);
  });

  it("Reload reloads the window; outside the dev loop there is no Rebuild and restart", async () => {
    const Page = failingPage();
    const { host } = mount(() => createComponent(Page, {}));
    await failed(host);
    expect(button(host, "page-restart")).toBeNull();
    button(host, "page-reload")?.click();
    expect(fake.reload).toHaveBeenCalledTimes(1);
    expect(fake.request).not.toHaveBeenCalled();
  });

  it("in the dev loop, Rebuild and restart asks the dev loop's controller (its pre-flight), and waits while restarting", async () => {
    setLoop({ active: true });
    const Page = failingPage();
    const { host } = mount(() => createComponent(Page, {}));
    await failed(host);
    const restart = button(host, "page-restart");
    expect(restart?.textContent).toContain(dl("act.restart"));
    restart?.click();
    expect(fake.request).toHaveBeenCalledWith("page-failed");
    expect(fake.reload).not.toHaveBeenCalled();
    setLoop({ phase: "restarting", origin: "page-failed" });
    expect(button(host, "page-restart")?.disabled).toBe(true);
    expect(host.querySelector('[data-dev-restart="restarting"]')?.textContent).toBe(dl("act.restarting"));
  });

  it("is gone on another page, and still told on coming back", async () => {
    const Page = failingPage();
    const { host, go } = mount(() => createComponent(Page, {}));
    await failed(host);
    go("other");
    expect(alertOf(host)).toBeNull();
    expect(host.querySelector('[data-page="other"]')).not.toBeNull();
    go("settings");
    expect((await failed(host)).textContent).toContain("could not be loaded");
  });

  it("a page that throws while drawn says it stopped, with the reason", () => {
    const { host } = mount(() => createComponent(() => { throw new Error("boom"); }, {}));
    expect(alertOf(host)?.textContent).toContain("Settings stopped with an error: boom.");
  });

  // A rejection may hold anything: its words are said when it has some, else that the error is unknown.
  it.each<[string, unknown, string]>([
    ["a plain string", "the network is down", "the network is down"],
    ["an empty string", "", et("failed.unknown")],
    ["an error without a message", new Error(""), et("failed.unknown")],
    ["neither an error nor words", { code: 7 }, et("failed.unknown")],
  ])("a load that fails with %s still says what it can", async (_what, reason, said) => {
    const Page = lazyPage<object>(async () => { await Promise.resolve(); throw reason; });
    const { host } = mount(() => createComponent(Page, {}));
    expect((await failed(host)).textContent).toContain(`Settings could not be loaded: ${said}.`);
  });

  it("a page that loads is drawn, nothing said", async () => {
    const Page = lazyPage<{ word: string }>(() => Promise.resolve((p: { word: string }) => { const el = document.createElement("main"); el.textContent = p.word; return el; }));
    const { host } = mount(() => createComponent(Page, { word: "Folder" }));
    await vi.waitFor(() => { expect(host.querySelector("main")?.textContent).toBe("Folder"); });
    expect(alertOf(host)).toBeNull();
    expect(logged).not.toHaveBeenCalled();
  });
});

describe("Settings' frame around its failure", () => {
  it("is the workspace's, the conversation beside the alert", async () => {
    const Page = failingPage();
    const { host } = mount(() => createComponent(Page, {}), settingsFrame(() => "dev"));
    const alert = await failed(host);
    const frame = host.querySelector<HTMLElement>('[data-frame="dev"]');
    expect(frame?.dataset.label).toBe("Settings");
    expect(frame?.contains(alert)).toBe(true);
    expect(alert.closest("main")?.dataset.pageFailed).toBe("settings");
    expect(frame?.querySelector('[data-stand-in="conversation"]')?.textContent).toBe("The conversation");
  });

  it("is the page's main alone without a workspace", async () => {
    const Page = failingPage();
    const { host } = mount(() => createComponent(Page, {}), settingsFrame(() => null));
    const alert = await failed(host);
    expect(host.querySelector("[data-frame]")).toBeNull();
    expect(alert.closest("main")).not.toBeNull();
  });
});
