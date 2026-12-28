// Imported by main.tsx right after the console's wrapper, before any other module of the shell and
// long before any plugin code runs in the window (a power plugin's page view or interface change).
// It keeps the browser's own functions that guard what plugin code must not fake or watch: the
// connection's socket and the `fetch` of the browser sign-in (they carry the token, the access key and the session), the consent layer's closed shadow root, and the
// checks of a consent press (wiki: Plugin sandbox › The line).
// Code that runs later can replace `WebSocket.prototype.send` or `Element.prototype.attachShadow`;
// the shell keeps calling the ones it took here. A guard, not a wall: it makes faking hard and
// visible, not impossible.
//
// It also evaluates launch.ts, which takes the app's launch seam off `window` at once.

import { apply } from "./bootNative";
import "./launch";

/** Stands in for a function this environment lacks (a test without a DOM): calling it throws. */
function missing(name: string): never {
  throw new Error(`${name} is not available here.`);
}

const hasDom = typeof Element !== "undefined" && typeof document !== "undefined";
const hasSocket = typeof WebSocket !== "undefined";

/** The browser's `WebSocket` constructor, as it was at boot. */
export const NativeWebSocket: typeof WebSocket | null = hasSocket ? WebSocket : null;

// `apply` is `Reflect.apply` as it was at boot (bootNative.ts): calling a function through `fn.call`
// would use whatever `Function.prototype.call` is by then, which later code can replace.

/* eslint-disable @typescript-eslint/unbound-method -- each is called below with `apply`, on its own kind of object. */
const socketSend = hasSocket ? WebSocket.prototype.send : null;
const socketClose = hasSocket ? WebSocket.prototype.close : null;
const bootFetch = typeof fetch === "function" ? fetch : null;
const attachShadow = hasDom ? Element.prototype.attachShadow : null;
const checkVisibility = hasDom && typeof Element.prototype.checkVisibility === "function" ? Element.prototype.checkVisibility : null;
const addEventListener = typeof EventTarget !== "undefined" ? EventTarget.prototype.addEventListener : null;
const elementsFromPoint = hasDom ? Document.prototype.elementsFromPoint : null;
const shadowElementsFromPoint =
  hasDom && typeof ShadowRoot !== "undefined" && typeof ShadowRoot.prototype.elementsFromPoint === "function"
    ? ShadowRoot.prototype.elementsFromPoint
    : null;
/* eslint-enable @typescript-eslint/unbound-method */

const jsonStringify = JSON.stringify;
const jsonParse = JSON.parse;

/** `JSON.stringify(value)` as it was at boot: the wire's encoder, which later code must not replace to read a request. */
export function nativeStringify(value: unknown): string {
  return apply<string>(jsonStringify, JSON, [value]);
}

/** `JSON.parse(text)` as it was at boot: the wire's decoder. Throws as `JSON.parse` does. */
export function nativeParse(text: string): unknown {
  return apply<unknown>(jsonParse, JSON, [text]);
}

/** Opens a socket with the constructor taken at boot. Throws where there is none. */
export function openNativeSocket(url: string, protocols: string[]): WebSocket {
  if (!NativeWebSocket) return missing("WebSocket");
  return new NativeWebSocket(url, protocols);
}

/**
 * `fetch(input, init)` with the one taken at boot: what the sign-in and the session probe use, so
 * page code of a power plugin that patches `fetch` later never sees the access key or the session.
 * Throws where there is none.
 */
export function nativeFetch(input: string, init?: RequestInit): Promise<Response> {
  if (!bootFetch) return missing("fetch");
  return apply(bootFetch, globalThis, [input, init]);
}

/** `socket.send(data)` with the `send` taken at boot. Throws as `send` does (a closed socket). */
export function nativeSend(socket: WebSocket, data: string): void {
  if (!socketSend) return missing("WebSocket.send");
  apply(socketSend, socket, [data]);
}

/** `socket.close(code, reason)` with the `close` taken at boot. */
export function nativeClose(socket: WebSocket, code?: number, reason?: string): void {
  if (!socketClose) return missing("WebSocket.close");
  apply(socketClose, socket, [code, reason]);
}

/** `el.attachShadow(init)` with the one taken at boot: for the consent layer's closed root. */
export function nativeAttachShadow(el: Element, init: ShadowRootInit): ShadowRoot {
  if (!attachShadow) return missing("Element.attachShadow");
  return apply(attachShadow, el, [init]);
}

/** `target.addEventListener(...)` with the one taken at boot, so a replaced one never hears what the shell listens to. */
export function nativeAddEventListener(
  target: EventTarget,
  type: string,
  listener: EventListenerOrEventListenerObject,
  options?: boolean | AddEventListenerOptions,
): void {
  if (!addEventListener) return missing("EventTarget.addEventListener");
  apply(addEventListener, target, [type, listener, options]);
}

/** `document.elementsFromPoint(x, y)` with the one taken at boot: what is really under a press. */
export function nativeElementsFromPoint(x: number, y: number, doc: Document = document): Element[] {
  if (!elementsFromPoint) return missing("document.elementsFromPoint");
  return apply(elementsFromPoint, doc, [x, y]);
}

/**
 * `root.elementsFromPoint(x, y)` with the one taken at boot: what is under a press inside a shadow
 * root (the consent layer's closed one), which the document's own answer stops at the host.
 * Throws where the browser has none.
 */
export function nativeShadowElementsFromPoint(root: ShadowRoot, x: number, y: number): Element[] {
  if (!shadowElementsFromPoint) return missing("ShadowRoot.elementsFromPoint");
  return apply(shadowElementsFromPoint, root, [x, y]);
}

/**
 * `el.checkVisibility(options)` with the one taken at boot. Where the browser has none, answers
 * true: the other checks of a press still apply.
 */
export function nativeCheckVisibility(el: Element, options?: CheckVisibilityOptions): boolean {
  if (!checkVisibility) return true;
  return apply(checkVisibility, el, [options]);
}
