// Links in a log's lines (wiki: Log widget, "Links"): found in the shown text of the rows being
// drawn, never by building HTML from a line. A URL is `https:`, or `http:` on a loopback host
// (what `pnpm dev` prints); any other scheme, and `http:` elsewhere, stays text. A path is
// underlined by its pattern (a separator or a line number, an extension of 1 to 6 letters or
// digits) and reported to the view, which resolves it. Linear: one pass for URLs, one for tokens,
// each token tested by an anchored pattern on at most {@link TOKEN_MAX} characters. Pure.

/** Lines longer than this get no links. */
export const LINK_LINE_MAX = 4000;
/** Links found in one line at most. */
export const LINKS_PER_LINE = 20;
/** A token longer than this is not taken for a path. */
const TOKEN_MAX = 512;

export type LinkSpan =
  | { kind: "url"; from: number; to: number; href: string }
  | { kind: "path"; from: number; to: number; path: string; line?: number; col?: number };

const LOOPBACK = new Set(["localhost", "127.0.0.1", "[::1]"]);

/**
 * The address a log may open, or null: `https:` anywhere, `http:` on a loopback host only; no
 * user or password; at most 2,048 characters. The same rule holds for a program's OSC 8 links.
 */
export function logUrlOf(text: string): string | null {
  if (text.length > 2048) return null;
  let url: URL;
  try {
    url = new URL(text);
  } catch {
    return null;
  }
  if (url.username !== "" || url.password !== "" || url.hostname === "") return null;
  if (url.protocol === "https:") return url.href;
  if (url.protocol === "http:" && LOOPBACK.has(url.hostname)) return url.href;
  return null;
}

/** Characters that end a URL in running text when they close it: kept only when balanced inside. */
const TRAILING = new Set<string>(".,;:!?'\"*_~");

/** `s` without the {@link TRAILING} characters at its end: one pass back from the end, linear. */
function stripTrailing(s: string): string {
  let end = s.length;
  while (end > 0 && TRAILING.has(s.charAt(end - 1))) end -= 1;
  return s.slice(0, end);
}

/** A URL as written, its trailing punctuation off (a `)` stays when the URL opened one). */
function trimUrl(raw: string): string {
  let s = stripTrailing(raw);
  for (const [open, close] of [["(", ")"], ["[", "]"]] as const) {
    while (s.endsWith(close) && count(s, close) > count(s, open)) s = stripTrailing(s.slice(0, -1));
  }
  return s;
}

function count(s: string, ch: string): number {
  let n = 0;
  for (const c of s) if (c === ch) n += 1;
  return n;
}

/** A URL's start: no nested quantifier, so the scan is linear. */
const URL_START = /\bhttps?:\/\/[^\s<>"'`]+/gi;
/** A token a path may be: runs between spaces, quotes and brackets. */
const TOKEN = /[^\s"'`<>()[\]{},;|]+/g;
/** A path token, anchored: an optional drive, then the path to its extension, then `:line` and `:col`. */
const PATH = /^((?:[A-Za-z]:)?[^:]*?\.[A-Za-z0-9]{1,6})(?::(\d{1,9})(?::(\d{1,9}))?)?$/u;
/** The `(line,col)` form after a path (MSBuild, `tsc --pretty false`). */
const PAREN = /\((\d{1,9})(?:,\s?(\d{1,9}))?\)/y;
/** The characters a path is made of (letters and digits of any script). */
const PATH_CHARS = /^[\p{L}\p{N}_.@+~$%#=\\/:-]+$/u;

/** The links in `text` (the shown text, no escapes), in order, at most {@link LINKS_PER_LINE}. */
export function detectLinks(text: string): LinkSpan[] {
  if (text.length > LINK_LINE_MAX || (!text.includes(".") && !text.includes("/"))) return [];
  const out: LinkSpan[] = [];
  const taken: [number, number][] = [];
  for (const m of text.matchAll(URL_START)) {
    const raw = trimUrl(m[0]);
    const from = m.index;
    // Seen as a URL either way: a non-loopback `http:` is text, not a path.
    taken.push([from, from + raw.length]);
    const href = logUrlOf(raw);
    if (href) out.push({ kind: "url", from, to: from + raw.length, href });
    if (out.length >= LINKS_PER_LINE) return out;
  }
  for (const m of text.matchAll(TOKEN)) {
    const from = m.index;
    if (taken.some(([a, b]) => from < b && from + m[0].length > a)) continue;
    const span = pathAt(text, m[0], from);
    if (span) out.push(span);
    if (out.length >= LINKS_PER_LINE) break;
  }
  return out.sort((a, b) => a.from - b.from);
}

/** `raw` without the dots and colons at its end: one pass back from the end, linear. */
function stripEnd(raw: string): string {
  let end = raw.length;
  while (end > 0 && (raw[end - 1] === "." || raw[end - 1] === ":")) end -= 1;
  return raw.slice(0, end);
}

const numberOf = (digits: string | undefined): number | undefined => (digits === undefined ? undefined : Number(digits));

/** The `(line,col)` at `at` in `text`, and where it ends, or null. */
function parenAt(text: string, at: number): { line: number; col: number | undefined; to: number } | null {
  PAREN.lastIndex = at;
  const p = PAREN.exec(text);
  return p ? { line: Number(p[1]), col: numberOf(p[2]), to: PAREN.lastIndex } : null;
}

/** The path a token is, with what follows it in `text` (`(12,5)`), or null. */
function pathAt(text: string, raw: string, from: number): LinkSpan | null {
  // What closes a sentence or a rustc panic (`file.rs:3:9:`) is not part of the path.
  const token = stripEnd(raw);
  if (token.length < 3 || token.length > TOKEN_MAX || !PATH_CHARS.test(token) || token.includes("://")) return null;
  const m = PATH.exec(token);
  const path = m?.[1];
  if (!m || !path) return null;
  const name = path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1);
  const stem = name.slice(0, name.lastIndexOf("."));
  if (stem === "" || /^[\d.]+$/.test(stem)) return null;
  let line = numberOf(m[2]);
  let col = numberOf(m[3]);
  let to = from + token.length;
  const paren = line === undefined && token.length === raw.length ? parenAt(text, to) : null;
  if (paren) ({ line, col, to } = paren);
  const separated = /[\\/]/.test(path);
  if (!separated && line === undefined) return null;
  const span: LinkSpan = { kind: "path", from, to, path };
  if (line !== undefined) span.line = line;
  if (col !== undefined) span.col = col;
  return span;
}

/** Whether `path` is absolute: `/x`, `\x`, `C:\x`, `C:/x`, `\\server\x`. */
export function isAbsolutePath(path: string): boolean {
  return /^(?:[A-Za-z]:[\\/]|[\\/])/.test(path);
}

/**
 * `path` against `cwd` (workspace-relative, `/`-separated): percent-decoded, no `?query` or
 * `#hash`, `.` and `..` worked out. Undefined for an absolute path, and for one that climbs above
 * the root.
 */
export function resolveLogPath(path: string, cwd: string): string | undefined {
  const query = path.search(/[?#]/);
  let p = query < 0 ? path : path.slice(0, query);
  try {
    p = decodeURIComponent(p);
  } catch {
    // Not percent-encoded after all: kept as written.
  }
  if (isAbsolutePath(p)) return undefined;
  const parts: string[] = [];
  for (const part of `${cwd}/${p}`.split(/[\\/]+/)) {
    if (part === "" || part === ".") continue;
    if (part === "..") {
      if (parts.length === 0) return undefined;
      parts.pop();
    } else parts.push(part);
  }
  return parts.length === 0 ? undefined : parts.join("/");
}
