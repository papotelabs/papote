// The parts Monitor's Dashboard panels share (views/panels/parts): the notice line per panel's
// sources, the alerts panel's list following the alerts as they start and clear, and the lifecycle every
// panel's entry runs (a new context, size or locale, hidden and shown again).

import { afterEach, describe, expect, it, vi } from "vitest";
import { asDisk, asProcesses } from "../views/shared/answers.ts";
import { formats } from "../views/shared/format.ts";
import { sharedWords } from "../views/shared/strings.ts";
import { ALERTS_PANEL_SOURCES, sourcesFor, type PanelState } from "../views/panels/health/poll.ts";
import { healthWords } from "../views/panels/health/strings.ts";
import type { PanelEnv } from "../views/panels/parts/env.ts";
import { noticeMessages } from "../views/panels/parts/lines.ts";
import { ALERTS, AT, DISK, backend, processesAnswer } from "./fixtures.ts";
import { startPanel, stopPanel } from "./panelShell.ts";

const EMPTY: PanelState = { range: "10m", processes: null, history: null, disk: null, alerts: null, errors: {} };

function env(state: Partial<PanelState>): PanelEnv {
  return { state: { ...EMPTY, ...state }, words: healthWords("en"), shared: sharedWords("en"), formats: formats("en"), columns: 1, now: AT + 60 };
}

afterEach(async () => {
  await stopPanel();
  vi.restoreAllMocks();
});

describe("the notice line", () => {
  it("reads until one of the panel's own sources has answered", () => {
    const disk = sourcesFor(["disk"]);
    expect(noticeMessages(env({}), disk)).toBe("loading");
    // The usage answered, but the disk panel does not read it.
    expect(noticeMessages(env({ processes: asProcesses(processesAnswer()) }), disk)).toBe("loading");
    expect(noticeMessages(env({ disk: asDisk(DISK) }), disk)).toEqual([]);
    // `history` alone never ends the wait: it comes with `processes`.
    expect(noticeMessages(env({ history: { range: "10m", total: [] } as never }), ["processes", "history"])).toBe("loading");
  });

  it("says why the panel's own sources failed, each reason once, and nothing of the others", () => {
    const failed = { message: "backend stopped" };
    const errors = { disk: { message: "no drive" }, alerts: failed, processes: failed } as PanelState["errors"];
    expect(noticeMessages(env({ errors }), ALERTS_PANEL_SOURCES)).toEqual(["Could not read Monitor: backend stopped"]);
    expect(noticeMessages(env({ errors: { disk: { message: null } } as PanelState["errors"] }), sourcesFor(["disk"]))).toEqual(["Monitor answered something this panel does not read."]);
  });
});

describe("the alerts panel's list", () => {
  const DISK_ALERT = { id: "disk", since: AT, overSince: AT, value: 12 * 1024 ** 3, bar: 20 * 1024 ** 3, notified: true, culprit: null };

  it("follows the alerts as they start and clear, a callout each", async () => {
    let active: unknown[] = [];
    const shell = await startPanel("alerts", backend({ alerts: () => ({ ...ALERTS, active }) }));
    // Hidden then shown: the panel reads everything again at once, as after its next poll.
    const reread = async () => {
      shell.post({ t: "hidden" });
      shell.post({ t: "visible" });
      await shell.settle();
    };
    expect(shell.all("ui-callout")).toEqual([]);
    active = [...ALERTS.active, DISK_ALERT];
    await reread();
    expect(shell.all("ui-callout").map((b) => shell.textOf(b))).toEqual([
      "Memory over 25% for 3 min · rust-analyzer.exe 6 GB. Show it",
      "Disk under 20 GB free for 1 min · 12 GB free. Show it",
    ]);
    expect(shell.text()).not.toContain("All normal");
    active = [DISK_ALERT];
    await reread();
    expect(shell.all("ui-callout").map((b) => shell.textOf(b))).toEqual(["Disk under 20 GB free for 1 min · 12 GB free. Show it"]);
    active = [];
    await reread();
    expect(shell.all("ui-callout")).toEqual([]);
    expect(shell.text()).toContain("All normal · 3 processes");
    expect(shell.refused).toEqual([]);
  });
});

describe("a panel's lifecycle", () => {
  const calm = { alerts: () => ({ ...ALERTS, active: [] }) };

  it("reads an hour and names the top process when the dashboard widens it", async () => {
    const shell = await startPanel("memory", backend(calm));
    expect(shell.text()).not.toContain("top:");
    shell.context({ columns: 2, config: {} });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "history").at(-1)?.args).toEqual({ range: "1h", watch: false });
    expect(shell.text()).toContain("top: rust-analyzer");
    expect(shell.refused).toEqual([]);
  });

  it("draws for its columns in a compact box too, and keeps drawing in another locale", async () => {
    // A panel at Half or Three quarters width is under 768 px: compact, yet two or three columns.
    const shell = await startPanel("health", backend(calm), { columns: 2, config: {} });
    expect(shell.text()).toContain("top:");
    // A repeated init is the slot resized: here into a compact box.
    shell.initPanel({ columns: 2, config: {} }, "compact");
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "history").at(-1)?.args).toEqual({ range: "1h", watch: false });
    expect(shell.text()).toContain("top:");
    shell.initPanel({ columns: 2, config: {} }, "compact", "fr");
    await shell.settle();
    expect(shell.text()).toContain("of 16 cores");
    expect(shell.refused).toEqual([]);
  });

  it("reads again at once when shown after being hidden", async () => {
    const shell = await startPanel("disk", backend(calm));
    const before = shell.calls.length;
    shell.post({ t: "hidden" });
    await shell.settle();
    expect(shell.calls.length).toBe(before);
    shell.post({ t: "visible" });
    await shell.settle();
    expect(shell.calls.slice(before).map((c) => c.handler).sort()).toEqual(["alerts", "disk"]);
  });

  it("rebuilds the health panel when its config picks other rows", async () => {
    const shell = await startPanel("health", backend(calm), { columns: 1, config: { rows: ["disk"] } });
    expect(shell.calls.some((c) => c.handler === "processes")).toBe(false);
    shell.context({ columns: 1, config: { rows: ["cpu"] } });
    await shell.settle();
    expect(shell.all("ui-link").map((l) => shell.textOf(l))).toEqual(["CPU", "Open Monitor"]);
    expect(shell.calls.some((c) => c.handler === "processes")).toBe(true);
    expect(shell.refused).toEqual([]);
  });
});
