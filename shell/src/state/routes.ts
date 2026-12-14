// The URL format's addresses, read and written (wiki: URL format). Pure: no window here.

import { queryParamOf } from "./query";
import { withoutTrailing } from "./trimEnd";

export type Route =
  | { name: "home" }
  /** `/conversations`: every conversation, those outside any workspace first (Home's full view). */
  | { name: "conversations" }
  /**
   * `/w/<ws>[/<tab>[/<plugin path>]]`: `path` is every segment after the tab, decoded, which the
   * tab's plugin reads (wiki: URL format, "A plugin's part of the address"); empty without one.
   */
  | { name: "workspace"; slug: string; tab: string | null; path: string[] }
  | { name: "entry"; conversation: string }
  /**
   * `/settings[/<category>]`; no category opens the first (This workspace). `plugin` is a store
   * page's plugin id, `/settings/marketplace/<plugin>`, or a plugin's settings page's,
   * `/settings/plugins/<plugin>` (category `plugins`); null on every other Settings page.
   * `install`: the install view of a folder or a zip, `/settings/marketplace/install/file`
   * (four segments, so no plugin id's store page can be it); absent elsewhere. With `from`, the
   * install view of a plugin a source lists, `/settings/marketplace/install/<source>/<plugin>`
   * (five segments; wiki: Updates and distribution › Installing from a source). `mcp`: a sub page of
   * Settings › MCP servers, `/settings/mcp/add` or `/settings/mcp/<link>`; absent elsewhere.
   */
  | { name: "settings"; category: string | null; plugin: string | null; install?: true; from?: SourcePlugin; mcp?: McpPage }
  /**
   * An address that now lives elsewhere, which the app replaces with `to`: the workspace's Plugins
   * page, `/w/<ws>/plugins[/catalogue]`, is the Marketplace showing that workspace's plugins.
   */
  | { name: "redirect"; to: string }
  | { name: "not-found"; path: string };

/** A plugin a source lists, as the install view's address names it. */
export interface SourcePlugin {
  source: string;
  plugin: string;
}

export const SLUG = /^[a-z0-9][a-z0-9-]*$/;
export const CONVERSATION_ID = /^c_[0-9A-Za-z]+$/;
/**
 * A plugin id as a store page's address carries it: the manifest's id, or `folder:<name>` for a
 * refused one. The server checks it; this only keeps out controls, spaces, oversized text and
 * the dot-only names a URL resolves as steps (`..`, and `%2E%2E` too), which no plugin can have.
 */
export const PLUGIN_ID = /^(?!\.+$)[^\p{C}\s/\\]{1,128}$/u;

/** `decodeURIComponent`, or `null` for a malformed escape (`%E0%A4%A`), which it throws on. */
export function safeDecode(text: string): string | null {
  try {
    return decodeURIComponent(text);
  } catch {
    return null;
  }
}

/**
 * A segment of a tab or plugin path the shell refuses: `.` and `..` (a URL resolves them as steps)
 * and any control character. An empty one is refused before decoding.
 */
function badSegment(segment: string): boolean {
  // eslint-disable-next-line no-control-regex
  return segment === "." || segment === ".." || /[\u0000-\u001f\u007f]/.test(segment);
}

/** Reads a path as a route; exported for tests. A path that cannot be decoded is not found. */
export function parseRoute(pathname: string): Route {
  // A plugin path never has an empty segment (`/w/dev/files/a//b`); a trailing `/` is no segment.
  if (pathname.startsWith("/w/") && withoutTrailing(pathname, "/").includes("//")) return { name: "not-found", path: pathname };
  const decoded = pathname.split("/").filter((p) => p !== "").map(safeDecode);
  if (decoded.includes(null)) return { name: "not-found", path: pathname };
  const parts = decoded.filter((p): p is string => p !== null);
  const [first] = parts;
  if (first === undefined) return { name: "home" };
  if (first === "conversations" && parts.length === 1) return { name: "conversations" };
  return routeUnder(first, parts) ?? { name: "not-found", path: pathname };
}

/** The route of a path whose first segment is `first`; null when that segment owns none of its shapes. */
function routeUnder(first: string, parts: readonly string[]): Route | null {
  switch (first) {
    case "w": return workspaceRoute(parts);
    case "settings": return settingsRoute(parts);
    case "c": return entryRoute(parts);
    default: return null;
  }
}

