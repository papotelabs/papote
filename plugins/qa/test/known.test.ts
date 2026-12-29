// A run that met problems already on the list (`knownFindingIds`, counted as `knownCount`): it
// failed, though it stored no new finding. The model's result and readers, the list's badge, and
// the run's panel, which lists the known problems after its own.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { Finding, Run } from "../shared/types.ts";
import { readRuns, readScenarios, resultOf } from "../views/model.ts";
import { act, boot } from "./harness.ts";
import { bug, lastRun, signIn, signOut, signOutRun, ui } from "./fixtures.ts";
import type { FakeShell, Node } from "./fakeShell.ts";

afterEach(() => vi.useRealTimers());

/** Sign out's run, done, that found nothing new and met `known` again. */
const metAgain = (known: string[], own: string[] = []): Run => ({ ...signOutRun, id: "r_6", findingIds: own, knownFindingIds: known });
const ownFinding: Finding = { ...ui, id: "f_9", runId: "r_6", title: "Logout link is hidden" };

const panel = (shell: FakeShell): Node => shell.one("ui-panel", { label: "Run" });
const showSignOut = (shell: FakeShell) => act(shell, shell.one("ui-tree"), "select", { selected: ["sign-out"] });

describe("the result of a run that met known problems", () => {
  it("is Failed, counting the known with the new; Passed only with neither", () => {
    expect(resultOf({ state: "done", findingCount: 0, knownCount: 2 })).toEqual({ kind: "failed", findings: 2 });
    expect(resultOf({ state: "done", findingCount: 1, knownCount: 2 })).toEqual({ kind: "failed", findings: 3 });
    expect(resultOf({ state: "done", findingCount: 0, knownCount: 0 })).toEqual({ kind: "passed", findings: 0 });
    expect(resultOf({ state: "done", findingCount: 0 })).toEqual({ kind: "passed", findings: 0 });
    expect(resultOf({ state: "running", findingCount: 0, knownCount: 1 })).toEqual({ kind: "running", findings: 1 });
    expect(resultOf({ state: "stopped", findingCount: 0, knownCount: 1 })).toEqual({ kind: "failed", findings: 1 });
  });

  it("reads runs and last results with or without the fields, absent counting 0, and refuses wrong types", () => {
    const row = { ...signOutRun, findingCount: 0 };
    expect(readRuns({ runs: [row] })?.[0]?.knownCount).toBe(0);
    expect(readRuns({ runs: [{ ...row, knownCount: 2, knownFindingIds: ["f_1", "f_2"] }] })?.[0]).toMatchObject({ knownCount: 2, knownFindingIds: ["f_1", "f_2"] });
    expect(readRuns({ runs: [{ ...row, knownCount: "2" }] })).toBeNull();
    expect(readRuns({ runs: [{ ...row, knownFindingIds: "f_1" }] })).toBeNull();
    expect(readRuns({ runs: [{ ...row, knownFindingIds: [1] }] })).toBeNull();
    const last = { runId: "r_5", state: "done", findingCount: 0, startedAt: 1 };
    const list = (l: unknown) => ({ scenarios: [{ ...signIn, last: l }], dirs: [], problems: [] });
    expect(readScenarios(list(last))?.scenarios[0]?.last?.knownCount).toBe(0);
    expect(readScenarios(list({ ...last, knownCount: 3 }))?.scenarios[0]?.last?.knownCount).toBe(3);
    expect(readScenarios(list({ ...last, knownCount: null }))).toBeNull();
    expect(readScenarios(list(null))?.scenarios[0]?.last).toBeNull();
  });
});

describe("the list's badge", () => {
  it("shows Failed with the known problems counted, new ones added", async () => {
    const { shell } = await boot({ runs: [{ ...lastRun, knownFindingIds: ["f_4", "f_5"] }, metAgain(["f_1"])], findings: [bug] });
    const rows = shell.all("ui-list-item");
    expect(shell.textOf(rows[0]!)).toContain("Failed · 5 findings");
    expect(shell.textOf(rows[1]!)).toContain("Failed · 1 finding");
  });
});

describe("the run's panel", () => {
  it("lists the known problems met, marked as already known, with their actions and evidence", async () => {
    const { shell } = await boot({ scenarios: [signIn, signOut], runs: [lastRun, metAgain(["f_1"])], findings: [bug] });
    await showSignOut(shell);
    const text = shell.textOf(panel(shell));
    expect(text).toContain("Failed · 1 finding");
    expect(text).toContain("Save does nothing");
    expect(text).toContain("Already known");
    expect(text).not.toContain("No findings.");
    expect(shell.all("ui-image").map((i) => i.props.args)).toContainEqual({ path: "runs/r_2/save.png" });
    await act(shell, shell.byText("ui-button", "Ignore"));
    expect(shell.one("ui-form-dialog", { open: true }).props.title).toBe("Ignore this finding?");
  });

  it("lists the run's own findings first, then the known ones", async () => {
    const { shell } = await boot({ scenarios: [signIn, signOut], runs: [lastRun, metAgain(["f_1"], ["f_9"])], findings: [bug, ownFinding] });
    await showSignOut(shell);
    const text = shell.textOf(panel(shell));
    expect(text).toContain("Failed · 2 findings");
    expect(text.indexOf("Logout link is hidden")).toBeLessThan(text.indexOf("Save does nothing"));
    expect(shell.all("ui-badge").filter((b) => shell.textOf(b) === "Already known")).toHaveLength(1);
  });

  it("says known problems were met when they are no longer in the list", async () => {
    const { shell } = await boot({ scenarios: [signIn, signOut], runs: [lastRun, metAgain(["f_gone", "f_1"])], findings: [bug] });
    await showSignOut(shell);
    const text = shell.textOf(panel(shell));
    expect(text).toContain("Failed · 2 findings");
    expect(text).toContain("Met 1 known problem again; it is no longer in the list.");
    expect(text).not.toContain("No findings.");
  });

  it("says so for several known problems gone, and nothing else", async () => {
    const { shell } = await boot({ scenarios: [signIn, signOut], runs: [lastRun, metAgain(["f_x", "f_y"])], findings: [] });
    await showSignOut(shell);
    const text = shell.textOf(panel(shell));
    expect(text).toContain("Met 2 known problems again; they are no longer in the list.");
    expect(text).not.toContain("No findings.");
    expect(text).not.toContain("Already known");
  });

  it("still shows a clean run as Passed with no findings", async () => {
    const { shell } = await boot({ scenarios: [signIn, signOut], runs: [lastRun, signOutRun], findings: [bug] });
    await showSignOut(shell);
    const text = shell.textOf(panel(shell));
    expect(text).toContain("Passed");
    expect(text).toContain("No findings.");
    expect(text).not.toContain("Already known");
  });

  it("reads an old answer without the fields as before", async () => {
    const old = { ...signOutRun, findingCount: 0 };
    const { shell } = await boot({
      scenarios: [signOut], runs: [signOutRun], findings: [],
      handlers: {
        runs: () => ({ runs: [old] }),
        scenarios: () => ({ scenarios: [{ ...signOut, last: { runId: "r_5", state: "done", findingCount: 0, startedAt: 1 } }], dirs: [], problems: [] }),
      },
    });
    expect(shell.toasts()).toEqual([]);
    expect(shell.textOf(shell.all("ui-list-item")[0]!)).toContain("Passed");
    expect(shell.textOf(panel(shell))).toContain("No findings.");
  });
});
