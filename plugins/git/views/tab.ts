// The Git tab (wiki: Git plugin › The tab and the panes), run by the shell in a Web Worker. It
// reads the repository when it starts, when the address changes (another file, the tab shown
// again), on Refresh, and when another of Git's views read something new (the notice `changes`
// with a fingerprint it has not seen). Plugins have no file watcher yet (wiki: Plugin sandbox ›
// `papote:watch`, proposed), so a change made elsewhere shows on Refresh or the next visit.

import { onContext, onEnvironmentChange, onInit, onViewEvent } from "@papote/plugin/view";
import { GitTab } from "./gitTab.ts";
import { readPlace } from "./model.ts";

let tab: GitTab | null = null;

onInit(async (context, init) => {
  tab = new GitTab(init.locale, init.size);
  tab.setPlace(readPlace(context));
  tab.render();
  await tab.load();
});

onContext(async (context) => {
  if (!tab) return;
  tab.setPlace(readPlace(context));
  await tab.load();
});

onEnvironmentChange((env, changed) => {
  if (changed.includes("locale")) tab?.setLocale(env.locale);
  if (changed.includes("size")) tab?.setSize(env.size);
});

onViewEvent("changes", (data) => {
  const fingerprint = typeof data === "object" && data !== null ? (data as Record<string, unknown>).fingerprint : null;
  if (tab?.reading === 0 && fingerprint !== tab.fingerprint) void tab.load();
});

// A branch switched, created or fetched (the branch switcher): the files may differ now.
onViewEvent("branch", () => {
  if (tab?.reading === 0) void tab.load();
});
