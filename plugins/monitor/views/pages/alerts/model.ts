// The pages' alert arithmetic, pure so it is tested in Node: which processes are over an alert,
// the alert a `pid:` filter came from, the events newest first with how long each held, and the
// days left before the disk alert at the pace Papote's storage grows.

import { alertOf, type ActiveAlert, type AlertEvent, type AlertId, type Alerts, type DiskMeasured } from "../../shared/answers.ts";
import { parseFilter } from "../processes/model.ts";

/** The active alerts naming `pid` as their culprit, in the backend's order. */
export function alertsOn(alerts: Alerts | null, pid: number): ActiveAlert[] {
  return (alerts?.active ?? []).filter((a) => a.culprit?.pid === pid);
}

/** The alert a Processes filter came from: `pid:<n>` naming exactly an active alert's culprit. */
export function alertOfFilter(alerts: Alerts | null, filter: string): ActiveAlert | null {
  const f = parseFilter(filter);
  const pid = f.kind === "pid" && f.pids.length === 1 ? f.pids[0] : undefined;
  return pid !== undefined ? alertsOn(alerts, pid)[0] ?? null : null;
}

/** An event to list: what happened, and for a clearing how long the alert held, when its start is in the list. */
export interface EventRow extends AlertEvent {
  /** Seconds from its start to this clearing; null for a start or a clearing whose start is older. */
  held: number | null;
}

/** The events newest first, each clearing with how long it held. */
export function eventRows(events: readonly AlertEvent[]): EventRow[] {
  const started = new Map<AlertId, number>();
  const rows: EventRow[] = [];
  for (const e of [...events].sort((a, b) => a.at - b.at)) {
    if (e.state === "started") {
      started.set(e.id, e.at);
      rows.push({ ...e, held: null });
    } else {
      const from = started.get(e.id);
      started.delete(e.id);
      rows.push({ ...e, held: from !== undefined ? e.at - from : null });
    }
  }
  return rows.reverse();
}

/** The shortest span of kept measurements an estimate is made from: less is noise. */
export const MIN_ESTIMATE_SPAN = 3600;

/** The disk estimate: how fast Papote's storage grows, and the days until free space reaches the bar. */
export type DiskEstimate =
  | { kind: "days"; perDay: number; days: number }
  | { kind: "notGrowing"; perDay: number }
  | { kind: "none" };

/**
 * The days until the disk alert at the pace Papote grew over the measurements kept: the data
 * folder's change plus the workspaces' (worktrees, mockups) since `changeSince`, a day at most,
 * as a rate per day; the room left is the free space above the bar. None when the alert is off
 * or already holds, the drive is not known, or the span kept is under an hour.
 */
export function diskEstimate(d: DiskMeasured, alerts: Alerts | null): DiskEstimate {
  const s = alerts?.settings.disk;
  if (!s?.on || !d.volume || alertOf(alerts, "disk") || d.changeSince === null || d.dataFolder.change === null) return { kind: "none" };
  const span = d.measuredAt - d.changeSince;
  if (span < MIN_ESTIMATE_SPAN) return { kind: "none" };
  const outside = d.categories.filter((c) => !c.inDataFolder).reduce((sum, c) => sum + (c.change ?? 0), 0);
  const perDay = ((d.dataFolder.change + outside) / span) * 86400;
  const room = d.volume.free - s.bytes;
  if (room <= 0) return { kind: "none" };
  if (perDay <= 0) return { kind: "notGrowing", perDay };
  return { kind: "days", perDay, days: room / perDay };
}
