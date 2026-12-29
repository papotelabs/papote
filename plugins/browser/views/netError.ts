// A load that failed, as the engine says it: the code a failure's words end with (`net::ERR_…`)
// and the kind of failure it is. Shared by the tab's error page (loadError.ts, newTabPage.ts) and
// the URL check panel (panel/checkFailure.ts), each saying the kind in its own words. Also the way
// to the setting that allows a host, which both offer.

import { settingsRoute, workspaceLink } from "@papote/plugin/view";

/** The kinds of failed load said in plain words; `other` for the rest. */
export type NetKind = "refused" | "noSite" | "timeout" | "offline" | "certificate" | "port" | "blocked" | "other";

/** The engine's code a failure's words end with ("could not open …: net::ERR_UNSAFE_PORT"), or `null`. */
export function netCode(message: string): string | null {
  return /\bnet::ERR_[A-Z0-9_]+$/.exec(message.trim())?.[0] ?? null;
}

const KINDS: Readonly<Record<string, NetKind>> = {
  CONNECTION_REFUSED: "refused",
  NAME_NOT_RESOLVED: "noSite",
  TIMED_OUT: "timeout",
  CONNECTION_TIMED_OUT: "timeout",
  INTERNET_DISCONNECTED: "offline",
  UNSAFE_PORT: "port",
  // Papote's origin rules refused the request: a host an agent's page may not open.
  BLOCKED_BY_CLIENT: "blocked",
};

/** The kind of a code: the common ones by name, every certificate error as one, `other` for the rest. */
export function netKind(code: string): NetKind {
  const name = code.replace(/^net::ERR_/, "");
  if (name.startsWith("CERT_")) return "certificate";
  return Object.hasOwn(KINDS, name) ? (KINDS[name] ?? "other") : "other";
}

/** The Browser plugin's settings, at "Other hosts agents may open" when the shell knows the setting's place. */
export function allowedHostsHref(): string {
  return settingsRoute("allowedHosts") ?? workspaceLink(["settings", "plugins", "plugin", "browser"]);
}
