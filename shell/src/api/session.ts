// The browser's sign-in to a remote papote-server (REMOTE-BACKEND contract, "HTTP surface"): the
// access key is posted once to `/papote/session` on the page's own origin and swapped for a session
// (64 hex, 12 h on the server). The key is never stored, logged or kept after the request. The
// session is what the WebSocket's `token.<hex>` subprotocol carries.
//
// Where the session lives: in this module's memory while the page runs, and in this tab's
// `sessionStorage` (never `localStorage`, never a cookie) between two pages, so a reload keeps the
// person signed in. It is read once when this module is evaluated (guard.ts imports it before any
// plugin code runs), removed from the storage at once, written back on a trusted `pagehide` and
// removed again on `pageshow`. The browser's "reopen closed tab" can bring the stored session back
// until it expires or the person signs out; closing the tab does not sign out. Page code of a power
// plugin that reads the storage while the page runs finds nothing; the requests go through the
// `fetch` guard.ts took at boot, and the storage, JSON and `Reflect.apply` are the ones taken at
// boot too (bootNative.ts), so a patched function sees none of it. A synthetic `pagehide` from page
// code (`isTrusted` false) writes nothing.
//
// Nothing here runs in the desktop app or in `pnpm dev`: launch.ts asks for a session only in
// browser mode. A remote server's page code is not run in a browser tab at all (state/pageCode.ts).

import { type Store, bootStorage, nativeParse, nativeResponseJson, nativeStringify } from "./bootNative";
import { nativeFetch } from "./guard";
import { isHexToken, trimmedLower } from "./hexText";
import { pageMaySignIn } from "./launch";

/** The path of the server's session endpoint, on the page's own origin. */
export const SESSION_PATH = "/papote/session";
/** The path that ends every session of the server (`DELETE`, with a live session as the bearer). */
export const SESSIONS_PATH = "/papote/sessions";
/** The storage key of the session between two pages. */
export const SESSION_STORAGE_KEY = "papote.session";

/** What the server gave at sign-in: the session and when it ends (ms since the epoch). */
export interface Session {
  session: string;
  expiresAt: number;
}

/** How a sign-in attempt ended. `ok` carries the session already kept. */
export type SignInResult =
  | { kind: "ok"; session: Session }
  | { kind: "wrong-key" }
  /** `retryAfterS`: the server's `Retry-After` in seconds, when it gave a whole number. */
  | { kind: "too-many"; retryAfterS?: number }
  | { kind: "unreachable" }
  | { kind: "unexpected" }
  /** The page is not https (nor loopback): the key would cross the network in clear; nothing was sent. */
  | { kind: "not-https" };

/** A session longer than this is not believed (the server gives 12 h). */
const MAX_LIFETIME_S = 7 * 24 * 3600;
/** How long a sign-in or sign-out request may take. */
const REQUEST_TIMEOUT_MS = 15_000;

/** The pieces the functions below use; tests pass fakes. */
export interface SessionDeps {
  /** The request function; by default the `fetch` taken at boot (guard.ts). */
  fetch?: (input: string, init?: RequestInit) => Promise<Response>;
  now?: () => number;
  /** The tab's `sessionStorage`; null where there is none. */
  store?: Store | null;
  /** The page's protocol and host name; by default `location`. */
  place?: { protocol: string; hostname: string };
}

/** The live session, held for the page's life. */
let held: Session | null = null;

function storeOf(deps: SessionDeps): Store | null {
  return deps.store !== undefined ? deps.store : bootStorage();
}

function parseSession(raw: unknown): Session | null {
  if (typeof raw !== "object" || raw === null) return null;
  const v = raw as Record<string, unknown>;
  if (typeof v.session !== "string" || !isHexToken(v.session)) return null;
  if (typeof v.expiresAt !== "number" || !Number.isFinite(v.expiresAt)) return null;
  return { session: v.session, expiresAt: v.expiresAt };
}

/** Removes the session's entry from the storage; a storage that refuses is blanked instead. Never throws. */
function eraseEntry(store: Store | null): void {
  try {
    store?.removeItem(SESSION_STORAGE_KEY);
  } catch {
    try {
      store?.setItem(SESSION_STORAGE_KEY, "");
    } catch {
      // Nothing more to clear.
    }
  }
}

/**
 * Takes the session a previous page left in the storage into memory and removes it from the
 * storage. Run once when this module is evaluated; tests call it again. A malformed or expired
 * entry is dropped.
 */
