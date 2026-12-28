// Links that leave Papote (a plugin's homepage, repository, support, publisher, Markdown links):
// the one path that opens them. In the desktop app the webview cannot open a new window, so the
// system browser opens them through `tauri-plugin-opener` (its capability allows `https://*` and
// `http://*`); in a browser the `<a target="_blank" rel="noopener noreferrer">` does it.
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

/** How a link was (or was not) opened, for tests and callers that care. */
export type OpenResult = "refused" | "tauri" | "browser" | "failed";

/** `http`: an `http:` address opens too, for the links that allow it; `https:` only without it. */
export interface ExternalOptions {
  http?: boolean;
}

/** `url` as an address that may open under `options`, or null. */
function checked(url: string, options: ExternalOptions): string | null {
  return options.http === true ? safeWebUrl(url) : safeHttpsUrl(url);
}

/** The owner of the toast below. */
const LOCAL_LINK = {};

/**
 * Whether `href` is refused because the server is another machine and the link points at this
 * computer or its network (state/localLinks.ts): it says so in a toast, and nothing opens.
 */
function refusedAsLocal(href: string): boolean {
  if (!serverIsRemote() || !pointsAtThisComputer(href)) return false;
  toasts.pushApp(LOCAL_LINK, "local-link", { title: xt("local.title"), detail: xt("local.detail"), tone: "warning" }, null);
  return true;
}

/**
 * Opens `url` outside Papote. Refuses anything but a well-formed `https:` address without user
 * info (`http:` too with `options.http`). In Tauri, the opener plugin, loaded only then (a browser
 * build never runs it); in a browser, a new window with no opener and no referrer.
 */
export async function openExternal(url: string, options: ExternalOptions = {}): Promise<OpenResult> {
  const href = checked(url, options);
  if (href === null || refusedAsLocal(href)) return "refused";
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

/**
 * The click handler of an external `<a href target="_blank" rel="noopener noreferrer">`. In a
 * browser it lets the link act (modified clicks included); in Tauri, where the webview would do
 * nothing, it stops the default and opens the address through `openExternal`, for every left or
 * middle click, modified or not. Bind it to both `onClick` and `onAuxClick`. A link whose address
 * fails the check (an `http:` one without `options.http`) opens nothing anywhere.
 */
export function onExternalClick(event: MouseEvent, url: string, options: ExternalOptions = {}): void {
  // Left (`click`) and middle (`auxclick`); the right button's menu stays the browser's.
  if (event.button !== 0 && event.button !== 1) return;
  const href = checked(url, options);
  if (href === null || refusedAsLocal(href)) {
    event.preventDefault();
    return;
  }
  if (!isTauri()) return;
  event.preventDefault();
  void openExternal(url, options);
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
