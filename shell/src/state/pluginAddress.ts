// A plugin's part of the address (wiki: URL format, "A plugin's part of the address"):
// `/w/<ws>/<tab>/<plugin path>?<plugin query>`. The path is read by `parseRoute`; this reads the
// query, writes the addresses a view's `navigate` asks for, and checks what a view sends. Pure.

import { keepWorktree, queryString, workspaceHref } from "./routes";

/** The shell's own parameters: never the plugin's, and kept when a plugin navigates. */
export const SHELL_PARAMS: ReadonlySet<string> = new Set(["c", "pane", "rpane", "palette", "preview", "ws", "q", "plugin", "show", "wt", "end"]);

/**
 * A worktree's slug, `?wt=<slug>` (wiki: Git plugin, "Worktrees"): lowercase letters, digits and
 * `-`, neither first nor last, at most 64 characters (the Git plugin makes them up to 40, then
 * `-wt` or `-2`…). The folder is `.papote/work/<slug>`, so nothing here can climb out of it.
 */
const WORKTREE_SLUG = /^[a-z0-9](?:[a-z0-9-]{0,62}[a-z0-9])?$/;
/** An end action's id, `?end=<id>` (wiki: Core slot handlers, "End actions"). */
const END_ACTION = /^[a-z][a-z0-9-]{0,31}$/;

/** The worktree shown, read from `?wt`; null for the main checkout, or a malformed slug. */
export function parseWorktree(value: string | null): string | null {
  return value !== null && WORKTREE_SLUG.test(value) ? value : null;
}

/** A worktree a view asked to show: a slug or null (the main checkout); undefined when malformed. */
export function checkWorktree(value: unknown): string | null | undefined {
  if (value === null) return null;
  return typeof value === "string" && WORKTREE_SLUG.test(value) ? value : undefined;
}

/** The end action whose dialog the address opens, read from `?end`; null when absent or malformed. */
export function parseEndAction(value: string | null): string | null {
  return value !== null && END_ACTION.test(value) ? value : null;
}

/** `href` (an in-app address) with `?wt` set to `worktree`, or removed for null; the rest kept. */
export function hrefWithWorktree(href: string, worktree: string | null): string {
  const url = new URL(href, "https://papote.invalid");
  if (worktree === null) url.searchParams.delete("wt");
  else url.searchParams.set("wt", worktree);
  return `${url.pathname}${queryString(url.searchParams)}${url.hash}`;
}

/**
 * The address that shows `slug` (null: the main checkout) in the tabs of `workspace`: `here` with
 * `?wt` set or removed, the rest kept, when `here` holds that workspace's panel (`framed`);
 * otherwise the workspace's address (its default tab, with `conversation` open) with `?wt`.
 */
export function worktreeTarget(here: string, framed: string | null, workspace: string, conversation: string, slug: string | null): string {
  return hrefWithWorktree(framed === workspace ? here : workspaceHref(workspace, conversation), slug);
}

/** At most this many plugin parameters; the rest are dropped. */
export const MAX_QUERY_KEYS = 20;
/** A longer value (in characters) drops its parameter. */
export const MAX_QUERY_VALUE = 2048;
/** A plugin path has at most this many segments, each at most MAX_SEGMENT characters. */
export const MAX_SEGMENTS = 64;
export const MAX_SEGMENT = 1024;

/** Control characters, and the bidi controls that would reorder what is shown. */
// eslint-disable-next-line no-control-regex
const UNSAFE = /[\u0000-\u001f\u007f\u200E\u200F\u202A-\u202E\u2066-\u2069]/gu;
const KEY = /^[A-Za-z0-9_.-]{1,64}$/;

export type PluginQuery = Record<string, string>;

/** Puts `value` under `key` as an own property, whatever the key (`__proto__` included). */
function put(query: PluginQuery, key: string, value: string): void {
  Object.defineProperty(query, key, { value, enumerable: true, writable: true, configurable: true });
}

