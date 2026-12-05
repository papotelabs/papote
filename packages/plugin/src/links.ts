// A view's link to a page of the workspace it is drawn in, for `ui-link`'s `href` (wiki: Remote
// rendering, "ui-link"). A view does not know its workspace's slug; the shell resolves
// `papote:<route>` to the workspace hosting the view:
//
// - `papote:settings/…` is a Settings page about that workspace (`/settings/…?ws=<slug>`);
// - `papote:<tab>/…` is a page of it (`/w/<slug>/<tab>/…`), `papote:` alone the workspace.
//
// The shell refuses a route starting with `/`, holding `\`, an empty segment or a `.`/`..` one.

/** The scheme of a link to a page of the view's own workspace. */
export const WORKSPACE_LINK_SCHEME = "papote";

/**
 * A `ui-link` `href` to a page of the view's own workspace: each segment percent-encoded and
 * joined with `/`, then the query, if any. `workspaceLink(["settings", "plugins", "runner"])` is
 * `papote:settings/plugins/runner`; `workspaceLink(["files", ".papote", "dashboard"])` opens that
 * folder in the Files tab.
 */
export function workspaceLink(segments: readonly string[], query?: Readonly<Record<string, string>>): string {
  const path = segments.map((s) => encodeURIComponent(s)).join("/");
  const search = query && Object.keys(query).length > 0 ? `?${new URLSearchParams(query).toString()}` : "";
  return `${WORKSPACE_LINK_SCHEME}:${path}${search}`;
}
