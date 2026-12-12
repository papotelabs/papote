// Where the sidecar listens and the per-launch token, the one seam between the shell and
// whatever started it.
//
// - In Tauri: the app starts papote-server, writes the token to its stdin, reads the ready
//   line, and hands `{ port, token }` to the page. The hook is `window.__PAPOTE_LAUNCH__`, a
//   function the app provides, a Tauri command behind it.
// - In `pnpm dev`: scripts/papote-dev.mjs starts the sidecar and Vite serves the values as a virtual
//   module. The import sits under `import.meta.env.DEV`, so a production build drops it.
//
// The token is kept only in the object this returns, read by the connection when it opens the
// socket; it is never logged, stored or put in a URL.
//
// The app's hook is taken off `window` when this module is evaluated (guard.ts imports it before
// the rest of the shell), and kept here only: plugin code that runs later in the window (a power
// plugin's page view) finds no seam to ask for the token. A reload evaluates this again first.

/**
 * The host the shell reaches its server on. Always this machine today: the Tauri app's sidecar,
 * or the one `pnpm dev` starts. Read by the connection and by what tells a local server from a
 * remote one (state/noProvider.ts `serverPlace`), so a remote address changes both at once.
 */
export const SERVER_HOST = "127.0.0.1";

export interface Launch {
  /** The sidecar's port on SERVER_HOST. */
  port: number;
  /** The per-launch token, 32 to 128 lowercase hex characters. */
  token: string;
}

declare global {
  interface Window {
    /** Provided by the Tauri app: the running sidecar's port and token. */
    __PAPOTE_LAUNCH__?: () => Promise<Launch>;
  }
}

/** Why the shell cannot reach a backend at all. */
export class LaunchUnavailable extends Error {
  override name = "LaunchUnavailable";
}

function isLaunch(value: unknown): value is Launch {
  if (typeof value !== "object" || value === null) return false;
  const v = value as Record<string, unknown>;
  return (
    typeof v.port === "number" &&
    Number.isInteger(v.port) &&
    v.port > 0 &&
    v.port <= 65535 &&
    typeof v.token === "string" &&
    /^[0-9a-f]{32,128}$/.test(v.token)
  );
}

/** The app's hook, taken off `window` at boot; null where the app gave none (a browser, `pnpm dev`). */
let fromApp: (() => Promise<Launch>) | null = null;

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

/** Asks for the port and token; called again on each reconnect, as the sidecar may restart. */
export async function getLaunch(): Promise<Launch> {
  if (fromApp) {
    const launch = await fromApp();
    if (!isLaunch(launch)) throw new LaunchUnavailable("The app gave no valid port and token.");
    return launch;
  }
  if (import.meta.env.DEV) {
    const dev = (await import("virtual:papote-dev-launch")).default;
    if (isLaunch(dev)) return dev;
    throw new LaunchUnavailable(
      "No backend: start the shell with `pnpm dev`, which starts papote-server first.",
    );
  }
  throw new LaunchUnavailable("No backend: the shell runs inside the Papote app.");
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
  if (typeof text !== "string") return "The backend's address could not be read.";
  // eslint-disable-next-line no-control-regex
  let clean = text.replace(/[\s\u0000-\u0008\u000e-\u001f\u007f]+/g, " ").trim();
  if (clean === "") return "The backend's address could not be read.";
  if (clean.length > MAX_REASON) {
    // Never half of a character written as two UTF-16 units (an emoji): it would draw as U+FFFD.
    let cut = clean.slice(0, MAX_REASON - 1);
    if (/[\uD800-\uDBFF]$/.test(cut)) cut = cut.slice(0, -1);
    clean = `${cut.trimEnd()}\u2026`;
  }
  return /[.!?\u2026]$/.test(clean) ? clean : `${clean}.`;
}
