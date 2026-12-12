// The Git tab (wiki: Git plugin › The tab and the panes), run by the shell in a Web Worker. It
// reads the repository when it starts, when the address changes (another file, the tab shown
// again), on Refresh, and when another of Git's views read something new (the notice `changes`
// with a fingerprint it has not seen) or a branch moved (`branch`). It does not watch the files
// itself (the branch chip does, `branch.ts`), so a change made elsewhere shows on Refresh or the
// next visit.

import { onContext, onEnvironmentChange, onInit } from "@papote/plugin/view";
import { GitTab } from "./gitTab.ts";
import { readPlace } from "./model.ts";
import { readOnNotices } from "./parts.ts";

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

readOnNotices(() => tab);
