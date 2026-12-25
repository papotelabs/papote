// Where papote-server listens and the credential for it, the one seam between the shell and
// whatever started it.
//
// - In Tauri: the app starts papote-server as its sidecar (or, set to a remote backend, reads the
//   remote address and key), and hands `{ url, token }` to the page. The hook is
//   `window.__PAPOTE_LAUNCH__`, a function the app provides, a Tauri command behind it. An older
//   app answers `{ port, token }`: that is `ws://127.0.0.1:<port>`.
// - In `pnpm dev`: scripts/papote-dev.mjs starts the sidecar and Vite serves the values as a virtual
//   module. The import sits under `import.meta.env.DEV`, so a production build drops it.
// - In a browser (production build, no hook, page served over http(s) by papote-server itself):
//   the person signs in (api/session.ts) and the session is the token; the server is the page's
//   own origin.
//
// `url` is `ws://127.0.0.1:<port>` (this machine) or `wss://host[:port]`. A `ws://` address to any
// host that is not loopback is refused: the token would cross the network in clear.
//
// The token is kept only in the object this returns, read by the connection when it opens the
// socket; it is never logged, stored or put in a URL.
//
// The app's hook is taken off `window` when this module is evaluated (guard.ts imports it before
// the rest of the shell), and kept here only: plugin code that runs later in the window (a power
// plugin's page view) finds no seam to ask for the token. A reload evaluates this again first.

import { createSignal } from "solid-js";
import { isHexToken } from "./hexText";
import { lnt } from "./launchStrings";
import { loadSession } from "./session";

export interface Launch {
  /** The server's WebSocket address: `ws://127.0.0.1:<port>` or `wss://host[:port]`, nothing after the host. */
  url: string;
  /** The access key (the app) or the live session (a browser), 32 to 128 lowercase hex characters. */
  token: string;
  /**
   * Set (true) only when the app says it connected to a saved remote backend, whatever the host
   * name: an SSH tunnel to `https://127.0.0.1` is still another machine's server.
   */
  remote?: boolean;
}

declare global {
  interface Window {
    /** Provided by the Tauri app: the server's address and the credential for it. */
    __PAPOTE_LAUNCH__?: () => Promise<unknown>;
  }
}

/** Why the shell cannot reach a backend at all. */
export class LaunchUnavailable extends Error {
  override name = "LaunchUnavailable";
}

/** A browser with no live session: the person must sign in (the shell shows the sign-in screen). */
export class SignInRequired extends LaunchUnavailable {
  override name = "SignInRequired";
}

/** Whether `host` (a URL's host name, `[::1]` bracketed or not) names this machine. */
export function isLoopbackHost(host: string): boolean {
  const h = host.trim().toLowerCase().replace(/^\[(.*)\]$/, "$1").replace(/\.$/, "");
  return h === "localhost" || h.endsWith(".localhost") || h === "::1" || /^127(\.\d{1,3}){3}$/.test(h);
}

/**
 * Whether `ws://` / `http:` in clear may go to `host`: exactly `localhost`, `127.0.0.0/8` or `[::1]`
 * (a `*.localhost` name is for the gating of `isLoopbackHost`, never for sending a key in clear).
 */
export function isClearTextHost(host: string): boolean {
  const h = host.trim().toLowerCase().replace(/^\[(.*)\]$/, "$1").replace(/\.$/, "");
  return h === "localhost" || h === "::1" || /^127(\.\d{1,3}){3}$/.test(h);
}

const MAX_URL = 2048;

/**
 * The address `value` names as `ws://host[:port]` or `wss://host[:port]`, or a reason it is
 * refused: another scheme (`javascript:`, `http:`), user info, a path, query or fragment, no host,
 * a port out of range, or `ws:` to a host that is not loopback.
 */
