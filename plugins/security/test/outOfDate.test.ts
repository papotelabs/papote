// Leak checks that read an older commit (HEAD moved since they ended) claim no zero anywhere: not
// in the tab (list, compact select, chips, empty state, wand, badges) nor in the Dashboard panel;
// they say so plainly and offer Scan again, and what they found stays shown as of their read. Also:
// a change of a scanner's freshness reads the findings again, and the empty state's Scan again is
// disabled while a read the person asked for is pending.

import { describe, expect, it, vi } from "vitest";
import { BUILTIN, asStates, claimsZero, coverage, resultKey } from "../views/model.ts";
import { allRead, asSummary, checksLine, type Summary } from "../views/panel/model.ts";
import { FakeShell, type Node } from "./fakeShell.ts";

type Obj = Record<string, unknown>;

const at = Date.UTC(2026, 11, 30, 14, 5);
const outOfDate = { state: "outOfDate", finishedAt: at, commit: "abc1234" };
const env = { id: "aaaaaaaaaaaaaaaa", kind: "committed", path: ".env", what: "environment file", foundBy: ["plugin"], pushed: false };
const gitleaks = (more: Obj = {}): Obj => ({ id: "gitleaks", label: "Gitleaks", on: true, state: "done", fresh: true, findings: 0, finishedAt: 1, ...more });
const base = (more: Obj = {}): Obj => ({ truncated: false, notes: [], checks: outOfDate, scans: [], findings: [], ...more });

/** A shell whose `settle` does not wait for a call the test holds on purpose. */
class HoldingShell extends FakeShell {
  protected override settleWaitsForCalls = false;
}

let shell: FakeShell;
let answer: Obj;
let calls: Obj[];
/** Set while a `findings` call is held: answers it. */
let release: (() => void) | null = null;
let hold = false;

