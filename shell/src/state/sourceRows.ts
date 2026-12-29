// What a row of Settings › Marketplace › Advanced › Sources says, from its SourceView (wiki:
// Updates and distribution › Fetching, states and what the person sees), and where Move sends it.
// Pure, so the rules are tested without a page.

import type { PluginUpdateSettings } from "@bindings/PluginUpdateSettings";
import type { SourceView } from "@bindings/SourceView";
import { formatTime } from "./format";
import { sx, sxCount } from "./sourceStrings";
import { relativeTime } from "./updates";

/** The dot before a state line: running, failing (in the error colour) or idle. */
export type StateTone = "run" | "fail" | "stop";

export interface StateLine {
  text: string;
  tone: StateTone;
}

const DAY_MS = 24 * 60 * 60 * 1000;

function sameDay(a: number, b: number): boolean {
  const x = new Date(a);
  const y = new Date(b);
  return x.getFullYear() === y.getFullYear() && x.getMonth() === y.getMonth() && x.getDate() === y.getDate();
}

/** "09:12 today" on the same day, else "18 Nov" (with the year when it is not this one's). */
export function sinceText(ms: number, now: number): string {
  if (sameDay(ms, now)) return sx("since.today", { time: formatTime(ms) });
  return dateText(ms, now);
}

/** "18 Nov", or "18 Nov 2025" when not in `now`'s year or more than 300 days away. */
export function dateText(ms: number, now: number): string {
  const far = new Date(ms).getFullYear() !== new Date(now).getFullYear() || Math.abs(now - ms) > 300 * DAY_MS;
  return new Date(ms).toLocaleDateString(undefined, far ? { day: "numeric", month: "short", year: "numeric" } : { day: "numeric", month: "short" });
}

/** "3 min ago" style, or "never" when it was never checked. */
function agoText(lastChecked: number | null, now: number): string {
  return lastChecked === null ? sx("state.never") : relativeTime(lastChecked, now);
}

/**
 * A kind read from a folder on this computer (offline export, local folder), never fetched: its
 * address is a folder, not an https URL; it stays usable with Remote marketplace off; and its
 * `since` on an `ok` row is the date its copy was made.
 */
export function isOnThisComputer(kind: SourceView["kind"] | undefined): boolean {
  return kind === "offline-export" || kind === "local-folder";
}

/** The State line of a source that is fine: a folder says when its copy was made. */
function okLine(view: SourceView, now: number, ago: string, plugins: string | null): StateLine {
  if (isOnThisComputer(view.kind) && view.since !== null) {
    const date = dateText(view.since, now);
    return { tone: "run", text: plugins === null ? sx("state.madeOn", { date, ago }) : sx("state.madeOnCount", { date, ago, plugins }) };
  }
  return { tone: "run", text: plugins === null ? sx("state.ok", { ago }) : sx("state.okCount", { ago, plugins }) };
}

/** The row's State line and its dot. */
export function stateLine(view: SourceView, now: number): StateLine {
  const ago = agoText(view.lastChecked, now);
  const plugins = view.pluginCount === null ? null : sxCount("plugins", view.pluginCount);
  switch (view.state) {
    case "ok":
      return okLine(view, now, ago, plugins);
    case "unreachable":
      return {
        tone: "fail",
        text: view.since === null ? sx("state.unreachable", { ago }) : sx("state.unreachableSince", { since: sinceText(view.since, now), ago }),
      };
    case "expired":
      return {
        tone: "fail",
        text: view.since === null ? sx("state.expired", { ago }) : sx("state.expiredSince", { since: dateText(view.since, now), ago }),
      };
    case "untrusted":
      return { tone: "fail", text: sx("state.untrusted", { reason: view.message?.trim() || sx("state.untrustedReason"), ago }) };
    case "not-configured":
      return { tone: "stop", text: sx("state.notConfigured", { message: view.message?.trim() || "" }).trim() };
    case "off":
      return { tone: "stop", text: plugins === null ? sx("state.off") : sx("state.offCount", { plugins }) };
    case "checking":
      return { tone: "stop", text: view.lastChecked === null ? sx("state.checkingFirst") : sx("state.checking") };
  }
}

