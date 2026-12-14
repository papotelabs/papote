// A view's link to a page of the workspace it is drawn in, for `ui-link`'s `href` (wiki: Remote
// rendering, "ui-link"). Written without the workspace's slug (`init.workspace` gives it, but a
// `papote:` link needs none): the shell resolves `papote:<route>` to the workspace hosting the view:
//
// - `papote:settings/…` is a Settings page about that workspace (`/settings/…?ws=<slug>`);
// - `papote:<tab>/…` is a page of it (`/w/<slug>/<tab>/…`), `papote:` alone the workspace.
//
// The shell refuses a route starting with `/`, holding `\`, an empty segment or a `.`/`..` one.

/** The scheme of a link to a page of the view's own workspace. */
export const WORKSPACE_LINK_SCHEME = "papote";

/**
 * A `ui-link` `href` to a page of the view's own workspace: each segment percent-encoded and
 * joined with `/`, then the query, if any. `workspaceLink(["settings", "plugins", "plugin", "runner"])`
 * is `papote:settings/plugins/plugin/runner`, the Runner's settings page; the earlier
 * `papote:settings/plugins/runner` still opens it. `workspaceLink(["files", ".papote", "dashboard"])`
 * opens that folder in the Files tab.
 */
export function workspaceLink(segments: readonly string[], query?: Readonly<Record<string, string>>): string {
  const path = segments.map((s) => encodeURIComponent(s)).join("/");
  const search = query && Object.keys(query).length > 0 ? `?${new URLSearchParams(query).toString()}` : "";
  return `${WORKSPACE_LINK_SCHEME}:${path}${search}`;
}

/**
 * The segment before a plugin's id in its settings page's address, `/settings/plugins/plugin/<id>`:
 * a segment of its own, so that no plugin id (`marketplace` included) is read as a page of the
 * Plugins category. The earlier `/settings/plugins/<id>` (and `papote:settings/plugins/<id>`) still
 * opens the page: the shell leads it to the new address.
 */
export const PLUGIN_SETTINGS_SEGMENT = "plugin";

/**
 * The in-app route of `plugin`'s settings page in the workspace `workspace` (its slug):
 * `/settings/plugins/plugin/<plugin>?ws=<workspace>`. With `key`, `#setting-<key>`: Settings brings
 * that setting's row into view and rings it (opening Advanced when it is there). A `ui-link` `href`
 * and a `navigate` route both take it. In a view, `settingsRoute(key?)` fills in its own plugin and
 * workspace.
 */
export function pluginSettingsRoute(workspace: string, plugin: string, key?: string): string {
  const anchor = key === undefined || key === "" ? "" : `#setting-${encodeURIComponent(key)}`;
  const search = new URLSearchParams({ ws: workspace }).toString();
  return `/settings/plugins/${PLUGIN_SETTINGS_SEGMENT}/${encodeURIComponent(plugin)}?${search}${anchor}`;
}