/** `/w/<ws>[/<tab>[/<plugin path>…]]`, or the redirect of a workspace's Plugins page; null when it is neither. */
function workspaceRoute(parts: readonly string[]): Route | null {
  const [, second, third] = parts;
  if (second === undefined || !SLUG.test(second)) return null;
  const path = parts.slice(3);
  // `plugins` is reserved (no tab has it): the Marketplace, this workspace's plugins only.
  if (third === "plugins" && (path.length === 0 || (path.length === 1 && path[0] === "catalogue"))) {
    return { name: "redirect", to: marketplaceHref(second, null, true) };
  }
  if ((third !== undefined && badSegment(third)) || path.some(badSegment)) return null;
  return { name: "workspace", slug: second, tab: third ?? null, path };
}

/** `/c/<id>`; null for anything else. */
function entryRoute(parts: readonly string[]): Route | null {
  const [, second] = parts;
  if (second !== undefined && CONVERSATION_ID.test(second) && parts.length === 2) return { name: "entry", conversation: second };
  return null;
}

/** The Settings addresses: a category, a plugin's page, or the install view (`/settings/marketplace/install/…`); null otherwise. */
function settingsRoute(parts: readonly string[]): Route | null {
  const [, second, third] = parts;
  if (parts.length <= 2 && (second === undefined || SLUG.test(second))) {
    return { name: "settings", category: second ?? null, plugin: null };
  }
  if ((second === "marketplace" || second === "plugins") && parts.length === 3 && third !== undefined && PLUGIN_ID.test(third)) {
    return { name: "settings", category: second, plugin: third };
  }
  if (second === "mcp" && parts.length === 3 && third !== undefined) {
    const mcp = mcpPageOf(third);
    return mcp === null ? null : { name: "settings", category: "mcp", plugin: null, mcp };
  }
  if (second !== "marketplace" || third !== "install") return null;
  if (parts.length === 4 && parts[3] === "file") {
    return { name: "settings", category: "marketplace", plugin: null, install: true };
  }
  const [, , , source, plugin] = parts;
  if (parts.length === 5 && source !== undefined && plugin !== undefined && source !== "file" && SLUG.test(source) && PLUGIN_ID.test(plugin)) {
    return { name: "settings", category: "marketplace", plugin: null, install: true, from: { source, plugin } };
  }
  return null;
}

/** A sub page of Settings › MCP servers: the add form, or one link's page. */
export type McpPage = { page: "add" } | { page: "link"; link: string };

/** A link id as the server allows it (`LinkId`): a lower-case letter, then up to 23 of `[a-z0-9-]`. */
export const LINK_ID = /^[a-z][a-z0-9-]{0,23}$/;

/** `add`, or a link's id; null for anything else. `add` wins over a link of that id. */
function mcpPageOf(segment: string): McpPage | null {
  if (segment === "add") return { page: "add" };
  return LINK_ID.test(segment) ? { page: "link", link: segment } : null;
}

/** The address of a workspace, with a conversation open in its panel or none. */
export function workspaceHref(slug: string, conversation: string | null = null, tab: string | null = null): string {
  const tabPart = tab ? "/" + encodeURIComponent(tab) : "";
  const path = `/w/${encodeURIComponent(slug)}${tabPart}`;
  return conversation ? `${path}?c=${encodeURIComponent(conversation)}` : path;
}

/**
 * The shell's parameters a link to a bare workspace address sets: `keepTab` takes these from the
 * link. `end` is one: a card's button opens the end dialog with `/w/<ws>?c=<id>&end=<action>`
 * (Git's finish card), and without it the link would lead to the address as it stands, a move to
 * nowhere.
 */
const LINK_PARAMS = ["c", "rpane", "plugin", "end"] as const;

/**
 * `to`, kept on the tab shown: a bare workspace address (`/w/<ws>?c=<id>`, `/w/<ws>?rpane=activity`)
 * would fall back to the workspace's first tab, so when `here` is that workspace, the answer is
 * `here`'s path and parameters with the link's `c`, `rpane`, `plugin` and `end` (removed when the
 * link has none) and its fragment. Any other link is `to` unchanged. `framed`: the workspace whose panel
 * `here` holds, when not its own tab (a Settings page framed on it), for a caller that opens a
 * conversation or Activity there in place.
 */