function checkedUrl(value: unknown): { url: string } | { reason: string } {
  if (typeof value !== "string" || value === "" || value.length > MAX_URL) return { reason: lnt("address.missing") };
  // The URL parser skips extra slashes (`wss:///host` is `wss://host`): the host must follow `//` at once.
  if (!/^wss?:\/\/[^/\\]/i.test(value)) return { reason: lnt("address.scheme") };
  let url: URL;
  try {
    url = new URL(value);
  } catch {
    return { reason: lnt("address.invalid") };
  }
  if (url.protocol !== "ws:" && url.protocol !== "wss:") return { reason: lnt("address.scheme") };
  if (url.username !== "" || url.password !== "") return { reason: lnt("address.user") };
  if (url.hostname === "") return { reason: lnt("address.noHost") };
  if ((url.pathname !== "/" && url.pathname !== "") || url.search !== "" || url.hash !== "") {
    return { reason: lnt("address.path") };
  }
  if (url.protocol === "ws:" && !isClearTextHost(url.hostname)) {
    return { reason: lnt("address.clearText") };
  }
  return { url: `${url.protocol}//${url.host}` };
}

/**
 * The launch an app, the dev server or the browser mode gave, checked: `{ url, token }`, or the
 * older app's `{ port, token }` as `ws://127.0.0.1:<port>`, with `remote: true` when the app says
 * so (only the value `true` counts). Other fields are dropped. Throws `LaunchUnavailable` for
 * anything else, with a reason that names no token. The token is checked without a RegExp, so a
 * replaced `RegExp.prototype.exec` never receives it.
 */
export function parseLaunch(value: unknown): Launch {
  if (typeof value !== "object" || value === null) throw new LaunchUnavailable(lnt("app.noLaunch"));
  const v = value as Record<string, unknown>;
  // Each field is read once: a getter or Proxy cannot pass the check and answer otherwise later.
  const token = v.token;
  const url = v.url;
  const port = v.port;
  const remote = v.remote === true;
  if (typeof token !== "string" || !isHexToken(token)) throw new LaunchUnavailable(lnt("app.noLaunch"));
  let address: unknown = url;
  if (address === undefined && typeof port === "number") {
    if (!Number.isInteger(port) || port <= 0 || port > 65535) throw new LaunchUnavailable(lnt("app.noLaunch"));
    address = `ws://127.0.0.1:${port}`;
  }
  const checked = checkedUrl(address);
  if ("reason" in checked) throw new LaunchUnavailable(checked.reason);
  return remote ? { url: checked.url, token, remote } : { url: checked.url, token };
}

/** The host name of the server the shell last got a launch for; null before the first one. Reactive. */
const [launchHostSignal, setLaunchHost] = createSignal<string | null>(null);
/** Whether the last launch said the server is a remote backend, whatever its host name. Reactive. */
const [launchRemoteSignal, setLaunchRemote] = createSignal(false);

/** Whether the app said, in the last launch, that the server is a saved remote backend. */
export function launchSaysRemote(): boolean {
  return launchRemoteSignal();
}

/**
 * The host (name only) of the server the shell reaches, as the last launch gave it: what
 * `serverPlace` reads to tell this machine from another. Null until the first launch.
 */
export function launchHost(): string | null {
  return launchHostSignal();
}

/** Remembers the host of `launch`, and answers it. */
function remember(launch: Launch): Launch {
  setLaunchHost(new URL(launch.url).hostname);
  setLaunchRemote(launch.remote === true);
  return launch;
}

/** The app's hook, taken off `window` at boot; null where the app gave none (a browser, `pnpm dev`). */
let fromApp: (() => Promise<unknown>) | null = null;

/**
 * Takes the app's hook off `window` and keeps it here: run once when this module is evaluated.
 * A hook that cannot be deleted (an app that defined it non-configurable) is still taken. Tests
 * call it again after putting a fake hook on `window`; nothing else does.
 */
export function takeLaunchSeam(): void {
  if (typeof window === "undefined") return;
  const hook = window.__PAPOTE_LAUNCH__;
  if (typeof hook !== "function") return;
  fromApp = hook;
  Reflect.deleteProperty(window, "__PAPOTE_LAUNCH__");
}
takeLaunchSeam();

