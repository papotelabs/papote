// What the URL check panel says of a check that failed (urlcheck.ts): one message in plain words,
// never the address the panel already shows above it, and the core's own words behind Details. The
// engine's codes are read as the tab's error page reads them (../netError.ts); the words differ,
// since the tab names the host and the panel does not.

import { netCode, netKind, type NetKind } from "../netError.ts";
import type { Failure } from "./urlModel.ts";
import type { Key } from "./urlWords.ts";

/** The message: its key, the values it takes, and the original words for Details (none to add). */
export interface Said {
  key: Key;
  values: Record<string, string>;
  details: string | null;
}

const BY_KIND: Readonly<Record<NetKind, Key>> = {
  refused: "downRefused",
  noSite: "downNoSite",
  timeout: "downTimeout",
  offline: "downOffline",
  certificate: "downCertificate",
  port: "downPort",
  blocked: "downBlocked",
  other: "downUnreachable",
};

/** The core's timeouts: no answer at all, or a page that did not finish loading. */
const TIMED_OUT = /\bdid not (?:answer|finish loading) within\b/;
/** A redirect to a host the origin rules refuse: "the origin rules blocked <url>: <why>". */
const BLOCKED = /\bthe origin rules blocked (\S+?):? /;

/** The host of an address, or `null` when it is not one. */
function hostOf(url: string): string | null {
  try {
    return new URL(url).host || null;
  } catch {
    return null;
  }
}

/** What to say of `why` (not a host refused nor "busy": those the panel draws or hides itself). */
export function said(why: Failure): Said {
  const details = why.message.trim() === "" ? null : why.message;
  if (why.kind === "unreadable") return { key: "badAnswer", values: {}, details: null };
  if (why.kind === "timeout" || TIMED_OUT.test(why.message)) return { key: "downTimeout", values: {}, details };
  const blocked = BLOCKED.exec(why.message)?.[1];
  if (blocked !== undefined) {
    const host = hostOf(blocked);
    return host === null ? { key: "downBlocked", values: {}, details } : { key: "downLeads", values: { host }, details };
  }
  const code = netCode(why.message);
  return { key: code === null ? "downOther" : BY_KIND[netKind(code)], values: {}, details };
}
