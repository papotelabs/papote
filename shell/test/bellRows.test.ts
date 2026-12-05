// The bell's list: filters, days, one row per conversation and day, times and the badge.

import type { NotificationParams } from "@bindings/NotificationParams";
import { describe, expect, it } from "vitest";
import { ALL_WORKSPACES, NO_WORKSPACE, badgeText, bellGroups, entryTime, filterEntries } from "../src/state/bellRows";

const NOW = new Date(2026, 10, 20, 14, 20).getTime();
const at = (day: number, h: number, m = 0) => new Date(2026, 10, day, h, m).getTime();

let seq = 0;
function e(more: Partial<NotificationParams>): NotificationParams {
  seq += 1;
  return { id: `n_${String(seq)}`, kind: "notify", title: "t", at: NOW, read: false, ...more };
}

describe("filterEntries", () => {
  const list = [
    e({ kind: "needs-you", workspace: "dev" }),
    e({ kind: "notify", workspace: "mkt", read: true }),
    e({ kind: "needs-you", read: true }),
    e({ kind: "turn-finished", workspace: "dev" }),
  ];
  it("keeps by chip and workspace", () => {
    expect(filterEntries(list, "all", ALL_WORKSPACES)).toHaveLength(4);
    expect(filterEntries(list, "unread", ALL_WORKSPACES).map((x) => x.kind)).toEqual(["needs-you", "turn-finished"]);
    expect(filterEntries(list, "needs-you", ALL_WORKSPACES)).toHaveLength(2);
    expect(filterEntries(list, "all", "dev")).toHaveLength(2);
    expect(filterEntries(list, "all", NO_WORKSPACE).map((x) => x.kind)).toEqual(["needs-you"]);
    expect(filterEntries(list, "unread", "mkt")).toEqual([]);
  });
});

describe("bellGroups", () => {
  it("groups by local day and folds a conversation's older entries of that day under its newest", () => {
    const list = [
      e({ conversation: "c_a", at: at(20, 14, 18) }),
      e({ conversation: "c_b", at: at(20, 14, 10) }),
      e({ at: at(20, 13, 0) }),
      e({ conversation: "c_a", at: at(20, 12, 0) }),
      e({ conversation: "c_a", at: at(20, 11, 0) }),
      e({ conversation: "c_a", at: at(19, 18, 0) }),
      e({ at: at(12, 9, 0) }),
    ];
    const groups = bellGroups(list, NOW, "en-GB");
    expect(groups.map((g) => g.day)).toEqual(["today", "yesterday", "Thursday 12 November"]);
    const today = groups[0];
    expect(today?.rows.map((r) => r.entry.id)).toEqual([list[0]?.id, list[1]?.id, list[2]?.id]);
    expect(today?.rows[0]?.earlier.map((x) => x.id)).toEqual([list[3]?.id, list[4]?.id]);
    // Another day starts its own row for the same conversation.
    expect(groups[1]?.rows[0]?.entry.id).toBe(list[5]?.id);
  });
  it("is empty for no entries", () => {
    expect(bellGroups([], NOW)).toEqual([]);
  });
});

describe("times and the badge", () => {
  it("says now, minutes ago under an hour, then the time of day", () => {
    expect(entryTime(NOW - 20_000, NOW, "en")).toBe("now");
    expect(entryTime(NOW - 5 * 60_000, NOW, "en")).toBe("5 min. ago");
    expect(entryTime(at(20, 9, 40), NOW, "en-GB")).toBe("09:40");
  });
  it("counts to 99, then 99+, and nothing at 0", () => {
    expect(badgeText(0)).toBeNull();
    expect(badgeText(4, "en")).toBe("4");
    expect(badgeText(99, "en")).toBe("99");
    expect(badgeText(150, "en")).toBe("99+");
  });
});