/** A source with a problem the Marketplace warns about (unreachable, expired or refused). */
export function hasProblem(view: SourceView): boolean {
  return view.state === "unreachable" || view.state === "expired" || view.state === "untrusted";
}

/** The server lists the folders the command line gave as derived local-folder rows: the shell's own row is then left out. */
export function listsCommandLineFolder(sources: readonly SourceView[]): boolean {
  return sources.some((s) => s.derived && s.kind === "local-folder");
}

/** A source the person may move: saved, not derived. */
export function movable(view: SourceView): boolean {
  return !view.derived;
}

/**
 * Where Move up or down sends source `id`: the `before` of `plugin.sourceMove` (an id, or null
 * for last), or `undefined` when it cannot move that way (an end, or a derived row in the way).
 */
export function moveTarget(sources: readonly SourceView[], id: string, direction: "up" | "down"): string | null | undefined {
  const i = sources.findIndex((s) => s.id === id);
  const self = sources[i];
  if (self === undefined || !movable(self)) return undefined;
  if (direction === "up") {
    const above = sources[i - 1];
    return above !== undefined && movable(above) ? above.id : undefined;
  }
  const below = sources[i + 1];
  if (below === undefined || !movable(below)) return undefined;
  return sources[i + 2]?.id ?? null;
}

function checksHint(updates: PluginUpdateSettings): string {
  if (updates.checkAtStart && updates.checkDaily) return sx("hint.checks.both");
  if (updates.checkAtStart) return sx("hint.checks.start");
  if (updates.checkDaily) return sx("hint.checks.daily");
  return sx("hint.checks.none");
}

/** When a listed source that is on was last read or checked (each row's "last checked"); null when none has been. */
export function lastCheckedOf(sources: readonly SourceView[]): number | null {
  let last: number | null = null;
  for (const s of sources) if (s.state !== "off" && s.lastChecked !== null && (last === null || s.lastChecked > last)) last = s.lastChecked;
  return last;
}

/** "3 saved", or "1 saved, 1 for this run only" when some rows are not saved (a folder the command line gave). */
function savedText(rows: number, unsaved: number): string {
  if (unsaved === 0) return sxCount("hint.sources", rows);
  const forRun = sxCount("hint.unsaved", unsaved);
  return rows === unsaved ? forRun : sx("hint.savedUnsaved", { saved: sxCount("hint.sources", rows - unsaved), unsaved: forRun });
}

/**
 * Advanced's summary: "sources (5 saved, 1 with a problem), update policy (Ask), checks at start
 * and daily". `extra` counts the rows the shell adds (the local folder it was started with), which
 * are not saved, as the server's derived rows are not. `withUpdates` false (plugin updates off,
 * Settings › Experimental): the sources alone.
 */
export function advancedHint(sources: readonly SourceView[] | null, updates: PluginUpdateSettings | null, extra = 0, withUpdates = true): string {
  if (sources === null || (withUpdates && updates === null)) return sx("hint.loading");
  const saved = savedText(sources.length + extra, sources.filter((s) => s.derived).length + extra);
  const problems = sources.filter(hasProblem).length;
  if (!withUpdates || updates === null) {
    return problems === 0 ? sx("hint.sourcesOnly", { sources: saved }) : sx("hint.sourcesOnlyProblems", { sources: saved, problems: sxCount("hint.problems", problems) });
  }
  const values = { sources: saved, policy: sx(`pol.${updates.policy}`), checks: checksHint(updates) };
  return problems === 0 ? sx("hint.line", values) : sx("hint.lineProblems", { ...values, problems: sxCount("hint.problems", problems) });
}
