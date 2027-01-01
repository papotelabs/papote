// Web links the person clicks open in the Browser plugin's tab when the workspace on screen has
// that plugin added and working, rather than in the system browser (state/external.ts asks, at
// each click, through `routeWebLinks`). The shell goes to the route the plugin's own `browser:<url>`
// resolver gives (`/w/<ws>/browser?open=<url>`), keeping the open conversation beside it as a
// resolved link does (state/links.ts `openResolved`), and marks the click for the tab's view
// (`clickedLink`, state/clickedLink.ts) so it loads the page at once. Anything that fails answers
// false, and the caller opens the system browser.

import { batch } from "solid-js";
import type { LinkResolveResult } from "@bindings/LinkResolveResult";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { pluginList } from "../plugins/slots";
import { markClicked } from "./clickedLink";
import { connection, topics } from "./client";
import { routeWebLinks } from "./external";
import { parsePluginQuery } from "./pluginAddress";
import { currentSearch, framedWorkspace, navigate } from "./router";
import { keepConversation } from "./routes";
import { statusLinkRoute } from "./statusLink";

/** The scheme whose owner opens web links inside Papote: the Browser plugin's (`shell.link`). */
export const BROWSER_SCHEME = "browser";
/** How long the resolver has before the link opens in the system browser instead. */
export const RESOLVE_DEADLINE_MS = 3_000;

/** The Browser tab a link opens in: the workspace on screen, and the plugin owning `browser:` there. */
export interface BrowserTab {
  workspace: string;
  plugin: string;
}

/**
 * The plugin that opens web links in `snapshot`'s workspace: added, not failed, with a tab, and
 * owning the `browser` scheme (the first by id, should two claim it); null when none does.
 */
export function browserOwnerOf(snapshot: PluginsSnapshot | undefined): string | null {
  const owner = pluginList(snapshot).find((p) => p.added !== null && p.state !== "failed" && p.tabs.length > 0 && p.links.some((l) => l.scheme === BROWSER_SCHEME));
  return owner?.id ?? null;
}

/** The Browser tab of the workspace on screen, read now from its plugins as the shell holds them; null: none, or no workspace. */
export function browserTabNow(): BrowserTab | null {
  const workspace = framedWorkspace();
  if (workspace === null) return null;
  const plugin = browserOwnerOf(topics.peek(`workspace/${workspace}/plugins`) as PluginsSnapshot | undefined);
  return plugin === null ? null : { workspace, plugin };
}

/** `promise`, or a rejection once `ms` have passed. */
function withDeadline<T>(promise: Promise<T>, ms: number): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => { timer = setTimeout(() => { reject(new Error("timeout")); }, ms); });
  return Promise.race([promise, late]).finally(() => { clearTimeout(timer); });
}

/** Whether the Browser tab on screen is still `tab`: the person may have moved to another workspace meanwhile. */
function stillOn(tab: BrowserTab): boolean {
  const now = browserTabNow();
  return now !== null && now.workspace === tab.workspace && now.plugin === tab.plugin;
}

/**
 * Opens checked `href` in `tab`: resolves `browser:<href>` there, goes to its route keeping the
 * open conversation, and marks the click for the view. False, with nothing done, when it does not
 * resolve in time, resolves to another plugin or outside the workspace, names no address the tab
 * can read, or the person left the workspace meanwhile.
 */
export async function openInBrowserTab(href: string, tab: BrowserTab): Promise<boolean> {
  let answer: LinkResolveResult;
  try {
    answer = await withDeadline(connection.request("link.resolve", { workspace: tab.workspace, links: [`${BROWSER_SCHEME}:${href}`] }), RESOLVE_DEADLINE_MS);
  } catch {
    return false;
  }
  const result = answer.results[0];
  if (result === undefined || "error" in result || result.plugin !== tab.plugin) return false;
  const route = statusLinkRoute(result.route);
  if (route === null || !route.startsWith(`/w/${tab.workspace}/`)) return false;
  // The address as the tab will read it (a value over MAX_QUERY_VALUE is dropped there).
  const opened = parsePluginQuery(new URL(route, "https://papote.invalid").search).open;
  if (opened === undefined || !stillOn(tab)) return false;
  batch(() => {
    navigate(keepConversation(route, currentSearch()));
    markClicked(tab.workspace, tab.plugin, opened);
  });
  return true;
}

/** From now on, web links the person clicks open in the Browser tab when the workspace on screen has it. */
export function startWebLinks(): void {
  routeWebLinks({
    now: (fromPlugin) => {
      const tab = browserTabNow();
      // The Browser plugin's own views open the system browser: their way out of the tab.
      if (tab === null || tab.plugin === fromPlugin) return null;
      return (href) => openInBrowserTab(href, tab);
    },
  });
}
