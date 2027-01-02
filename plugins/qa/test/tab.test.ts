// The QA tab (views/tab.ts) against a stand-in shell and backend: the scenario list and its filter, the
// selected scenario with its results and their findings and evidence, the empty and compact states,
// and the redraw on the backend's `changed` (and the core's `conversations.changed` while a run goes on). The form and Delete: test/scenarioForm.test.ts; Run:
// test/runScenarios.test.ts; the findings of every run: test/findingsView.test.ts.

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, boot, changed, header, rowKeys, showRows } from "./harness.ts";
import { lastRun, reset, runningRun, signIn } from "./fixtures.ts";
import type { FakeShell } from "./fakeShell.ts";

afterEach(() => vi.useRealTimers());

const list = (shell: FakeShell) => shell.all("ui-tree")[0]!;
const choose = (shell: FakeShell, id: string) => act(shell, list(shell), "select", { selected: [id], via: "click" });
const filterField = (shell: FakeShell) => shell.one("ui-text-field", { label: "Filter" });
const buttons = (shell: FakeShell, label: string) => shell.all("ui-button").filter((b) => shell.textOf(b) === label);

describe("the scenario list", () => {
  it("draws the header, the scenarios with their last result, and the first scenario in the centre", async () => {
    const { shell } = await boot();
    expect(shell.one("ui-page-header", { title: "QA" })).toBeTruthy();
    expect(shell.textOf(header(shell).runAll)).toBe("Run all (3)");
    expect(shell.textOf(header(shell).fixAll)).toBe("Fix all (2)");
    expect(rowKeys(shell)).toEqual(["sign-in", "sign-out", "reset-password"]);
    const rows = shell.all("ui-list-item");
    expect(rows.map((r) => r.props.label)).toEqual(["Sign in", "Sign out", "Reset password"]);
    // The tags are the filter's chips and the detail's, not the row's: a virtual row is one line.
    expect(shell.textOf(rows[0]!)).not.toContain("auth, smoke");
    expect(shell.textOf(rows[0]!)).toContain("Failed · 3 findings");
    expect(shell.textOf(rows[1]!)).toContain("Passed");
    expect(shell.textOf(rows[2]!)).toContain("Never run");
    // A proposed scenario's row carries no mark: its detail says it was proposed.
    expect(shell.textOf(rows[2]!)).not.toContain("Proposed");
    expect(shell.all("ui-badge").filter((b) => b.props.icon === "sparkles")).toEqual([]);
    expect(shell.one("ui-icon-button", { label: "Run Sign in" })).toBeTruthy();
    expect(list(shell).props.selected).toEqual(["sign-in"]);
    expect(shell.one("ui-page-header", { title: "Sign in" })).toBeTruthy();
    expect(shell.reds()).toEqual([]);
    expect(shell.toasts()).toEqual([]);
  });

  it("shows Running for a pending or running last run, and Failed for a stopped or failed one", async () => {
    const running = { ...lastRun, id: "r_9", state: "pending" as const, findingIds: [], startedAt: lastRun.startedAt + 10 };
    const { shell } = await boot({ runs: [lastRun, running, { ...lastRun, id: "r_8", scenario: "sign-out", state: "failed", findingIds: [] }] });
    const rows = shell.all("ui-list-item");
    expect(shell.textOf(rows[0]!)).toContain("Running");
    expect(shell.textOf(rows[1]!)).toMatch(/Failed$/);
  });

  it("filters by text (name or tag) and by tags, and counts what Run all would run", async () => {
    const { shell } = await boot();
    await act(shell, filterField(shell), "input", { value: "OUT" });
    expect(rowKeys(shell)).toEqual(["sign-out"]);
    expect(shell.textOf(header(shell).runAll)).toBe("Run all (1)");
    await act(shell, filterField(shell), "input", { value: "billing" });
    expect(rowKeys(shell)).toEqual(["reset-password"]);
    await act(shell, filterField(shell), "input", { value: "zzz" });
    expect(rowKeys(shell)).toEqual([]);
    expect(shell.text()).toContain("No scenario matches the filter.");
    expect(header(shell).runAll.props.disabled).toBe(true);
    await act(shell, filterField(shell), "input", { value: "" });
    // A list that was empty asks for its rows again, as the shell does.
    await showRows(shell);
    await act(shell, shell.one("ui-chip", { label: "auth" }));
    expect(rowKeys(shell)).toEqual(["sign-in", "sign-out"]);
    expect(shell.one("ui-chip", { label: "auth" }).props.selected).toBe(true);
    await act(shell, shell.one("ui-chip", { label: "smoke" }));
    expect(rowKeys(shell)).toEqual(["sign-in"]);
    await act(shell, shell.one("ui-chip", { label: "smoke" }));
    await act(shell, shell.one("ui-chip", { label: "auth" }));
    await showRows(shell);
    expect(rowKeys(shell)).toEqual(["sign-in", "sign-out", "reset-password"]);
  });

  it("names the scenario files it could not read, with a link to each", async () => {
    const { shell } = await boot({ prepare: (b) => { b.problems = [{ file: ".papote/qa/scenarios/broken.md", problem: "bad front matter" }]; } });
    expect(shell.text()).toContain("1 scenario file could not be read:");
    expect(shell.one("ui-link", { href: "file:.papote/qa/scenarios/broken.md" })).toBeTruthy();
    expect(shell.text()).toContain("bad front matter");
  });

  it("shows an empty state, with the folder and a New scenario button, before the first scenario", async () => {
    const { shell } = await boot({ scenarios: [], runs: [], findings: [] });
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No QA scenario yet" });
    expect(String(shell.one("ui-empty").props.text)).toContain(".papote/qa/scenarios/");
    expect(shell.all("ui-tree")).toEqual([]);
    await act(shell, shell.byText("ui-button", "New scenario"));
    expect(shell.one("ui-text-field", { label: "Name" })).toBeTruthy();
    expect(shell.all("ui-empty")).toEqual([]);
  });
});

