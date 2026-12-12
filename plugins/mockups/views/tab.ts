// The Mockups tab (wiki: Mockups plugin › The tab), run by the shell in a Web Worker. It reads the
// mockups when it starts, when the address changes, and when the backend says `changed` (a write by
// the tab, the pane or an agent's tool). There is no watcher: a file changed outside Papote shows on
// Refresh or the next visit.

import { onContext, onEnvironmentChange, onInit, onViewEvent } from "@papote/plugin/view";
import { MockupsTab } from "./mockupsTab.ts";

let tab: MockupsTab | null = null;

function placeOf(context: Record<string, unknown>): { path: string[]; query: Record<string, string> } {
  const path = Array.isArray(context.path) ? context.path.filter((s): s is string => typeof s === "string") : [];
  const raw = typeof context.query === "object" && context.query !== null ? (context.query as Record<string, unknown>) : {};
  const query = Object.fromEntries(Object.entries(raw).filter((e): e is [string, string] => typeof e[1] === "string"));
  return { path, query };
}

onInit(async (context, init) => {
  tab = new MockupsTab(init.locale);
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