export function keepTab(to: string, here: { pathname: string; search: string }, framed: string | null = null): string {
  const target = new URL(to, "https://papote.invalid");
  const r = parseRoute(here.pathname);
  const slug = r.name === "workspace" ? r.slug : framed;
  if (slug === null || target.pathname !== workspaceHref(slug)) return to;
  const params = new URLSearchParams(here.search);
  const linked = new URLSearchParams(target.search);
  for (const key of LINK_PARAMS) {
    const value = linked.get(key);
    if (value === null) params.delete(key);
    else params.set(key, value);
  }
  return `${here.pathname}${queryString(params)}${target.hash}`;
}

/**
 * The workspace whose panel a page holds: a workspace's tab, or a Settings page framed on it;
 * null elsewhere. `ws` is the page's `?ws`, already checked against SLUG (null when absent).
 */
export function framedOf(route: Route, ws: string | null): string | null {
  if (route.name === "workspace") return route.slug;
  return route.name === "settings" ? ws : null;
}

/** `framedOf` for an address, its `?ws` read and checked. */
function framedBy(pathname: string, search: string): string | null {
  const ws = new URLSearchParams(search).get("ws");
  return framedOf(parseRoute(pathname), ws !== null && SLUG.test(ws) ? ws : null);
}

/**
 * `to`, with the conversation (`c`) and the worktree (`wt`) of `here` kept: when `to` leads to
 * another path, and both addresses hold the panel of the same workspace (a tab or a Settings page
 * framed on it), the answer is `to` with `here`'s `c` and `wt`, each unless `to` sets it. Any other
 * link is `to` unchanged, so a move to another workspace or Home closes the conversation and drops
 * the worktree (a slug names a folder of one workspace), and so does a link that keeps the path
 * without `c` (`withConversation(null)`). `carryWorktree` false: `wt` is not added (a view asked
 * for the main checkout).
 */
export function keepConversationAcross(to: string, here: { pathname: string; search: string }, carryWorktree = true): string {
  const kept = new URLSearchParams(here.search);
  const target = new URL(to, "https://papote.invalid");
  if (target.pathname === here.pathname) return to;
  const frame = framedBy(here.pathname, here.search);
  if (frame === null || frame !== framedBy(target.pathname, target.search)) return to;
  let changed = false;
  for (const key of carryWorktree ? ["c", "wt"] : ["c"]) {
    const value = kept.get(key);
    if (value === null || target.searchParams.has(key)) continue;
    target.searchParams.set(key, value);
    changed = true;
  }
  return changed ? `${target.pathname}${queryString(target.searchParams)}${target.hash}` : to;
}

/**
 * `route` with the `wt` of `here` added, when `route` sets none and both addresses hold the panel
 * of the same workspace: a worktree is one workspace's, so it never goes to another workspace,
 * Home or another workspace's Settings.
 */
export function keepWorktree(route: string, here: { pathname: string; search: string }): string {
  const wt = new URLSearchParams(here.search).get("wt");
  if (wt === null) return route;
  const target = new URL(route, "https://papote.invalid");
  if (target.searchParams.has("wt")) return route;
  const frame = framedBy(here.pathname, here.search);
  if (frame === null || frame !== framedBy(target.pathname, target.search)) return route;
  target.searchParams.set("wt", wt);
  return `${target.pathname}${queryString(target.searchParams)}${target.hash}`;
}

/**
 * `route` with the open conversation (`?c`) kept, so following a link leaves the panel as it was,
 * and the viewed worktree (`?wt`) when `route` stays in the workspace `pathname` + `search` hold.
 */
export function keepConversation(route: string, search: string, pathname: string = window.location.pathname): string {
  return keepWorktree(keepOpenConversation(route, search), { pathname, search });
}

function keepOpenConversation(route: string, search: string): string {
  const c = new URLSearchParams(search).get("c");
  if (!c) return route;
  const url = new URL(route, "https://papote.invalid");
  if (url.searchParams.has("c")) return route;
  url.searchParams.set("c", c);
  return `${url.pathname}${url.search.replaceAll("+", "%20")}${url.hash}`;
}

/** Home, `/`, with a conversation open in its panel (`/?c=<id>`) or none. */
export function homeHref(conversation: string | null = null): string {
  return conversation ? `/?c=${encodeURIComponent(conversation)}` : "/";
}

/** Home's full view of the conversations, `/conversations[?c=<id>]`. */
export function conversationsHref(conversation: string | null = null): string {
  return conversation ? `/conversations?c=${encodeURIComponent(conversation)}` : "/conversations";
}

