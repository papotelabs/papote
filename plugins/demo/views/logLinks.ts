// What the Log tab does with a link the person activated in its `ui-log` (wiki: Log widget,
// "Links"). The widget opens a URL outside Papote itself and only reports it; a path it never
// opens: the view decides. A path the widget resolved against the log's `cwd` is a file of the
// workspace, which the view opens in Files' tab at its line with `navigate`. An absolute path, or one that climbs above the
// workspace, has no `resolved`: the view cannot tell whether it lies in the workspace, so it says
// so and opens nothing.

import { workspaceLink, type LogLinkEvent } from "@papote/plugin/view";

export type LinkOutcome =
  /** The shell opened it outside Papote (an `https:` or loopback `http:` URL). */
  | { kind: "url"; href: string }
  /** A workspace file: `href` is the `papote:` address of it in Files' tab, at `line` when the link named one. */
  | { kind: "file"; path: string; line?: number; href: string }
  /** An absolute path (`C:\…`, `/home/…`): nothing to resolve it against. */
  | { kind: "absolute"; path: string }
  /** A relative path that climbs above the workspace. */
  | { kind: "outside"; path: string };

/** `C:\a`, `C:/a`, `\\server\share`, `/a`: a path that does not hang off `cwd`. */
export function isAbsolutePath(path: string): boolean {
  return /^[A-Za-z]:[\\/]/.test(path) || path.startsWith("/") || path.startsWith("\\");
}

/** What activating `link` comes to. */
export function linkOutcome(link: LogLinkEvent): LinkOutcome {
  if (link.kind === "url") return { kind: "url", href: link.href };
  if (link.resolved !== undefined && link.resolved !== "") {
    const segments = link.resolved.split("/").filter((s) => s !== "");
    const query = link.line !== undefined ? { line: String(link.line) } : undefined;
    return { kind: "file", path: link.resolved, line: link.line, href: workspaceLink(["files", ...segments], query) };
  }
  return { kind: isAbsolutePath(link.path) ? "absolute" : "outside", path: link.path };
}
