// The push service worker, served at /push-worker.js with the root's scope, as its own small
// bundle (scripts/push-worker-build.mjs): `push` shows a notification (always one: see note.ts),
// `notificationclick` opens its place (click.ts). No `fetch` handler, no cache: the page loads as it
// would without it. `pushsubscriptionchange` is not heard: the worker holds no session to tell the
// server, and the page subscribes again at its next connection when the browser's subscription
// changed (state/push.ts). This entry only wires; the logic is in the modules it imports.

import { openFromClick, type WindowLike } from "./click";
import { noteOf, payloadOfEvent } from "./note";

interface ExtendableEvent {
  waitUntil(work: Promise<unknown>): void;
}

interface PushEventLike extends ExtendableEvent {
  data: { json(): unknown } | null;
}

interface NotificationClickLike extends ExtendableEvent {
  notification: { data: unknown; close(): void };
}

/** What this worker uses of its global scope (the shell's types are the page's, not a worker's). */
interface WorkerScope {
  location: { origin: string };
  registration: { showNotification(title: string, options: NotificationOptions & { renotify?: boolean }): Promise<void> };
  clients: {
    matchAll(options: { type: "window"; includeUncontrolled: boolean }): Promise<readonly WindowLike[]>;
    openWindow(url: string): Promise<unknown>;
    claim(): Promise<void>;
  };
  skipWaiting(): Promise<void>;
  addEventListener(type: "install" | "activate", fn: (event: ExtendableEvent) => void): void;
  addEventListener(type: "push", fn: (event: PushEventLike) => void): void;
  addEventListener(type: "notificationclick", fn: (event: NotificationClickLike) => void): void;
}

const scope = globalThis as unknown as WorkerScope;

/** The icon the notifications wear (public/icons, made by scripts/brand-icons.mjs). */
const ICON = "/icons/icon-192.png";

// A new build's worker takes over at once: it holds no state an older one would need.
scope.addEventListener("install", (event) => { event.waitUntil(scope.skipWaiting()); });
scope.addEventListener("activate", (event) => { event.waitUntil(scope.clients.claim()); });

scope.addEventListener("push", (event) => {
  const note = noteOf(payloadOfEvent(event.data));
  event.waitUntil(
    scope.registration.showNotification(note.title, {
      ...(note.body === null ? {} : { body: note.body }),
      tag: note.tag,
      icon: ICON,
      data: note.click,
    }),
  );
});

scope.addEventListener("notificationclick", (event) => {
  event.notification.close();
  event.waitUntil(
    openFromClick(
      {
        origin: scope.location.origin,
        windows: () => scope.clients.matchAll({ type: "window", includeUncontrolled: true }),
        openWindow: (url) => scope.clients.openWindow(url),
      },
      event.notification.data,
    ),
  );
});