export function takeStoredSession(deps: SessionDeps = {}): void {
  const store = storeOf(deps);
  let found: Session | null = null;
  try {
    const text = store?.getItem(SESSION_STORAGE_KEY) ?? null;
    if (text !== null) found = parseSession(nativeParse(text));
  } catch {
    found = null;
  }
  eraseEntry(store);
  if (found !== null && found.expiresAt > (deps.now ?? Date.now)()) held = found;
}

/** The page is going away (a reload, a close, the back-forward cache): leaves the session in the storage for the next page. */
export function writeSessionBack(deps: SessionDeps = {}): void {
  const store = storeOf(deps);
  if (held === null) {
    eraseEntry(store);
    return;
  }
  try {
    // No prototype: an `Object.prototype.toJSON` added by page code is never called on it.
    const entry: Record<string, unknown> = Object.create(null) as Record<string, unknown>;
    entry.session = held.session;
    entry.expiresAt = held.expiresAt;
    store?.setItem(SESSION_STORAGE_KEY, nativeStringify(entry));
  } catch {
    // Kept in memory only: a reload then asks for the key again.
  }
}

/** The page is shown again (from the back-forward cache): the session is in memory, so the storage gives it up again. */
export function hideSessionFromStorage(deps: SessionDeps = {}): void {
  eraseEntry(storeOf(deps));
}

/** Forgets the session everywhere this module keeps it. */
export function clearSession(deps: SessionDeps = {}): void {
  held = null;
  eraseEntry(storeOf(deps));
}

/** The live session, or null: none, or expired (an expired one is cleared). */
export function loadSession(deps: SessionDeps = {}): Session | null {
  if (held === null) return null;
  if (held.expiresAt <= (deps.now ?? Date.now)()) {
    clearSession(deps);
    return null;
  }
  return held;
}

/** The session and its lifetime from the server's 200 answer, or null when it is not what the contract says. */
function readAnswer(body: unknown, now: number): Session | null {
  if (typeof body !== "object" || body === null) return null;
  const v = body as Record<string, unknown>;
  if (typeof v.session !== "string" || !isHexToken(v.session)) return null;
  const s = v.expiresIn;
  if (typeof s !== "number" || !Number.isFinite(s) || s <= 0) return null;
  return { session: v.session, expiresAt: now + Math.min(s, MAX_LIFETIME_S) * 1000 };
}

/** The longest `Retry-After` the sign-in obeys, in seconds. */
const MAX_RETRY_AFTER_S = 3600;

/**
 * A 429's `Retry-After` when it is a whole number of seconds, at most {@link MAX_RETRY_AFTER_S};
 * undefined for anything else (none, a date, zero). Never throws.
 */
export function retryAfterSeconds(response: Response): number | undefined {
  let text = "";
  try {
    text = response.headers.get("Retry-After") ?? "";
  } catch {
    // No header read: the caller then knows no wait.
  }
  if (text === "" || text.length > 7) return undefined;
  for (let i = 0; i < text.length; i += 1) {
    const c = text[i] ?? "";
    if (c < "0" || c > "9") return undefined;
  }
  const seconds = Number(text);
  return seconds < 1 ? undefined : Math.min(seconds, MAX_RETRY_AFTER_S);
}

/** The `too-many` result for a 429, with its wait when the server gave one. */
function retryAfterOf(response: Response): SignInResult {
  const retryAfterS = retryAfterSeconds(response);
  return retryAfterS === undefined ? { kind: "too-many" } : { kind: "too-many", retryAfterS };
}

/**
 * Signs in with the access key `key`: POST `/papote/session` (same origin, no cookies, no
 * referrer), then keeps the session in memory. A page that is not https (nor on this machine) is
 * refused as `not-https` before any request: the key would cross the network in clear. A key that is
 * not 32 to 128 hex characters (after trimming and lowercasing, done without a String method) is
 * refused here as a wrong key without a request, so a typo spends none of the server's failure
 * allowance. Never throws; the key is not kept.
 */
