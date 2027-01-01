// The URL format's addresses, read and written (wiki: URL format). Pure: no window here.

import { queryParamOf } from "./query";
import { MARKETPLACE_PAGE, MCP_PAGE, MOVED_PAGES, PLUGIN_PAGE_SEGMENT, firstPage, isCategory, movedPage, movedSubpage, removedPage } from "./settingsCategories";
import { SHOW_ADDED, marketplaceHref, pluginSettingsHref } from "./settingsHrefs";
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
   * `/settings[/<category>/<page>]`; `/settings` alone (both null) opens Workspace › Folder.
   * `plugin` is a store page's plugin id, `/settings/plugins/marketplace/<plugin>`, or a plugin's
   * settings page's, `/settings/plugins/plugin/<plugin>` (category `plugins`, no `page`); null on every
   * other Settings page. `install`: the install view of a folder or a zip,
   * `/settings/plugins/marketplace/install/file` (one segment more than a store page, so no plugin
   * id's store page can be it); absent elsewhere. With `from`, the install view of a plugin a
   * source lists, `/settings/plugins/marketplace/install/<source>/<plugin>` (wiki: Updates and
   * distribution › Installing from a source). `mcp`: a sub page of Experimental › MCP servers,
   * `/settings/experimental/mcp-servers/add` or `…/<link>`; absent elsewhere. A category or a page
   * the tree lacks is still a Settings route: the frame says there is no such page.
   */
  | { name: "settings"; category: string | null; page: string | null; plugin: string | null; install?: true; from?: SourcePlugin; mcp?: McpPage }
  /**
   * An address that now lives elsewhere, which the app replaces with `to`: the workspace's Plugins
   * page, `/w/<ws>/plugins[/catalogue]`, is the Marketplace showing that workspace's plugins.
   * `keep`: the address's own query and fragment go along (a Settings address of the earlier flat
   * list, or a category alone). `moved`: that flat list's id, whose fragment may name a part that
   * went to another page (`redirectTarget`).
   */
  | { name: "redirect"; to: string; keep?: true; moved?: string }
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

/** `parts` as an address, each segment percent-encoded. */
function pathOf(parts: readonly string[]): string {
  return `/${parts.map(encodeURIComponent).join("/")}`;
}

/**
 * The Settings addresses: `/settings`, a category's sub-page, a plugin's page, the pages under the
 * Marketplace and MCP servers, and the redirect of an address of the earlier flat list or of a
 * category alone (to its first sub-page); null otherwise.
 */
function settingsRoute(parts: readonly string[]): Route | null {
  const [, second, third] = parts;
  if (second === undefined) return { name: "settings", category: null, page: null, plugin: null };
  if (parts.length === 2) return settingsAlone(second);
  // The pages the flat list had under Marketplace and MCP servers keep their tail under the new page.
  if (second === "marketplace" || second === "mcp") {
    const under = ["settings", ...(MOVED_PAGES[second] ?? "").split("/"), ...parts.slice(2)];
    return settingsRoute(under)?.name === "settings" ? { name: "redirect", to: pathOf(under), keep: true } : null;
  }
  if (third === undefined) return null;
  const rest = parts.slice(3);
  // An unknown category is Settings' to say, as an unknown page is: not found, the side list kept.
  if (!isCategory(second)) return rest.length === 0 && SLUG.test(second) && SLUG.test(third) ? { name: "settings", category: second, page: third, plugin: null } : null;
  // A sub-page that moved to another category: its old address leads to the new one.
  const moved = rest.length === 0 ? movedSubpage(second, third) : null;
  if (moved !== null) return { name: "redirect", to: `/settings/${moved}`, keep: true };
  if (second === "plugins") return pluginsRoute(third, rest);
  // A sub-page since removed leads to the one that took over what it showed, its query kept.
  const removed = rest.length === 0 ? removedPage(second, third) : null;
  if (removed !== null) return { name: "redirect", to: `/settings/${removed}`, keep: true };
  if (`${second}/${third}` === MCP_PAGE && rest.length > 0) {
    const mcp = rest.length === 1 ? mcpPageOf(rest[0] ?? "") : null;
    return mcp === null ? null : { name: "settings", category: second, page: third, plugin: null, mcp };
  }
  return rest.length === 0 && SLUG.test(third) ? { name: "settings", category: second, page: third, plugin: null } : null;
}

/** `/settings/<one segment>`: an id of the earlier flat list, a category, or a name the frame says it lacks. */
function settingsAlone(segment: string): Route | null {
  if (!SLUG.test(segment)) return null;
  // The flat list's ids first: `/settings/agents` was a page before `agents` was a category.
  const moved = movedPage(segment, "");
  if (moved !== null) return { name: "redirect", to: `/settings/${moved}`, keep: true, moved: segment };
  if (isCategory(segment)) return { name: "redirect", to: `/settings/${firstPage(segment)}`, keep: true };
  return { name: "settings", category: segment, page: null, plugin: null };
}

/**
 * Under `/settings/plugins/`: the Marketplace with its store and install pages, or a plugin's
 * settings page, `/settings/plugins/plugin/<id>`, under a segment of its own so that any id has
 * one (`marketplace` too). The earlier `/settings/plugins/<id>` leads there, but for `marketplace`,
 * which was always the Marketplace.
 */
function pluginsRoute(third: string, rest: readonly string[]): Route | null {
  if (third === PLUGIN_PAGE_SEGMENT && rest.length === 1) {
    const [id = ""] = rest;
    return PLUGIN_ID.test(id) ? { name: "settings", category: "plugins", page: null, plugin: id } : null;
  }
  if (`plugins/${third}` !== MARKETPLACE_PAGE) {
    return rest.length === 0 && PLUGIN_ID.test(third) ? { name: "redirect", to: pluginSettingsHref(third), keep: true } : null;
  }
  const base = { name: "settings", category: "plugins", page: third } as const;
  const [first, source, plugin] = rest;
  if (first === undefined) return { ...base, plugin: null };
  if (rest.length === 1) return PLUGIN_ID.test(first) ? { ...base, plugin: first } : null;
  if (first !== "install") return null;
  if (rest.length === 2 && source === "file") return { ...base, plugin: null, install: true };
  if (rest.length === 3 && source !== undefined && plugin !== undefined && source !== "file" && SLUG.test(source) && PLUGIN_ID.test(plugin)) {
    return { ...base, plugin: null, install: true, from: { source, plugin } };
  }
  return null;
}

/**
 * Where a redirect leads from the address `search` + `hash` stand at: `to`, with the query and
 * the fragment when it keeps them, on the page the fragment's part moved to when it names one.
 */
export function redirectTarget(redirect: { to: string; keep?: true; moved?: string }, search: string, hash: string): string {
  if (redirect.keep !== true) return redirect.to;
  const fragment = safeDecode(hash.replace(/^#/, "")) ?? "";
  const page = redirect.moved === undefined ? null : movedPage(redirect.moved, fragment);
  return `${page === null ? redirect.to : `/settings/${page}`}${search}${hash}`;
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
 * and without it the link would lead to the address as it stands, a move to nowhere.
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
  // A Settings address of the earlier flat list is on its way to a Settings page: framed as one.
  return route.name === "settings" || (route.name === "redirect" && route.keep === true) ? ws : null;
}

/** `framedOf` for an address, its `?ws` read and checked. */
function framedBy(pathname: string, search: string): string | null {
  const ws = new URLSearchParams(search).get("ws");
  return framedOf(parseRoute(pathname), ws !== null && SLUG.test(ws) ? ws : null);
}

/**
 * `to`, with the conversation (`c`), the worktree (`wt`) and the right bar's pane (`rpane`, and
 * Activity's `plugin`, unless `to` names a right pane) of `here` kept: when `to` leads to
 * another path, and both addresses hold the panel of the same workspace (a tab or a Settings page
 * framed on it), the answer is `to` with `here`'s `c` and `wt`, each unless `to` sets it. Any other
 * link is `to` unchanged, so a move to another workspace or Home closes the conversation and drops
 * the worktree (a slug names a folder of one workspace), and so does a link that keeps the path
 * without `c` (`withConversation(null)`). `carryWorktree` false: `wt` is not added (a view asked
 * for the main checkout).
 */
export function keepConversationAcross(to: string, here: { pathname: string; search: string }, carryWorktree = true): string {
  return new URL(to, "https://papote.invalid").pathname === here.pathname ? to : keepConversationWithin(to, here, carryWorktree);
}

/**
 * `keepConversationAcross` for a route that is not the address rebuilt, so one to the path already
 * shown keeps `c` and `wt` too: a plugin view's `navigate { route }` names a place of its own and
 * knows neither parameter, and it may name the place shown (the same file opened twice by a
 * double-click, the file's other side). Still `to` unchanged for another workspace, Home, or a
 * parameter `to` sets itself.
 */
export function keepConversationWithin(to: string, here: { pathname: string; search: string }, carryWorktree = true): string {
  const kept = new URLSearchParams(here.search);
  const target = new URL(to, "https://papote.invalid");
  const frame = framedBy(here.pathname, here.search);
  if (frame === null || frame !== framedBy(target.pathname, target.search)) return to;
  let changed = false;
  // The right bar's pane (`rpane`, with the Activity filter `plugin`) is the frame's, as `c` is:
  // a move to another tab leaves it open, unless `to` names a right pane itself.
  const rightPaneSet = target.searchParams.has("rpane");
  for (const key of carryWorktree ? ["c", "wt", "rpane", "plugin"] : ["c", "rpane", "plugin"]) {
    const value = kept.get(key);
    if (value === null || target.searchParams.has(key)) continue;
    if ((key === "rpane" || key === "plugin") && rightPaneSet) continue;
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

// The Settings addresses, written (settingsHrefs.ts).
export { SHOW_ADDED, installHref, marketplaceHref, mcpHref, pluginSettingsHref, settingsHref, settingsRouteHref, settingsScopeHref, sourceInstallHref, storeHref } from "./settingsHrefs";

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
