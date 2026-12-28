// The edges the other files leave: the model's readers and formatters, the evidence fallbacks, the
// list's badge for each last-run state, a failed read of the runs, the form's error replaced by the
// next one, and the runs that cannot be prepared or dropped.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { Evidence, RunState } from "../shared/types.ts";
import { evidenceLabel } from "../views/evidence.ts";
import { costText, durationText, readCreatedRun, readRuns, readScenarios, resultOf } from "../views/model.ts";
import { strings } from "../views/strings.ts";
import { act, boot, header } from "./harness.ts";
import { bug, lastRun, signIn } from "./fixtures.ts";

afterEach(() => vi.useRealTimers());

const s = strings("en");
const calls = (shell: { calls: { handler: string; args: Record<string, unknown> }[] }, handler: string) => shell.calls.filter((c) => c.handler === handler).map((c) => c.args);

describe("the model", () => {
  it("formats durations from seconds to hours, and never below zero", () => {
    expect(durationText(-5000)).toBe("0 s");
    expect(durationText(45_000)).toBe("45 s");
    expect(durationText(134_000)).toBe("2 min 14 s");
    expect(durationText(3_900_000)).toBe("1 h 05 min");
  });

  it("formats a cost as dollars with two decimals", () => {
    expect(costText(420_000, "en")).toBe("$0.42");
    expect(costText(0, "en")).toBe("$0.00");
  });

  it("names the result of each last-run state", () => {
    const of = (state: RunState, findingCount: number) => resultOf({ state, findingCount });
    expect(resultOf(null)).toEqual({ kind: "never", findings: 0 });
    expect(of("pending", 0).kind).toBe("running");
    expect(of("running", 2)).toEqual({ kind: "running", findings: 2 });
    expect(of("done", 0)).toEqual({ kind: "passed", findings: 0 });
    expect(of("done", 4)).toEqual({ kind: "failed", findings: 4 });
    expect(of("failed", 0).kind).toBe("failed");
    expect(of("stopped", 0).kind).toBe("failed");
  });

  it("refuses answers that are not what the backend sends", () => {
    expect(readCreatedRun(null)).toBeNull();
    expect(readCreatedRun({ runId: "r", title: "t" })).toBeNull();
    expect(readCreatedRun({ runId: "r", title: "t", task: "k", more: 1 })).toEqual({ runId: "r", title: "t", task: "k" });
    expect(readRuns({ runs: "x" })).toBeNull();
    expect(readRuns({ runs: [{ id: "r" }] })).toBeNull();
    expect(readScenarios({ scenarios: [], dirs: [], problems: [{ file: "a.md" }] })).toBeNull();
    expect(readScenarios({ scenarios: [{ id: 1 }], dirs: [], problems: [] })).toBeNull();
    expect(readScenarios({ scenarios: [], problems: [] })).toBeNull();
    expect(readScenarios({ scenarios: [], dirs: [1], problems: [] })).toBeNull();
    expect(readScenarios({ scenarios: [], dirs: ["a"], problems: [{ file: "a.md", problem: "bad" }] })).toEqual({ scenarios: [], dirs: ["a"], problems: [{ file: "a.md", problem: "bad" }] });
  });
});

describe("evidence", () => {
  it("names an item by its caption, else its file, else its kind", () => {
    expect(evidenceLabel(s, { kind: "log", caption: "Console" })).toBe("Console");
    expect(evidenceLabel(s, { kind: "video", path: "runs/r/a\\b.webm" })).toBe("b.webm");
    expect(evidenceLabel(s, { kind: "screenshot" })).toBe("Screenshot");
  });

  it("draws a video with its caption above its link, and no caption line without one", async () => {
    const evidence: Evidence[] = [{ kind: "video", path: "runs/r_2/a.webm", caption: "The checkout" }, { kind: "video", path: "runs/r_2/b.webm" }];
    const { shell } = await boot({ findings: [{ ...bug, evidence }] });
    expect(shell.all("ui-video").map((v) => [v.props.label, v.props.args])).toEqual([["The checkout", { path: "runs/r_2/a.webm" }], ["b.webm", { path: "runs/r_2/b.webm" }]]);
    expect(shell.text()).toContain("The checkout");
    expect(shell.all("ui-link").map((l) => shell.textOf(l))).toEqual(expect.arrayContaining(["Open video (a.webm)", "Open video (b.webm)"]));
  });

  it("draws a screenshot without a file, a log without text and a video without a file as a plain badge", async () => {
    const evidence: Evidence[] = [{ kind: "screenshot", caption: "Missing shot" }, { kind: "log", path: "runs/r_2/out.log" }, { kind: "video" }];
    const { shell } = await boot({ findings: [{ ...bug, evidence }] });
    expect(shell.all("ui-image")).toEqual([]);
    expect(shell.all("ui-code-block")).toEqual([]);
    expect(shell.all("ui-link").filter((l) => String(l.props.href).startsWith("file:"))).toEqual([]);
    expect(shell.all("ui-badge").map((b) => shell.textOf(b))).toEqual(expect.arrayContaining(["Screenshot", "Log", "Video"]));
    expect(shell.text()).toContain("Missing shot");
    expect(shell.all("ui-code").map((c) => shell.textOf(c))).toContain("runs/r_2/out.log");
  });
});