export async function signIn(key: string, deps: SessionDeps = {}): Promise<SignInResult> {
  const place = deps.place ?? (typeof location === "undefined" ? null : location);
  if (place === null || !pageMaySignIn(place)) return { kind: "not-https" };
  const typed = trimmedLower(key);
  if (!isHexToken(typed)) return { kind: "wrong-key" };
  const now = (deps.now ?? Date.now)();
  let response: Response;
  try {
    response = await (deps.fetch ?? nativeFetch)(SESSION_PATH, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      // Hex only (checked above), so it needs no escaping, and no `JSON.stringify` sees it.
      body: `{"key":"${typed}"}`,
      credentials: "omit",
      cache: "no-store",
      redirect: "error",
      referrerPolicy: "no-referrer",
      signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
    });
  } catch {
    return { kind: "unreachable" };
  }
  if (response.status === 401) return { kind: "wrong-key" };
  if (response.status === 429) return retryAfterOf(response);
  if (response.status !== 200) return { kind: "unexpected" };
  let session: Session | null;
  try {
    session = readAnswer(await nativeResponseJson(response), now);
  } catch {
    session = null;
  }
  if (session === null) return { kind: "unexpected" };
  held = session;
  return { kind: "ok", session };
}

/** How a sign-out ended on the server: it said the sessions are over, or it did not say so (not reached, or another answer). */
export type SignOutResult = "ended" | "unreachable";

/**
 * Signs out: ends the session on the server with `DELETE /papote/session` and `Authorization:
 * Bearer`, then forgets it here, whatever the request came to. `ended`: the server ended it (204),
 * says it was already over (401), or there was none to end. Anything else (no answer, another
 * status) is `unreachable`: the session then ends on the server by expiry. Never throws. The caller
 * stops the connection first (state/browserAuth.ts).
 */
export async function signOut(deps: SessionDeps = {}): Promise<SignOutResult> {
  const current = loadSession(deps);
  let result: SignOutResult = "unreachable";
  try {
    if (current === null) return "ended";
    const status = (await deleteOnServer(SESSION_PATH, current, deps)).status;
    if (status === 204 || status === 401) result = "ended";
  } catch {
    // Unreachable: the session ends by itself.
  } finally {
    clearSession(deps);
  }
  return result;
}

/** `DELETE path` with `current` as the bearer, through the `fetch` taken at boot. */
function deleteOnServer(path: string, current: Session, deps: SessionDeps): Promise<Response> {
  return (deps.fetch ?? nativeFetch)(path, {
    method: "DELETE",
    headers: { Authorization: `Bearer ${current.session}` },
    credentials: "omit",
    cache: "no-store",
    redirect: "error",
    referrerPolicy: "no-referrer",
    signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
  });
}

/**
 * Signs out everywhere: `DELETE /papote/sessions` with the bearer ends every session of the server
 * and closes their sockets (204), then this one is forgotten here whatever the request came to. A
 * server that does not answer 204 (unreachable, a dead session's 401) leaves the other sessions to
 * expire by themselves (12 h): `unreachable`. Never throws. The caller stops the connection first.
 */
export async function signOutEverywhere(deps: SessionDeps = {}): Promise<SignOutResult> {
  const current = loadSession(deps);
  let result: SignOutResult = "unreachable";
  try {
    if (current !== null) result = (await deleteOnServer(SESSIONS_PATH, current, deps)).status === 204 ? "ended" : "unreachable";
  } catch {
    // Unreachable: the other sessions end by themselves.
  } finally {
    clearSession(deps);
  }
  return result;
}

/** What the page's lifecycle handlers need of an event: only a browser's own (`isTrusted`) is believed. */
export type PageEvent = Pick<Event, "isTrusted">;

/** `pagehide`: writes the session back, but only for the browser's own event; a synthetic one from page code writes nothing. */
export function onPageHide(event: PageEvent, deps: SessionDeps = {}): void {
  if (!event.isTrusted) return;
  writeSessionBack(deps);
}

/** `pageshow`: takes the session out of the storage again, but only for the browser's own event. */
export function onPageShow(event: PageEvent, deps: SessionDeps = {}): void {
  if (!event.isTrusted) return;
  hideSessionFromStorage(deps);
}

/** Starts the page's hand-over: reads the stored session now, writes it back on `pagehide`, takes it out again on `pageshow`. */
function watchPage(): void {
  if (typeof window === "undefined") return;
  takeStoredSession();
  // Registered now, at boot, before any plugin code runs: page code that patches `addEventListener` later changes nothing here.
  window.addEventListener("pagehide", (event) => { onPageHide(event); });
  window.addEventListener("pageshow", (event) => { onPageShow(event); });
}
watchPage();
