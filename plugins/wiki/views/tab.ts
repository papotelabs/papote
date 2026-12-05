// The Wiki tab (wiki: Wiki plugin › The tab), run by the shell in a Web Worker. It reads the wiki
// when it starts and again when the address changes (the tab shown again) or the backend says it
// `changed` (a write by the tab, the Pages pane or an agent's tool); there is no watcher, so a
// change made outside Papote shows on Refresh or the next visit. The backend's `action` (Settings or
// Delete chosen in the shell's menu on a page) is passed to the tab.

import { onContext, onEnvironmentChange, onInit, onViewEvent } from "@papote/plugin/view";
import { WikiTab } from "./wikiTab.ts";

let tab: WikiTab | null = null;

function placeOf(context: Record<string, unknown>): { path: string[]; query: Record<string, string> } {
  const path = Array.isArray(context.path) ? context.path.filter((s): s is string => typeof s === "string") : [];
  const raw = typeof context.query === "object" && context.query !== null ? (context.query as Record<string, unknown>) : {};
  const query = Object.fromEntries(Object.entries(raw).filter((e): e is [string, string] => typeof e[1] === "string"));
  return { path, query };
}

onInit(async (context, init) => {
  tab = new WikiTab(init.locale);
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

/** The backend answers the Settings and Delete items of the place `wiki.page` with `{ action, id }`. */
onViewEvent("action", (data) => {
  if (!tab || typeof data !== "object" || data === null) return;
  const { action, id } = data as Record<string, unknown>;
  if (typeof action === "string" && typeof id === "string") tab.menuAction(action, id);
});

onViewEvent("changed", () => {
  if (tab?.drawn) void tab.load();
});