describe("the selected scenario", () => {
  it("shows its script, tags, goal, steps and expected result, with Run, Edit and Delete", async () => {
    const { shell } = await boot();
    const text = shell.text();
    for (const part of ["Script", "Goal", "Check that a user can sign in.", "Steps", "1. Open the app", "3. Submit", "Expected result", "The dashboard shows."]) {
      expect(text).toContain(part);
    }
    expect(shell.one("ui-code", {})).toBeTruthy();
    expect(buttons(shell, "Run")).toHaveLength(1);
    expect(buttons(shell, "Edit")).toHaveLength(1);
    expect(buttons(shell, "Delete")).toHaveLength(1);
  });

  it("marks a proposed scenario and leaves out the parts its file leaves empty", async () => {
    const { shell } = await boot({ scenarios: [reset], runs: [], findings: [] });
    expect(shell.text()).toContain("The QA agent proposed this scenario.");
    expect(shell.text()).not.toContain("Goal");
    expect(shell.text()).toContain("This scenario has not run yet.");
  });

  it("draws no panel above Results for a scenario with no goal, steps or expected result", async () => {
    const { shell } = await boot({ scenarios: [{ ...signIn, name: "Bare scenario", goal: " ", steps: [], expected: "" }], runs: [], findings: [] });
    expect(shell.one("ui-page-header", { title: "Bare scenario" })).toBeTruthy();
    expect(shell.all("ui-panel", { label: "Goal, steps and expected result" })).toEqual([]);
    expect(shell.text()).toContain("This scenario has not run yet.");
    const { shell: withGoal } = await boot({ scenarios: [{ ...signIn, steps: [], expected: "" }], runs: [], findings: [] });
    expect(withGoal.all("ui-panel", { label: "Goal, steps and expected result" })).toHaveLength(1);
  });

  it("selects another scenario, reads its runs, and draws them", async () => {
    const { shell } = await boot();
    const reads = () => shell.calls.filter((c) => c.handler === "runs").map((c) => c.args);
    expect(reads()).toEqual([{ scenario: "sign-in" }]);
    await choose(shell, "sign-out");
    expect(reads().at(-1)).toEqual({ scenario: "sign-out" });
    expect(shell.one("ui-page-header", { title: "Sign out" })).toBeTruthy();
    expect(shell.text()).toContain("1 min 0 s");
    expect(shell.all("ui-link", { href: "papote:?c=c_run2" })).toEqual([]);
  });

  it("draws each run, newest first, with its status, start, duration, cost, conversation and words", async () => {
    const { shell } = await boot();
    const panels = shell.all("ui-panel", { label: "Run" });
    expect(panels).toHaveLength(2);
    const first = shell.textOf(panels[0]!);
    for (const part of ["Failed · 3 findings", "2 min 14 s", "$0.42", "Open conversation", "The session is lost after a reload."]) expect(first).toContain(part);
    expect(shell.all("ui-time", { at: lastRun.startedAt })).toHaveLength(1);
    expect(shell.one("ui-link", { href: "papote:?c=c_run2" })).toBeTruthy();
    const second = shell.textOf(panels[1]!);
    expect(second).toContain("Failed · 1 finding");
    expect(second).toContain("30 min 0 s");
    expect(second).toContain("Stopped by the person.");
    expect(second).not.toContain("Open conversation");
  });

  it("shows a run under way with the time so far, and no duration or cost", async () => {
    const running = { ...lastRun, id: "r_7", state: "running" as const, findingIds: [], summary: undefined, costMicros: undefined, endedAt: undefined };
    const { shell } = await boot({ runs: [running], findings: [] });
    const panel = shell.one("ui-panel", { label: "Run" });
    expect(shell.textOf(panel)).toContain("Running");
    expect(shell.all("ui-time", { mode: "duration" })).toHaveLength(1);
    expect(shell.textOf(panel)).not.toContain("$");
    expect(shell.textOf(panel)).not.toContain("No findings.");
  });

  it("says a finished run found nothing", async () => {
    const { shell } = await boot({ runs: [{ ...lastRun, findingIds: [] }], findings: [] });
    expect(shell.textOf(shell.one("ui-panel", { label: "Run" }))).toContain("No findings.");
  });

  it("draws a run's findings with their evidence: a screenshot inline and as a link, a video inline with its link, a log", async () => {
    const { shell } = await boot();
    expect(shell.all("ui-video").map((v) => v.props)).toEqual([
      { label: "login.webm", source: "evidence", args: { path: "runs/r_2/login.webm" }, loop: true, muted: true, autoplay: true, controls: true, maxHeight: 240, keep: "evidence:runs/r_2/login.webm" },
    ]);
    const images = shell.all("ui-image");
    // Each keeps its zoom and pan, named by its file.
    expect(images.map((i) => i.props)).toEqual([
      { label: "After the press", source: "evidence", args: { path: "runs/r_2/save.png" }, zoom: true, keep: "evidence:runs/r_2/save.png" },
      { label: "plain.png", source: "evidence", args: { path: "runs/r_2/plain.png" }, zoom: true, keep: "evidence:runs/r_2/plain.png" },
    ]);
    expect(shell.one("ui-link", { href: "file:.papote/qa/runs/r_2/save.png" })).toBeTruthy();
    expect(shell.textOf(shell.one("ui-link", { href: "file:.papote/qa/runs/r_2/login.webm" }))).toBe("Open video (login.webm)");
    expect(shell.one("ui-code-block").props).toMatchObject({ text: "TypeError: x is undefined", label: "Console" });
    for (const part of ["Save does nothing", "Spec lacks undo", "Button is clipped", "Old glitch"]) expect(shell.text()).toContain(part);
    expect(shell.all("ui-link", { href: "papote:?c=c_9" })).toHaveLength(1);
  });

  it("offers each finding the actions of its state: Fix, Mark fixed, Ignore, Restore", async () => {
    const { shell } = await boot();
    expect(buttons(shell, "Fix")).toHaveLength(2);
    expect(buttons(shell, "Mark fixed")).toHaveLength(1);
    expect(buttons(shell, "Ignore")).toHaveLength(3);
    expect(buttons(shell, "Restore")).toHaveLength(1);
  });

  it("starts a fix from a finding of a run, then marks it", async () => {
    const { shell, backend } = await boot();
    await act(shell, buttons(shell, "Fix")[0]!);
    expect(shell.starts()[0]).toMatchObject({ title: "Fix: Save does nothing" });
    expect(backend.findings[0]?.state).toBe("fixing");
    expect(buttons(shell, "Fix")).toHaveLength(1);
  });

  it("marks a finding fixed, restores an ignored one, and ignores one after a reason", async () => {
    const { shell, backend } = await boot();
    await act(shell, shell.byText("ui-button", "Mark fixed"));
    expect(backend.findings[1]?.state).toBe("fixed");
    await act(shell, shell.byText("ui-button", "Restore"));
    expect(backend.findings[3]?.state).toBe("new");
    await act(shell, buttons(shell, "Ignore")[0]!);
    expect(shell.one("ui-form-dialog").props.open).toBe(true);
    await act(shell, shell.one("ui-chip", { label: "Duplicate" }));
    await act(shell, shell.one("ui-form-dialog"), "submit");
    expect(backend.findings[0]?.state).toBe("ignored");
    expect(shell.calls.find((c) => c.handler === "ignore")?.args).toEqual({ id: "f_1", reason: "Duplicate" });
  });
});

