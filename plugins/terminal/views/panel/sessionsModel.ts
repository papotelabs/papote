// What the Dashboard panel Terminals (`terminal.sessions`) shows of the workspace's sessions: the
// core's listing (`list_sessions`) and the tabs the layout keeps (`layout`), put in the Terminal
// tab's strip order (`settle`), a tab whose session the core lost counted as ended by a Papote
// restart (`restoredOf`), as the tab itself counts it. Each row's words, icon and the address it
// opens. Never any output: the listing has none. Pure, so it is tested without a shell.

import { workspaceLink, type StatusState } from "@papote/plugin/view";
import { iconOf, type Profile, type Session } from "../model.ts";
import { settle } from "../order.ts";
import { restoredOf, type LayoutTab } from "../restore.ts";
import type { Strings } from "../strings.ts";

/** The rows shown at most; the rest are counted ("and 3 more") and the Terminal tab has them. */
export const SHOWN = 8;

/** One row of the panel. */
export interface PanelRow {
  /** The session's id: the row's key. */
  id: string;
  name: string;
  /** Its profile's icon (a Lucide name). */
  icon: string;
  /** `PowerShell 7 · opened by you`. */
  detail: string;
  /** Its state on the shared vocabulary, and the words of its badge. */
  state: StatusState;
  stateText: string;
  /** A running session: a program runs in front of its shell, or not; `null` for an ended one or when the core cannot tell (the row then says neither). */
  busy: boolean | null;
  /** When it last printed, in ms since the epoch, to the second; `null` when it never did or the core lost it. */
  printedAt: number | null;
  /** The Terminal tab, selected on it. */
  href: string;
}

/** The panel's list: the rows shown and how many more there are. */
export interface PanelList {
  rows: PanelRow[];
  more: number;
}

/** The columns the Dashboard gave the panel (1 to 4), read as untrusted: anything else is 2. */
export function columnsOf(context: Record<string, unknown>): number {
  const c = context.columns;
  return typeof c === "number" && Number.isInteger(c) && c >= 1 && c <= 4 ? c : 2;
}

/** Whether rows leave out when they last printed: a one-column panel in a compact box. */
export function narrow(columns: number, size: string): boolean {
  return columns === 1 && size === "compact";
}

/**
 * The sessions in the strip's order: the layout's tabs first, as placed, then the person's new
 * ones, then the agents' unplaced ones. A tab of `tabs` the core no longer lists is an ended one
 * (a Papote restart); `tabs` `null` (the layout could not be read) leaves the core's order.
 */
export function panelSessions(listed: readonly Session[], tabs: readonly LayoutTab[] | null): Session[] {
  if (tabs === null) return settle(listed, []).sessions;
  return settle([...listed, ...restoredOf(tabs, listed)], tabs.map((t) => t.session)).sessions;
}

/** The profiles named by `sessions` that `profiles` does not hold: a reason to list the shells again. */
export function unknownProfiles(sessions: readonly Session[], profiles: readonly Profile[]): string[] {
  const known = new Set(profiles.map((p) => p.id));
  return [...new Set(sessions.map((s) => s.profile).filter((p) => p !== "" && !known.has(p)))];
}

/** A row's state: running, ended with its code, or ended when Papote restarted. */
function stateOf(s: Session, w: Strings): { state: StatusState; stateText: string } {
  if (s.restored) return { state: "stopped", stateText: w.t("panel.endedOnRestart") };
  if (s.state === "running") return { state: "running", stateText: w.t("panel.running") };
  if (s.exitCode === null) return { state: "stopped", stateText: w.t("panel.ended") };
  // The code as written: an exit code is an identifier, not a quantity to group by thousands.
  return { state: s.exitCode === 0 ? "succeeded" : "failed", stateText: w.t("panel.exited", { code: String(s.exitCode) }) };
}

/** Who opened it: the person, or the conversation's title (an agent's without one: "an agent"). */
function ownerOf(s: Session, w: Strings): string {
  if (!s.agent) return w.t("panel.byYou");
  return s.title ?? w.t("panel.byAgent");
}

/** One row of `s`, `now` the moment the listing was read. */
export function panelRow(s: Session, profiles: readonly Profile[], w: Strings, now: number): PanelRow {
  const profile = profiles.find((p) => p.id === s.profile);
  const shell = profile?.name ?? (s.profile || w.t("title"));
  const running = s.state === "running" && !s.restored;
  const printed = !s.restored && s.lastOutputAgoS !== undefined ? Math.floor(now / 1000 - s.lastOutputAgoS) * 1000 : null;
  return {
    id: s.id,
    name: s.name ?? profile?.name ?? (s.profile || s.id),
    icon: iconOf(s, profiles),
    detail: w.t("panel.detail", { shell, owner: ownerOf(s, w) }),
    ...stateOf(s, w),
    busy: running ? s.busy : null,
    printedAt: printed,
    href: workspaceLink(["terminal"], { session: s.id }),
  };
}

/** The rows of `sessions` (already in the strip's order), at most {@link SHOWN}, and how many more. */
export function panelList(sessions: readonly Session[], profiles: readonly Profile[], w: Strings, now: number): PanelList {
  return {
    rows: sessions.slice(0, SHOWN).map((s) => panelRow(s, profiles, w, now)),
    more: Math.max(sessions.length - SHOWN, 0),
  };
}