/** A value as the plugin gets it: controls taken out; null when too long. */
function cleanValue(value: string): string | null {
  return value.length > MAX_QUERY_VALUE ? null : value.replace(UNSAFE, "");
}

/**
 * The plugin's parameters of `search`: every one but the shell's own, the first of a repeated
 * key, at most MAX_QUERY_KEYS. Keys are letters, digits, `_`, `.`, `-` (others are dropped).
 */
export function parsePluginQuery(search: string): PluginQuery {
  const query: PluginQuery = {};
  let count = 0;
  for (const [key, value] of new URLSearchParams(search)) {
    if (SHELL_PARAMS.has(key) || !KEY.test(key) || Object.hasOwn(query, key)) continue;
    const clean = cleanValue(value);
    if (clean === null) continue;
    put(query, key, clean);
    if (++count >= MAX_QUERY_KEYS) break;
  }
  return query;
}

/** Whether two plugin queries hold the same parameters. */
export function sameQuery(a: PluginQuery, b: PluginQuery): boolean {
  const keys = Object.keys(a);
  return keys.length === Object.keys(b).length && keys.every((k) => Object.hasOwn(b, k) && b[k] === a[k]);
}

/**
 * The address of a tab at `path` with `query`, keeping the shell's own parameters of `search`
 * (`c`, `pane`…): what a view's `navigate { path, query }` leads to.
 */
export function tabHref(slug: string, segment: string, path: readonly string[], query: PluginQuery, search = ""): string {
  const base = workspaceHref(slug, null, segment);
  const tail = path.map((p) => `/${encodeURIComponent(p)}`).join("");
  const params = new URLSearchParams();
  for (const [key, value] of new URLSearchParams(search)) if (SHELL_PARAMS.has(key) && !params.has(key)) params.set(key, value);
  for (const key of Object.keys(query)) if (!SHELL_PARAMS.has(key)) params.set(key, query[key] ?? "");
  return `${base}${tail}${queryString(params)}`;
}

/**
 * `route` (an in-app address the core built, as `plugin.runCommand` answers it) with the
 * shell's own parameters of `here` (the address as it stands) that it does not set itself (`c`,
 * `rpane`…): what following a handler's route leads to, as a view's `navigate` keeps them. What
 * the route sets wins: the `pane` a handler names replaces the one shown. The worktree (`wt`) is
 * kept only when `route` stays in the workspace `here` holds (`keepWorktree`): a slug names a
 * folder of one workspace, and a route followed from Home or another workspace (a conversation's
 * menu item, state/conversationPluginItems.ts) must not carry it over.
 */
export function keepShellParams(route: string, here: { pathname: string; search: string }): string {
  const url = new URL(route, "https://papote.invalid");
  for (const [key, value] of new URLSearchParams(here.search)) {
    if (key !== "wt" && SHELL_PARAMS.has(key) && !url.searchParams.has(key)) url.searchParams.set(key, value);
  }
  return keepWorktree(`${url.pathname}${url.search.replaceAll("+", "%20")}${url.hash}`, here);
}

/** A plugin path a view sent, checked as `parseRoute` reads one; null when refused. */
export function checkPath(value: unknown): string[] | null {
  if (!Array.isArray(value) || value.length > MAX_SEGMENTS) return null;
  const out: string[] = [];
  for (const segment of value) {
    if (typeof segment !== "string" || segment === "" || segment === "." || segment === ".." || segment.length > MAX_SEGMENT) return null;
    if (segment.replace(UNSAFE, "") !== segment) return null;
    out.push(segment);
  }
  return out;
}

/** A plugin query a view sent: string values only, the shell's own keys dropped; null when not an object. */
export function checkQuery(value: unknown): PluginQuery | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const query: PluginQuery = {};
  let count = 0;
  for (const [key, raw] of Object.entries(value)) {
    if (typeof raw !== "string" || SHELL_PARAMS.has(key) || !KEY.test(key)) continue;
    const clean = cleanValue(raw);
    if (clean === null) continue;
    put(query, key, clean);
    if (++count >= MAX_QUERY_KEYS) break;
  }
  return query;
}
