// What the QA tab does when a read fails (views/failures.ts; plugin authoring guide › Failures and
// starts go through toasts): a danger toast with what failed, the backend's words and Retry, the
// page saying QA is not loaded in the muted state, and nothing drawn in red. A write that runs on
// says so, then how it ended, in one toast.

import { afterEach, describe, expect, it, vi } from "vitest";
import { SLOW_MS } from "@papote/plugin/view";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";
import { bug, lastRun, signIn } from "./fixtures.ts";
import { rowKeys, showRows } from "./harness.ts";

let shell: FakeShell;
let backend: FakeBackend;

afterEach(() => vi.useRealTimers());

async function start(handlers: Record<string, Handler>): Promise<void> {
  shell = new FakeShell(handlers);
  backend.shell = shell;
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init("shell.tab", { tab: "qa", path: [], query: {} });
  await shell.settle();
  await showRows(shell);
  expect(shell.refused).toEqual([]);
}

function setup(): Record<string, Handler> {
  backend = new FakeBackend([signIn], [lastRun], [bug]);
  return backend.handlers();
}

const changed = async () => {
  shell.viewEvent("changed", {});
  await shell.settle();
};
const WHY = "Could not read the QA scenarios: denied";

describe("the tab when the scenarios cannot be read", () => {
  it("tells it in a toast with Retry and says QA not loaded in the page, once for the same failure", async () => {
    const handlers = setup();
    const real = handlers.scenarios as Handler;
    let broken = true;
    handlers.scenarios = (a) => {
      if (broken) throw new Error("denied");
      return real(a);
    };
    await start(handlers);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "qa-tab-load", tone: "danger", text: WHY, action: { label: "Retry" } })]);
    expect(shell.one("ui-empty").props).toEqual({ title: "QA not loaded" });
    expect(shell.text()).not.toContain("denied");
    expect(shell.reds()).toEqual([]);
    await changed();
    expect(shell.toasts()).toHaveLength(1);
    // The person's Retry tells it again, in the toast's place; then it works.
    shell.event(shell.byText("ui-button", "Retry"), "press", null);
    await shell.settle();
    expect(shell.toasts().map((t) => t.id)).toEqual(["qa-tab-load", "qa-tab-load"]);
    broken = false;
    shell.pressToast("qa-tab-load");
    await shell.settle();
    await showRows(shell);
    expect(shell.all("ui-empty")).toEqual([]);
    expect(rowKeys(shell)).toEqual(["sign-in"]);
  });

  it("keeps what it read when a later read fails or answers something else", async () => {
    await start(setup());
    shell.handlers.findings = () => ({ nope: true });
    await changed();
    expect(shell.told("danger")).toEqual(["Could not read the QA scenarios: the backend answered something else"]);
    expect(rowKeys(shell)).toEqual(["sign-in"]);
    expect(shell.all("ui-empty")).toEqual([]);
    expect(shell.text()).not.toContain("answered something else");
    shell.handlers.scenarios = () => { throw new Error("denied"); };
    await changed();
    expect(shell.told("danger").at(-1)).toBe(WHY);
    expect(shell.reds()).toEqual([]);
  });

  it("refuses answers that are not what the backend sends", async () => {
    const bads: unknown[] = [
      { scenarios: [{ id: "x" }], problems: [] },
      { scenarios: [], problems: [{ file: 1 }] },
      { scenarios: [{ ...signIn, last: { runId: "r", state: "odd", findingCount: 0, startedAt: 1 } }], problems: [] },
      "x",
    ];
    for (const bad of bads) {
      const handlers = setup();
      handlers.scenarios = () => bad;
      await start(handlers);
      expect(shell.one("ui-empty").props).toEqual({ title: "QA not loaded" });
    }
    const handlers = setup();
    handlers.runs = () => ({ runs: [{ id: "r" }] });
    await start(handlers);
    expect(shell.one("ui-empty").props).toEqual({ title: "QA not loaded" });
  });

  it("tells the runs of the selected scenario that cannot be read, and keeps the scenarios", async () => {
    await start(setup());
    shell.handlers.runs = () => { throw new Error("denied"); };
    await changed();
    expect(shell.told("danger")).toEqual(["Could not read the QA scenarios: denied"]);
    expect(rowKeys(shell)).toEqual(["sign-in"]);
    expect(shell.reds()).toEqual([]);
  });
});

describe("a change that runs on", () => {
  it("says it started only once it has run for a while, then how it ended, in the same toast", async () => {
    const handlers = setup();
    let answer: () => void = () => undefined;
    const real = handlers.restore as Handler;
    handlers.restore = (a) => new Promise((resolve) => { answer = () => resolve(real(a)); });
    backend.findings[0]!.state = "ignored";
    await start(handlers);
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"], now: Date.now() });
    const turn = async (ms = 0): Promise<void> => {
      await vi.advanceTimersByTimeAsync(ms);
      for (let i = 0; i < 12; i += 1) await vi.advanceTimersByTimeAsync(1);
    };
    // The ignored finding is in its run's results, with Restore.
    shell.event(shell.byText("ui-button", "Restore"), "press", null);
    await turn(SLOW_MS);
    expect(shell.toasts().map((t) => [t.id, t.tone, t.text])).toEqual([["qa-restore", "neutral", "Restoring Save does nothing…"]]);
    answer();
    await turn();
    expect(shell.toasts().at(-1)).toMatchObject({ id: "qa-restore", text: "Restored Save does nothing." });
    expect(shell.refused).toEqual([]);
  });
});
