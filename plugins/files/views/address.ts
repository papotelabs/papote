// The Files tab's address, read and written (wiki: URL format › A plugin's part of the address;
// Core slot handlers › shell.search and The `file:` link): the open file is the sub-path,
// `/w/<ws>/files/src/main.rs`; one-off hints ride in the query: `line=16-17` (a `file:` link's
// lines), `find=<text>` (Ctrl K's "Find in the open file"), `search=<text>` (its "Search in all
// files"), `do=<command>` (a Files command run from another tab: the backend's route),
// `view=text|rendered` (how a Markdown file is shown: markdown.ts). Pure: the tab (tab.ts)
// applies them and then drops them with a `replace`.

import { isMode, type Mode } from "./mode.ts";

/** The Files commands a `do` hint names (the manifest's `shell.command` ids). */
export const COMMANDS = ["quick-open", "search-files", "new-file", "new-folder"] as const;
export type Command = (typeof COMMANDS)[number];
const isCommand = (v: string): v is Command => (COMMANDS as readonly string[]).includes(v);

/** Lines `from` to `to`, 1-based, inclusive. */
export interface Lines {
  from: number;
  to: number;
}

/** What the address asks of the tab. */
export interface Address {
  /** The file or folder named, `/`-separated; `""` for none. */
  path: string;
  line?: Lines;
  find?: string;
  search?: string;
  /** A command to carry out, from `do`. */
  command?: Command;
  /** How a Markdown file is shown. */
  view?: Mode;
}

/** `16-17` or `16`: lines; anything else is none. */
export function parseLines(text: string): Lines | undefined {
  const m = /^(\d{1,9})(?:-(\d{1,9}))?$/.exec(text.trim());
  if (!m) return undefined;
  const from = Number(m[1]);
  const to = m[2] === undefined ? from : Number(m[2]);
  return from >= 1 && to >= from ? { from, to } : undefined;
}

/** The tab's context (`{ tab, path, query }`) read as an address. */
export function readAddress(context: Record<string, unknown>): Address {
  const segments = Array.isArray(context.path) ? context.path.filter((p): p is string => typeof p === "string" && p !== "") : [];
  const query = typeof context.query === "object" && context.query !== null ? (context.query as Record<string, unknown>) : {};
  const text = (key: string) => (typeof query[key] === "string" && query[key] !== "" ? (query[key] as string) : undefined);
  const address: Address = { path: segments.join("/") };
  const line = text("line");
  const lines = line === undefined ? undefined : parseLines(line);
  if (lines) address.line = lines;
  const find = text("find");
  if (find !== undefined) address.find = find;
  const search = text("search");
  if (search !== undefined) address.search = search;
  const command = text("do");
  if (command !== undefined && isCommand(command)) address.command = command;
  const view = text("view");
  if (isMode(view)) address.view = view;
  return address;
}

/** Whether the address carries a one-off hint the tab drops once used. */
export const hasHint = (a: Address) => a.line !== undefined || a.find !== undefined || a.search !== undefined || a.command !== undefined || a.view !== undefined;

/** The icon of a file by its extension, a name among those the shell draws (as the backend's `icon_of`). */
export function iconOf(path: string, dir: boolean): string {
  if (dir) return "folder";
  const dot = path.lastIndexOf(".");
  const ext = dot > path.lastIndexOf("/") ? path.slice(dot + 1).toLowerCase() : "";
  // An own entry only: `constructor` or `__proto__` as an extension is not an icon.
  return (Object.hasOwn(ICONS, ext) ? ICONS[ext] : undefined) ?? "file";
}

const ICONS: Record<string, string> = Object.fromEntries([
  ...["rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "mts", "cts", "py", "go", "c", "h", "cpp", "java", "kt", "swift", "rb", "sh", "ps1", "css", "html", "vue", "svelte"].map((e) => [e, "file-code"]),
  ...["json", "jsonc", "json5"].map((e) => [e, "file-json"]),
  ...["png", "jpg", "jpeg", "gif", "webp", "svg", "ico", "bmp", "avif"].map((e) => [e, "image"]),
  ...["md", "txt", "toml", "yaml", "yml", "csv", "log"].map((e) => [e, "file-text"]),
]);

/** The folder of `path` (`""` at the top). */
export function dirOf(path: string): string {
  const i = path.lastIndexOf("/");
  return i < 0 ? "" : path.slice(0, i);
}

/** The last segment of `path`. */
export const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);

/** `path` as the tab's address segments. */
export const segmentsOf = (path: string) => path.split("/").filter((s) => s !== "");

/** Whether `path` is `dir` or inside it. */
export const within = (path: string, dir: string) => path === dir || path.startsWith(`${dir}/`);

/** `path` with its `from` prefix (itself, or a folder above it) replaced by `to`. */
export const moved = (path: string, from: string, to: string) => (within(path, from) ? to + path.slice(from.length) : path);
