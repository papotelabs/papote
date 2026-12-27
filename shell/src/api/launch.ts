// Where papote-server listens and the credential for it, the one seam between the shell and
// whatever started it.
//
// - In Tauri: the app starts papote-server as its sidecar (or, set to a remote backend, reads the
//   remote address, trades the key for a session itself), and hands `{ url, token }` to the page. The
//   hook is `window.__PAPOTE_LAUNCH__`, a frozen function the app provides, a Tauri command behind
//   it, with the three commands that change the remote backend as members. An older app answers
//   `{ port, token }`: that is `ws://127.0.0.1:<port>`.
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
import { parseLaunchRefusal } from "./launchError";
import { lnt } from "./launchStrings";
import { loadSession } from "./session";

export interface Launch {
  /** The server's WebSocket address: `ws://127.0.0.1:<port>` or `wss://host[:port]`, nothing after the host. */
  url: string;
  /** The live session (the app and a browser; the shell never sees an access key), 32 to 128 lowercase hex characters. */
  token: string;
  /**
   * Set (true) only when the app says it connected to a saved remote backend, whatever the host
   * name: an SSH tunnel to `https://127.0.0.1` is still another machine's server.
   */
  remote?: boolean;
}

/** The app's launch seam: a frozen function, with the commands that change the remote backend as members. */
export interface LaunchSeam {
  (retry?: boolean): Promise<unknown>;
  remoteBackendSet?: (address: string, accessKey?: string | null) => Promise<unknown>;
  remoteBackendClear?: () => Promise<unknown>;
  remoteBackendRestart?: () => Promise<unknown>;
}

declare global {
  interface Window {
    /** Provided by the Tauri app: the server's address and the credential for it. */
    __PAPOTE_LAUNCH__?: LaunchSeam;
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
/** Its host and port, `host[:port]`; null before the first launch. Reactive. */
const [launchAddressSignal, setLaunchAddress] = createSignal<string | null>(null);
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

/**
 * The host and port (`host[:port]`, as a URL writes them) of the server the shell reaches, as the
 * last launch gave them: what tells one remote server from another (state/serverStorage.ts). Null
 * until the first launch.
 */
export function launchAddress(): string | null {
  return launchAddressSignal();
}

/** Remembers the host of `launch`, and answers it. */
function remember(launch: Launch): Launch {
  const url = new URL(launch.url);
  setLaunchHost(url.hostname);
  setLaunchAddress(url.host);
  setLaunchRemote(launch.remote === true);
  return launch;
}

/** The app's hook, taken off `window` at boot; null where the app gave none (a browser, `pnpm dev`). */
let fromApp: LaunchSeam | null = null;
/** The seam's remote backend commands, read once with it; null in an older app that lacks them. */
let seamSet: LaunchSeam["remoteBackendSet"] = undefined;
let seamClear: LaunchSeam["remoteBackendClear"] = undefined;
let seamRestart: LaunchSeam["remoteBackendRestart"] = undefined;

/** The member `value` is, when it is a function. */
function member<T>(value: T | undefined): T | undefined {
  return typeof value === "function" ? value : undefined;
}

/**
 * Takes the app's hook and its three remote backend members off `window` and keeps them here: run
 * once when this module is evaluated, never read from `window` again. A hook that cannot be deleted
 * (an app that defined it non-configurable) is still taken. Tests call it again after putting a
 * fake hook on `window`; nothing else does.
 */
export function takeLaunchSeam(): void {
  if (typeof window === "undefined") return;
  const hook = window.__PAPOTE_LAUNCH__;
  if (typeof hook !== "function") return;
  fromApp = hook;
  seamSet = member(hook.remoteBackendSet);
  seamClear = member(hook.remoteBackendClear);
  seamRestart = member(hook.remoteBackendRestart);
  Reflect.deleteProperty(window, "__PAPOTE_LAUNCH__");
}
takeLaunchSeam();

/** The reason (a plain string, as the app's own errors) when the seam has no such command. */
// eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors -- a string, like the app's own errors, so one handler words both
const missing = (): Promise<never> => Promise.reject(lnt("app.noSeam"));

/**
 * The app's `remote_backend_set` through the seam, which alone holds the launch key it needs. Rejects
 * with a string: the app's error, or one saying this app is too old to have the command.
 */
export function seamRemoteSet(address: string, accessKey?: string | null): Promise<unknown> {
  return seamSet ? seamSet(address, accessKey ?? null) : missing();
}

/** The app's `remote_backend_clear` through the seam; rejects like {@link seamRemoteSet}. */
export function seamRemoteClear(): Promise<unknown> {
  return seamClear ? seamClear() : missing();
}

/** The app's `remote_backend_restart` through the seam; rejects like {@link seamRemoteSet}. */
export function seamRemoteRestart(): Promise<unknown> {
  return seamRestart ? seamRestart() : missing();
}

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

/**
 * Asks the app, and turns a remote backend's refusal object into a `LaunchRefused`; any other
 * rejection (the sidecar's plain string) passes as it is. `retry` is the person's "Retry now": the
 * app then asks the server again after a refused key.
 */
async function askApp(app: LaunchSeam, retry: boolean): Promise<unknown> {
  try {
    return await (retry ? app(true) : app());
  } catch (error: unknown) {
    // The sidecar's plain-string error passes as it is: launchFailureText words it.
    throw parseLaunchRefusal(error) ?? error;
  }
}

/**
 * Asks for the address and token; called again on each reconnect, as the sidecar may restart.
 * Rejects with `LaunchRefused` when the app says why a remote backend gave no session.
 */
export async function getLaunch(retry = false): Promise<Launch> {
  if (fromApp) return remember(parseLaunch(await askApp(fromApp, retry)));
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