async function start(size = "wide", Shell: typeof FakeShell = FakeShell): Promise<void> {
  calls = [];
  shell = new Shell({
    findings: (a) => {
      calls.push(a);
      if (!hold) return answer;
      return new Promise((resolve) => {
        release = () => resolve(answer);
      });
    },
    scans: () => answer,
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const rows = (): string[] => shell.all("ui-list-item").map((n) => `${String(n.props.label)}: ${shell.textOf(n)}`);
const chips = (): unknown[] => shell.all("ui-chip").map((n) => n.props.label);
const empty = (): Node => shell.one("ui-empty");
const inEmpty = (text: string): Node => shell.find("ui-button", (n) => shell.textOf(n) === text && [...shell.walk(empty().id)].includes(n));
const wand = (): unknown => shell.one("ui-stack", { menu: "security.findings" }).props.menuContext;

describe("leak checks of an older commit", () => {
  it("are read as not read: no zero for them, alone or under All scanners", () => {
    const states = asStates({ checks: outOfDate, scans: [gitleaks()] });
    expect(states.checks).toEqual(outOfDate);
    expect(coverage(states, BUILTIN)).toEqual({ read: false, noneOn: false, unread: [{ id: BUILTIN, state: "outOfDate" }] });
    expect(claimsZero(states, "all")).toBe(false);
    expect(claimsZero(states, "gitleaks")).toBe(true);
  });

  it("claim no zero anywhere in the tab, say so, and offer Scan again", async () => {
    answer = base({ scans: [gitleaks()] });
    await start();
    expect(rows()).toEqual(["All scanners: ", "Leak checks: out of date", "Gitleaks: done 0 findings"]);
    expect(chips()).toEqual(["Secrets", "Dependencies", "Code", "Infrastructure"]);
    expect(empty().props).toMatchObject({ title: "The repository was not checked", text: "Out of date: the leak checks read an older commit, so an empty list does not mean it is clean now." });
    expect(shell.text()).not.toContain("Nothing found here");
    expect(wand()).toEqual({ open: "none counted yet: not every check has read the repository as it is now" });
    // Under All scanners, a line with its own Scan again.
    expect(shell.find("ui-button", (n) => shell.textOf(n) === "Scan again" && n.props.emphasis === "low")).toBeTruthy();

    await act(inEmpty("Scan again"), "press");
    expect(calls.at(-1)).toEqual({ refresh: true });

    await act(shell.one("ui-item-list"), "select", { key: BUILTIN, selected: [BUILTIN] });
    expect(shell.all("ui-callout").map((n) => shell.textOf(n)).join(" ")).toContain("Leak checks: read at an older commit.");
    // Gitleaks's badge alone: it read the current commit, the leak checks did not.
    const succeeded = shell.all("ui-status").filter((n) => n.props.state === "succeeded");
    expect(succeeded.length).toBe(1);
    expect(shell.textOf(shell.find("ui-list-item", (n) => n.props.label === "Gitleaks"))).toContain(shell.textOf(succeeded[0] as Node));
  });

  it("keep what they found shown, as of their read", async () => {
    answer = base({ findings: [env] });
    await start();
    expect(rows()).toEqual(["All scanners: 1 finding", "Leak checks: out of date 1 finding"]);
    expect(shell.text()).toContain("environment file");
    expect(shell.text()).toContain("These findings are from the read at");
    expect(shell.text()).toContain("Not read as it is now: the leak checks (out of date).");
  });

  it("give the compact select no count", async () => {
    answer = base({ scans: [gitleaks()] });
    await start("compact");
    const options = (shell.one("ui-select", { label: "Scanners" }).props.options as { label: string }[]).map((o) => o.label);
    expect(options).toEqual(["All scanners", "Leak checks · out of date", "Gitleaks · done · 0 findings"]);
  });

  it("are no read in the Dashboard panel either", () => {
    const summary = asSummary({ sections: [], scans: [], checks: { state: "outOfDate" } }) as Summary;
    expect(summary.checks).toBe("outOfDate");
    expect(checksLine(summary)).toEqual({ word: "outOfDate", state: "warning" });
    expect(allRead(summary)).toBe(false);
  });
});

describe("the Dashboard panel when the leak checks read an older commit", () => {
  it("does not say No open findings, and says why", async () => {
    const panel = new FakeShell({ summary: () => ({ sections: [], scans: [], checks: { state: "outOfDate" }, truncated: false }) });
    panel.install();
    vi.resetModules();
    await import("../views/panel/findings.ts");
    panel.post({ t: "init", api: 1, slot: "dashboard.panel", context: { instance: "p1", dashboard: "main", columns: 1, rows: 3, config: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" });
    await panel.settle();
    expect(panel.refused).toEqual([]);
    expect(panel.one("ui-empty").props).toMatchObject({ title: "The leak checks read an older commit" });
    expect(panel.text()).not.toContain("No open findings");
    expect(panel.text()).toContain("out of date");
  });
});

describe("what reads the findings again", () => {
  it("counts a scanner's freshness and the commit the leak checks read", () => {
    const key = (scan: Obj, checks: Obj = { state: "done", finishedAt: at }) => resultKey(asStates({ scans: [scan], checks }));
    expect(key(gitleaks({ fresh: false }))).not.toBe(key(gitleaks()));
    expect(key(gitleaks(), { ...outOfDate, state: "done" })).not.toBe(key(gitleaks(), { ...outOfDate, state: "done", commit: "def5678" }));
  });

  it("disables the empty state's Scan again while the read the person asked for is pending", async () => {
    answer = base({ checks: { state: "interrupted" } });
    hold = false;
    await start("wide", HoldingShell);
    expect(inEmpty("Scan again").props.disabled).toBe(false);
    hold = true;
    await act(inEmpty("Scan again"), "press");
    expect(inEmpty("Scan again").props.disabled).toBe(true);
    hold = false;
    release?.();
    await shell.settle();
    expect(inEmpty("Scan again").props.disabled).toBe(false);
  });
});
