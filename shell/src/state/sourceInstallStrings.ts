// The words of installing a plugin from a saved source and of the install confirmation both installs
// share (wiki: Updates and distribution › Installing from a source; row 203 D6 and D14; mockups
// marketplace-install-source and marketplace-install-file), by key, in one place (the shell has no
// i18n layer yet: wiki, UI component guidelines). Sources', plugins' and workspaces' names,
// versions and fingerprints are shown as they are.

import type { InstallOrigin } from "@bindings/InstallOrigin";
import type { InstallRefusalData } from "@bindings/InstallRefusalData";
import { fill } from "./catalog";
import { refusalText } from "./installStrings";

const EN = {
  // The page
  "page.crumb": "Install {name} from {source}",
  "page.loading": "Loading the plugin…",
  "page.unknown": "{source} does not list “{plugin}” now.",
  "page.back": "‹ Back to Marketplace",
  "page.sources": "Sources in Advanced",
  // Downloading
  "dl.button": "Downloading…",
  "dl.line": "Downloading {name} {version} from {source}…",
  "dl.lineAny": "Downloading {name} from {source}…",
  "dl.checked": "checked as it arrives.",
  "dl.note": "What it adds and the permissions it asks for are read from the package itself once it is here, not from the card.",
  // Refused
  "err.unknownSource": "There is no saved source “{source}”: it may have been removed.",
  "err.failed": "{name} could not be downloaded: {message}",
  "err.expired": "The package downloaded has expired: it is kept for 10 minutes. Download it again to install it.",
  "err.unreachable": "{name} cannot be downloaded: {source} is unreachable.",
  "err.unreachableSince": "{name} cannot be downloaded: {source} is unreachable since {time}.",
  "err.sourceExpired": "{name} cannot be downloaded: the listing of {source} has expired.",
  "err.untrusted": "{name} cannot be downloaded: {source} could not be verified.",
  "err.nothing": "Nothing was installed.",
  "err.sourceProblem": "Plugins already installed from it keep running; installs and updates from it wait until it answers again.",
  "err.retry": "Try again",
  // The header, once read
  "from.line": "From {source}",
  "from.checked": "· package downloaded; its size and SHA-256 match the signed metadata",
  "from.switch": "· installed now from a file: installing this switches it to {source}, which then updates it",
  "state.notInstalled": "Not installed",
  "state.installed": "{version} installed",
  "state.fromFile": "{version} installed from a file",
  "facts.published": "published {date}",
  // Details
  "det.source": "Source",
  "det.rank": "{rank} of your sources",
  "det.newest": "· the newest that fits this Papote",
  "det.signature": "Signature",
  "det.key": "{source}'s key · {fingerprint}",
  "det.grants": "grants",
  "det.noBadge": "grants no badge",
  "det.updates": "Updates",
  "det.updatesFrom": "From {source} only",
  "det.alsoIn": "Also in",
  "det.permissionsFrom": "· from the package's plugin.json",
  "det.legend": "Everything on this page but the source's rows comes from the package's plugin.json.",
  // "Install from <source>…" (row 202 D4, row 203 priority)
  "link.installFrom": "Install from {source}…",
  "link.installFromLabel": "Install {name} from {source}",
  "note.availableFrom": "Also available from {source} {version}.",
  "note.availableFromRest": "It never replaces this copy on its own, and is not listed in the updates.",
  "note.switches": "switches it, with its confirmation and Undo.",
  // The confirmation
  "confirm.signed": "Signed by {source}'s key ({fingerprint})",
  "confirm.badge": "Papote installs it with the {badge} badge; it updates from {source} only.",
  "confirm.noBadge": "Papote installs it from {source}, which grants no badge; it updates from {source} only.",
  "confirm.switch": "It is installed now from a file: from now on it updates from {source} only.",
  "confirm.asks": "Adding it to {workspace} asks for: {list}.",
  "confirm.asksNothing": "Adding it to {workspace} asks for nothing: it reads no file, runs no program and reaches no address.",
  "confirm.addNote": "Install alone adds it to no workspace. Install and add asks nothing more when {workspace}'s add needs only what is listed here; otherwise the Add dialog opens.",
  "confirm.install": "Install",
  "confirm.installAndAdd": "Install and add to {workspace}",
  "confirm.cancel": "Cancel",
  // The toast
  "toast.added": "{name} {version} is installed and added to {workspace}.",
  "toast.installedAsk": "{name} {version} is installed.",
  "toast.openPage": "Open its page",
  "toast.addFailed": "{name} {version} is installed, but adding it to {workspace} failed: {message}",
} as const;

