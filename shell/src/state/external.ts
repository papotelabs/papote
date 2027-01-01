// Web links the person follows (a plugin's homepage, repository, support, publisher, Markdown
// links, a log's or terminal's address, a pill, a toast, a view's `open-external`): the one path
// that opens them. When the workspace on screen has the Browser plugin added and working, a link
// opens in its tab (state/webLinks.ts, set at boot by `routeWebLinks`); otherwise, and for a
// Ctrl/Cmd, Shift or middle click, in the system browser. In the desktop app the webview cannot
// open a new window, so the system browser opens them through `tauri-plugin-opener` (its
// capability allows `https://*` and `http://*`); in a browser the `<a target="_blank"
// rel="noopener noreferrer">` does it. A sign-in page (Connected accounts, an MCP server's OAuth)
// always opens in the system browser: `openInSystemBrowser`, never the Browser tab, whose profile
// agents share.
//
// The address is checked again here, whatever drew the link: `https:`, well formed, no user or
// password. Anything else is refused and nothing opens. `http:` passes only for a caller that
// says so (`http: true`): a link of a `ui-markdown` whose view set `httpLinks` (wiki: Automated
// notes, "Links in a note"), and a log's loopback address (log/open.ts).
//
// With a remote server (state/remoteServer.ts), a link that points at this computer or its network
// (state/localLinks.ts) is refused with a toast too: its author wrote it on another machine.

import { xt } from "./externalStrings";
import { pointsAtThisComputer } from "./localLinks";
import { serverIsRemote } from "./remoteServer";
import { notEncrypted, safeHttpsUrl, safeWebUrl } from "./storePage";
import { toasts } from "./toasts";

/**
 * Whether the page runs inside Tauri: the flag Tauri 2 sets on the window, which is what
 * `isTauri()` of `@tauri-apps/api/core` reads. Checked here so the shell needs no direct
 * dependency on `@tauri-apps/api` for one boolean.
 */
export function isTauri(): boolean {
  return (globalThis as { isTauri?: unknown }).isTauri === true;
}

/**
 * How a link was (or was not) opened, for tests and callers that care: `tab`, in the Browser tab;
 * `offered`, the tab could not be reached and a toast offers the system browser (a plain browser,
 * once the click's activation has passed).
 */
export type OpenResult = "refused" | "tauri" | "browser" | "tab" | "offered" | "failed";

/**
 * `http`: an `http:` address opens too, for the links that allow it; `https:` only without it.
 * `system`: the person asked for the system browser (a Ctrl/Cmd, Shift or middle click), so the
 * Browser tab is skipped. `fromPlugin`: the plugin whose view asked; the Browser plugin's own views
 * open the system browser, their way out of the tab.
 */
export interface ExternalOptions {
  http?: boolean;
  system?: boolean;
  fromPlugin?: string;
}

/**
 * Where web links open inside Papote (state/webLinks.ts): `now` reads, at the click, whether the
 * workspace on screen has the Browser tab, and answers the opener bound to it, or null for the
 * system browser. The opener resolves false when the tab could not be reached.
 */
export interface WebLinkRoute {
  now(fromPlugin: string | undefined): ((href: string) => Promise<boolean>) | null;
}

let webLinks: WebLinkRoute | null = null;

/** Sets where web links open inside Papote (main.tsx, through state/webLinks.ts); null: always the system browser. */
export function routeWebLinks(route: WebLinkRoute | null): void {
  webLinks = route;
}

/** `url` as an address that may open under `options`, or null. */
function checked(url: string, options: ExternalOptions): string | null {
  return options.http === true ? safeWebUrl(url) : safeHttpsUrl(url);
}

/** The owner of the toasts below. */
const LOCAL_LINK = {};
const FALLBACK = {};

/**
 * Whether `href` is refused because the server is another machine and the link points at this
 * computer or its network (state/localLinks.ts): it says so in a toast, and nothing opens.
 */
function refusedAsLocal(href: string): boolean {
  if (!serverIsRemote() || !pointsAtThisComputer(href)) return false;
  toasts.pushApp(LOCAL_LINK, "local-link", { title: xt("local.title"), detail: xt("local.detail"), tone: "warning" }, null);
  return true;
}

/** The Browser tab's opener for this click, or null: the system browser. */
function inPapote(options: ExternalOptions): ((href: string) => Promise<boolean>) | null {
  return options.system === true ? null : (webLinks?.now(options.fromPlugin) ?? null);
}

