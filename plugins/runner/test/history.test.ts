// History (views/history.ts, historyPane.ts, historyModel.ts) and the log reader (logReader.ts):
// the table of a script's runs, a past run's stored log opened below it, Delete log, the live
// run's row leading back to Run, the address of a past run; and how records become whole lines.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeBackend, type FakeScript } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";
import { asHistory, endShown, openedRun } from "../views/historyModel.ts";
import { Splitter, asIs, feedAction } from "../views/logReader.ts";
import type { LogRecord } from "../views/logModel.ts";

let shell: FakeShell;

const dev: FakeScript = { name: "dev", command: "pnpm dev", cwd: "web" };
const HOUR = 3_600_000;

async function start(b: FakeBackend, query: Record<string, string> = {}): Promise<void> {
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function send(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** dev with a live run x_7, a stopped x_4, an agent's failed x_2 and x_1 whose log went. */
function withRuns(): FakeBackend {
  const b = new FakeBackend([dev]);
  const now = Date.now();
  b.runs.push(
    { id: "x_1", script: "dev", owner: { kind: "person" }, state: "stopped", pid: 1, startedAt: now - 9 * HOUR, endedAt: now - 8 * HOUR },
    { id: "x_2", script: "dev", owner: { kind: "agent", title: "Fix login redirect" } as never, state: "failed", pid: 2, startedAt: now - 6 * HOUR, endedAt: now - 6 * HOUR + 9000, exitCode: 1 },
    { id: "x_4", script: "dev", owner: { kind: "person" }, state: "stopped", pid: 4, startedAt: now - 5 * HOUR, endedAt: now - HOUR },
    { id: "x_7", script: "dev", owner: { kind: "person" }, state: "running", pid: 7, startedAt: now - 60_000 },
  );
  b.store("x_2", [{ stream: "stderr", ts: 1, text: "boom\n" }, { close: true }, { end: { state: "failed", exitCode: 1, endedAt: now } }]);
  b.store("x_4", [{ stream: "stdout", ts: 1, text: "ready\n" }, { close: true }, { end: { state: "stopped", endedAt: now } }]);
  b.removed.add("x_1");
  return b;
}

async function openHistory(b: FakeBackend): Promise<void> {
  await start(b);
  await send(shell.one("ui-tabs"), "select", { key: "history" });
}

// Settled, so what the view writes as it is disposed lands in its own shell, not the next test's.
afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("History", () => {
  it("lists the script's runs, newest first, with how each ended and who started it", async () => {
    await openHistory(withRuns());
    const table = shell.one("ui-table");
    expect(table.props.label).toBe("Past runs of dev");
    const text = shell.text(table);
    // A run is named by when it started, never by its id.
    expect(shell.text()).not.toMatch(/x_\d/);
    expect(text.indexOf("live, in Run")).toBeGreaterThan(-1);
    expect(text.indexOf("live, in Run")).toBeLessThan(text.indexOf("failed · 1"));
    expect(text).toContain("failed · 1");
    expect(text).toContain("an agent: Fix login redirect");
    expect(text).toContain("log removed");
  });

  it("opens the newest ended run's stored log below, under Delete log", async () => {
    await openHistory(withRuns());
    const log = shell.one("ui-log");
    expect(log.props.log).toBe("run:x_4");
    expect(log.props.label).toMatch(/^Log of dev, past run started .*\d+:\d\d/);
    await send(log, "ready", { first: 0, total: 0, held: 0 });
    const cmds = shell.sent("command").map((m) => ({ name: String(m.name), args: m.args }));
    expect(cmds.find((c) => c.name === "append")?.args).toEqual({ lines: [{ text: "ready", stream: "stdout", ts: 1 }] });
    expect(cmds.find((c) => c.name === "divider")?.args).toMatchObject({ tone: "neutral" });
    expect(cmds.find((c) => c.name === "divider")?.args).toMatchObject({ label: "End of the run" });
    expect(shell.text()).toMatch(/Run of .*\d+:\d\d/);
  });

  it("opens another run from its log column, and the address follows", async () => {
    await openHistory(withRuns());
    const open = shell.all("ui-button", { icon: "file-text" });
    expect(open).toHaveLength(1);
    await send(open[0] as Node, "press");
    expect(shell.one("ui-log").props.log).toBe("run:x_2");
    expect(shell.sent("navigate").at(-1)).toMatchObject({ query: { script: "dev", run: "x_2" } });
  });

  it("deletes the open log after asking, and keeps its row", async () => {
    const b = withRuns();
    await openHistory(b);
    await send(shell.byText("ui-button", "Delete log"), "press");
    const dialog = shell.one("ui-confirm");
    expect(dialog.props.title).toMatch(/^Delete the log of the run of .*\d+:\d\d.*\?$/);
    expect(dialog.props.confirmLabel).toBe("Delete log");
    await send(dialog, "confirm");
    expect(shell.calls.find((c) => c.handler === "deleteLog")?.args).toEqual({ run: "x_4" });
    expect(b.removed.has("x_4")).toBe(true);
    // x_4 shows "log removed" now; the next ended run with a log opens.
    expect(shell.one("ui-log").props.log).toBe("run:x_2");
  });

  it("leads back to Run from the live run's row", async () => {
    await openHistory(withRuns());
    await send(shell.byText("ui-button", "live, in Run"), "press");
    expect(shell.one("ui-log").props.log).toBe("run:x_7");
  });

  it("opens a past run an address names", async () => {
    await start(withRuns(), { run: "x_2" });
    expect(shell.one("ui-log").props.log).toBe("run:x_2");
  });

  it("says when a script has no runs yet", async () => {
    await openHistory(new FakeBackend([dev]));
    expect(shell.one("ui-empty").props.title).toBe("No past runs yet");
  });
});

describe("History's model", () => {
  it("reads runs newest first, and opens the chosen run or the newest ended one with a log", () => {
    const runs = asHistory({ runs: [
      { id: "x_1", script: "a", state: "stopped", startedAt: 1, log: "kept", logSize: 5 },
      { id: "x_3", script: "a", state: "running", startedAt: 3 },
      { id: "x_2", script: "a", state: "failed", startedAt: 2, log: "removed", endedOnRestart: true },
      { nope: 1 },
    ] }) ?? [];
    expect(runs.map((r) => r.id)).toEqual(["x_3", "x_2", "x_1"]);
    expect(openedRun(runs, null)?.id).toBe("x_1");
    expect(openedRun(runs, "x_2")?.id).toBe("x_2");
    expect(openedRun(runs, "x_9")?.id).toBe("x_1");
    expect(runs.map(endShown)).toEqual([{ kind: "live" }, { kind: "restart" }, { kind: "state", state: "stopped", code: null }]);
    expect(asHistory({})).toBeNull();
  });

  it("says a run was stopped because its worktree ended", () => {
    const runs = asHistory({ runs: [
      { id: "x_4", script: "a", state: "stopped", startedAt: 4, endedAt: 5, worktree: ".papote/work/a", stoppedBy: "worktree-end", log: "kept" },
    ] }) ?? [];
    expect(runs.map(endShown)).toEqual([{ kind: "worktree-end" }]);
  });
});

describe("the log reader", () => {
  const chunk = (text: string, stream: "stdout" | "stderr" = "stdout", ts = 1): LogRecord => ({ kind: "chunk", text, stream, ts });

  it("splits records into whole lines, each with its first chunk's time, and closes them at the end", () => {
    const s = new Splitter();
    s.add([chunk("a\nb", "stdout", 1), chunk("x\r\n", "stderr", 2), chunk("c\n", "stdout", 3), chunk("open", "stdout", 4)]);
    expect(s.take(false)).toEqual([{ kind: "lines", lines: [
      { text: "a", stream: "stdout", ts: 1 }, { text: "x", stream: "stderr", ts: 2 }, { text: "bc", stream: "stdout", ts: 1 },
    ] }]);
    s.add([chunk("ed", "stdout", 5), { kind: "close", stream: undefined }, { kind: "end", end: { state: "stopped", exitCode: null, endedAt: null, onRestart: false, stoppedBy: null } }]);
    expect(s.take(true)).toEqual([
      { kind: "lines", lines: [{ text: "opened", stream: "stdout", ts: 4 }] },
      { kind: "end", end: { state: "stopped", exitCode: null, endedAt: null, onRestart: false, stoppedBy: null } },
    ]);
  });

  it("leaves a line still open as a chunk the widget keeps open, and cuts appends at 2,000 lines", () => {
    const s = new Splitter();
    s.add([chunk("x\n".repeat(2500) + "tail")]);
    const ops = s.take(true);
    expect(ops.map((o) => o.kind)).toEqual(["lines", "lines", "chunk"]);
    expect(ops[0]?.kind === "lines" && ops[0].lines.length).toBe(2000);
  });

  it("joins the chunks of one stream that follow each other when going on", () => {
    expect(asIs([chunk("a"), chunk("b"), chunk("c", "stderr"), { kind: "close", stream: undefined }])).toEqual([
      { kind: "chunk", text: "ab", stream: "stdout", ts: 1 },
      { kind: "chunk", text: "c", stream: "stderr", ts: 1 },
      { kind: "close", stream: undefined },
    ]);
  });

  it("takes a piece at its place, skips one it has, reads before one past it", () => {
    expect(feedAction(10, 10, 20)).toBe("take");
    expect(feedAction(20, 10, 20)).toBe("skip");
    expect(feedAction(10, 15, 20)).toBe("read");
  });
});