export type SourceInstallKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function sx(key: SourceInstallKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}

/**
 * The text of `key` cut around its `{slot}` placeholder, the other placeholders filled: what goes
 * before and after an element the view draws there (a badge, a fingerprint, a list).
 */
export function sxAround(key: SourceInstallKey, slot: string, values: Record<string, string | number> = {}): [string, string] {
  const [before = "", after = ""] = EN[key].split(`{${slot}}`);
  return [fill(before, values), fill(after, values)];
}

/** A fingerprint as the confirmation shortens it: its first and last four hex digits, "4f9a…c21e". */
export function shortFingerprint(fingerprint: string): string {
  const hex = fingerprint.replace(/[^0-9a-f]/gi, "");
  return hex.length <= 8 ? fingerprint : `${hex.slice(0, 4)}…${hex.slice(-4)}`;
}

/** A fingerprint as the Details row shows it: its first three groups and its last, "4f9a 33c1 d7e0 … c21e". */
export function elidedFingerprint(fingerprint: string): string {
  const groups = fingerprint.trim().split(/\s+/);
  return groups.length <= 5 ? fingerprint : `${groups.slice(0, 3).join(" ")} … ${groups.at(-1) ?? ""}`;
}

/** A 1-based position as the Details row says it: "1st", "2nd", "3rd", "4th", "11th". */
export function ordinal(n: number): string {
  const tens = n % 100;
  if (tens >= 11 && tens <= 13) return `${String(n)}th`;
  switch (n % 10) {
    case 1: return `${String(n)}st`;
    case 2: return `${String(n)}nd`;
    case 3: return `${String(n)}rd`;
    default: return `${String(n)}th`;
  }
}

/** The installed version a source plan replaces, as the header's state line says it. */
export function replacedLine(replaces: string | null, origin: InstallOrigin | null): string {
  if (replaces === null) return sx("state.notInstalled");
  return origin?.kind === "file" ? sx("state.fromFile", { version: replaces }) : sx("state.installed", { version: replaces });
}

/** A refusal as the source's install view says it: a short heading, and the server's own words under it. */
export interface RefusalWords {
  title: string;
  detail: string | null;
}

/**
 * How the view says `refusal` of `name`: a problem of the source in a short sentence (since when it
 * has been unreachable, when known), its technical message apart; anything else as the install's
 * own sentence.
 */
export function sourceRefusalWords(
  refusal: InstallRefusalData,
  name: string,
  sourceName: (id: string) => string,
  since: string | null,
): RefusalWords {
  switch (refusal.reason) {
    case "source-unreachable": {
      const source = sourceName(refusal.source);
      const title = since === null ? sx("err.unreachable", { name, source }) : sx("err.unreachableSince", { name, source, time: since });
      return { title, detail: refusal.message };
    }
    case "source-expired":
      return { title: sx("err.sourceExpired", { name, source: sourceName(refusal.source) }), detail: refusal.message };
    case "source-untrusted":
      return { title: sx("err.untrusted", { name, source: sourceName(refusal.source) }), detail: refusal.message };
    case "plan-expired":
      return { title: sx("err.expired"), detail: null };
    default:
      return { title: refusalText(refusal, { picked: null, nameOf: () => name, workspaceName: (s) => s, sourceName }), detail: null };
  }
}
