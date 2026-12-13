// A view's `navigate` (wiki: URL format, "A plugin's part of the address"; Remote rendering,
// "navigate"): read from what the worker posted, then its `papote:` route resolved against the
// view's own workspace as a `ui-link`'s is (state/workspaceLink.ts). A form the shell refuses is
// answered to the view (`bad-navigate`), never dropped without a word. Pure.

import type { NavigateMessage } from "@papote/plugin";
import { checkPath, checkQuery, checkWorktree, hrefWithWorktree } from "../state/pluginAddress";
import { statusLinkRoute } from "../state/statusLink";
import { isWorkspaceLink, workspaceLinkRoute } from "../state/workspaceLink";

/** A `navigate` the shell will not follow, and why: the runtime answers it as an `error`. */
export interface NavigateRefusal {
  t: "navigate-refused";
  message: string;
}

/** How much of a refused route the refusal quotes. */
const QUOTED_MAX = 120;

function refuse(message: string): NavigateRefusal {
  return { t: "navigate-refused", message };
}

function quote(route: string): string {
  return JSON.stringify(route.length > QUOTED_MAX ? `${route.slice(0, QUOTED_MAX)}…` : route);
}

/**
 * Reads a `navigate`: a malformed path, query or route refuses the whole message (a half move
 * would land somewhere the view did not ask for), and so does one with nothing to do. `route` is
 * an in-app route (`/w/…`, checked as a status link is) or a `papote:` address, kept as written
 * until `resolveNavigate` puts the workspace in.
 */
export function parseNavigate(data: Record<string, unknown>): NavigateMessage | NavigateRefusal {
  const message: NavigateMessage = { t: "navigate" };
  const refused = readPlace(data, message) ?? readRoute(data, message) ?? readWorktree(data, message);
  if (refused) return refused;
  if (message.path === undefined && message.query === undefined && message.route === undefined && message.worktree === undefined) {
    return refuse("navigate: nothing to go to (no `path`, `query`, `route` or `worktree`).");
  }
  if (data.replace === true) message.replace = true;
  return message;
}

/** Reads `path` and `query` into `message`; a refusal when one is malformed. */
function readPlace(data: Record<string, unknown>, message: NavigateMessage): NavigateRefusal | null {
  if (data.path !== undefined) {
    const path = checkPath(data.path);
    if (path === null) return refuse("navigate: `path` must be at most 64 segments, none empty, `.`, `..`, over 1,024 characters or with a control character.");
    message.path = path;
  }
  if (data.query !== undefined) {
    const query = checkQuery(data.query);
    if (query === null) return refuse("navigate: `query` must be an object of strings.");
    message.query = query;
  }
  return null;
}

/** An in-app route or a `papote:` address as written, or null. */
function routeOf(raw: unknown): string | null {
  if (typeof raw !== "string") return null;
  return statusLinkRoute(raw) ?? (isWorkspaceLink(raw) ? raw : null);
}

/** Reads `route` into `message`; a refusal when it is neither form, or comes with `path` or `query`. */
function readRoute(data: Record<string, unknown>, message: NavigateMessage): NavigateRefusal | null {
  if (data.route === undefined) return null;
  if (message.path !== undefined || message.query !== undefined) return refuse("navigate: give `route`, or `path` and `query`, not both.");
  const raw = data.route;
  const route = routeOf(raw);
  if (route === null) return refuse(`navigate: ${typeof raw === "string" ? quote(raw) : "`route`"} is neither an in-app route (/…) nor a papote: address.`);
  message.route = route;
  return null;
}

/**
 * Reads `worktree` (the shell's key `wt`, which a view sets only this way: `query` drops it, and
 * a `route` written with it would have to repeat the whole address) into `message`.
 */
function readWorktree(data: Record<string, unknown>, message: NavigateMessage): NavigateRefusal | null {
  if (data.worktree === undefined) return null;
  const worktree = checkWorktree(data.worktree);
  if (worktree === undefined) return refuse("navigate: `worktree` must be null or a slug of lowercase letters, digits and -, at most 64 characters, not starting or ending with -.");
  message.worktree = worktree;
  return null;
}

/**
 * `message` with a `papote:` route made an in-app one in `workspace`, the workspace the view is
 * drawn in; refused when there is none, or when the address is one a `ui-link` would not follow
 * (a route starting with `/`, a `\`, an empty, `.` or `..` segment). Anything else is as it came.
 */
export function resolveNavigate(message: NavigateMessage, workspace: string | null): NavigateMessage | NavigateRefusal {
  const raw = message.route;
  if (raw === undefined || !isWorkspaceLink(raw)) return message;
  if (workspace === null || workspace === "") return refuse(`navigate: ${quote(raw)} names a page of the view's workspace, and this view is drawn in none.`);
  const route = workspaceLinkRoute(raw, workspace);
  if (route === null) return refuse(String.raw`navigate: ${quote(raw)} is refused: a papote: address may not start with /, hold \, or have an empty, . or .. segment.`);
  return { ...message, route };
}

/**
 * Where a view that only goes to routes moves (a pane, a status item): its `route` (already
 * checked and resolved), or `here` (the address as it stands) for a `worktree` alone, with `wt`
 * set as it asks; null for a `path` or `query`, which only a tab has.
 */
export function routeMove(message: NavigateMessage, here: string): { to: string; replace: boolean } | null {
  const to = message.route ?? (message.worktree !== undefined && message.path === undefined && message.query === undefined ? here : null);
  return to === null ? null : { to: withWorktree(to, message), replace: message.replace === true };
}

/** `to` with `wt` set as `message` asks, or as it is when the message names no worktree. */
export function withWorktree(to: string, message: NavigateMessage): string {
  return message.worktree === undefined ? to : hrefWithWorktree(to, message.worktree);
}
