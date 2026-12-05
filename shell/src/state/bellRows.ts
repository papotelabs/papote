// The bell's list as the dropdown draws it (mockup generic/notifications.html): the entries a
// filter keeps (All, Unread, Needs you; a workspace), by day (Today, Yesterday, then the date,
// local time), and within a day one row per conversation, its older entries of that day folded
// under it ("+ 2 earlier from this conversation"). Pure.

import type { NotificationParams } from "@bindings/NotificationParams";

export const BELL_FILTERS = ["all", "unread", "needs-you"] as const;
export type BellFilter = (typeof BELL_FILTERS)[number];

/** The workspace filter: every entry, those outside any workspace, or one workspace's slug. */
export const ALL_WORKSPACES = "*";
export const NO_WORKSPACE = "";

export interface BellRow {
  entry: NotificationParams;
  /** Older entries of the same conversation, the same day, newest first. */
  earlier: NotificationParams[];
}

export interface BellGroup {
  /** The local day, `YYYY-MM-DD`. */
  key: string;
  /** "today", "yesterday", or the date in the locale's words. */
  day: string;
  rows: BellRow[];
}

/** The entries a chip and the workspace filter keep, in the order given. */
export function filterEntries(entries: readonly NotificationParams[], filter: BellFilter, workspace: string): NotificationParams[] {
  return entries.filter((e) => {
    if (filter === "unread" && e.read) return false;
    if (filter === "needs-you" && e.kind !== "needs-you") return false;
    if (workspace === ALL_WORKSPACES) return true;
    return workspace === NO_WORKSPACE ? e.workspace === undefined : e.workspace === workspace;
  });
}

function dayKey(ms: number): string {
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${String(d.getFullYear())}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

function dayLabel(ms: number, now: number, locale?: string): string {
  const key = dayKey(ms);
  if (key === dayKey(now)) return "today";
  const y = new Date(now);
  y.setDate(y.getDate() - 1);
  if (key === dayKey(y.getTime())) return "yesterday";
  return new Date(ms).toLocaleDateString(locale, { weekday: "long", day: "numeric", month: "long" });
}

/** Entries (newest first) grouped by day, one row per conversation and day. */
export function bellGroups(entries: readonly NotificationParams[], now: number, locale?: string): BellGroup[] {
  const groups: BellGroup[] = [];
  const rowOf = new Map<string, BellRow>();
  for (const entry of entries) {
    const key = dayKey(entry.at);
    let group = groups.at(-1);
    if (group?.key !== key) {
      group = { key, day: dayLabel(entry.at, now, locale), rows: [] };
      groups.push(group);
    }
    const fold = entry.conversation === undefined ? null : `${key}\n${entry.conversation}`;
    const head = fold === null ? undefined : rowOf.get(fold);
    if (head) {
      head.earlier.push(entry);
      continue;
    }
    const row: BellRow = { entry, earlier: [] };
    if (fold !== null) rowOf.set(fold, row);
    group.rows.push(row);
  }
  return groups;
}

/** When an entry came: "now", "5 min ago" under an hour, else the time of day. */
export function entryTime(at: number, now: number, locale?: string): string {
  const minutes = Math.floor(Math.max(0, now - at) / 60_000);
  if (minutes < 1) return new Intl.RelativeTimeFormat(locale, { numeric: "auto" }).format(0, "second");
  if (minutes < 60) return new Intl.RelativeTimeFormat(locale, { style: "short" }).format(-minutes, "minute");
  return clockTime(at, locale);
}

/** A time of day in the locale's form: "14:20", "2:20 PM". */
export function clockTime(at: number, locale?: string): string {
  return new Date(at).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });
}

/** The badge's text: the count, "99+" past 99; null when nothing is unread. */
export function badgeText(unread: number, locale?: string): string | null {
  if (unread <= 0) return null;
  return unread > 99 ? `${new Intl.NumberFormat(locale).format(99)}+` : new Intl.NumberFormat(locale).format(unread);
}
