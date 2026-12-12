// The Disk page's arithmetic, apart from its drawing so it is tested alone: the categories in
// their order, each one's share of the data folder, the total row, the workspaces' rows, how far
// back the change goes, and the drive's meter.

import type { ChartColor } from "@papote/plugin/view";
import type { DiskCategory, DiskMeasured } from "../../shared/answers.ts";
import { DISK_COLOR, USED_ELSEWHERE } from "../../shared/palette.ts";

/** The data folder's categories in the order of the wiki's table; an unknown key goes before `other`. */
export const DATA_ORDER: readonly string[] = ["store", "plugin-data", "plugins", "claude-tmp", "logs", "other"];
/** The categories in the workspaces, outside the data folder. */
export const WORKSPACE_ORDER: readonly string[] = ["worktrees", "mockups"];

/** What a category's `items` counts (wiki: Monitor plugin › The answer of `disk`). */
export type ItemsWord = "files" | "workspaces" | "plugins" | "conversations" | "worktrees" | "entries";
const ITEMS: Record<string, ItemsWord> = {
  store: "files",
  "plugin-data": "workspaces",
  plugins: "plugins",
  "claude-tmp": "conversations",
  logs: "files",
  worktrees: "worktrees",
  mockups: "files",
};

export function itemsWord(key: string): ItemsWord {
  return ITEMS[key] ?? "entries";
}

/** The place of `key` in `order`: known keys first in order, unknown ones next by name, `other` last. */
function rank(order: readonly string[], key: string): number {
  if (key === "other") return order.length + 1;
  const i = order.indexOf(key);
  return i === -1 ? order.length : i;
}

/** `categories` in the page's order. */
export function ordered(categories: readonly DiskCategory[], order: readonly string[]): DiskCategory[] {
  return [...categories].sort((a, b) => rank(order, a.key) - rank(order, b.key) || a.key.localeCompare(b.key));
}

export interface Row extends DiskCategory {
  /** Percent of the data folder's total, null when the total is 0 or the row is outside it. */
  share: number | null;
}

export interface Total {
  size: number;
  /** The rows' changes added up, null when none has one. */
  change: number | null;
  /** 100 when there is anything, else null. */
  share: number | null;
}

/** A percent of `whole`, null when `whole` is 0 or less. */
export function shareOf(part: number, whole: number): number | null {
  return whole > 0 ? (Math.max(0, part) / whole) * 100 : null;
}

/** The sum of the changes that are known, null when none is. */
export function sumChanges(changes: readonly (number | null)[]): number | null {
  const known = changes.filter((c): c is number => c !== null);
  return known.length > 0 ? known.reduce((a, b) => a + b, 0) : null;
}

/** The data folder's rows, in order, with their shares, and the total row. */
export function dataRows(d: Pick<DiskMeasured, "categories">): { rows: Row[]; total: Total } {
  const inside = ordered(d.categories.filter((c) => c.inDataFolder), DATA_ORDER);
  const size = inside.reduce((a, c) => a + Math.max(0, c.size), 0);
  return {
    rows: inside.map((c) => ({ ...c, share: shareOf(c.size, size) })),
    total: { size, change: sumChanges(inside.map((c) => c.change)), share: size > 0 ? 100 : null },
  };
}

export interface WorkspaceRow extends Row {
  /** How many workspace folders found hold some of it. */
  folders: number;
}

/** The workspaces' rows (worktrees, mockups), outside the total: no share. */
export function workspaceRows(d: Pick<DiskMeasured, "categories" | "workspaces">): WorkspaceRow[] {
  const outside = ordered(d.categories.filter((c) => !c.inDataFolder), WORKSPACE_ORDER);
  return outside.map((c) => ({
    ...c,
    share: null,
    folders: d.workspaces.filter((w) => {
      const part = workspacePart(c.key, w);
      return part !== null && (part.size > 0 || part.items > 0);
    }).length,
  }));
}

function workspacePart(key: string, w: DiskMeasured["workspaces"][number]) {
  if (key === "worktrees") return w.worktrees;
  if (key === "mockups") return w.mockups;
  return null;
}

/** How far back the change goes: a full day, a shorter span (since when), or nothing yet. */
export type ChangeSpan = { kind: "day" } | { kind: "since"; since: number } | { kind: "none" };

/** Ten minutes of slack: measured every 10 min, the one kept "24 h back" may be a little short of it. */
const DAY_SLACK = 600;

export function changeSpan(d: Pick<DiskMeasured, "changeSince" | "measuredAt">): ChangeSpan {
  if (d.changeSince === null) return { kind: "none" };
  return d.measuredAt - d.changeSince >= 86400 - DAY_SLACK ? { kind: "day" } : { kind: "since", since: d.changeSince };
}

export interface VolumeParts {
  data: number;
  workspaces: number;
  elsewhere: number;
  free: number;
  total: number;
}

/**
 * The drive's parts: Papote's data folder, the workspaces, everything else, free. Each is kept
 * within what is used, so the parts never add up past the drive (the logs, counted in the data
 * folder, may be on it too; a workspace on another drive is not told apart).
 */
export function volumeParts(d: Pick<DiskMeasured, "dataFolder" | "inWorkspaces" | "volume">): VolumeParts | null {
  const v = d.volume;
  if (!v || v.total <= 0) return null;
  const free = Math.min(Math.max(0, v.free), v.total);
  const used = v.total - free;
  const data = Math.min(Math.max(0, d.dataFolder.size), used);
  const workspaces = Math.min(Math.max(0, d.inWorkspaces), used - data);
  return { data, workspaces, elsewhere: used - data - workspaces, free, total: v.total };
}

/** The meter's segments for `volumeParts` (free is the track left grey). */
export function volumeSegments(p: VolumeParts): { key: "data" | "workspaces" | "elsewhere"; value: number; color: ChartColor }[] {
  return [
    { key: "data", value: p.data, color: DISK_COLOR.data ?? USED_ELSEWHERE },
    { key: "workspaces", value: p.workspaces, color: DISK_COLOR.worktrees ?? USED_ELSEWHERE },
    { key: "elsewhere", value: p.elsewhere, color: USED_ELSEWHERE },
  ];
}

/** A category's colour, grey for an unknown one. */
export function categoryColor(key: string): ChartColor {
  return DISK_COLOR[key] ?? DISK_COLOR.other ?? USED_ELSEWHERE;
}