describe("the list's last-result badge", () => {
  it("shows a stopped run with no finding as Failed, and a done run with one finding in the singular", async () => {
    const stopped = { ...lastRun, id: "r_s", state: "stopped" as const, findingIds: [], summary: undefined };
    const one = { ...lastRun, id: "r_o", scenario: "sign-out", findingIds: ["f_1"] };
    const { shell } = await boot({ runs: [stopped, one], findings: [] });
    const rows = shell.all("ui-list-item");
    expect(shell.textOf(rows[0]!)).toMatch(/Failed$/);
    expect(shell.textOf(rows[1]!)).toContain("Failed · 1 finding");
    expect(shell.textOf(rows[2]!)).toContain("Never run");
  });

  it("selects a scenario the person activates", async () => {
    const { shell } = await boot();
    await act(shell, shell.all("ui-tree")[0]!, "activate", { key: "sign-out" });
    expect(shell.one("ui-page-header", { title: "Sign out" })).toBeTruthy();
  });
});

describe("a failed read of the runs", () => {
  it("tells it with Retry, keeps the scenario, and draws the runs once the retry reads them", async () => {
    const { shell } = await boot();
    const real = shell.handlers.runs!;
    let broken = true;
    shell.handlers.runs = (a) => {
      if (broken) throw new Error("denied");
      return real(a);
    };
    await act(shell, shell.all("ui-tree")[0]!, "select", { selected: ["sign-out"], via: "click" });
    expect(shell.told("danger")).toEqual(["Could not read the runs: denied"]);
    expect(shell.one("ui-page-header", { title: "Sign out" })).toBeTruthy();
    broken = false;
    const id = shell.toasts().find((t) => t.action)!.id;
    shell.pressToast(id);
    await shell.settle();
    expect(calls(shell, "runs").at(-1)).toEqual({ scenario: "sign-out" });
    expect(shell.text()).toContain("1 min 0 s");
  });
});

describe("the form's error", () => {
  it("replaces the last refusal with the next, and clears it once saved", async () => {
    const { shell, backend } = await boot();
    await act(shell, header(shell).newScenario);
    await act(shell, shell.all("ui-text-field", { label: "Name" })[0]!, "input", { value: "Fresh" });
    await act(shell, shell.one("ui-text-field", { label: "Runner script" }), "input", { value: "dev" });
    backend.refuse = "first refusal";
    await act(shell, shell.byText("ui-button", "Save"));
    expect(shell.text()).toContain("first refusal");
    backend.refuse = "second refusal";
    await act(shell, shell.byText("ui-button", "Save"));
    expect(shell.text()).toContain("second refusal");
    expect(shell.text()).not.toContain("first refusal");
    await act(shell, shell.byText("ui-button", "Save"));
    expect(shell.text()).not.toContain("second refusal");
    expect(shell.one("ui-page-header", { title: "Fresh" })).toBeTruthy();
  });
});

describe("Run when the runs cannot be prepared or dropped", () => {
  it("tells the runs of a batch it could not drop after a cancelled card, one by one", async () => {
    const { shell } = await boot();
    shell.startError = () => ({ code: "declined", message: "The person pressed Cancel." });
    shell.handlers.dropRun = (a) => { throw new Error(`locked ${String(a.runId)}`); };
    await act(shell, header(shell).runAll);
    expect(shell.told("danger")).toEqual([
      "Could not keep the run of Sign in: locked r_new1",
      "Could not keep the run of Sign out: locked r_new2",
      "Could not keep the run of Reset password: locked r_new3",
    ]);
  });

  it("tells an answer of createRun that is not a run, and starts nothing", async () => {
    const { shell } = await boot();
    shell.handlers.createRun = () => ({ runId: 7 });
    await act(shell, shell.byText("ui-button", "Run"));
    expect(shell.told("danger")).toEqual(["Could not prepare a run of Sign in: the backend answered something else"]);
    expect(shell.sent("start")).toEqual([]);
  });

  it("tells a run it could not drop after a cancelled card", async () => {
    const { shell } = await boot();
    shell.startError = () => ({ code: "declined", message: "The person pressed Cancel." });
    shell.handlers.dropRun = () => { throw new Error("locked"); };
    await act(shell, shell.byText("ui-button", "Run"));
    expect(shell.told("danger")).toEqual(["Could not keep the run of Sign in: locked"]);
  });

  it("ignores Run all when only a pressed Run holds the guard, and runs again after", async () => {
    const { shell } = await boot({ scenarios: [signIn], runs: [], findings: [] });
    const all = header(shell).runAll;
    shell.event(all, "press", null);
    shell.event(all, "press", null);
    await shell.settle();
    expect(shell.sent("start")).toHaveLength(1);
    await act(shell, header(shell).runAll);
    expect(shell.sent("start")).toHaveLength(2);
  });
});
