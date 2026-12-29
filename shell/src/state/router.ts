// Path routing as the wiki's URL format sets it: `/`, `/w/<workspace>[/<tab>…][?c=<id>]`,
// `/c/<id>` (the entry address). The address is the truth: views read these signals, and every
// change of place goes through `navigate`, which pushes or replaces a history entry, marked with
// its position (state/historySteps.ts) so the top bar knows whether Back and Forward lead anywhere.

import { createMemo, createRoot, createSignal } from "solid-js";
import { readStored, tabStorage, writeStored } from "./browserStorage";
import { canGoBack, canGoForward, parseTop, stateWith, stepsAfterPop, stepsAfterPush, stepsAtLoad, type Steps } from "./historySteps";
import type { RightPane } from "./routes";
import { parseEndAction, parsePluginQuery, parseWorktree, sameQuery } from "./pluginAddress";
import { rememberPlace, restoreLastPlace } from "./placeMemory";
import { CONVERSATION_ID, SLUG, entryTarget, framedOf, keepConversationAcross, keepTab, parseActivityPlugin, parsePane, parseRightPane, parseRoute, parseSearchQuery, parseShowAdded, queryString, safeDecode, searchWithActivityPlugin, searchWithPane, searchWithQuery, searchWithRightPane } from "./routes";

export type { McpPage, RightPane, Route } from "./routes";
export { conversationsHref, entryTarget, homeHref, installHref, marketplaceHref, mcpHref, sourceInstallHref, pluginSettingsHref, settingsHref, settingsRouteHref, settingsScopeHref, storeHref, workspaceHref } from "./routes";

interface Place {
  pathname: string;
  search: string;
  hash: string;
}

function current(): Place {
  const { pathname, search, hash } = window.location;
  return { pathname, search, hash };
}

// A fresh start on Home goes back to where the person was (state/placeMemory.ts).
restoreLastPlace();
const firstPlace = current();
const [place, setPlaceSignal] = createSignal<Place>(firstPlace);
rememberPlace(addressOf(firstPlace));

function addressOf(p: Place): string {
  return p.pathname + p.search + p.hash;
}

/** The address moved: the signal follows, and the place is kept for the next start. */
function setPlace(p: Place): void {
  setPlaceSignal(p);
  rememberPlace(addressOf(p));
}

/** The tab's furthest position, in sessionStorage (state/historySteps.ts). */
const TOP_KEY = "papote.history.top";
const atLoad = stepsAtLoad(window.history.state, parseTop(readStored(TOP_KEY, tabStorage())));
// The entry the window opened on carries its position from now on.
window.history.replaceState(stateWith(window.history.state, atLoad.index), "");
writeStored(TOP_KEY, String(atLoad.top), tabStorage());
const [steps, setStepsSignal] = createSignal<Steps>(atLoad);
function setSteps(next: Steps): void {
  setStepsSignal(next);
  writeStored(TOP_KEY, String(next.top), tabStorage());
}

window.addEventListener("popstate", (e) => {
  const { steps: next, unmarked } = stepsAfterPop(steps(), e.state);
  if (unmarked) window.history.replaceState(stateWith(e.state, next.index), "");
  setSteps(next);
  setPlace(current());
});

/** Whether Back leads to an earlier page of this window (none before the app opened in it). */
export const canBack = (): boolean => canGoBack(steps());
/** Whether Forward leads anywhere: the person went Back and has gone nowhere else since. */
export const canForward = (): boolean => canGoForward(steps());

/** One page back in the window's history, when one of the app's is behind. */
export function goBack(): void {
  if (canBack()) window.history.back();
}

/** One page forward, when the person went back. */
export function goForward(): void {
  if (canForward()) window.history.forward();
}

