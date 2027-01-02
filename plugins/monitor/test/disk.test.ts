// The Disk page: the categories' order, shares and total, the workspaces' rows, how far back the
// change goes and the drive's parts as plain unit tests, then the page in the tab against a
// stand-in shell (measuring, a measurement, a failure, an unknown category, the disk alert).

import { afterEach, describe, expect, it, vi } from "vitest";
import { asAlerts, type Alerts, type DiskCategory, type DiskMeasured } from "../views/shared/answers.ts";
import { diskEstimate } from "../views/pages/alerts/model.ts";
import { changeSpan, dataRows, itemsWord, ordered, DATA_ORDER, shareOf, sumChanges, volumeParts, workspaceRows } from "../views/pages/disk/model.ts";
import { diskView } from "../views/pages/disk.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadTab.ts";
import { ALERTS, AT, DISK, backend } from "./fixtures.ts";

const MB = 1024 ** 2;
const GB = 1024 ** 3;

const cat = (key: string, size: number, change: number | null = 0, inDataFolder = true, items = 1): DiskCategory => ({ key, inDataFolder, size, items, change });

const CATEGORIES: DiskCategory[] = [
  cat("other", 700 * MB, 0),
  cat("worktrees", 6.8 * GB, 900 * MB, false, 4),
  cat("logs", 24 * MB, 3 * MB),
  cat("store", 1.45 * GB, 22 * MB, true, 5),
  cat("mockups", 38 * MB, MB, false, 41),
  cat("claude-tmp", 290 * MB, 120 * MB),
  cat("zeta", 10 * MB, null),
  cat("plugins", 640 * MB, 0),
  cat("plugin-data", 1.08 * GB, 31 * MB),
];

function measured(more: Partial<DiskMeasured> = {}): DiskMeasured {
  return {
    measuredAt: AT,
    nextAt: AT + 600,
    dataFolder: { path: "C:\\data\\app.papote", from: "commandLine", found: true, size: 4.2 * GB, change: 176 * MB },
    logFolder: null,
    changeSince: AT - 86400,
    categories: CATEGORIES,
    workspaces: [],
    inWorkspaces: 6.8 * GB,
    volume: { mount: "C:\\", total: 476 * GB, free: 61.3 * GB },
    largestOver: 250 * MB,
    largest: [],
    unreadable: 0,
    ...more,
  };
}

describe("ordering the categories", () => {
  it("follows the wiki's table, an unknown key before other", () => {
    expect(ordered(CATEGORIES.filter((c) => c.inDataFolder), DATA_ORDER).map((c) => c.key)).toEqual(["store", "plugin-data", "plugins", "claude-tmp", "logs", "zeta", "other"]);
  });

  it("puts the workspaces' categories apart, worktrees then mockups", () => {
    expect(dataRows(measured()).rows.map((r) => r.key)).not.toContain("worktrees");
    expect(workspaceRows(measured()).map((r) => r.key)).toEqual(["worktrees", "mockups"]);
  });

  it("names what each category's items count", () => {
    expect(["store", "plugin-data", "plugins", "claude-tmp", "logs", "worktrees", "mockups", "other", "zeta"].map(itemsWord))
      .toEqual(["files", "workspaces", "plugins", "conversations", "files", "worktrees", "files", "entries", "entries"]);
  });
});

describe("shares and the total", () => {
  it("adds the data folder's rows and gives each its share of that sum", () => {
    const { rows, total } = dataRows(measured());
    const sum = (1.45 * GB) + (1.08 * GB) + (640 + 290 + 24 + 10 + 700) * MB;
    expect(total.size).toBeCloseTo(sum);
    expect(total.share).toBe(100);
    expect(rows.reduce((a, r) => a + (r.share ?? 0), 0)).toBeCloseTo(100);
    expect(rows[0]?.share).toBeCloseTo((1.45 * GB / sum) * 100);
  });

  it("adds the known changes, the total null only when none is known", () => {
    expect(dataRows(measured()).total.change).toBe((22 + 31 + 0 + 120 + 3 + 0) * MB);
    expect(sumChanges([null, null])).toBeNull();
    expect(sumChanges([])).toBeNull();
    expect(sumChanges([-5, null, 2])).toBe(-3);
  });

  it("has no share when the folder is empty, and counts no negative size", () => {
    const { rows, total } = dataRows({ categories: [cat("store", 0), cat("logs", 0)] });
    expect(total).toEqual({ size: 0, change: 0, share: null });
    expect(rows.every((r) => r.share === null)).toBe(true);
    expect(shareOf(-1, 10)).toBe(0);
    expect(shareOf(5, 0)).toBeNull();
  });

  it("gives the workspaces' rows no share and counts the folders holding some", () => {
    const ws = workspaceRows(measured({
      workspaces: [
        { folder: "C:\\a", workspace: "a", worktrees: { size: GB, items: 2 }, mockups: { size: 0, items: 0 } },
        { folder: "C:\\b", workspace: null, worktrees: { size: GB, items: 2 }, mockups: { size: MB, items: 3 } },
      ],
    }));
    expect(ws.map((r) => [r.key, r.share, r.folders])).toEqual([["worktrees", null, 2], ["mockups", null, 1]]);
  });
});

