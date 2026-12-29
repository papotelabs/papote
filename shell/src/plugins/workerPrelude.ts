// What a view's worker can no longer reach. A view's worker runs from a Blob URL and so inherits
// the shell page's Content-Security-Policy, which must let the shell reach its sidecar
// (`ws://127.0.0.1:*`) and the app (`ipc:`): left alone, a view could scan the person's local
// ports, talk to their local services, or try the app's command channel. A view needs none of it:
// its only way out is `call`, relayed by the shell.
//
// The prelude is a module of its own, `public/view-prelude.js`, served by the app (`'self'`, which
// the page's `script-src` allows). The view's Blob module imports it on its first line: an imported
// module runs before the body that imports it, and in its own scope, so nothing the view declares
// (a top-level `function globalThis(){}`) can shadow what the prelude works on. It removes, from
// the worker's global object and every prototype it inherits from:
// - every way to open a connection: fetch, XMLHttpRequest, WebSocket and WebSocketStream,
//   EventSource, WebTransport, RTCPeerConnection, the Direct Sockets API (TCPSocket, UDPSocket,
//   TCPServerSocket), and the Cache API (whose `add` fetches); and, by name, any other global of
//   the worker or its prototypes that says "socket" or "transport", so a connection API a later
//   WebView2 ships does not reopen the way out before this list names it;
// - every way to start a fresh realm that would have them back: Worker, SharedWorker;
// - the storage and channels every view shares, since all of them have the shell's origin:
//   indexedDB, BroadcastChannel, Chromium's sandboxed file system (`webkitRequestFileSystem`,
//   `webkitResolveLocalFileSystemURL` and their sync forms), `cookieStore`, and of `navigator` the
//   origin's file system (`storage`), its storage buckets (`storageBuckets`), `locks` and
//   `serviceWorker`, so a view reads neither another plugin's data nor the shell's;
// - the devices a worker can reach once a page was granted one: `navigator.usb`, `.hid`, `.serial`;
// - the system's notifications and push, which the page's permission opens to its own origin once
//   the person turns on notifications on this device (state/push.ts): `Notification` (a view could
//   show one in Papote's name), and the interfaces of push and service workers (`PushManager`,
//   `PushSubscription`, `ServiceWorker`, `ServiceWorkerContainer`, `ServiceWorkerRegistration`),
//   beside `navigator.serviceWorker` below.
//
// In a browser tab served by a remote papote-server (api/session.ts) the page's own origin is the
// server's, and a worker's Blob URL inherits it. Nothing needs adding for that: a view has no
// `fetch`, `XMLHttpRequest`, `WebSocket` or other way to open a connection, to any origin, and the
// server takes no cookie (the session travels only in the socket's subprotocol), so a same-origin
// worker inherits no credential. The session's `sessionStorage` is Window-only and removed here as well.
//
// The list was checked against MDN's "Functions and classes available to Web Workers" (2026-12).
// The rest of that page reaches the network only through what is removed here: Background Fetch,
// Background Sync, Push, Content Index and Payment Handler hang off a service worker registration
// (`navigator.serviceWorker`); a `FontFace` URL is held by the page's `default-src 'self'`.
// It then checks each is gone and throws if one is not: the import fails, the worker with it, and
// the shell shows the view as failed, rather than running a plugin with its network back. A
// prelude that does not load fails the view the same way.
//
// Script loading needs no removal: the page's `script-src 'self'` already refuses a module or an
// `import()` from anywhere but the app. This is a wall inside the realm, not a second origin: the
// sandboxed frame of Remote rendering would be one, and is not built.

/** The worker globals a view loses (as `public/view-prelude.js` lists them; the tests hold the two equal). */
export const REMOVED_GLOBALS = [
  "fetch", "XMLHttpRequest", "WebSocket", "WebSocketStream", "EventSource", "WebTransport", "RTCPeerConnection",
  "webkitRTCPeerConnection", "TCPSocket", "UDPSocket", "TCPServerSocket", "caches", "Worker", "SharedWorker",
  "indexedDB", "BroadcastChannel", "importScripts", "webkitRequestFileSystem", "webkitRequestFileSystemSync",
  "webkitResolveLocalFileSystemURL", "webkitResolveLocalFileSystemSyncURL", "cookieStore",
  "Notification", "PushManager", "PushSubscription", "ServiceWorker", "ServiceWorkerContainer", "ServiceWorkerRegistration",
] as const;

/**
 * Web Storage, removed without being read (as `public/view-prelude.js`'s `REMOVED_STORAGE`): the
 * browser sign-in keeps its session in the page's `sessionStorage`, which no view may reach. A real
 * worker has neither, so this is a second wall, not the first.
 */
export const REMOVED_STORAGE = ["sessionStorage", "localStorage"] as const;

/** What a view loses of `navigator`. */
export const REMOVED_NAVIGATOR = ["storage", "storageBuckets", "locks", "serviceWorker", "usb", "hid", "serial"] as const;

/** Any other global, own or inherited, whose name matches this is removed too (as the prelude's `REMOVED_PATTERN`). */
export const REMOVED_PATTERN = /socket|transport/i;

/** The prelude's file, under the app's root (`public/` in the sources, the bundle's root once built). */
export const PRELUDE_FILE = "view-prelude.js";

/**
 * The prelude's absolute URL on the page at `pageUrl`: a Blob module resolves nothing relative, and
 * the page's own path (`/w/<slug>/…`) is not the app's root.
 */
export function preludeUrl(pageUrl: string, base = "/"): string {
  return new URL(`${base}${PRELUDE_FILE}`, pageUrl).href;
}

/** A view's module source, importing the prelude on its first line (a view's own line numbers move by one). */
export function withPrelude(source: string, prelude: string): string {
  return `import ${JSON.stringify(prelude)};\n${source}`;
}
