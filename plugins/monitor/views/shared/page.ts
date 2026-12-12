// The contract between the tab's frame (frame.ts, tab.ts) and its pages (pages/*.ts).
//
// A page is a `Page`: the sources it reads besides the header's, and `build(env)`, which draws it
// once and answers a `Drawn` whose `update(env)` sends only what changed. The frame builds the page
// again when the person goes to another page, or when the locale or the size class changes; any
// other change (a poll's answer, the range, the page's query) is an `update`.
//
// To add a page: a `views/pages/<id>.ts` exporting a `Page`, its id in `PAGE_IDS` and `PAGES`
// (tab.ts), its title in the frame's words (shared/strings.ts). Its own words, helpers and tests
// stay in its own files (`views/pages/<id>.ts`, `views/pages/<id>/…`, `test/<id>.test.ts`).

import { workspaceLink, type ViewSize } from "@papote/plugin/view";
import type { Formats } from "./format.ts";
import type { Drawn } from "./live.ts";
import type { Snapshot, Source } from "./poller.ts";
import type { SharedWords } from "./strings.ts";

export type PageId = "overview" | "processes" | "memory" | "disk";
export const PAGE_IDS: readonly PageId[] = ["overview", "processes", "memory", "disk"];

/** The tab's own id: its address is `/w/<workspace>/monitor/<page>?range=…`. */
export const TAB_ID = "monitor";

/** What a page is given when it is built and at each update. */
export interface PageEnv {
  /** The store: the last answers, the range, the errors. Read it, never change it. */
  readonly state: Snapshot;
  readonly size: ViewSize;
  readonly words: SharedWords;
  readonly formats: Formats;
  /** The address after the page's id (`/monitor/processes/1234` gives `["1234"]`). */
  readonly path: readonly string[];
  /** The address's query, `range` included. */
  readonly query: Readonly<Record<string, string>>;
  /** Now, in Unix seconds: the last sample's time, else the clock's. */
  readonly now: number;
  /** A `ui-link` `href` to `page`, keeping the range; `query` adds the page's own parameters. */
  href(page: PageId, path?: readonly string[], query?: Readonly<Record<string, string>>): string;
  /** Goes to `page` as a link would; `replace` for a change Back should skip (a filter typed). */
  go(page: PageId, path?: readonly string[], query?: Readonly<Record<string, string>>, replace?: boolean): void;
  /** Reads a polled source now (after an action that changes it). */
  refresh(source?: Source): void;
  /** Calls a handler that is not polled (`history` of one `pid`, `clearHistory`). */
  call<T = unknown>(handler: string, args?: Record<string, unknown>): Promise<T>;
}

export interface Page {
  /** The sources the page reads, besides the header's (`processes`, `addresses`). */
  readonly sources: readonly Source[];
  build(env: PageEnv): Drawn<PageEnv>;
}

/** The route of `page` (the overview is the tab's root) for `workspaceLink` and `navigate`. */
export function pagePath(page: PageId, path: readonly string[] = []): string[] {
  return page === "overview" ? [...path] : [page, ...path];
}

/** A link to `page` of this tab, with `query`. */
export function pageLink(page: PageId, path: readonly string[], query: Readonly<Record<string, string>>): string {
  return workspaceLink([TAB_ID, ...pagePath(page, path)], query);
}

/** The page shown for a tab path (its first segment), the overview for an unknown one. */
export function pageOf(path: readonly string[]): PageId {
  const first = path[0];
  return first !== undefined && (PAGE_IDS as readonly string[]).includes(first) && first !== "overview" ? (first as PageId) : "overview";
}