/**
 * Where `/c/<id>[#<fragment>]` leads: its workspace's address with `?c=<id>`, or Home's
 * (`/?c=<id>`) for a conversation outside any workspace. The fragment (`m_…`) is kept.
 */
export function entryTarget(conversation: string, workspace: string | null, fragment: string): string {
  const base = workspace === null ? homeHref(conversation) : workspaceHref(workspace, conversation);
  return fragment ? `${base}#${fragment}` : base;
}

/**
 * The Marketplace's filter to the plugins added to the `?ws` workspace, `?show=added`: the
 * workspace's Plugins page (`/w/<ws>/plugins[/catalogue]` leads here).
 */
export const SHOW_ADDED = "added";

/** Whether an address's query (`?…`) asks for the `?ws` workspace's plugins only (`show=added`). */
export function parseShowAdded(search: string): boolean {
  return new URLSearchParams(search).get("show") === SHOW_ADDED;
}

/**
 * `params` as a `?…` part, or "" when empty. URLSearchParams writes a space as `+` (and a `+` as
 * `%2B`); the shell's links write `%20`.
 */
export function queryString(params: URLSearchParams): string {
  const out = params.toString().replaceAll("+", "%20");
  return out === "" ? "" : `?${out}`;
}

/** `?ws=<ws>[&q=<text>][&show=added]`, or nothing; `q` only when the cleaned text is not blank. */
function settingsSearch(ws: string | null, q: string | null, added = false): string {
  const parts: string[] = [];
  if (ws) parts.push(`ws=${encodeURIComponent(ws)}`);
  const text = q === null ? null : queryParamOf(q);
  if (text !== null) parts.push(`q=${encodeURIComponent(text)}`);
  if (added) parts.push(`show=${SHOW_ADDED}`);
  return parts.length > 0 ? `?${parts.join("&")}` : "";
}

/** A Settings page, for the workspace `ws` (`?ws=`, as the URL format writes it for plugins). */
export function settingsHref(category: string, ws: string | null = null): string {
  return `/settings/${encodeURIComponent(category)}${settingsSearch(ws, null)}`;
}

/**
 * The Marketplace, `/settings/marketplace?ws=<ws>[&q=<text>][&show=added]`, searching `q`
 * (cleaned) if given; `added`: only the plugins added to `ws` (the workspace's Plugins page).
 */
export function marketplaceHref(ws: string | null = null, q: string | null = null, added = false): string {
  return `/settings/marketplace${settingsSearch(ws, q, added)}`;
}

/**
 * A plugin's store page, `/settings/marketplace/<plugin>`, in the frame of the workspace `ws`.
 * `q` and `added` are the Marketplace search and filter it was opened from, which its back link restores.
 */
export function storeHref(plugin: string, ws: string | null = null, q: string | null = null, added = false): string {
  return `/settings/marketplace/${encodeURIComponent(plugin)}${settingsSearch(ws, q, added)}`;
}

/**
 * The install view of a folder or a zip, `/settings/marketplace/install/file`, in the frame of
 * `ws`. It names no plan: the plan shown is kept in memory (state/pluginInstall.ts).
 */
export function installHref(ws: string | null = null): string {
  return `/settings/marketplace/install/file${settingsSearch(ws, null)}`;
}

/**
 * The install view of a plugin a source lists, `/settings/marketplace/install/<source>/<plugin>`,
 * in the frame of the workspace `ws` (the address names the source and the plugin, never a plan).
 */
export function sourceInstallHref(from: SourcePlugin, ws: string | null = null): string {
  return `/settings/marketplace/install/${encodeURIComponent(from.source)}/${encodeURIComponent(from.plugin)}${settingsSearch(ws, null)}`;
}

/** Settings › MCP servers, its add form or a link's page, in the frame of `ws`. */
export function mcpHref(page: McpPage | null, ws: string | null = null): string {
  let tail = "";
  if (page?.page === "add") tail = "/add";
  else if (page?.page === "link") tail = `/${encodeURIComponent(page.link)}`;
  return `/settings/mcp${tail}${settingsSearch(ws, null)}`;
}

/** A plugin's settings page in the workspace `ws`, `/settings/plugins/<plugin>?ws=<ws>`. */
export function pluginSettingsHref(plugin: string, ws: string | null = null): string {
  return `/settings/plugins/${encodeURIComponent(plugin)}${settingsSearch(ws, null)}`;
}

