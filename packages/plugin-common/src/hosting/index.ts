// How a tab or a pane is run by the shell in a Web Worker: the view's events (start, a move of the
// address, a change of language, the backend's `changed`) are wired to the object that draws it.

import { onContext, onEnvironmentChange, onInit, onViewEvent } from "@papote/plugin/view";

/** The strings of `value`, or none when it is not a list. */
function stringsOf(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((s): s is string => typeof s === "string") : [];
}

/** The address a tab was given: the path after its name, and the query the strings of it. */
export function placeOf(context: Record<string, unknown>): { path: string[]; query: Record<string, string> } {
  const raw = typeof context.query === "object" && context.query !== null ? (context.query as Record<string, unknown>) : {};
  const query = Object.fromEntries(Object.entries(raw).filter((e): e is [string, string] => typeof e[1] === "string"));
  return { path: stringsOf(context.path), query };
}

/** The path of the work area's address when it shows the tab `tab`, as a pane lent to its rail sees it; none otherwise. */
export function tabRoutePath(context: Record<string, unknown>, tab: string): string[] {
  const route = typeof context.route === "object" && context.route !== null ? (context.route as Record<string, unknown>) : {};
  return route.tab === tab ? stringsOf(route.path) : [];
}

/** What a tab does for the shell's events. */
export interface TabView {
  setPlace(path: string[], query: Record<string, string>): void;
  mount(): void;
  load(): Promise<void>;
  setLocale(locale: string): void;
  /** Whether the tab has drawn once: a `changed` from the backend before that is not needed. */
  readonly drawn: boolean;
}

/**
 * Runs a tab: it is made, placed, mounted and read when the view starts, read again when the
 * address changes and when the backend says `changed`, and worded again when the language changes.
 * Answers the tab once it is made, for the events its plugin handles on its own.
 */
export function runTab<T extends TabView>(create: (locale: string) => T): () => T | null {
  let tab: T | null = null;
  onInit(async (context, init) => {
    tab = create(init.locale);
    const { path, query } = placeOf(context);
    tab.setPlace(path, query);
    tab.mount();
    await tab.load();
  });
  onContext(async (context) => {
    if (!tab) return;
    const { path, query } = placeOf(context);
    tab.setPlace(path, query);
    await tab.load();
  });
  onEnvironmentChange((env, changed) => {
    if (changed.includes("locale")) tab?.setLocale(env.locale);
  });
  onViewEvent("changed", () => {
    if (tab?.drawn) void tab.load();
  });
  return () => tab;
}

/** What a pane lent to a tab's rail does for the shell's events. */
export interface PaneView {
  setRoute(context: Record<string, unknown>): void;
  mount(): void;
  render(): void;
  load(): Promise<void>;
  setLocale(locale: string): void;
}

/**
 * Runs a pane: made, given the work area's address, mounted and read when the view starts. The
 * listing is read again on `changed`; a move of the work area only marks another row.
 */
export function runPane<P extends PaneView>(create: (locale: string) => P): void {
  let pane: P | null = null;
  onInit(async (context, init) => {
    pane = create(init.locale);
    pane.setRoute(context);
    pane.mount();
    await pane.load();
  });
  onContext((context) => {
    if (!pane) return;
    pane.setRoute(context);
    pane.render();
  });
  onEnvironmentChange((env, changed) => {
    if (changed.includes("locale")) pane?.setLocale(env.locale);
  });
  onViewEvent("changed", () => void pane?.load());
}
