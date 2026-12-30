// Shared by the Browser tab's tests: a fake backend that keeps a list of tabs as the real one does,
// and helpers to start the view against a stand-in shell and read what it drew.

import { afterEach, beforeEach, expect, vi } from "vitest";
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
}

/** A tab of the person's, `t<n>`. */
export function person(n: number, over: Partial<WireTab> = {}): WireTab {
  return { id: `t${n}`, page: { tab: n }, owner: "person", url: `http://localhost:517${n}/`, title: `Page ${n}`, favicon: null, loading: false, active: false, closed: false, shares: [], access: null, ...over };
}

/** An agent's page, named by its conversation. */
export function agentPage(conversation = "c_abc123def", over: Partial<WireTab> = {}): WireTab {
  return { ...person(0), id: conversation, page: { conversation }, owner: { conversation }, url: "https://docs.rs/serde", title: "serde", ...over };
}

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
    "page.history": () => at(find(world.active)?.url ?? ""),
    "page.open": () => ({}),
    "page.navigate": () => at("http://localhost:5171/next"),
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

export async function start(handlers: Record<string, Handler>, query: Record<string, unknown> = {}): Promise<void> {
  shell = new FakeShell(handlers);
  started.push(shell);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(query);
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