/**
 * The Marketplace search an address carries, `?q=`: its first `q`, cleaned as typed text is,
 * or null when absent or blank. Never a pattern; never trusted beyond plain text.
 */
export function parseSearchQuery(search: string): string | null {
  const q = new URLSearchParams(search).get("q");
  return q === null ? null : queryParamOf(q);
}

/**
 * `search` (a `?…` part) with `q` set to `text` cleaned, or removed when it is blank; every
 * other parameter kept, and any second `q` dropped.
 */
export function searchWithQuery(search: string, text: string): string {
  const params = new URLSearchParams(search);
  const q = queryParamOf(text);
  if (q !== null) params.set("q", q);
  else params.delete("q");
  return queryString(params);
}

/**
 * The Settings address `route` stands at, for the workspace `ws`: the switcher keeps the page,
 * and the Marketplace's search `q` and filter `added` on the Marketplace and its store pages.
 */
export function settingsRouteHref(
  route: { category: string | null; plugin: string | null; install?: true; from?: SourcePlugin; mcp?: McpPage },
  fallback: string,
  ws: string | null,
  q: string | null = null,
  added = false,
): string {
  if (route.category === "plugins" && route.plugin !== null) return pluginSettingsHref(route.plugin, ws);
  if (route.category === "mcp" && route.mcp) return mcpHref(route.mcp, ws);
  if (route.category === "marketplace" && route.install) return route.from ? sourceInstallHref(route.from, ws) : installHref(ws);
  if (route.category === "marketplace") return route.plugin !== null ? storeHref(route.plugin, ws, q, added) : marketplaceHref(ws, q, added);
  return settingsHref(route.category ?? fallback, ws);
}

/**
 * Where a Settings page's workspace picker leads for `ws`: the same Settings page, `?ws` changed
 * (the search `q` and the filter `added` kept), never the workspace itself. Off Settings, the
 * `fallback` category.
 */
export function settingsScopeHref(route: Route, fallback: string, ws: string, q: string | null = null, added = false): string {
  return route.name === "settings" ? settingsRouteHref(route, fallback, ws, q, added) : settingsHref(fallback, ws);
}

/** A plugin's pane in the address, `?pane=` or `?rpane=`: `<plugin>:<pane id>`. */
export const PANE_KEY = /^[a-z0-9][a-z0-9_-]{0,63}:[a-z0-9][a-z0-9_-]{0,63}$/i;

/**
 * A pane of the right toolbar shown in place of the conversations (`?rpane`): Activity, or a
 * plugin's `bar: "right"` pane as `<plugin>:<id>`. Usage is not built.
 */
export type RightPane = "activity" | `${string}:${string}`;

/** Reads `?rpane`: a pane the shell knows or a plugin pane's key, else null (the conversations). */
export function parseRightPane(value: string | null): RightPane | null {
  if (value === "activity") return value;
  return value !== null && PANE_KEY.test(value) ? (value as RightPane) : null;
}

/** Reads `?pane` (a tab's left column): a plugin pane's key, `none`, or null when absent or malformed. */
export function parsePane(value: string | null): string | null {
  return value !== null && (value === "none" || PANE_KEY.test(value)) ? value : null;
}

/** `search` with `pane` set to `value`, or removed for null; other parameters kept. */
export function searchWithPane(search: string, value: string | null): string {
  const params = new URLSearchParams(search);
  if (value !== null) params.set("pane", value);
  else params.delete("pane");
  return queryString(params);
}

/**
 * `search` with `rpane` set to `pane`, or removed for null; other parameters kept. `plugin` (the
 * Activity pane's filter) goes with any pane but Activity.
 */
export function searchWithRightPane(search: string, pane: RightPane | null): string {
  const params = new URLSearchParams(search);
  if (pane !== null) params.set("rpane", pane);
  else params.delete("rpane");
  if (pane !== "activity") params.delete("plugin");
  return queryString(params);
}

/** Reads `?plugin`, the plugin the Activity pane filters on: a plugin id, else null (all plugins). */
export function parseActivityPlugin(value: string | null): string | null {
  return value !== null && PLUGIN_ID.test(value) ? value : null;
}

/** `search` with `plugin` set to `id`, or removed for null; other parameters kept. */
export function searchWithActivityPlugin(search: string, id: string | null): string {
  const params = new URLSearchParams(search);
  if (id !== null) params.set("plugin", id);
  else params.delete("plugin");
  return queryString(params);
}