// Module-level memos, owned by a root that lives as long as the page.
const memos = createRoot(() => {
  const route = createMemo(() => parseRoute(place().pathname));
  /** The open conversation, `?c=<id>`. */
  const conversationParam = createMemo(() => {
    const c = new URLSearchParams(place().search).get("c");
    return c !== null && CONVERSATION_ID.test(c) ? c : null;
  });
  /** The workspace a Settings page is about, `?ws=<slug>`. */
  const workspaceParam = createMemo(() => {
    const w = new URLSearchParams(place().search).get("ws");
    return w !== null && SLUG.test(w) ? w : null;
  });
  /** The Marketplace search, `?q=<text>`, cleaned (state/query.ts); null when absent or blank. */
  const searchParam = createMemo(() => parseSearchQuery(place().search));
  /** The Marketplace's filter to the `?ws` workspace's plugins, `?show=added` (its Plugins page). */
  const showAddedParam = createMemo(() => parseShowAdded(place().search));
  /** The fragment without `#`, e.g. a message id from `/c/<id>#m_…`. */
  const fragment = createMemo(() => safeDecode(place().hash.replace(/^#/, "")) ?? "");
  /** The right toolbar's pane shown in place of the conversations, `?rpane=<pane>`; null: none. */
  const rightPaneParam = createMemo(() => parseRightPane(new URLSearchParams(place().search).get("rpane")));
  /** The plugin the Activity pane filters on, `?plugin=<id>`; null: all plugins. */
  const activityPluginParam = createMemo(() => parseActivityPlugin(new URLSearchParams(place().search).get("plugin")));
  /** A tab's open pane, `?pane=<plugin>:<id>` or `none`; null: absent (the first pane). */
  const paneParam = createMemo(() => parsePane(new URLSearchParams(place().search).get("pane")));
  /** The plugin's parameters of the address: every one but the shell's own (state/pluginAddress.ts). */
  const pluginQuery = createMemo(() => parsePluginQuery(place().search), undefined, { equals: sameQuery });
  /** The worktree shown, `?wt=<slug>` (wiki: Git plugin, "Worktrees"); null: the main checkout. */
  const worktreeParam = createMemo(() => parseWorktree(new URLSearchParams(place().search).get("wt")));
  /** The end action whose dialog opens for the open conversation, `?end=<id>`; null: none. */
  const endParam = createMemo(() => parseEndAction(new URLSearchParams(place().search).get("end")));
  return { route, conversationParam, workspaceParam, searchParam, showAddedParam, fragment, rightPaneParam, activityPluginParam, paneParam, pluginQuery, worktreeParam, endParam };
});
export const { route, conversationParam, workspaceParam, searchParam, showAddedParam, fragment, rightPaneParam, activityPluginParam, paneParam, pluginQuery, worktreeParam, endParam } = memos;

/** The address as it stands, path and query (no fragment): tracked, so an effect reading it runs at each move. */
export function currentAddress(): string {
  const p = place();
  return p.pathname + p.search;
}

/** The address's query as it stands (`?…` or empty), for builders that keep the shell's parameters. */
export function currentSearch(): string {
  return place().search;
}

/** The address's path and query as they stand, apart: for builders that need the workspace it holds (`keepShellParams`). */
export function currentPlace(): { pathname: string; search: string } {
  const p = place();
  return { pathname: p.pathname, search: p.search };
}

/**
 * Goes to `to`; pushes a history entry unless `replace` (redirects, hints). A bare address of the
 * workspace on screen (`/w/<ws>?c=<id>`) keeps the tab shown (`keepTab`), rather than fall back
 * to the first tab: to reach a tab, name it. Between pages framed on the same workspace (its tabs
 * and its Settings pages), the open conversation and the worktree stay (`keepConversationAcross`);
 * `dropWorktree`: a view asked for the main checkout, so `wt` is not put back. `exact`: `to` is
 * taken as it is, with none of the above restored (removing a parameter the address carries).
 */
export function navigate(to: string, options: { replace?: boolean; dropWorktree?: boolean; exact?: boolean } = {}): void {
  const target = new URL(options.exact === true ? to : keepConversationAcross(keepTab(to, window.location), window.location, options.dropWorktree !== true), window.location.href);
  const now = window.location;
  if (target.pathname === now.pathname && target.search === now.search && target.hash === now.hash) return;
  const url = target.pathname + target.search + target.hash;
  if (options.replace) {
    window.history.replaceState(stateWith(null, steps().index), "", url);
  } else {
    const next = stepsAfterPush(steps());
    window.history.pushState(stateWith(null, next.index), "", url);
    setSteps(next);
  }
  setPlace(current());
}

/**
 * The current address with `?c` set to `conversation` (or removed), its other parameters kept.
 * Unlike the other `with*` builders, the fragment is dropped: it names a message (`#m_…`) of
 * the conversation being left.
 */
export function withConversation(conversation: string | null): string {
  const p = place();
  const params = new URLSearchParams(p.search);
  if (conversation) params.set("c", conversation);
  else params.delete("c");
  return p.pathname + queryString(params);
}

/** The current address with `?rpane` set to `pane`, or removed (the conversations), other parts kept. */
export function withRightPane(pane: RightPane | null): string {
  const p = place();
  return `${p.pathname}${searchWithRightPane(p.search, pane)}${p.hash}`;
}

/** The current address with `?plugin` (the Activity pane's filter) set to `id`, or removed. */
export function withActivityPlugin(id: string | null): string {
  const p = place();
  return `${p.pathname}${searchWithActivityPlugin(p.search, id)}${p.hash}`;
}

/** The current address with `?pane` set to `value` (a tab's open pane, or `none`), or removed. */
export function withPane(value: string | null): string {
  const p = place();
  return `${p.pathname}${searchWithPane(p.search, value)}${p.hash}`;
}

/** The current address with `?q` set to `text` (cleaned), or removed when it is blank. */
export function withSearch(text: string): string {
  const p = place();
  return `${p.pathname}${searchWithQuery(p.search, text)}${p.hash}`;
}

/**
 * A click the shell may take on a link: the main button, no modifier, not already handled. A
 * Ctrl/Cmd/Shift/Alt or middle click is the browser's (a new tab or window, a download).
 */
export function isPlainClick(event: MouseEvent): boolean {
  return !event.defaultPrevented && event.button === 0 && !event.metaKey && !event.ctrlKey && !event.shiftKey && !event.altKey;
}

/** For `<a>` links: follows the click in place, leaving modified clicks to the browser. */
export function followLink(event: MouseEvent, href: string): void {
  if (!isPlainClick(event)) return;
  event.preventDefault();
  navigate(href);
}

/** The workspace whose panel the page holds: a workspace's tab, or a Settings page framed on it (`?ws`); null elsewhere. */
export function framedWorkspace(): string | null {
  return framedOf(route(), workspaceParam());
}

/** The worktree a view of `workspace` is told (`?wt`): only the workspace the page holds shows one. Tracked. */
export function viewWorktree(workspace: string | null): string | null {
  return workspace !== null && framedWorkspace() === workspace ? worktreeParam() : null;
}

/**
 * Where a conversation opens from a panel whose frame is `frame`: Home (null) shows any of them
 * in place; a workspace shows its own in place, on whatever page holds the panel (a tab and its
 * path, or a Settings page framed on it: a bare `/w/<ws>` would fall back to the first tab), and
 * leads to the others' own address.
 */
export function conversationHref(frame: string | null, conversation: string, workspace: string | null): string {
  if (frame === null || workspace === frame) return withConversation(conversation);
  return entryTarget(conversation, workspace, "");
}