describe("what the tab reads and when", () => {
  it("reads again on the backend's `changed`, with no polling, and drops a selection that is gone", async () => {
    const { shell, backend } = await boot();
    const reads = () => shell.calls.filter((c) => c.handler === "scenarios").length;
    expect(reads()).toBe(1);
    backend.scenarios = backend.scenarios.filter((x) => x.id !== "sign-in");
    await changed(shell);
    await showRows(shell);
    expect(reads()).toBe(2);
    expect(rowKeys(shell)).toEqual(["sign-out", "reset-password"]);
    expect(shell.one("ui-page-header", { title: "Sign out" })).toBeTruthy();
  });

  it("reads again on the core's `conversations.changed` only while a run is going on", async () => {
    const { shell, backend } = await boot({ runs: [lastRun, { ...runningRun }] });
    const reads = () => shell.calls.filter((c) => c.handler === "scenarios").length;
    const conversationsChanged = async () => {
      shell.viewEvent("conversations.changed", null);
      await shell.settle();
      await showRows(shell);
    };
    const resetRow = () => shell.all("ui-list-item").find((r) => r.props.key === "reset-password")!;
    expect(shell.textOf(resetRow())).toContain("Running");
    // The run's agent ended its turn without end_run: the backend now answers the run stopped.
    backend.runs = backend.runs.map((r) => (r.id === runningRun.id ? { ...r, state: "stopped" as const } : r));
    await conversationsChanged();
    expect(reads()).toBe(2);
    expect(shell.textOf(resetRow())).not.toContain("Running");
    // No run goes on any more: another conversation's change reads nothing.
    await conversationsChanged();
    expect(reads()).toBe(2);
  });

  it("takes a new scenario of the backend into the list", async () => {
    const { shell, backend } = await boot();
    backend.scenarios.push({ ...signIn, id: "billing", name: "Billing", tags: [] });
    await changed(shell);
    await showRows(shell);
    expect(rowKeys(shell)).toEqual(["sign-in", "sign-out", "reset-password", "billing"]);
  });

  it("takes the compact size as master-detail: the list, then the scenario with a way back", async () => {
    const { shell } = await boot({ size: "compact" });
    expect(rowKeys(shell)).toEqual(["sign-in", "sign-out", "reset-password"]);
    expect(shell.all("ui-page-header", { title: "Sign in" })).toEqual([]);
    await choose(shell, "sign-out");
    expect(shell.one("ui-page-header", { title: "Sign out" })).toBeTruthy();
    expect(shell.all("ui-tree")).toEqual([]);
    await act(shell, shell.byText("ui-button", "Back"));
    await showRows(shell);
    expect(rowKeys(shell)).toEqual(["sign-in", "sign-out", "reset-password"]);
    expect(shell.all("ui-page-header", { title: "Sign out" })).toEqual([]);
  });

  it("builds the page again in another language, with what it read", async () => {
    const { shell } = await boot();
    shell.init("shell.tab", { tab: "qa", path: [], query: {} }, "regular", "fr");
    await shell.settle();
    await showRows(shell);
    expect(shell.refused).toEqual([]);
    expect(rowKeys(shell)).toEqual(["sign-in", "sign-out", "reset-password"]);
  });
});