describe("the change's span", () => {
  it("is a day when the earliest kept is about 24 h back, else since then, else none", () => {
    expect(changeSpan({ measuredAt: AT, changeSince: AT - 86400 })).toEqual({ kind: "day" });
    expect(changeSpan({ measuredAt: AT, changeSince: AT - 86400 + 300 })).toEqual({ kind: "day" });
    expect(changeSpan({ measuredAt: AT, changeSince: AT - 3600 })).toEqual({ kind: "since", since: AT - 3600 });
    expect(changeSpan({ measuredAt: AT, changeSince: null })).toEqual({ kind: "none" });
  });
});

describe("the drive's parts", () => {
  it("splits what is used into Papote's data, the workspaces and the rest", () => {
    const p = volumeParts(measured());
    expect(p).not.toBeNull();
    expect(p?.free).toBeCloseTo(61.3 * GB);
    expect((p?.data ?? 0) + (p?.workspaces ?? 0) + (p?.elsewhere ?? 0) + (p?.free ?? 0)).toBeCloseTo(476 * GB);
  });

  it("never goes past what is used, and has none without a drive", () => {
    const p = volumeParts(measured({ volume: { mount: "D:\\", total: 10 * GB, free: 9 * GB }, inWorkspaces: 5 * GB }));
    expect(p).toEqual({ data: GB, workspaces: 0, elsewhere: 0, free: 9 * GB, total: 10 * GB });
    expect(volumeParts(measured({ volume: null }))).toBeNull();
  });
});

describe("the days to the disk alert", () => {
  const alerts = asAlerts(ALERTS) as Alerts;
  const DISK_ALERT = { id: "disk", since: AT - 60, overSince: AT - 60, value: 15 * GB, bar: 20 * GB, notified: true, culprit: null };

  it("divides the free space above the bar by Papote's growth a day, the workspaces' included", () => {
    // 176 MB in the data folder + 900 MB of worktrees + 1 MB of mockups in 24 h; 41.3 GB above the bar.
    const e = diskEstimate(measured(), alerts);
    expect(e.kind).toBe("days");
    if (e.kind !== "days") return;
    expect(e.perDay).toBeCloseTo(1077 * MB, -3);
    expect(e.days).toBeCloseTo((41.3 * GB) / (1077 * MB), 5);
    // Over half a day, the rate is scaled to a day.
    const half = diskEstimate(measured({ changeSince: AT - 43200 }), alerts);
    expect(half.kind === "days" && half.perDay).toBeCloseTo(2154 * MB, -3);
  });

  it("says the storage is not growing, and gives nothing without a fair estimate", () => {
    const shrinking = measured({ dataFolder: { ...measured().dataFolder, change: -2 * GB } });
    expect(diskEstimate(shrinking, alerts).kind).toBe("notGrowing");
    expect(diskEstimate(measured({ changeSince: AT - 1800 }), alerts)).toEqual({ kind: "none" });
    expect(diskEstimate(measured({ changeSince: null }), alerts)).toEqual({ kind: "none" });
    expect(diskEstimate(measured({ volume: null }), alerts)).toEqual({ kind: "none" });
    expect(diskEstimate(measured(), null)).toEqual({ kind: "none" });
    expect(diskEstimate(measured(), { ...alerts, settings: { ...alerts.settings, disk: { ...alerts.settings.disk, on: false } } })).toEqual({ kind: "none" });
    expect(diskEstimate(measured(), { ...alerts, active: [DISK_ALERT as Alerts["active"][number]] })).toEqual({ kind: "none" });
  });
});

describe("what the page shows", () => {
  it("measures before the first answer and while the backend measures, fails only without an answer", () => {
    expect(diskView(null, undefined)).toEqual({ kind: "measuring" });
    expect(diskView({ measuring: true, measuredAt: null }, undefined)).toEqual({ kind: "measuring" });
    expect(diskView(null, { message: "boom" })).toEqual({ kind: "failed", reason: "boom" });
    expect(diskView(measured(), { message: "boom" })).toEqual({ kind: "measured", key: `${String(AT)}:${String(AT + 600)}` });
  });
});

let shell: FakeShell;
let running: FakeShell | null = null;

async function stop(): Promise<void> {
  if (!running) return;
  running.post({ t: "dispose" });
  await running.settle();
  running = null;
}

