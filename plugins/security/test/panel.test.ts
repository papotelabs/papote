// The Security plugin's Dashboard panel (views/panel/findings.ts) against a stand-in shell and its
// backend's `summary`: what it draws from the counts and states, its links, its empty states (no
// open finding only once the leak checks read the repository, else why not) and error state, and
// when it reads again (shown again, the plugin's own event, Try again). It never calls
// anything but `summary`, so it never starts a scan.

import { describe, expect, it, vi } from "vitest";
import { asSummary, checksLine, notLooked, severityTone, totalOpen, type Summary } from "../views/panel/model.ts";
import { FakeShell, type Node } from "./fakeShell.ts";

type Obj = Record<string, unknown>;

const sections = (counts: Partial<Record<string, [number, string | null]>> = {}): Obj[] =>
  ["secrets", "dependencies", "code", "infrastructure"].map((section) => {
    const [open, severity] = counts[section] ?? [0, null];
    return { section, open, severity };
  });
const scan = (id: string, more: Obj = {}): Obj => ({ id, label: id.toUpperCase(), on: true, state: "done", fresh: true, ...more });
const summary = (more: Obj = {}): Obj => ({
  sections: sections({ secrets: [2, null], dependencies: [3, "high"] }),
  scans: [scan("gitleaks"), scan("semgrep", { state: "notRun", fresh: null }), scan("osv", { state: "done", fresh: false }), scan("trivy", { on: false, state: "notRun" })],
  checks: { state: "done" },
  truncated: false,
  ...more,
});

let shell: FakeShell;

/** A shell whose `settle` does not wait for a call the test holds on purpose. */
class HoldingShell extends FakeShell {
  protected override settleWaitsForCalls = false;
}