/** What decides browser mode. */
export interface ModeFacts {
  hasApp: boolean;
  dev: boolean;
  /** The page runs inside Tauri (its own flag). */
  tauri: boolean;
  /** `location.protocol`, or "" where there is no page. */
  protocol: string;
}

/** Browser mode: a production page served over http(s), with no app around it. */
export function isBrowserModeOf(facts: ModeFacts): boolean {
  return !facts.hasApp && !facts.dev && !facts.tauri && (facts.protocol === "https:" || facts.protocol === "http:");
}

/** Whether the app's hook was taken off `window`. */
const hasAppHook = (): boolean => fromApp !== null;

/** Browser mode as it was when this module was evaluated: page code that sets `isTauri` later flips nothing. */
const browserModeAtBoot = isBrowserModeOf({
  hasApp: hasAppHook(),
  dev: import.meta.env.DEV,
  tauri: (globalThis as { isTauri?: unknown }).isTauri === true,
  protocol: typeof location === "undefined" ? "" : location.protocol,
});

/** Whether the shell runs as a page served by papote-server in a browser (it then signs in). Decided once, at boot. */
export function isBrowserMode(): boolean {
  return browserModeAtBoot;
}

/** Whether a page at `place` may send the access key: `https:`, or `http:` on a clear-text-safe host (this machine). */
export function pageMaySignIn(place: { protocol: string; hostname: string }): boolean {
  return place.protocol === "https:" || (place.protocol === "http:" && isClearTextHost(place.hostname));
}

/**
 * The launch of a browser page: the page's own origin as `wss://` (`ws://` only when the page is
 * `http:` on a loopback host), with `session` as the token. Throws `LaunchUnavailable` for a page
 * that is neither.
 */
export function browserLaunch(session: string, place: { protocol: string; host: string; hostname: string }): Launch {
  if (!pageMaySignIn(place)) throw new LaunchUnavailable(lnt("browser.notHttps"));
  return parseLaunch({ url: `${place.protocol === "https:" ? "wss" : "ws"}://${place.host}`, token: session });
}

/** Asks for the address and token; called again on each reconnect, as the sidecar may restart. */
export async function getLaunch(): Promise<Launch> {
  if (fromApp) return remember(parseLaunch(await fromApp()));
  if (import.meta.env.DEV) {
    const dev = (await import("virtual:papote-dev-launch")).default;
    if (dev !== null) return remember(parseLaunch(dev));
    throw new LaunchUnavailable(lnt("none.dev"));
  }
  if (isBrowserMode()) {
    const live = loadSession();
    if (live === null) throw new SignInRequired(lnt("browser.signIn"));
    return remember(browserLaunch(live.session, location));
  }
  throw new LaunchUnavailable(lnt("none.app"));
}

/** The longest launch failure the banner shows; the rest is cut. */
const MAX_REASON = 300;

/**
 * Why `getLaunch` failed, in the app's own words, for the banner. The Tauri command rejects
 * with its `Err(String)` as a plain string; an `Error`'s message is taken too. Drawn as text
 * (never HTML), single-spaced, cut to a sentence-sized length.
 */
export function launchFailureText(error: unknown): string {
  let text: unknown = error;
  if (error instanceof Error || (typeof error === "object" && error !== null && "message" in error)) {
    text = error.message;
  }
  if (typeof text !== "string") return lnt("address.unread");
  // eslint-disable-next-line no-control-regex
  let clean = text.replace(/[\s\u0000-\u0008\u000e-\u001f\u007f]+/g, " ").trim();
  if (clean === "") return lnt("address.unread");
  if (clean.length > MAX_REASON) {
    // Never half of a character written as two UTF-16 units (an emoji): it would draw as U+FFFD.
    let cut = clean.slice(0, MAX_REASON - 1);
    if (/[\uD800-\uDBFF]$/.test(cut)) cut = cut.slice(0, -1);
    clean = `${cut.trimEnd()}\u2026`;
  }
  return /[.!?\u2026]$/.test(clean) ? clean : `${clean}.`;
}