/** A checked address in the system browser: the opener plugin in Tauri, loaded only then; else a new window with no opener and no referrer. */
async function openSystem(href: string): Promise<OpenResult> {
  if (isTauri()) {
    try {
      const { openUrl } = await import("@tauri-apps/plugin-opener");
      await openUrl(href);
      return "tauri";
    } catch (err: unknown) {
      // Not the URL (checked above): the plugin or its capability. Said once, without the address.
      console.error("The link could not be opened in the system browser:", err instanceof Error ? err.message : String(err));
      return "failed";
    }
  }
  window.open(href, "_blank", "noopener,noreferrer");
  return "browser";
}

/** Whether the person's click still lets the page open a window (`navigator.userActivation`; unknown: no). */
function clickStillActive(): boolean {
  const activation = (globalThis.navigator as { userActivation?: { isActive?: unknown } } | undefined)?.userActivation;
  return activation?.isActive === true;
}

/**
 * The Browser tab could not be reached: the system browser, never a dead click. In a plain
 * browser a window opened once the click's activation has passed is lost to the popup blocker, so
 * a toast offers it then, its button a press of its own.
 */
function fallBack(href: string): Promise<OpenResult> {
  if (isTauri() || clickStillActive()) return openSystem(href);
  toasts.pushApp(FALLBACK, "fallback", { title: xt("fallback.title"), detail: href, tone: "warning", action: xt("fallback.action") }, () => {
    window.open(href, "_blank", "noopener,noreferrer");
  });
  return Promise.resolve("offered");
}

/** Opens a checked address in the Browser tab through `open`, else in the system browser. */
async function openIn(open: (href: string) => Promise<boolean>, href: string): Promise<OpenResult> {
  const reached = await open(href).catch(() => false);
  return reached ? "tab" : fallBack(href);
}

/**
 * Opens `url` the person followed: in the Browser tab when the workspace on screen has it (and
 * `options` does not rule it out), else in the system browser. Refuses anything but a well-formed
 * `https:` address without user info (`http:` too with `options.http`).
 */
export async function openExternal(url: string, options: ExternalOptions = {}): Promise<OpenResult> {
  const href = checked(url, options);
  if (href === null || refusedAsLocal(href)) return "refused";
  const open = inPapote(options);
  return open === null ? openSystem(href) : openIn(open, href);
}

/**
 * Opens `url` in the system browser, never the Browser tab: for a sign-in or OAuth page (Connected
 * accounts, an MCP server's sign-in), which must not load in a profile agents share. Checked as
 * `openExternal` checks.
 */
export async function openInSystemBrowser(url: string, options: Pick<ExternalOptions, "http"> = {}): Promise<OpenResult> {
  const href = checked(url, options);
  if (href === null || refusedAsLocal(href)) return "refused";
  return openSystem(href);
}

/** Whether a click asks for the system browser: Ctrl/Cmd, Shift, Alt or the middle button. */
export function wantsSystemBrowser(event: Pick<MouseEvent, "button" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey">): boolean {
  return event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey;
}

/**
 * The click handler of an external `<a href target="_blank" rel="noopener noreferrer">`. A plain
 * left click opens the Browser tab when the workspace on screen has it. Otherwise, in a browser it
 * lets the link act (modified and middle clicks included); in Tauri, where the webview would do
 * nothing, it stops the default and opens the address in the system browser, for every left or
 * middle click. Bind it to both `onClick` and `onAuxClick`. A link whose address fails the check
 * (an `http:` one without `options.http`) opens nothing anywhere.
 */
export function onExternalClick(event: MouseEvent, url: string, options: ExternalOptions = {}): void {
  // Left (`click`) and middle (`auxclick`); the right button's menu stays the browser's.
  if (event.button !== 0 && event.button !== 1) return;
  const href = checked(url, options);
  if (href === null || refusedAsLocal(href)) {
    event.preventDefault();
    return;
  }
  const open = wantsSystemBrowser(event) ? null : inPapote(options);
  if (open !== null) {
    event.preventDefault();
    void openIn(open, href);
    return;
  }
  if (!isTauri()) return;
  event.preventDefault();
  void openSystem(href);
}

/**
 * An external link's tooltip: always the address it opens, after the author's title when there is
 * one. WebView2 shows no status bar, so a title alone (`[Docs](https://evil.example
 * "https://papote.dev/docs")`) would hover as one address and open another. An `http:` address
 * is followed by "· not encrypted".
 */
export function externalTitle(href: string, title?: string | null): string {
  const words = title?.trim() ?? "";
  const address = notEncrypted(href) ? `${href} · ${xt("notEncrypted")}` : href;
  return words === "" || words === href ? address : `${words} · ${address}`;
}
