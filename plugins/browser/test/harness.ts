// Shared by the Browser tab's tests: a fake backend that keeps a list of tabs as the real one does,
// and helpers to start the view against a stand-in shell and read what it drew.

import { afterEach, beforeEach, expect, vi } from "vitest";
import type { Tab } from "../views/tabsModel.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

export interface WireTab {
  id: string;
  page: { tab: number } | { conversation: string };
  owner: "person" | { conversation: string };
  url: string;
  title: string;
  favicon: string | null;
  loading: boolean;
  active: boolean;
  closed: boolean;
  shares: { conversation: string; level: "read" | "control"; site: string; duration: "turn" | "untilStopped" }[];
  access: null;
  /** The engine's code while the tab shows the engine's error page. */
  loadError?: string;
  /** While `loading`, where the main frame's navigation goes; absent from an older core. */
  loadingUrl?: string;
}

/** A tab of the person's, `t<n>`. */
export function person(n: number, over: Partial<WireTab> = {}): WireTab {
  return { id: `t${n}`, page: { tab: n }, owner: "person", url: `http://localhost:517${n}/`, title: `Page ${n}`, favicon: null, loading: false, active: false, closed: false, shares: [], access: null, ...over };
}

/** An agent's page, named by its conversation. */
export function agentPage(conversation = "c_abc123def", over: Partial<WireTab> = {}): WireTab {
  return { ...person(0), id: conversation, page: { conversation }, owner: { conversation }, url: "https://docs.rs/serde", title: "serde", ...over };
}

/** A tab as the view reads it (tabsModel.ts `Tab`), the person's `t1` by default. */
export const modelTab = (over: Partial<Tab> = {}): Tab => ({ id: "t1", page: { tab: 1 }, agent: null, url: "http://localhost:5173/", title: "", loading: false, closed: false, shares: [], loadError: null, loadingUrl: null, ...over });

export const at = (url: string, over: Record<string, unknown> = {}) => ({ url, title: "", canGoBack: false, canGoForward: false, ...over });

/** What the fake backend holds. */
export interface World {
  tabs: WireTab[];
  active: string | null;
  conversations?: { id: string; title: string }[];
}

export const list = (w: World) => ({ tabs: w.tabs, active: w.active });

/** The Browser backend's `page.*` calls over `world`, with `overrides` replacing any. */
export function backend(world: World, overrides: Record<string, Handler> = {}): Record<string, Handler> {
  const find = (id: unknown) => world.tabs.find((t) => t.id === id);
  let next = 100;
  return {
    "page.tabs": () => list(world),
    "page.tab_new": () => {
      const t = person(next, { url: "about:blank", title: "" });
      next += 1;
      world.tabs.push(t);
      world.active = t.id;
      return t;
    },
    "page.tab_close": (a) => {
      world.tabs = world.tabs.filter((t) => t.id !== a.tab);
      if (world.active === a.tab) world.active = world.tabs.find((t) => t.owner === "person")?.id ?? null;
      return list(world);
    },
    "page.tab_activate": (a) => {
      world.active = String(a.tab);
      return list(world);
    },
    "page.tab_duplicate": (a) => {
      const copy = person(next, { url: find(a.tab)?.url ?? "" });
      next += 1;
      world.tabs.push(copy);
      return copy;
    },
    "page.share": (a) => {
      const t = find(a.tab);
      if (t) t.shares = [{ conversation: String(a.conversation), level: a.level as "read" | "control", site: "localhost:5171", duration: (a.duration as "turn") ?? "untilStopped" }];
      return list(world);
    },
    "page.unshare": (a) => {
      const t = find(a.tab);
      if (t) t.shares = [];
      return list(world);
    },
    "page.conversations": () => ({ conversations: world.conversations ?? [] }),
    // The core's: the history of the tab asked for (the active one when none is named).
    "page.history": (a) => at(find(a.tab ?? world.active)?.url ?? ""),
    "page.open": () => ({}),
    "page.navigate": (a) => {
      if (a.action !== "stop") return at("http://localhost:5171/next");
      // The core's Stop answers where the page is: a load stopped before its page came is still at the old address (a new tab's about:blank).
      const t = find(a.tab ?? world.active);
      if (t) t.loading = false;
      return at(t?.url ?? "");
    },
    ...overrides,
  };
}

export let shell: FakeShell;
/** Every shell a test started: each tab keeps polling through the global `postMessage` until disposed. */
export let started: FakeShell[] = [];

/** Lets the tab and the stand-in shell finish what they were told: the shell's own wait, or, under fake timers, turns of the fake clock. */
export async function settled(): Promise<void> {
  if (!vi.isFakeTimers()) return shell.settle();
  for (let i = 0; i < 10; i += 1) await vi.advanceTimersByTimeAsync(1);
}

/**
 * How a tab starts: `extra`, more of the context beside the route (the shell's `clickedLink`);
 * `state`, the views' store a tab before it kept (Papote's page reloaded); `before`, what to set on
 * the shell before the tab starts (a store that fails).
 */
export interface Launch {
  extra?: Record<string, unknown>;
  state?: Map<string, unknown>;
  before?: (s: FakeShell) => void;
}

/** Starts the tab and sends `init`, without waiting for it: a test that holds a call of the start uses it. */
export async function launch(handlers: Record<string, Handler>, query: Record<string, unknown> = {}, how: Launch = {}): Promise<void> {
  shell = new FakeShell(handlers, undefined, how.state);
  how.before?.(shell);
  started.push(shell);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(query, how.extra);
}

