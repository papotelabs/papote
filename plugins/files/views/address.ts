// The Files tab's address, read and written (wiki: URL format › A plugin's part of the address;
// Core slot handlers › shell.search and The `file:` link): the open file is the sub-path,
// `/w/<ws>/files/src/main.rs`; one-off hints ride in the query: `line=16-17` (a `file:` link's
// lines), `find=<text>` (Ctrl K's "Find in the open file"), `search=<text>` (its "Search in all
// files"), `do=<command>` (a Files command run from another tab: the backend's route),
// `view=text|rendered` (how a Markdown file is shown: markdown.ts). Pure: the tab (tab.ts)
// applies them and then drops them with a `replace`. `sent=<fingerprint>` (with `name`, `at`) is no
// hint: with no file named, it is the document shown, a text a reply was sent (sent.ts), and stays.

import { fileIconOf, segmentsOf } from "@papote/plugin/view";
import { isMode, type Mode } from "./mode.ts";
import { isSent, readSent, sentQuery, type SentDoc } from "./sent.ts";
import { COMMANDS } from "../shared/ids.ts";

/** The Files commands a `do` hint names (the manifest's `shell.command` ids). */
export { COMMANDS };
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
  /** A text a reply was sent, shown instead of a file; only with no `path`. */
  sent?: SentDoc;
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
  const sent = address.path === "" ? readSent(query) : null;
  if (sent) address.sent = sent;
  return address;
}

/** Where the address shows `path`: a file as the sub-path, a text sent (its key, sent.ts) in the query. */
export function placeOf(path: string | null): { path: string[]; query: Record<string, string> } {
  if (path === null) return { path: [], query: {} };
  return isSent(path) ? { path: [], query: sentQuery(path) } : { path: segmentsOf(path), query: {} };
}

/** Whether the address carries a one-off hint the tab drops once used. */
export const hasHint = (a: Address) => a.line !== undefined || a.find !== undefined || a.search !== undefined || a.command !== undefined || a.view !== undefined;

/**
 * The icon of a file by its extension, a name among those the shell draws (as the backend's
 * `icon_of`). A PDF is `file-text`, as the backend's kind.rs says: the SDK's table has no `.pdf`.
 */
export const iconOf = (path: string, dir: boolean): string => (!dir && /\.pdf$/i.test(path) ? "file-text" : fileIconOf(path, dir));

export { dirOf, nameOf, segmentsOf } from "@papote/plugin/view";

/** Whether `path` is `dir` or inside it. */
export const within = (path: string, dir: string) => path === dir || path.startsWith(`${dir}/`);

/** `path` with its `from` prefix (itself, or a folder above it) replaced by `to`. */
export const moved = (path: string, from: string, to: string) => (within(path, from) ? to + path.slice(from.length) : path);
