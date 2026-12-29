// What the push service worker (sw.ts) and the page share: the worker's address and scope, and the
// message the worker sends a Papote window when the person clicks one of its notifications. Pure,
// and free of Solid: it is bundled into the worker (scripts/push-worker-build.mjs).

import { parseShow } from "../state/showLink";
import { statusLinkRoute } from "../state/statusLink";

/** The worker, at the root of the origin, registered with the root's scope. */
export const PUSH_WORKER_PATH = "/push-worker.js";
export const PUSH_SCOPE = "/";

/** The `type` of the message a click on a pushed notification sends the window. */
export const PUSH_CLICK = "papote.push-click";

/** A click on a pushed notification: its bell entry (none for a test or one that did not read) and where it leads. */
export interface PushClick {
  type: typeof PUSH_CLICK;
  id: string | null;
  /** An in-app route (`/…`) or a `show:` link, checked by `safeHref`. */
  href: string;
}

/** A bell entry's id as the server makes them. */
const ENTRY_ID = /^n_[0-9A-Za-z]{1,64}$/;

/** Whether `id` reads as a bell entry's id. */
export function isEntryId(id: unknown): id is string {
  return typeof id === "string" && ENTRY_ID.test(id);
}

/**
 * `href` when it is a place in Papote: Home (`/`), an in-app route as a status item's link is
 * checked (never another origin, `//host`, `/\host`, `javascript:`, a dot segment or a control
 * character), or a valid `show:` link. Null for anything else.
 */
export function safeHref(href: unknown): string | null {
  if (typeof href !== "string") return null;
  if (href === "/") return href;
  if (statusLinkRoute(href) !== null) return href;
  return parseShow(href) === null ? null : href;
}

/** The click message for an entry (or none) and its place. */
export function pushClick(id: string | null, href: string): PushClick {
  return { type: PUSH_CLICK, id: isEntryId(id) ? id : null, href: safeHref(href) ?? "/" };
}

/** `data` read as a click message: its type, an entry id or null, and a safe place; null for anything else. */
export function pushClickOf(data: unknown): PushClick | null {
  if (typeof data !== "object" || data === null || Array.isArray(data)) return null;
  const d = data as Record<string, unknown>;
  if (d.type !== PUSH_CLICK) return null;
  if (d.id !== null && !isEntryId(d.id)) return null;
  const href = safeHref(d.href);
  if (href === null) return null;
  return { type: PUSH_CLICK, id: d.id, href };
}
