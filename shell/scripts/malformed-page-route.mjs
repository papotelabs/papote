// Dev server: a page address with a malformed percent escape. Used by vite.config.ts.
//
// Vite's own middleware fails to decode `/w/%E0%A4%A` and answers a bare 404. The shell's router
// shows its "Nothing lives at this address" page for such a path, and papote-server serves
// index.html for it (crates/papote-server/src/static_files.rs): the dev server does the same.

/** Vite's internal prefixes, never a page. */
const INTERNAL = ["/@", "/__", "/node_modules/"];
/** A `%` not followed by two hex digits. */
const BROKEN_ESCAPE = /%(?![0-9A-Fa-f]{2})/;

/**
 * Whether `url` (a request target) is a page route whose only fault is a malformed escape: a
 * pathname with a `%` not followed by two hex digits, no "." in its last raw segment, and not
 * under Vite's internal prefixes. The query is ignored.
 * @param {string} url
 * @returns {boolean}
 */
export function isMalformedPageRoute(url) {
  const path = url.split("?")[0] ?? "";
  if (!path.startsWith("/") || INTERNAL.some((prefix) => path.startsWith(prefix))) return false;
  const segments = path.split("/");
  if ((segments[segments.length - 1] ?? "").includes(".")) return false;
  // As papote-server: only a `%` not followed by two hex digits; escapes that decode to bytes that
  // are not UTF-8 (`%ff`, an overlong `%c0%af`) are left to Vite.
  return segments.some((segment) => BROKEN_ESCAPE.test(segment));
}

/**
 * The dev-only Vite plugin: a middleware before Vite's own rewrites such a request to `/` (query
 * kept), so index.html is served and the browser keeps its address.
 * @returns {import("vite").Plugin}
 */
export function malformedPageRoute() {
  return {
    name: "papote-malformed-page-route",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use((req, _res, next) => {
        const url = req.url ?? "";
        if ((req.method === "GET" || req.method === "HEAD") && isMalformedPageRoute(url)) {
          const query = url.indexOf("?");
          req.url = query < 0 ? "/" : `/${url.slice(query)}`;
        }
        next();
      });
    },
  };
}
