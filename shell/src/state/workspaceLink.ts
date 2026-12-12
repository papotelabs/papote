// A link to a page of the workspace a view is drawn in, written without its slug (wiki: Remote
// rendering, "ui-link"): `papote:<route>`. A view does not know its workspace's slug, so the
// shell puts it in. Pure.
//
// - `papote:settings[/<category>…][?…]` is a Settings page about this workspace:
//   `/settings/…?ws=<slug>`, any `ws` the link wrote replaced.
// - `papote:<tab>[/<path>…][?…]` is a page of the workspace: `/w/<slug>/<tab>/…`;
//   `papote:` alone is the workspace itself, `/w/<slug>`.
// - The rest is written as an address is (segments percent-encoded), with its `?query` and
//   `#fragment`. Refused (null): a route starting with `/`, a `\` anywhere (the URL parser reads it
//   as `/`), a `.` or `..` segment, even percent-encoded (the parser climbs out of the workspace on
//   it), an empty segment, and a control character; and any link when there is no workspace.

import { WORKSPACE_LINK_SCHEME } from "@papote/plugin";
import { DOTS, statusLinkRoute } from "./statusLink";

const PREFIX = `${WORKSPACE_LINK_SCHEME}:`;

/** Whether `href` is written as a workspace link, whatever it holds. */
export function isWorkspaceLink(href: string): boolean {
  return href.slice(0, PREFIX.length).toLowerCase() === PREFIX;
}

/** `href` as an in-app route in the workspace `ws`, or null when it is not a workspace link or is refused. */
export function workspaceLinkRoute(href: string, ws: string | null): string | null {
  if (ws === null || ws === "" || !isWorkspaceLink(href)) return null;
  const rest = href.slice(PREFIX.length);
  if (rest.startsWith("/") || rest.includes("\\")) return null;
  const cut = rest.search(/[?#]/);
  const path = cut < 0 ? rest : rest.slice(0, cut);
  const tail = cut < 0 ? "" : rest.slice(cut);
  const segments = path === "" ? [] : path.split("/");
  if (segments.some((s) => s === "" || DOTS.test(s))) return null;
  const hashAt = tail.indexOf("#");
  const query = hashAt < 0 ? tail : tail.slice(0, hashAt);
  const hash = hashAt < 0 ? "" : tail.slice(hashAt);
  const route =
    segments[0] === "settings"
      ? `/${segments.join("/")}?${withWorkspace(query, ws)}${hash}`
      : `/w/${encodeURIComponent(ws)}${segments.map((s) => "/" + s).join("")}${query}${hash}`;
  return statusLinkRoute(route);
}

/** The query of `?…` (or nothing) with `ws` set to this workspace, last. */
function withWorkspace(query: string, ws: string): string {
  const params = new URLSearchParams(query.slice(1));
  params.delete("ws");
  params.append("ws", ws);
  return params.toString();
}
