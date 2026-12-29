// The Security tab while something runs: it polls `scans` (the states alone), never redraws the
// findings pane or an open dialog for it, and reads the findings again only when a result changed.
// Also: a Stop that failed stays said, and the tab follows the locale and the size. The poller's
// timer is faked, so `flush` stands in for the shell's settle.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FakeShell } from "./fakeShell.ts";

type Obj = Record<string, unknown>;

const scan = (id: string, label: string, more: Obj = {}): Obj => ({ id, label, on: true, state: "notRun", ...more });

let shell: FakeShell;
let calls: string[];
let states: Obj;
let full: Obj;
let stopFails = false;
let scansFail: string | null = null;

function fixture(): void {
  states = {
    scans: [scan("gitleaks", "Gitleaks"), scan("semgrep", "Semgrep", { state: "running", step: "the source", says: "Running." })],
    checks: { state: "done", finishedAt: Date.UTC(2026, 11, 8, 13, 5) },
  };
  full = {
    ...states,
    notes: [],
    findings: [{ id: "aaaaaaaaaaaaaaaa", kind: "committed", path: "config/.env", what: "credential file", foundBy: ["plugin"] }],
  };
}

/** Lets the faked timers and the view's promises run, as the shell's settle would. */
async function flush(ms = 1): Promise<void> {
  for (let i = 0; i < 40; i += 1) await vi.advanceTimersByTimeAsync(ms);
}

async function start(size = "wide", locale = "en"): Promise<void> {
  calls = [];
  shell = new FakeShell({
    findings: () => {
      calls.push("findings");
      return full;
    },
    runAll: () => {
      calls.push("runAll");
      return full;
    },
    scans: () => {
      calls.push("scans");
      if (scansFail !== null) throw new Error(scansFail);
      return states;
    },
    stop: () => {
      calls.push("stop");
      if (stopFails) throw new Error("the engine is gone");
      return {};
    },
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(size, locale);
  await flush();
  expect(shell.refused).toEqual([]);
}

/** The next poll, ten seconds on. */
async function poll(): Promise<void> {
  await vi.advanceTimersByTimeAsync(10_000);
  await flush();
}

const chips = (): string[] => shell.all("ui-chip").map((n) => n.id);

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  stopFails = false;
  scansFail = null;
  fixture();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("the Security tab while a scanner runs", () => {
  it("polls the states alone and keeps the findings pane as it is", async () => {
    await start();
    const before = chips();
    states = { ...states, scans: [scan("gitleaks", "Gitleaks"), scan("semgrep", "Semgrep", { state: "running", step: "the tests", says: "Running." })] };

    await poll();

    expect(calls).toEqual(["findings", "scans"]);
    // What runs is a spinner's line: the shell draws its label.
    expect(shell.all("ui-spinner").map((n) => n.props.label)).toContain("Semgrep: Running. Now: the tests.");
    expect(chips()).toEqual(before);
  });

  it("keeps an open Mark safe dialog, and what is typed in it, through a poll", async () => {
    await start();
    shell.event(shell.find("ui-button", (n) => shell.textOf(n) === "Mark safe…"), "press", null);
    await flush();
    const area = shell.one("ui-text-area");
    shell.event(area, "input", { value: "a fixture" });
    await flush();
    states = { ...states, scans: [scan("gitleaks", "Gitleaks"), scan("semgrep", "Semgrep", { state: "running", step: "more", says: "Running." })] };

    await poll();

    expect(shell.one("ui-text-area").id).toBe(area.id);
    expect(shell.one("ui-form-dialog").props.submitDisabled).toBe(false);
  });

  it("reads the findings again when a scanner ends, and stops polling once nothing runs", async () => {
    await start();
    states = { ...states, scans: [scan("gitleaks", "Gitleaks"), scan("semgrep", "Semgrep", { state: "done", fresh: true, findings: 0, finishedAt: 1 })] };
    full = { ...full, ...states };

    await poll();
    await poll();

    expect(calls).toEqual(["findings", "scans", "findings"]);
  });

  it("tells why Stop failed in a toast, not in the layout, and reads again", async () => {
    stopFails = true;
    await start();

    shell.event(shell.find("ui-button", (n) => shell.textOf(n) === "Stop"), "press", null);
    await flush();

    expect(calls).toEqual(["findings", "stop", "findings"]);
    expect(shell.sent("toast").map((t) => [t.id, t.tone, t.text])).toEqual([["security-tab-action", "danger", "Could not stop: the engine is gone"]]);
    expect(shell.text()).not.toContain("Could not stop");
  });

  it("tells a poll's failure once in a toast, and keeps what it read", async () => {
    await start();
    scansFail = "the backend restarted";
    await poll();
    await poll();
    expect(shell.sent("toast").map((t) => t.text)).toEqual(["Could not read the findings: the backend restarted"]);
    expect(shell.text()).toContain("credential file");
  });
});

describe("the Security tab's locale and size", () => {
  it("writes the time the checks ended in the locale, and has no pane for the list when compact", async () => {
    await start("compact", "de-DE");

    const time = new Intl.DateTimeFormat("de-DE", { dateStyle: "medium", timeStyle: "short" }).format(new Date(Date.UTC(2026, 11, 8, 13, 5)));
    const today = new Intl.DateTimeFormat("de-DE", { timeStyle: "short" }).format(new Date(Date.UTC(2026, 11, 8, 13, 5)));
    expect([time, today].some((t) => shell.text().includes(`read at ${t}`))).toBe(true);
    expect(shell.all("ui-splitter")).toEqual([]);
    expect(shell.one("ui-select").props.value).toBe("all");
  });
});