async function start(handlers: Record<string, (args: Obj) => unknown>, locale = "en", Shell: typeof FakeShell = FakeShell): Promise<void> {
  shell = new Shell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/panel/findings.ts");
  shell.post({ t: "init", api: 1, slot: "dashboard.panel", context: { instance: "p1", dashboard: "main", columns: 1, rows: 3, config: {} }, theme: { mode: "light", tokens: {} }, locale, size: "regular" });
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function post(message: unknown): Promise<void> {
  shell.post(message);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string): Promise<void> {
  shell.event(n, name);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const count = (): number => shell.calls.filter((c) => c.handler === "summary").length;
const hrefs = (): unknown[] => shell.all("ui-link").map((n) => n.props.href);

describe("the panel's model", () => {
  it("reads a summary, keeping the four sections in order and leaving out what it cannot read", () => {
    const read = asSummary({
      sections: [{ section: "code", open: 4, severity: "critical" }, { section: "secrets", open: -1, severity: "weird" }, "x"],
      scans: [scan("a"), { id: 3 }, null, scan("b", { on: "yes", fresh: "no" })],
      checks: { state: "sleeping" },
      image: { state: "building" },
      truncated: true,
    });
    expect(read?.sections).toEqual([
      { section: "secrets", open: 0, severity: null },
      { section: "dependencies", open: 0, severity: null },
      { section: "code", open: 4, severity: "critical" },
      { section: "infrastructure", open: 0, severity: null },
    ]);
    expect(read?.scans.map((s) => [s.id, s.on, s.fresh])).toEqual([["a", true, true], ["b", false, null]]);
    // An unknown state is no read: never "done", which would let "No open findings" be said.
    expect(read?.checks).toBe("notRun");
    expect(asSummary({ sections: [], scans: [] })?.checks).toBe("notRun");
    expect(read?.image).toBe("building");
    expect(read?.truncated).toBe(true);
    expect(asSummary({ sections: [], scans: [], image: { state: "ready" }, checks: null })?.image).toBeNull();
    expect(asSummary(null)).toBeNull();
    expect(asSummary({ sections: [] })).toBeNull();
  });

  it("says which scanners that are on have not looked at the current commit, and why", () => {
    const states = ["done", "running", "queued", "notRun", "stopped", "interrupted", "unavailable", "failed", "other"];
    const s = asSummary({ sections: [], scans: states.map((state) => scan(state, { state, fresh: state === "done" })).concat([scan("off", { on: false, state: "failed" })]) }) as Summary;
    expect(notLooked(s).map((n) => [n.id, n.word, n.state])).toEqual([
      ["running", "running", "running"],
      ["queued", "starting", "pending"],
      ["notRun", "notRun", "idle"],
      ["stopped", "stopped", "stopped"],
      ["interrupted", "interrupted", "warning"],
      ["unavailable", "unavailable", "error"],
      ["failed", "failed", "failed"],
      ["other", "failed", "failed"],
    ]);
    expect(totalOpen(asSummary(summary()) as Summary)).toBe(5);
  });

  it("tells the checks' state and the severities' tones", () => {
    const of = (state: string) => checksLine(asSummary({ sections: [], scans: [], checks: { state } }) as Summary);
    expect(["running", "notRun", "failed", "interrupted", "done"].map((state) => of(state)?.word ?? null)).toEqual(["running", "notRun", "failed", "interrupted", null]);
    expect((["critical", "high", "medium", "low"] as const).map(severityTone)).toEqual(["danger", "danger", "warning", "neutral"]);
  });
});

describe("the Security panel", () => {
  it("counts the open findings of each section with the worst severity, each opening the Security tab", async () => {
    await start({ summary: () => summary() });
    expect(shell.calls).toEqual([{ handler: "summary", args: {} }]);
    expect(shell.all("ui-list-item").map((n) => [n.props.key, n.props.dim])).toEqual([
      ["secrets", false], ["dependencies", false], ["code", true], ["infrastructure", true],
      ["semgrep", undefined], ["osv", undefined],
    ]);
    const text = shell.text();
    expect(text).toContain("2 open");
    expect(text).toContain("3 open");
    expect(text).toContain("high");
    expect(text).toContain("not run");
    expect(text).toContain("out of date");
    expect(shell.all("ui-list-item").map((n) => n.props.label).filter(Boolean)).toEqual(["SEMGREP", "OSV"]);
    expect(shell.all("ui-badge").map((n) => n.props.tone)).toEqual(["neutral", "danger", "danger"]);
    // Each section opens the tab on itself; the footer opens the tab.
    expect(hrefs()).toEqual(["papote:security", "papote:security?section=dependencies", "papote:security?section=code", "papote:security?section=infrastructure", "papote:security"]);
  });

  it("says when nothing is open, when every scanner has read the commit, and the leak checks not run", async () => {
    await start({ summary: () => summary({ sections: sections(), scans: [scan("gitleaks")], truncated: true }) });
    expect(shell.one("ui-empty").props.title).toBe("No open findings");
    expect(shell.text()).toContain("Every scanner that is on has read the current commit.");
    expect(shell.text()).not.toContain("left out");
    await start({ summary: () => summary({ checks: { state: "notRun" }, truncated: true }) });
    expect(shell.one("ui-list-item", { key: "checks" }).props.label).toBe("Leak checks");
    expect(shell.text()).toContain("Some findings past a check's limit were left out.");
  });

  it("never says nothing is open while the leak checks have not read the repository, and says why and what to do", async () => {
    const expected: [string, string, string][] = [
      ["notRun", "Nothing checked yet", "Opening the Security tab runs the leak checks."],
      ["running", "The leak checks are reading the repository", "What they find shows here once they end."],
      ["failed", "The leak checks failed", "The Security tab says why; Scan again there runs them again."],
      ["interrupted", "The leak checks were cut short", "The plugin was restarted while they ran: Scan again in the Security tab reads the repository."],
    ];
    for (const [state, title, text] of expected) {
      // A workspace nothing looked at: no finding, every scanner off.
      await start({ summary: () => summary({ sections: sections(), scans: [scan("gitleaks", { on: false, state: "notRun" })], checks: { state } }) });
      expect(shell.one("ui-empty").props).toMatchObject({ title, text, icon: "shield" });
      expect(shell.text()).not.toContain("No open findings");
      // The lists under it stay: the leak checks' line, every scanner off, Open Security.
      expect(shell.one("ui-list-item", { key: "checks" }).props.label).toBe("Leak checks");
      expect(shell.text()).toContain("Every scanner is off");
      expect(hrefs()).toContain("papote:security");
    }
    await start({ summary: () => summary({ sections: sections(), scans: [scan("gitleaks")], checks: { state: "done" } }) });
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No open findings", icon: "shield-check" });
    // Open findings are counted whatever the checks' state.
    await start({ summary: () => summary({ checks: { state: "notRun" } }) });
    expect(shell.all("ui-empty")).toEqual([]);
    expect(shell.text()).toContain("3 open");
  });

  it("never says nothing is open while a scanner that is on has not looked, and keeps the list of those", async () => {
    for (const state of ["interrupted", "failed", "notRun", "running"]) {
      await start({ summary: () => summary({ sections: sections(), scans: [scan("gitleaks"), scan("osv", { state, fresh: null })], checks: { state: "done" } }) });
      expect(shell.one("ui-empty").props).toMatchObject({ title: "Nothing open so far", text: "Some scanners that are on have not read the repository as it is now: what they would find is not counted.", icon: "shield" });
      expect(shell.text()).not.toContain("No open findings");
      expect(shell.all("ui-list-item").map((n) => n.props.label).filter(Boolean)).toEqual(["OSV"]);
      // The way to the tab is in the empty state, not repeated under it.
      expect(hrefs()).toEqual(["papote:security"]);
    }
  });

  it("says every scanner is off, with a link to the plugin's settings", async () => {
    await start({ summary: () => summary({ scans: [scan("gitleaks", { on: false, state: "notRun" })] }) });
    expect(shell.text()).toContain("Every scanner is off");
    expect(hrefs()).toContain("papote:settings/plugins/plugin/security");
    expect(shell.text()).not.toContain("Every scanner that is on");
  });

  it("says while the scanners image is built, and when its build failed", async () => {
    await start({ summary: () => summary({ image: { state: "building" } }) });
    expect(shell.all("ui-status").map((n) => n.props.state)).toContain("running");
    expect(shell.text()).toContain("Building the scanners image");
    await start({ summary: () => summary({ image: { state: "failed" } }) });
    expect(shell.text()).toContain("The scanners image could not be built");
  });

  it("reads again on its own event and when shown again, and draws only what changed", async () => {
    let answer = summary();
    await start({ summary: () => answer });
    expect(count()).toBe(1);
    const drawn = shell.records.length;
    shell.viewEvent("findings.changed", { why: "scans" });
    await shell.settle();
    expect(count()).toBe(2);
    expect(shell.records.length).toBe(drawn);
    shell.viewEvent("something.else", {});
    await shell.settle();
    expect(count()).toBe(2);
    answer = summary({ sections: sections() });
    await post({ t: "hidden" });
    await post({ t: "visible" });
    expect(count()).toBe(3);
    // Semgrep has not run and OSV is out of date: nothing open is not all clear.
    expect(shell.one("ui-empty").props.title).toBe("Nothing open so far");
  });

  it("tells a failed read in a toast with Retry, says Findings not loaded, and keeps what it read before", async () => {
    let fail = true;
    await start({
      summary: () => {
        if (fail) throw new Error("not a Git repository");
        return summary();
      },
    });
    const toasts = () => shell.sent("toast").map((t) => [t.id, t.tone, t.text]);
    expect(toasts()).toEqual([["security-panel-findings", "danger", "The findings could not be read: not a Git repository"]]);
    expect(shell.text()).toContain("Findings not loaded");
    expect(shell.text()).not.toContain("not a Git repository");
    // Read again by itself, failing the same: not told twice. The person's Retry tells it again.
    shell.viewEvent("findings.changed", {});
    await shell.settle();
    expect(toasts()).toHaveLength(1);
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(toasts()).toHaveLength(2);
    fail = false;
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(shell.text()).toContain("3 open");
    fail = true;
    shell.viewEvent("findings.changed", {});
    await shell.settle();
    expect(toasts()).toHaveLength(3);
    expect(shell.text()).toContain("3 open");
    await start({ summary: () => ({ nothing: true }) });
    expect(shell.sent("toast")[0]?.text).toContain("cannot read");
  });

  it("tells the failure of a Retry pressed during an automatic read, not the automatic read's", async () => {
    // Each read after the first waits until the test ends it; `settle` does not wait for them.
    const pending: { fail: (e: Error) => void }[] = [];
    let first = true;
    await start(
      {
        summary: () => {
          if (first) {
            first = false;
            throw new Error("not a Git repository");
          }
          return new Promise((_resolve, reject) => { pending.push({ fail: reject }); });
        },
      },
      "en",
      HoldingShell,
    );
    const toasts = () => shell.sent("toast").length;
    expect(toasts()).toBe(1);
    // An automatic read starts; Retry while it runs waits for the next read.
    shell.viewEvent("findings.changed", {});
    await vi.waitFor(() => { expect(pending).toHaveLength(1); });
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(count()).toBe(2);
    // The automatic read fails the same way: not told again, and the person's request stays queued.
    pending[0]?.fail(new Error("not a Git repository"));
    await vi.waitFor(() => { expect(pending).toHaveLength(2); });
    await shell.settle();
    expect(toasts()).toBe(1);
    // The read the person asked for fails the same way: told, since they asked.
    pending[1]?.fail(new Error("not a Git repository"));
    await vi.waitFor(() => { expect(toasts()).toBe(2); });
    expect(shell.sent("toast").at(-1)?.text).toBe("The findings could not be read: not a Git repository");
  });

  it("shows the first read as an empty state with a spinner, and one way on in each empty state", async () => {
    let answer: (value: unknown) => void = () => {};
    shell = new FakeShell({ summary: () => new Promise((resolve) => { answer = resolve; }) });
    shell.install();
    vi.resetModules();
    await import("../views/panel/findings.ts");
    shell.post({ t: "init", api: 1, slot: "dashboard.panel", context: {}, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" });
    await vi.waitFor(() => { expect(shell.calls).toHaveLength(1); });
    expect(shell.one("ui-empty").props.title).toBe("Reading the last scans…");
    expect(shell.one("ui-spinner").props.label).toBe("Reading the last scans…");
    // Nothing checked yet: the empty state carries the link to the tab, and no footer repeats it.
    answer(summary({ sections: sections(), checks: { state: "notRun" } }));
    await shell.settle();
    const empty = shell.one("ui-empty");
    expect([...shell.walk(empty.id)].filter((n) => n.tag === "ui-link").map((n) => n.props.href)).toEqual(["papote:security"]);
    expect(hrefs()).toEqual(["papote:security"]);
  });

  it("draws again in the new locale", async () => {
    await start({ summary: () => summary() }, "fr");
    const drawn = shell.records.length;
    await post({ t: "init", api: 1, slot: "dashboard.panel", context: { columns: 1 }, theme: { mode: "light", tokens: {} }, locale: "de", size: "compact" });
    expect(shell.records.length).toBeGreaterThan(drawn);
    expect(count()).toBe(1);
  });
});
