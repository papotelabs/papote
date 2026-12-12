// Which status item links the shell follows (row 114, URL format › Status item links): only an
// in-app route, `/` and then a character other than `/` or `\`. Anything else is refused and the
// item is drawn without a link.

/** A segment the URL parser reads as `.` or `..`: `%2e` is a dot to it. */
export const DOTS = /^(?:\.|%2e){1,2}$/i;

/**
 * The link as a route, or null when it is refused.
 *
 * Refused: anything not starting with `/` (`https://…`, `javascript:…`, a relative path), a lone
 * `/`, `//host` (protocol-relative: another site), `/\host` (the URL parser reads `\` as `/`), any
 * control character (the parser drops tab, LF and CR wherever they are, so `/\t/host` would become
 * `//host`), and a `.` or `..` segment of the path, written with `%2e` or after a `\` too: the
 * parser reads them as dots and slashes, so `/w/a/files/%2e%2e/%2e%2e/settings` would climb out
 * of the tab. Other percent escapes stay as they are (`/%2F%2Fhost` is a path on this origin).
 */
export function statusLinkRoute(link: string | null | undefined): string | null {
  if (typeof link !== "string" || link.length < 2) return null;
  if (!link.startsWith("/")) return null;
  const second = link[1];
  if (second === "/" || second === "\\") return null;
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f]/.test(link)) return null;
  const cut = link.search(/[?#]/);
  const path = cut < 0 ? link : link.slice(0, cut);
  if (path.split(/[/\\]/).some((segment) => DOTS.test(segment))) return null;
  return link;
}
