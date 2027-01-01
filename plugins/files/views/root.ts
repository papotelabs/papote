// The root the Files tab shows (wiki: Files plugin › Following a viewed worktree): the workspace
// folder, or the worktree `.papote/work/<slug>` while the address holds `wt=<slug>`. Every path the
// view shows, stores or puts in an address is relative to the root; this module turns the root into
// what the backend and the shell need:
//
// - `call` adds `folder: <slug>` to each handler call, so the backend roots it there (an answer
//   starting with `worktree-gone` says the worktree is not there any more: `isGone`);
// - the editor calls its handlers itself with the path only, so its `source` carries the root
//   (`wt.s<slug with _ for ->.editor`) and its `doc` too, so that the shell keeps the unsaved buffers
//   of each root apart;
// - Papote's watches name paths from the workspace folder: `watchPath` prefixes them, `fromWatch`
//   takes the prefix off what a watch reports.

import { call as sdkCall } from "@papote/plugin/view";
import { EDITOR_SOURCE } from "../shared/types.ts";
import { reason } from "./util.ts";

/** The folder of the conversations' worktrees, in the workspace folder. */
export const WORKTREES = ".papote/work";

/** The start of the backend's answer when the worktree a call names is not there. */
export const WORKTREE_GONE = "worktree-gone";

/** The key of the main checkout among the roots (a slug is never empty). */
export const MAIN = "";

let slug: string | null = null;

/** The worktree shown, null for the main checkout. */
export function worktree(): string | null {
  return slug;
}

/** The key of a root: its slug, or {@link MAIN}. */
export function rootKey(of: string | null = slug): string {
  return of ?? MAIN;
}

/** The root shown is now `next` (a slug, or null for the main checkout). */
export function setWorktree(next: string | null): void {
  slug = next;
}

/** The root's path from the workspace folder: `.papote/work/<slug>`, `""` for the main checkout. */
export function rootFolder(of: string | null = slug): string {
  return of === null ? "" : `${WORKTREES}/${of}`;
}

/** A handler's `params` at the root shown. */
export function atRoot(params: Record<string, unknown>): Record<string, unknown> {
  return slug === null ? params : { ...params, folder: slug };
}

let gone: ((slug: string) => void) | null = null;

/** `fn` is told when a call answers that the worktree shown is gone (the tab falls back). */
export function onGone(fn: (slug: string) => void): void {
  gone = fn;
}

/** The SDK's `call`, at the root shown; a `worktree-gone` answer is told {@link onGone} too. */
export function call<T = unknown>(handler: string, args: Record<string, unknown> = {}): Promise<T> {
  return callAt<T>(slug, handler, args);
}

/**
 * The SDK's `call` at the root `at` (a slug, null for the main checkout), shown or not by then: for
 * what belongs to one root, such as its tree's listings. A `worktree-gone` answer about the root
 * shown is told {@link onGone}.
 */
export async function callAt<T = unknown>(at: string | null, handler: string, args: Record<string, unknown> = {}): Promise<T> {
  try {
    return await sdkCall<T>(handler, at === null ? args : { ...args, folder: at });
  } catch (error) {
    if (at !== null && at === slug && isGone(error)) gone?.(at);
    throw error;
  }
}

/** The slug of a root key ({@link rootKey}): null for the main checkout. */
export function slugOf(key: string): string | null {
  return key === MAIN ? null : key;
}

/**
 * Whether a call failed because the worktree it named is gone: the backend's `data.reason`, or
 * its message's start (never a path inside it that happens to hold the words).
 */
export function isGone(error: unknown): boolean {
  const data = typeof error === "object" && error !== null ? (error as { data?: { reason?: unknown } }).data : undefined;
  if (data?.reason === WORKTREE_GONE) return true;
  return reason(error).startsWith(WORKTREE_GONE);
}

/**
 * The editor's handler prefix at the root `of`, `wt.s<slug>.editor`: a handler name holds no `-`
 * (a slug no `_`), and each segment of a source starts with a letter (a slug may start with a digit).
 */
export function editorSource(of: string | null = slug): string {
  return of === null ? EDITOR_SOURCE : `wt.s${of.replaceAll("-", "_")}.${EDITOR_SOURCE}`;
}

/** The editor's document id of `path` at the root `of`: the path itself in the main checkout. */
export function docId(path: string, of: string | null = slug): string {
  return of === null ? path : `wt:${of}:${path}`;
}

/**
 * The root key and path of an editor document id ({@link docId}): `wt:<slug>:<path>` is the
 * worktree's (a slug holds no `:`), any other id the main checkout's path (a path has no `:` on
 * Windows, and `wt:` is no folder Files names). Null for an id that names no file.
 */
export function docPlace(doc: string): { root: string; path: string } | null {
  if (!doc.startsWith("wt:")) return doc === "" ? null : { root: MAIN, path: doc };
  const cut = doc.indexOf(":", 3);
  if (cut <= 3 || cut === doc.length - 1) return null;
  return { root: doc.slice(3, cut), path: doc.slice(cut + 1) };
}

/** A path of the root shown (`.` for the root) as Papote's watches name it: from the workspace folder. */
export function watchPath(path: string): string {
  if (slug === null) return path;
  return path === "." || path === "" ? rootFolder() : `${rootFolder()}/${path}`;
}

/** A path a watch reported, back to the root shown: `.` for the root itself; null for one outside it. */
export function fromWatch(path: string): string | null {
  if (slug === null) return path;
  let p = path.replaceAll("\\", "/");
  while (p.endsWith("/")) p = p.slice(0, -1);
  const folder = rootFolder();
  if (p === folder) return ".";
  return p.startsWith(`${folder}/`) ? p.slice(folder.length + 1) : null;
}

/**
 * The `path` of a backend notice about one file (`disk`, `proposal`, `trashed`) when it is about
 * the root shown: a notice carries the `folder` of its root when that is not the workspace folder
 * (an agent's edit in its worktree). Null for another root's.
 */
export function noticePath(data: unknown): string | null {
  const notice = data as { path?: unknown; folder?: unknown } | null;
  const folder = typeof notice?.folder === "string" ? notice.folder : "";
  if (folder !== rootFolder()) return null;
  return typeof notice?.path === "string" ? notice.path : null;
}
