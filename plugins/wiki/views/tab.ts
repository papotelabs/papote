// The Wiki tab (wiki: Wiki plugin › The tab), run by the shell in a Web Worker. It reads the wiki
// when it starts and again when the address changes (the tab shown again) or the backend says it
// `changed` (a write by the tab, the Pages pane or an agent's tool); there is no watcher, so a
// change made outside Papote shows on Refresh or the next visit. The backend's `action` (Settings or
// Delete chosen in the shell's menu on a page) is passed to the tab.

import { runTab } from "@papote/plugin-common/hosting";
import { onViewEvent } from "@papote/plugin/view";
import { WikiTab } from "./wikiTab.ts";

const tabOf = runTab((locale) => new WikiTab(locale));

/** The backend answers the Settings and Delete items of the place `wiki.page` with `{ action, id }`. */
onViewEvent("action", (data) => {
  const tab = tabOf();
  if (!tab || typeof data !== "object" || data === null) return;
  const { action, id } = data as Record<string, unknown>;
  if (typeof action === "string" && typeof id === "string") tab.menuAction(action, id);
});
