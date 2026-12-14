// The Settings addresses, written (wiki: URL format): `/settings/<category>/<page>?ws=<workspace>`,
// the pages under the Marketplace and MCP servers, and a plugin's own page. Pure; read back by
// routes.ts, which also exports these.

import { queryParamOf } from "./query";
import type { McpPage, Route, SourcePlugin } from "./routes";
import { MARKETPLACE_PAGE, MCP_PAGE, PLUGIN_PAGE_SEGMENT, type SettingsPageId } from "./settingsCategories";

/**
 * The Marketplace's filter to the plugins added to the `?ws` workspace, `?show=added`: the
 * workspace's Plugins page (`/w/<ws>/plugins[/catalogue]` leads here).
 */
export const SHOW_ADDED = "added";

/** `?ws=<ws>[&q=<text>][&show=added]`, or nothing; `q` only when the cleaned text is not blank. */
function settingsSearch(ws: string | null, q: string | null, added = false): string {
  const parts: string[] = [];
  if (ws) parts.push(`ws=${encodeURIComponent(ws)}`);
  const text = q === null ? null : queryParamOf(q);
  if (text !== null) parts.push(`q=${encodeURIComponent(text)}`);
  if (added) parts.push(`show=${SHOW_ADDED}`);
  return parts.length > 0 ? `?${parts.join("&")}` : "";
}

/** A Settings page, `/settings/<category>/<page>`, for the workspace `ws` (`?ws=`, as the URL format writes it for plugins). */
export function settingsHref(page: SettingsPageId, ws: string | null = null): string {
  return `/settings/${page}${settingsSearch(ws, null)}`;
}

/**
 * The Marketplace, `/settings/plugins/marketplace?ws=<ws>[&q=<text>][&show=added]`, searching `q`
 * (cleaned) if given; `added`: only the plugins added to `ws` (the workspace's Plugins page).
 */
export function marketplaceHref(ws: string | null = null, q: string | null = null, added = false): string {
  return `/settings/${MARKETPLACE_PAGE}${settingsSearch(ws, q, added)}`;
}

/**
 * A plugin's store page, `/settings/plugins/marketplace/<plugin>`, in the frame of the workspace `ws`.
 * `q` and `added` are the Marketplace search and filter it was opened from, which its back link restores.
 */
export function storeHref(plugin: string, ws: string | null = null, q: string | null = null, added = false): string {
  return `/settings/${MARKETPLACE_PAGE}/${encodeURIComponent(plugin)}${settingsSearch(ws, q, added)}`;
}

/**
 * The install view of a folder or a zip, `/settings/plugins/marketplace/install/file`, in the frame
 * of `ws`. It names no plan: the plan shown is kept in memory (state/pluginInstall.ts).
 */
export function installHref(ws: string | null = null): string {
  return `/settings/${MARKETPLACE_PAGE}/install/file${settingsSearch(ws, null)}`;
}

/**
 * The install view of a plugin a source lists, `/settings/plugins/marketplace/install/<source>/<plugin>`,
 * in the frame of the workspace `ws` (the address names the source and the plugin, never a plan).
 */
export function sourceInstallHref(from: SourcePlugin, ws: string | null = null): string {
  return `/settings/${MARKETPLACE_PAGE}/install/${encodeURIComponent(from.source)}/${encodeURIComponent(from.plugin)}${settingsSearch(ws, null)}`;
}

/** Experimental › MCP servers, its add form or a link's page, in the frame of `ws`. */
export function mcpHref(page: McpPage | null, ws: string | null = null): string {
  let tail = "";
  if (page?.page === "add") tail = "/add";
  else if (page?.page === "link") tail = `/${encodeURIComponent(page.link)}`;
  return `/settings/${MCP_PAGE}${tail}${settingsSearch(ws, null)}`;
}

/** A plugin's settings page in the workspace `ws`, `/settings/plugins/plugin/<plugin>?ws=<ws>`. */
export function pluginSettingsHref(plugin: string, ws: string | null = null): string {
  return `/settings/plugins/${PLUGIN_PAGE_SEGMENT}/${encodeURIComponent(plugin)}${settingsSearch(ws, null)}`;
}

/**
 * The Settings address `route` stands at, for the workspace `ws`: the switcher keeps the page,
 * and the Marketplace's search `q` and filter `added` on the Marketplace and its store pages.
 * `/settings` alone is the `fallback` page.
 */
export function settingsRouteHref(
  route: { category: string | null; page: string | null; plugin: string | null; install?: true; from?: SourcePlugin; mcp?: McpPage },
  fallback: SettingsPageId,
  ws: string | null,
  q: string | null = null,
  added = false,
): string {
  if (route.category === null) return settingsHref(fallback, ws);
  if (route.mcp) return mcpHref(route.mcp, ws);
  if (route.page === null && route.plugin !== null) return pluginSettingsHref(route.plugin, ws);
  if (`${route.category}/${route.page ?? ""}` === MARKETPLACE_PAGE) {
    if (route.install) return route.from ? sourceInstallHref(route.from, ws) : installHref(ws);
    return route.plugin !== null ? storeHref(route.plugin, ws, q, added) : marketplaceHref(ws, q, added);
  }
  // A page the tree may lack (the frame says so): written as the address has it.
  const path = route.page === null ? [route.category] : [route.category, route.page];
  return `/settings/${path.map(encodeURIComponent).join("/")}${settingsSearch(ws, null)}`;
}

/**
 * Where a Settings page's workspace picker leads for `ws`: the same Settings page, `?ws` changed
 * (the search `q` and the filter `added` kept), never the workspace itself. Off Settings, the
 * `fallback` page.
 */
export function settingsScopeHref(route: Route, fallback: SettingsPageId, ws: string, q: string | null = null, added = false): string {
  return route.name === "settings" ? settingsRouteHref(route, fallback, ws, q, added) : settingsHref(fallback, ws);
}
