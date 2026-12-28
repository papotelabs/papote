// What the bell's wiring (notifications.ts) needs of push, without push's own wiring: whether push
// covers this device (the page then shows no system notification of its own), closing the worker's
// notifications of entries read, and the clicks on pushed notifications that the service worker
// tells this window. pushLive.ts fills the hooks; until then push covers nothing. A click heard
// before the bell is listening (the app still starting, the sign-in screen) is held, not lost.

import { PUSH_WORKER_PATH, pushClickOf, type PushClick } from "../push/message";

let covers: () => boolean = () => false;
let withdraw: (tags: readonly string[]) => void = () => undefined;

/** Set once by pushLive.ts. */
export function setPushHooks(hooks: { covers: () => boolean; withdraw: (tags: readonly string[]) => void }): void {
  covers = hooks.covers;
  withdraw = hooks.withdraw;
}

/** Push alerts this device for what the page would show itself. */
export function pushCovers(): boolean {
  return covers();
}

/** Closes the pushed notifications of these entries (read here or elsewhere). */
export function withdrawPushed(tags: readonly string[]): void {
  withdraw(tags);
}

let pending: PushClick | null = null;
let handler: ((click: PushClick) => void) | null = null;

/** A click on a pushed notification, told by the worker: handled now, or held until `onPushClick`. */
export function receivePushClick(click: PushClick): void {
  if (handler === null) pending = click;
  else handler(click);
}

/** What a click does; a click held until now is handled at once. */
export function onPushClick(fn: (click: PushClick) => void): void {
  handler = fn;
  const held = pending;
  pending = null;
  if (held !== null) fn(held);
}

/** What a `message` event of the page's service worker container gives. */
export interface WorkerMessage {
  origin: string;
  source: unknown;
  data: unknown;
}

/**
 * A worker's message read as a click: only from this origin's push worker (its script's address),
 * and only in the click's shape. Null for anything else.
 */
export function pushClickFromMessage(e: WorkerMessage, origin: string): PushClick | null {
  if (e.origin !== origin) return null;
  const script = typeof e.source === "object" && e.source !== null ? (e.source as { scriptURL?: unknown }).scriptURL : undefined;
  if (typeof script !== "string" || script !== new URL(PUSH_WORKER_PATH, origin).href) return null;
  return pushClickOf(e.data);
}
