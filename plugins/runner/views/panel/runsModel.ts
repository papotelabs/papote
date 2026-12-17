// What the Dashboard panel Runs (`runner.runs`; wiki: Runner plugin › The Dashboard panel) shows
// of the backend's `runs` answer: the core's runs as the plugin last read them and the stored
// history's together, so
// no log is read. The live runs first, newest first, then the last runs that ended, newest first;
// each row's words and the address it opens in the Runner tab. Pure, so it is tested without a shell.

import { workspaceLink, type StatusState } from "@papote/plugin/view";
import { isLive, worktreeLabel, type Run } from "../model.ts";
import type { Strings } from "../strings.ts";

/** The ended runs shown at most, after every live one: the panel is a glance, History has the rest. */
export const ENDED_SHOWN = 12;

/** The columns the Dashboard gave the panel (1 to 4), read as untrusted: anything else is 1. */
export function columnsOf(context: Record<string, unknown>): number {
  const c = context.columns;
  return typeof c === "number" && Number.isInteger(c) && c >= 1 && c <= 4 ? c : 1;
}

/**
 * Whether the rows are brief, their duration left out and their badge holding the state and
 * time alone: in a one-column panel in a compact box only. A dashboard panel is compact below
 * 48rem, so most are; two columns hold the whole row well.
 */
export function narrow(columns: number, size: string): boolean {
  return columns === 1 && size === "compact";
}

/** One row of the panel. */
export interface PanelRow {
  /** The run's id: the row's key. */
  id: string;
  script: string;
  /** A run in an agent's worktree: its folder's last name, which the row shows beside the script's. */
  worktree: string | null;
  /** Its state on the shared vocabulary: the badge's tone and icon. */
  state: StatusState;
  /** `running · started by you`, `failed 09:50 · exit code 2`. */
  text: string;
  /** When a live run started, for a `ui-time` that counts how long it has run; `null` for an ended one. */
  startedAt: number | null;
  /** How long an ended run took; empty for a live one. */
  duration: string;
  /** The run in the Runner tab. */
  href: string;
}

/** A run as the `runs` answer gives it: a history's run says it ended when Papote restarted. */
export type PanelRun = Run & { endedOnRestart?: boolean };

/** The runs the panel lists, live first then ended, each newest first; one row per id. */
export function panelRuns<R extends Run>(runs: readonly R[]): R[] {
  const seen = new Set<string>();
  const unique = runs.filter((r) => !seen.has(r.id) && seen.add(r.id));
  const newest = (a: Run, b: Run) => b.startedAt - a.startedAt;
  const live = unique.filter((r) => isLive(r)).sort(newest);
  const ended = unique
    .filter((r) => !isLive(r))
    .sort((a, b) => (b.endedAt ?? b.startedAt) - (a.endedAt ?? a.startedAt))
    .slice(0, ENDED_SHOWN);
  return [...live, ...ended];
}

/** Who started a live run, as its row says it. */
function startedBy(r: Run, w: Strings): string {
  if (r.owner !== "agent") return w.t("panel.byYou");
  return r.title ? w.t("hist.byAgentTitled", { title: r.title }) : w.t("hist.byAgent");
}

/**
 * A row's words: a live run's state and who started it, an ended run's state, time and code.
 * `brief` (a one-column panel): the state and the time alone, which a badge there holds whole.
 */
export function rowText(r: PanelRun, w: Strings, now: number, brief = false): string {
  const state = w.t(`state.${r.state}`);
  if (isLive(r)) return brief ? state : w.t("panel.live", { state, by: startedBy(r, w) });
  const when = w.when(r.endedAt ?? r.startedAt, now);
  if (brief) return w.t("row.ended", { state, when });
  if (r.endedOnRestart === true) return w.t("panel.endedOnRestart", { when });
  if (r.stoppedBy === "worktree-end") return w.t("panel.stoppedByWorktreeEnd", { when });
  if (r.exitCode !== null && r.state === "failed") return w.t("panel.endedCode", { state, when, code: r.exitCode });
  return w.t("row.ended", { state, when });
}

/** How long an ended run took; a live run's length is a `ui-time` the shell keeps counting, so none here. */
export function rowDuration(r: Run, w: Strings): string {
  return isLive(r) ? "" : w.duration((r.endedAt ?? r.startedAt) - r.startedAt);
}

/** The Runner tab on `r`: its script selected, the run open (in Run when live, else in History). */
export function runHref(r: Run): string {
  return workspaceLink(["runner"], { script: r.script, run: r.id });
}

/** The rows of the runs of the `runs` answer, read by `asHistory` so a run keeps `endedOnRestart`. */
export function panelRows(runs: readonly PanelRun[], w: Strings, now: number, brief = false): PanelRow[] {
  return panelRuns(runs).map((r) => ({
    id: r.id,
    script: r.script,
    worktree: r.worktree === null ? null : worktreeLabel(r.worktree),
    state: r.state,
    text: rowText(r, w, now, brief),
    startedAt: isLive(r) ? r.startedAt : null,
    duration: rowDuration(r, w),
    href: runHref(r),
  }));
}
