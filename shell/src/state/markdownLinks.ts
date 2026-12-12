// The links and anchors of a Markdown document a view shows (`ui-markdown`): which link stays
// inside the document or the workspace, where a relative link points once resolved against the
// document's own path, and the anchors of its headings (GitHub's way, so `#install` in a README
// reaches `## Install`); and the file of the workspace an image's address names (`imagePath`).
// Pure, so the rules are tested without a page.

/** Longest `href` a local link may have; past it, the link is text (the file selectors' cap). */
export const MAX_LOCAL_HREF = 4096;

/** A scheme at the start (`https:`, `file:`, `javascript:`, `C:`): not a relative link. */
const SCHEME = /^[a-z][a-z0-9+.-]*:/i;
/** Whether `text` holds a C0 or C1 control character, which no real link holds. */
function hasControl(text: string): boolean {
  for (let i = 0; i < text.length; i++) {
    const c = text.codePointAt(i) ?? 0;
    if (c < 0x20 || (c >= 0x7f && c <= 0x9f)) return true;
  }
  return false;
}

/**
 * A link that stays in the workspace or the document: relative (`docs/setup.md`, `../a.md#x`),
 * from the workspace's root (`/docs/a.md`) or an anchor (`#install`). Null for a scheme
 * (`https:`, `file:`, `mailto:`), a protocol-relative `//host`, a backslash, a control character
 * or an empty or over-long text.
 */
export function localHref(url: string): string | null {
  const href = url.trim();
  if (href === "" || href.length > MAX_LOCAL_HREF) return null;
  if (SCHEME.test(href) || href.startsWith("//") || href.includes("\\") || hasControl(href)) return null;
  return href;
}

/** `%20` and the like decoded; the text as it is when it is not valid percent-encoding. */
function decoded(text: string): string {
  try {
    return decodeURIComponent(text);
  } catch {
    return text;
  }
}

/** `text` up to its first `?`: the query dropped. */
function withoutQuery(text: string): string {
  const at = text.indexOf("?");
  return at === -1 ? text : text.slice(0, at);
}

/** What a local link names: the workspace path it resolves to (when it names a file) and its anchor. */
export interface LocalTarget {
  /** Resolved against the document's folder, `/`-separated; absent for an anchor alone, or when the link climbs above the root. */
  path?: string;
  /** The `#fragment`, decoded, without the `#`; absent when there is none. */
  anchor?: string;
}

/** The folders of `rest` applied to the document's folder (or the root, for `/x`); null when a segment holds a separator or climbs above the root. */
function walkSegments(rest: string, document: string | undefined): string[] | null {
  const from = rest.startsWith("/") ? [] : (document ?? "").split("/").slice(0, -1);
  const parts = from.filter((p) => p !== "" && p !== ".");
  for (const segment of rest.split("/").map(decoded)) {
    if (segment.includes("/") || segment.includes("\\")) return null;
    if (segment === "" || segment === ".") continue;
    if (segment !== "..") parts.push(segment);
    else if (parts.length === 0) return null;
    else parts.pop();
  }
  return parts;
}

/**
 * Where `href` (from {@link localHref}) points, read from `document`, the document's own path
 * (`docs/README.md`). `/x` counts from the workspace's root; `..` past the root gives no path.
 * Each segment is decoded before it is read, as the URL parser and `resolveLogPath` read it: an
 * encoded `%2e%2e` is a step up too, never a name handed to the view, and a segment that decodes to
 * a `/` or a `\` gives no path. Without `document`, a relative link resolves from the root. A
 * `?query` is dropped.
 */
export function resolveLocal(href: string, document: string | undefined): LocalTarget {
  const hash = href.indexOf("#");
  const anchor = hash === -1 ? "" : decoded(href.slice(hash + 1));
  const rest = withoutQuery(hash === -1 ? href : href.slice(0, hash));
  const target: LocalTarget = {};
  if (anchor !== "") target.anchor = anchor;
  if (rest === "") return target;
  const parts = walkSegments(rest, document);
  if (parts === null) return target;
  if (parts.length > 0) target.path = parts.join("/");
  return target;
}

/** A `file:` link's start, as a plugin's link writes a workspace file (`file:docs/logo.png`). */
const FILE_SCHEME = /^file:/i;
/** A drive letter at the start of a segment (`C:`), once the segments are decoded (`%43%3A`). */
const DRIVE = /(?:^|\/)[a-z]:/i;

/**
 * The file of the workspace an image's address names, from the workspace's root and
 * `/`-separated, or null when it names none inside it. Three ways to write one:
 * - relative (`logo.png`, `../img/a.png`), from the folder of `document` (the document's own
 *   path), or from the root without one (an agent's reply);
 * - `/docs/a.png`, from the workspace's root, as a document's links read it;
 * - `file:docs/a.png`, a `file:` link's path, from the root.
 *
 * Null for any other scheme, a `file:` address of elsewhere (`file:///etc/passwd`, `file:/x`,
 * `file:C:/x`), a `//host` address, a backslash, a control character, a drive letter, an anchor
 * alone, and a path that climbs above the root (`..`, also written `%2e%2e`). A `?query` and a
 * `#fragment` are dropped. The handler that reads the file checks the path again.
 */
export function imagePath(url: string, document: string | undefined): string | null {
  const trimmed = url.trim();
  const fromFile = FILE_SCHEME.test(trimmed);
  const href = localHref(fromFile ? trimmed.slice(5) : trimmed);
  if (href === null || (fromFile && href.startsWith("/"))) return null;
  const path = resolveLocal(fromFile ? `/${href}` : href, document).path;
  return path === undefined || DRIVE.test(path) ? null : path;
}

/** The path with `./`, empty and `.` segments taken out, to compare with a resolved one. */
export function normalisedPath(path: string): string {
  return path.split("/").filter((p) => p !== "" && p !== ".").join("/");
}

/**
 * A heading's anchor, as GitHub makes it: lowercase, punctuation dropped, spaces as `-`. A second
 * heading of the same text gets `-1`, a third `-2`; `seen` keeps the count for one document.
 */
export function headingSlug(text: string, seen: Map<string, number>): string {
  const base = text
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{M}\p{N}\p{Pc} -]/gu, "")
    .replaceAll(" ", "-")
    .slice(0, 200);
  const count = seen.get(base);
  seen.set(base, (count ?? -1) + 1);
  return count === undefined ? base : `${base}-${count + 1}`;
}

/**
 * What following `href` in the document at `document` does: `here` when it names this document
 * (`#install`, `README.md#install` read from `README.md`), so a heading of it may be scrolled to;
 * else the target goes to the view.
 */
export function followLocal(href: string, document: string | undefined): LocalTarget & { here: boolean } {
  const target = resolveLocal(href, document);
  const file = withoutQuery(href.split("#")[0] ?? "");
  const here = file === "" || (document !== undefined && target.path !== undefined && target.path === normalisedPath(document));
  return { ...target, here };
}
