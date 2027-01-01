// The Dashboard tab (wiki: Dashboard plugin), run by the shell in a Web Worker. The tab's path is
// the shown dashboard's id (`/w/<workspace>/dashboard/d_…`; none: the first). It reads the file when
// it starts and again when the address changes (the tab shown again), follows the backend's
// `changed`, `contributions`, `limits`, `output` and `automation` events, the plugin's three
// commands, and the core's `conversations.changed`, which the conversation panels' feed reads
// again on (views/convFeed.ts), as it does when the tab is shown again.

import { onContext, onEnvironmentChange, onInit, onViewEvent, onVisibilityChange } from "@papote/plugin/view";
import { feed } from "./convFeed.ts";
import { loadDrafts } from "./drafts.ts";
import { Page } from "./page.ts";

let page: Page | null = null;

function pathOf(context: Record<string, unknown>): string[] {
  const path = context.path;
  return Array.isArray(path) ? path.filter((s): s is string => typeof s === "string") : [];
}

onInit(async (context, init) => {
  // The drafts left open (views/drafts.ts) come back before the first draw.
  await loadDrafts();
  page = new Page(init.locale, init.size);
  page.setPath(pathOf(context));
  page.mount();
  await page.load();
});

onContext(async (context) => {
  if (!page) return;
  page.setPath(pathOf(context));
  // Decision 14: a change made outside the plugin is seen when the dashboard is shown again.
  await page.reload();
  page.local.again();
  feed.shown(true);
});

onEnvironmentChange((env) => {
  page?.setEnvironment(env.locale, env.size);
});

onViewEvent("changed", (data) => {
  const version = typeof data === "object" && data !== null ? (data as { version?: unknown }).version : undefined;
  if (page && version !== page.data.version) void page.reload();
});

// Automated notes: a run's output was written here, and the core's states (some keys, merged by key).
onViewEvent("output", (data) => {
  const panel = typeof data === "object" && data !== null ? (data as { panel?: unknown }).panel : undefined;
  if (typeof panel === "string") page?.local.outputChanged(panel);
});
onViewEvent("automation", (data) => page?.local.merge(data));

// The conversation panels: the core says the workspace's list changed (data null); a change
// heard while the tab is out of sight is read once it is shown.
onViewEvent("conversations.changed", () => feed.changed());
onVisibilityChange((visible) => feed.shown(visible));

onViewEvent("limits", () => void page?.reload());
onViewEvent("contributions", () => void page?.relist());
onViewEvent("add-panel", () => page?.addPanelCommand());
onViewEvent("new-dashboard", () => void page?.create());
onViewEvent("rename-dashboard", () => page?.openDetails());