async function start(handlers: Record<string, Handler>, size = "wide"): Promise<void> {
  await stop();
  shell = new FakeShell(handlers);
  running = shell;
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(["disk"], {}, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

afterEach(stop);

describe("the Disk page in the tab", () => {
  it("says it is measuring before the first measurement", async () => {
    await start(backend({ disk: () => ({ measuredAt: null, measuring: true }) }));
    expect(shell.one("ui-empty").props.title).toBe("Measuring Papote's storage…");
    expect(shell.all("ui-table")).toEqual([]);
  });

  it("draws the header, the categories with their total, the workspaces apart, the drive and the largest items", async () => {
    const disk = {
      ...DISK,
      categories: CATEGORIES,
      changeSince: AT - 3600,
      workspaces: [{ folder: "C:\\work\\papote", workspace: "dev", worktrees: { size: 6.8 * GB, items: 4 }, mockups: { size: 38 * MB, items: 41 } }],
      largest: [{ path: "C:\\work\\papote\\.papote\\work\\x\\target", size: 3.1 * GB, folder: true, category: "worktrees" }],
      unreadable: 2,
    };
    await start(backend({ disk: () => disk }));
    const text = shell.text();
    expect(text).toContain("C:\\data\\app.papote");
    expect(text).toContain("from the server's command line");
    expect(text).toContain("4.2 GB · + 6.8 GB in the workspaces");
    expect(text).toContain("61.3 GB free on C:\\");
    expect(text).toContain("SQLite store");
    expect(text).toContain("zeta");
    expect(text).toContain("100%");
    expect(text).toContain("In workspaces");
    expect(text).toContain(".papote/work in 1 workspace");
    expect(text).toContain("4 worktrees");
    expect(text).toContain("the monitor started less than 24 hours ago");
    expect(text).toContain("workspace dev");
    expect(text).toContain("Worktrees · folder");
    expect(text).toContain("2 entries could not be read");
    const table = shell.one("ui-table", { label: "Papote's storage by category" });
    expect((table.props.columns as { label: string }[]).map((c) => c.label)).toEqual(["Category", "Where", "Items", "Size", "Share", expect.stringMatching(/^Since /)]);
    // 7 categories, the total, the group row and the workspaces' 2.
    expect(table.children).toHaveLength(11);
  });

  it("sends nothing when a read answers the same measurement, and draws a new one", async () => {
    let answer: Record<string, unknown> = DISK;
    await start(backend({ disk: () => answer }));
    const records = () => shell.sent("mutations").flatMap((m) => m.records ?? []).length;
    const before = records();
    shell.hide();
    shell.show();
    await shell.settle();
    expect(records()).toBe(before);
    answer = { ...DISK, measuredAt: AT + 540, nextAt: AT + 1140 };
    shell.hide();
    shell.show();
    await shell.settle();
    expect(records()).toBeGreaterThan(before);
  });

  it("says why when the backend cannot answer", async () => {
    await start(backend({ disk: () => { throw new Error("no walk"); } }));
    const empty = shell.one("ui-empty");
    expect(empty.props.title).toBe("The storage could not be read");
    expect(String(empty.props.text)).toContain("no walk");
  });

  it("marks the alert on the drive's meter and gives the days to it while it does not hold", async () => {
    await start(backend());
    const vol = shell.find("ui-chart", (n) => String(n.props.label).startsWith("The drive"));
    // The tick, in the warning tone, where free space reaches 20 GB: 476 − 20 GB used, out of the drive.
    expect(vol.props).toMatchObject({ kind: "bar", max: 476 * GB, threshold: 456 * GB, thresholdTone: "warning" });
    const text = shell.text();
    expect(text).toContain("alert under 20 GB free");
    expect(text).toContain("At +176 MB a day from Papote (its data folder and the workspaces' worktrees and mockups), the alert is about 240 days away.");
    expect(shell.byText("ui-badge", "61.3 GB free").props.tone).toBe("success");
  });

  it("puts the free badge in the warning tone under the alert, and draws again when the alert starts", async () => {
    const low = { ...DISK, volume: { mount: "C:\\", total: 476 * GB, free: 15 * GB } };
    let alerts: unknown = { ...ALERTS, active: [] };
    await start(backend({ disk: () => low, alerts: () => alerts }));
    expect(shell.byText("ui-badge", "15 GB free").props.tone).toBe("success");
    alerts = { ...ALERTS, active: [{ id: "disk", since: AT - 60, overSince: AT - 60, value: 15 * GB, bar: 20 * GB, notified: true, culprit: null }] };
    shell.hide();
    shell.show();
    await shell.settle();
    expect(shell.byText("ui-badge", "15 GB free").props.tone).toBe("warning");
    expect(shell.text()).toContain("15 GB free: under the alert's 20 GB.");
    expect(shell.text()).not.toContain("days away");
  });

  it("draws no tick when the disk alert is off", async () => {
    await start(backend({ alerts: () => ({ ...ALERTS, settings: { ...ALERTS.settings, disk: { on: false, freeGb: 20, bytes: 20 * GB } } }) }));
    const vol = shell.find("ui-chart", (n) => String(n.props.label).startsWith("The drive"));
    expect(vol.props.threshold).toBeUndefined();
    expect(shell.text()).not.toContain("alert under");
  });

  it("lets the table hide where a category is when it is narrow, and marks the total and group rows", async () => {
    await start(backend({ disk: () => ({ ...DISK, categories: CATEGORIES }) }), "compact");
    const table = shell.one("ui-table", { label: "Papote's storage by category" });
    expect(table.props.columns).toContainEqual({ label: "Where", hideBelow: "regular" });
    expect(shell.all("ui-table-row").filter((r) => r.props.kind === "total")).toHaveLength(1);
    expect(shell.all("ui-table-row").filter((r) => r.props.kind === "group")).toHaveLength(1);
  });
});
