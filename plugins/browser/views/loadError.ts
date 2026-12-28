// A page that did not load, without the view runtime (tested in test/loadError.test.ts): the
// engine's code (`net::ERR_…`) a tab's `loadError` or a refused `page.open` carries, the words
// that code gets (strings.ts), and what the window draws in place of the page.

import type { TabState } from "./model.ts";
import type { Key } from "./strings.ts";
import { securityOf, type Tab } from "./tabsModel.ts";

/** The engine's code a failure's words end with ("could not open …: net::ERR_UNSAFE_PORT"), or `null`. */
export function netCode(message: string): string | null {
  return /\bnet::ERR_[A-Z0-9_]+$/.exec(message.trim())?.[0] ?? null;
}

/** The words for a code: the common ones in plain words, one general text for the rest. */
export function loadWords(code: string): Key {
  const name = code.replace(/^net::ERR_/, "");
  if (name === "CONNECTION_REFUSED") return "errRefused";
  if (name === "NAME_NOT_RESOLVED") return "errNoSite";
  if (name === "TIMED_OUT" || name === "CONNECTION_TIMED_OUT") return "errTimeout";
  if (name === "INTERNET_DISCONNECTED") return "errOffline";
  if (name.startsWith("CERT_")) return "errCertificate";
  if (name === "UNSAFE_PORT") return "errPort";
  return "errOther";
}

/**
 * `page.open` failed for `url`: with an engine's code the address did not load (the error page),
 * else the failure is a notice. `over`: the tab's error page when the open began (`errorPageOf`).
 */
export function openFailed(s: TabState, url: string, message: string, over: string | null = null): TabState {
  const code = netCode(message);
  return code === null ? { ...s, busy: false, error: message } : { ...s, busy: false, error: null, refused: { url, code, over } };
}

/** The engine's error page a tab shows, as a key that changes when another one commits; `null` for any other page. */
export function errorPageOf(tab: Tab | undefined): string | null {
  return tab === undefined || tab.loadError === null ? null : `${tab.loadError} ${tab.url}`;
}

/**
 * Whether a refusal no longer stands: the tab's error page changed since the open began (the
 * engine committed its own error page for it, or a page replaced the one it stood over).
 */
export function refusalStale(tab: Tab | undefined, s: TabState): boolean {
  return s.refused !== null && errorPageOf(tab) !== s.refused.over;
}

/** A load to draw as failed: its address, the engine's code, and what Retry does (reload the tab, or open the address again). */
export interface LoadProblem {
  url: string;
  code: string;
  retry: "reload" | "open";
}

/**
 * What the shown tab failed to load, if anything, newest first: an address refused before the page
 * moved, even over an older error page of the engine's; else the engine's error page the tab shows
 * (`loadError`, which goes away by itself when the page loads).
 */
export function loadProblem(tab: Tab | undefined, s: TabState): LoadProblem | null {
  if (s.refused !== null && !refusalStale(tab, s)) return { url: s.refused.url, code: s.refused.code, retry: "open" };
  if (tab !== undefined && tab.loadError !== null) {
    // The engine's error page may have no address of its own: then the one asked for stands.
    const url = securityOf(tab.url) === "none" ? s.refused?.url ?? s.address : tab.url;
    return { url, code: tab.loadError, retry: "reload" };
  }
  return null;
}

/** Whether the toolbar may drive the tab: its page streams, or the engine's error page stands in its place (Back and Reload still work there). */
export function drivable(tab: Tab | undefined, s: TabState): boolean {
  return s.live || (tab !== undefined && tab.loadError !== null);
}
