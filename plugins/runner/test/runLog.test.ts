// The Run tab's log (views/runLog.ts, views/tab.ts) against a stand-in shell and backend: the
// `ui-log` a run gets, the stored log read from the start once the widget is ready, the live
// `run.log` events taken once each (a piece the view has is skipped, one past its place makes it
// read what it missed), the end with its divider, a failed run's banner and its error lines, and
// that a read of the list never draws the log again.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeBackend, type FakeScript } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";
import { RETRY_MS, asEnded, asFeed, asPage, asRecord, asTail, findQuery, linkHref } from "../views/logModel.ts";

let shell: FakeShell;
let backend: FakeBackend;

const build: FakeScript = { name: "build", command: "pnpm build", cwd: "web" };

async function start(b: FakeBackend): Promise<void> {
  backend = b;
  shell = new FakeShell(backend.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function send(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

function logCalls(): Record<string, unknown>[] {
  return shell.calls.filter((c) => c.handler === "log").map((c) => c.args);
}

function commands(): { name: string; args: unknown }[] {
  return shell.sent("command").map((m) => ({ name: String(m.name), args: m.args }));
}

/** The text of every line the view appended, in order. */
function appended(): string[] {
  return commands().flatMap((c) => {
    if (c.name !== "append") return [];
    const a = c.args as { text?: string; lines?: { text: string }[] };
    return a.lines ? a.lines.map((l) => l.text) : a.text !== undefined ? [a.text] : [];
  });
}

function running(): FakeBackend {
  const b = new FakeBackend([build]);
  b.runs.push({ id: "x_7", script: "build", owner: { kind: "person" }, state: "running", pid: 18244, startedAt: Date.now() - 5000 });
  return b;
}

const out = (text: string, ts = 1) => ({ stream: "stdout", ts, text });

// Settled, so what the view writes as it is disposed lands in its own shell, not the next test's.
afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("the run's log", () => {
  it("is a ui-log read from the script's folder, with every tool, and reads nothing before it is ready", async () => {
    await start(running());
    const log = shell.one("ui-log");
    expect(log.props).toMatchObject({
      log: "run:x_7", ansi: true, detectLevel: true, cwd: "web",
      toolbar: ["find", "filter", "levels", "time", "wrap", "follow", "copy"],
    });
    // Following is the widget's default, so the person's choice, kept by the shell per log, comes back.
    expect(log.props.follow).toBeUndefined();
    // Named by when it started, never by the run's id.
    expect(log.props.label).toMatch(/^Log of build, run started \d+:\d\d/);
    expect(shell.text()).not.toMatch(/x_7|pid/);
    expect(log.props.feed).toBeUndefined();
    expect(logCalls()).toEqual([]);
  });

  it("reads an empty log from the start, in whole lines, the open one left open", async () => {
    const b = running();
    b.store("x_7", [out("one\ntw", 1), out("o\nthr", 2)]);
    await start(b);
    await send(shell.one("ui-log"), "ready", { first: 0, total: 0, held: 0 });
    expect(logCalls()).toEqual([{ run: "x_7" }]);
    const [lines, open] = commands().filter((c) => c.name === "append");
    expect(lines?.args).toEqual({ lines: [{ text: "one", stream: "stdout", ts: 1 }, { text: "two", stream: "stdout", ts: 1 }] });
    expect(open?.args).toEqual({ text: "thr", stream: "stdout", ts: 2 });
  });

  it("reads a long log in pages", async () => {
    const b = running();
    b.pageRecords = 2;
    b.store("x_7", [out("a\n"), out("b\n"), out("c\n"), out("d\n"), out("e\n")]);
    await start(b);
    await send(shell.one("ui-log"), "ready", { first: 0, total: 0, held: 0 });
    expect(logCalls()).toHaveLength(3);
    expect(appended()).toEqual(["a", "b", "c", "d", "e"]);
  });

  it("takes each live piece once: a piece it has is skipped, one past its place makes it read what it missed", async () => {
    const b = running();
    const first = b.store("x_7", [out("one\n")]);
    await start(b);
    await send(shell.one("ui-log"), "ready", { first: 0, total: 0, held: 0 });
    // The piece read with the page comes as an event too (another window's read, a late event): skipped.
    shell.viewEvent("run.log", first);
    const second = b.store("x_7", [out("two\n")]);
    shell.viewEvent("run.log", second);
    shell.viewEvent("run.log", second);
    await shell.settle();
    expect(appended()).toEqual(["one", "two\n"]);
    // A piece lost on the way: the next one is past the view's place, so it reads from there.
    b.store("x_7", [out("three\n")]);
    const fourth = b.store("x_7", [out("four\n")]);
    shell.viewEvent("run.log", fourth);
    await shell.settle();
    expect(appended()).toEqual(["one", "two\n", "three\nfour\n"]);
    expect(logCalls().at(-1)).toEqual({ run: "x_7", from: second.next });
    // Another run's pieces are not this log's.
    shell.viewEvent("run.log", { ...fourth, run: "x_8", at: fourth.next, next: fourth.next + 10 });
    await shell.settle();
    expect(appended()).toHaveLength(3);
  });

  it("clears a log it holds no place in and reads it again", async () => {
    const b = running();
    b.store("x_7", [out("one\n")]);
    await start(b);
    await send(shell.one("ui-log"), "ready", { first: 1, total: 40, held: 40 });
    expect(commands()[0]?.name).toBe("clear");
    expect(appended()).toEqual(["one"]);
  });

  it("goes on from its place when the node is drawn again", async () => {
    const b = running();
    b.store("x_7", [out("one\n")]);
    await start(b);
    await send(shell.one("ui-log"), "ready", { first: 0, total: 0, held: 0 });
    // Run, History, Run: a new node on the same log.
    await send(shell.one("ui-tabs"), "select", { key: "history" });
    await send(shell.one("ui-tabs"), "select", { key: "run" });
    b.store("x_7", [out("two\n")]);
    await send(shell.one("ui-log"), "ready", { first: 1, total: 1, held: 1 });
    expect(commands().some((c) => c.name === "clear")).toBe(false);
    expect(appended()).toEqual(["one", "two\n"]);
  });

  it("says why when the log cannot be read", async () => {
    const b = running();
    b.logFails = "the logs folder cannot be read";
    await start(b);
    await send(shell.one("ui-log"), "ready", { first: 0, total: 0, held: 0 });
    expect(shell.text()).toContain("The log could not be read: the logs folder cannot be read");
  });

  it("ends with a divider from the stored end, and reads the list again when the run ends", async () => {
    const b = running();
    await start(b);
    const log = shell.one("ui-log");
    await send(log, "ready", { first: 0, total: 0, held: 0 });
    const endedAt = Date.now();
    Object.assign(b.runs[0] as object, { state: "succeeded", exitCode: 0, endedAt });
    const lists = shell.calls.filter((c) => c.handler === "scripts").length;
    b.store("x_7", [out("done\n"), { close: true }, { end: { state: "succeeded", exitCode: 0, endedAt } }]);
    shell.viewEvent("run.ended", { run: b.runs[0], size: b.size("x_7") });
    await shell.settle();
    // The head says how it ended; the log's last line only that it is the end.
    expect(commands().find((c) => c.name === "divider")?.args).toEqual({ label: "End of the run", tone: "neutral" });
    expect(shell.calls.filter((c) => c.handler === "scripts").length).toBeGreaterThan(lists);
  });

  it("keeps the words of an end Papote made: its restart, a worktree ended", async () => {
    for (const [end, label] of [[{ state: "stopped", endedOnRestart: true }, "Ended when Papote restarted"], [{ state: "stopped", endedAt: 5, stoppedBy: "worktree-end" }, "Stopped: worktree ended"]] as const) {
      const b = running();
      b.store("x_7", [{ end }]);
      await start(b);
      await send(shell.one("ui-log"), "ready", { first: 0, total: 0, held: 0 });
      expect(commands().find((c) => c.name === "divider")?.args).toEqual({ label, tone: "neutral" });
      shell.post({ t: "dispose" });
    }
  });

  it("is not drawn again when the list is read again", async () => {
    await start(running());
    const id = shell.one("ui-log").id;
    shell.viewEvent("scripts.changed");
    await shell.settle();
    expect(shell.one("ui-log").id).toBe(id);
  });
});

describe("a failed run", () => {
  it("says it failed with its exit code and last error lines, each finding its line in the log", async () => {
    const b = new FakeBackend([build]);
    const started = Date.now() - 8000;
    b.runs.push({ id: "x_5", script: "build", owner: { kind: "person" }, state: "failed", pid: 9, startedAt: started, endedAt: started + 8000, exitCode: 2 });
    b.tailLines = [{ text: "src/a.ts(3,23): error TS2307: Cannot find module './ui/Toast'.", stream: "stdout" }, { text: "boom", stream: "stderr" }];
    await start(b);
    await shell.settle();
    // One status, in the head: the panel is the lines alone, with no name, code or time of its own.
    expect(shell.text()).toContain("exit code 2 took 8 sec started by you Last error lines src/a.ts");
    expect(shell.text()).not.toMatch(/build failed|after 8 sec|x_5|pid/);
    expect(shell.text().match(/exit code 2/g)).toHaveLength(1);
    expect(shell.text()).toContain("boom");
    const finds = shell.all("ui-icon-button", { label: "Find this line in the log" });
    expect(finds).toHaveLength(2);
    await send(finds[1] as Node, "press");
    expect(commands().at(-1)).toEqual({ name: "find.open", args: { query: "boom" } });
    expect(shell.one("ui-log").props.log).toBe("run:x_5");
  });

  it("shows no panel when the run left no error lines", async () => {
    const b = new FakeBackend([build]);
    const started = Date.now() - 8000;
    b.runs.push({ id: "x_5", script: "build", owner: { kind: "person" }, state: "failed", pid: 9, startedAt: started, endedAt: started + 8000, exitCode: 2 });
    await start(b);
    await shell.settle();
    expect(shell.text()).toContain("exit code 2 took 8 sec started by you");
    expect(shell.text()).not.toContain("Last error lines");
    expect(shell.all("ui-panel", { tone: "danger" })).toEqual([]);
  });

  it("says why its last error lines could not be read, and asks again", async () => {
    const b = new FakeBackend([build]);
    const started = Date.now() - 8000;
    b.runs.push({ id: "x_5", script: "build", owner: { kind: "person" }, state: "failed", pid: 9, startedAt: started, endedAt: started + 8000, exitCode: 2 });
    b.tailLines = [{ text: "boom", stream: "stderr" }];
    let fail = true;
    const handlers = b.handlers();
    const tail = handlers.tail;
    b.handlers = () => ({ ...handlers, tail: (args) => {
      if (fail) throw new Error("the plugin is busy");
      return tail?.(args);
    } });
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"], shouldAdvanceTime: true });
    try {
      await start(b);
      expect(shell.text()).toContain("The last error lines could not be read: the plugin is busy. Trying again.");
      fail = false;
      await vi.advanceTimersByTimeAsync(RETRY_MS);
      await shell.settle();
    } finally {
      vi.useRealTimers();
    }
    expect(shell.calls.filter((c) => c.handler === "tail")).toHaveLength(2);
    expect(shell.text()).toContain("boom");
    expect(shell.text()).not.toContain("could not be read");
  });
});

describe("the log's model", () => {
  it("reads records, feeds, pages, ends and tails, and skips what it does not know", () => {
    expect(asRecord({ text: "a", stream: "stderr", ts: 3 })).toEqual({ kind: "chunk", text: "a", stream: "stderr", ts: 3 });
    expect(asRecord({ close: true })).toEqual({ kind: "close", stream: undefined });
    expect(asRecord({ end: { state: "stopped", endedOnRestart: true } })).toEqual({ kind: "end", end: { state: "stopped", exitCode: null, endedAt: null, onRestart: true, stoppedBy: null } });
    expect(asRecord({ end: { state: "stopped", endedAt: 5, stoppedBy: "worktree-end" } })).toEqual({ kind: "end", end: { state: "stopped", exitCode: null, endedAt: 5, onRestart: false, stoppedBy: "worktree-end" } });
    expect(asRecord({ what: 1 })).toBeNull();
    expect(asFeed({ run: "x_1", at: 5, next: 3, records: [] })).toBeNull();
    expect(asFeed({ run: "x_1", at: 0, next: 3, records: [{ close: true }, 7] })?.records).toHaveLength(1);
    expect(asPage({ state: "gone", from: 0, next: 0, size: 0 })).toBeNull();
    expect(asPage({ state: "removed", from: 0, next: 0, size: 0 })?.skipped).toBe(0);
    expect(asEnded({ run: { id: "x_1", script: "a", state: "failed", startedAt: 1 }, size: 9 })?.size).toBe(9);
    expect(asTail({ lines: [{ text: "x", stream: "stdout" }, { text: "" }, 3] })).toEqual([{ text: "x", stream: "stdout" }]);
    expect(asTail({})).toBeNull();
  });

  it("finds a line by its start, without the cut's ellipsis", () => {
    expect(findQuery("boom…")).toBe("boom");
    expect([...findQuery("é".repeat(300))]).toHaveLength(120);
  });

  it("sends a workspace path to Files", () => {
    expect(linkHref({ kind: "path", path: "src/a.ts", resolved: "web/src/a.ts", line: 3, text: "src/a.ts:3", at: 1 })).toContain("files/web/src/a.ts");
    expect(linkHref({ kind: "path", path: "C:\\a.ts", text: "C:\\a.ts", at: 1 })).toBeNull();
    expect(linkHref({ kind: "url", href: "https://a", text: "https://a", at: 1 })).toBeNull();
  });
});