/** {@link launch} with `extra` context fields. */
export const boot = (handlers: Record<string, Handler>, query: Record<string, unknown> = {}, extra: Record<string, unknown> = {}): Promise<void> =>
  launch(handlers, query, { extra });

/**
 * Starts the tab and waits for its start. The third argument is the views' store (a `Map`, with
 * `before`) or `extra` context fields (a plain object), as both kinds of test call it.
 */
export async function start(handlers: Record<string, Handler>, query: Record<string, unknown> = {}, third?: Map<string, unknown> | Record<string, unknown>, before?: (s: FakeShell) => void): Promise<void> {
  await launch(handlers, query, third instanceof Map ? { state: third, before } : { extra: third, before });
  await settled();
  expect(shell.refused).toEqual([]);
}

export async function send(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await settled();
  expect(shell.refused).toEqual([]);
}

/**
 * Registers the hooks a test file of the tab needs: the tab polls every second while shown, and a
 * timer or a tab left running from one test would draw into the next.
 */
export function lifecycle(): void {
  const realSetInterval = globalThis.setInterval;
  let intervals: ReturnType<typeof setInterval>[] = [];
  beforeEach(() => {
    vi.useRealTimers();
    globalThis.setInterval = ((fn: () => void, ms?: number) => {
      const timer = realSetInterval(fn, ms);
      intervals.push(timer);
      return timer;
    }) as typeof setInterval;
  });
  afterEach(async () => {
    vi.useRealTimers();
    releaseHeld();
    for (const each of started) each.dispose();
    await started[0]?.settle();
    started = [];
    for (const timer of intervals) clearInterval(timer);
    intervals = [];
    globalThis.setInterval = realSetInterval;
  });
}

export const page = () => shell.one("ui-browser");
export const field = () => shell.one("ui-text-field", { label: "Address" });
export const strip = () => shell.one("ui-tabs");
export const tabNodes = () => shell.all("ui-tab");
export const tabByLabel = (label: string) => {
  const found = tabNodes().find((t) => t.props.label === label);
  if (!found) throw new Error(`no tab ${label}: ${tabNodes().map((t) => String(t.props.label)).join(", ")}`);
  return found;
};
type Item = { key: string; label: string; icon?: string; disabled?: boolean };
const toolbarButton = (label: string): Node | undefined => shell.all("ui-icon-button").find((n) => n.props.label === label);
/** A toolbar button by its label now (Reload turns into Stop). */
export const button = (label: string): Item => {
  const found = toolbarButton(label);
  if (!found) throw new Error(`the toolbar has no button ${label}`);
  return { key: found.id, label, icon: found.props.icon as string, disabled: found.props.disabled === true };
};
/** Presses a toolbar button by its label, else the item of the ⋮ menu of that label. */
export async function press(label: string): Promise<void> {
  const direct = toolbarButton(label);
  if (direct) return send(direct, "press");
  await send(shell.one("ui-icon-button", { label: "More actions" }), "press");
  const item = shell.all("ui-menu-item").find((i) => i.props.label === label);
  if (!item) throw new Error(`the menu has no item ${label}`);
  await send(item, "select");
}
/** The slim line under the toolbar: an error or a link's ask; empty when there is none. */
export const note = () => {
  const found = shell.all("ui-callout", { anchor: "note" })[0];
  return found ? shell.text(found) : "";
};
export const noteNode = () => shell.one("ui-callout", { anchor: "note" });
export const calls = (handler: string) => shell.calls.filter((c) => c.handler === handler).map((c) => c.args);
export const opened = () => calls("page.open").map((a) => a.url);

// Sharing: the tab menu, the share dialog, and a world with two conversations to share with.
export const menu = () => shell.one("ui-menu");
export const menuItem = (label: string): Node => shell.all("ui-menu-item").find((i) => i.props.label === label) ?? (() => { throw new Error(`no menu item ${label}`); })();
export const dialog = () => shell.one("ui-form-dialog");
export const rightClick = (key: string) => send(strip(), "contextmenu", { key, x: 40, y: 30, via: "mouse" });
export const shareWorld = (over: Partial<World> = {}): World => ({
  tabs: [person(1), person(2)],
  active: "t1",
  conversations: [{ id: "c_fixlayout", title: "Claude · Fix layout" }, { id: "c_other", title: "Codex · Tests" }],
  ...over,
});
export const share = (level: "read" | "control", over: Partial<WireTab["shares"][number]> = {}): WireTab["shares"][number] =>
  ({ conversation: "c_fixlayout", level, site: "localhost:5171", duration: "untilStopped", ...over });

export const hasButton = (label: string): boolean => toolbarButton(label) !== undefined;

export { turns } from "./fakeShell.ts";

/** Every held call's release: `lifecycle` answers those a test left, so no handler stays pending. */
let heldCalls: (() => void)[] = [];
function releaseHeld(): void {
  for (const release of heldCalls) release();
  heldCalls = [];
}

/** A handler that answers when the test says so (`answer` by default), in the order it was called. */
export function slowCalls(answer: unknown = {}) {
  const pending: { resolve: (value?: unknown) => void; reject: (e: Error) => void }[] = [];
  const handler = () => new Promise<unknown>((resolve, reject) => {
    pending.push({ resolve: (value = answer) => resolve(value), reject });
    heldCalls.push(() => resolve(answer));
  });
  return { pending, handler };
}

/** Submits `value` in the bar while `page.open` is held, and waits for Stop. */
export async function submitSlow(value: string): Promise<void> {
  shell.event(field(), "submit", { value });
  await vi.waitFor(() => { expect(hasButton("Stop")).toBe(true); });
}
