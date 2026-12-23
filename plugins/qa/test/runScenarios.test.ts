// Run and Run all (views/runScenarios.ts, views/tab.ts): `createRun` for each scenario, one
// `startConversations` (agent qa.tester), `attachConversation` for each conversation that started and
// `dropRun` for each run that did not, a Cancel that changes nothing, and the guard against a second press.

import { afterEach, describe, expect, it, vi } from "vitest";
import { RUN_ALL_MAX, type Scenario } from "../shared/types.ts";
import { act, boot, header } from "./harness.ts";
import { signIn } from "./fixtures.ts";
import type { FakeShell } from "./fakeShell.ts";

afterEach(() => vi.useRealTimers());

const calls = (shell: FakeShell, handler: string) => shell.calls.filter((c) => c.handler === handler).map((c) => c.args);
const many = (n: number): Scenario[] => Array.from({ length: n }, (_, i) => ({ ...signIn, id: `s-${i + 1}`, name: `Scenario ${i + 1}` }));

describe("Run", () => {
  it("creates a run, starts the QA agent with its task, and attaches the conversation", async () => {
    const { shell, backend } = await boot();
    await act(shell, shell.byText("ui-button", "Run"));
    expect(calls(shell, "createRun")).toEqual([{ scenario: "sign-in" }]);
    expect(shell.sent("start")).toHaveLength(1);
    expect(shell.starts()).toEqual([{ agent: "qa.tester", title: "QA: Sign in", task: expect.stringContaining("Play sign-in as run r_new1") }]);
    expect(calls(shell, "attachConversation")).toEqual([{ runId: "r_new1", conversation: { id: expect.stringMatching(/^c_fakestart/), title: "QA: Sign in" } }]);
    expect(backend.runs.find((r) => r.id === "r_new1")?.conversation?.title).toBe("QA: Sign in");
    expect(shell.toasts().at(-1)).toMatchObject({ id: "qa-run", text: "Started 1 QA run." });
    expect(calls(shell, "dropRun")).toEqual([]);
    // The run shows, pending, in the scenario's results and as Running in the list.
    expect(shell.textOf(shell.all("ui-list-item")[0]!)).toContain("Running");
    expect(shell.reds()).toEqual([]);
  });

  it("runs from the row's button too", async () => {
    const { shell } = await boot();
    await act(shell, shell.one("ui-icon-button", { label: "Run Sign out" }));
    expect(calls(shell, "createRun")).toEqual([{ scenario: "sign-out" }]);
    expect(shell.starts()).toHaveLength(1);
  });

  it("drops the run and says nothing when the person cancels the card", async () => {
    const { shell, backend } = await boot();
    shell.startError = () => ({ code: "declined", message: "The person pressed Cancel." });
    const before = shell.toasts().length;
    await act(shell, shell.byText("ui-button", "Run"));
    expect(calls(shell, "dropRun")).toEqual([{ runId: "r_new1" }]);
    expect(calls(shell, "attachConversation")).toEqual([]);
    expect(backend.runs.some((r) => r.id === "r_new1")).toBe(false);
    expect(shell.toasts()).toHaveLength(before);
    // Pressing again is possible: nothing is stuck.
    shell.startError = null;
    await act(shell, shell.byText("ui-button", "Run"));
    expect(calls(shell, "attachConversation")).toHaveLength(1);
  });

  it("drops the run and tells why when the start fails", async () => {
    const { shell } = await boot();
    shell.startError = () => ({ code: -32001, message: "too many conversations" });
    await act(shell, shell.byText("ui-button", "Run"));
    expect(shell.told("danger")).toEqual(["Could not start the QA run: too many conversations"]);
    expect(calls(shell, "dropRun")).toEqual([{ runId: "r_new1" }]);
  });

  it("tells a run it could not prepare, and starts nothing", async () => {
    const { shell, backend } = await boot();
    backend.refuse = "denied";
    await act(shell, shell.byText("ui-button", "Run"));
    expect(shell.told("danger")).toEqual(["Could not prepare a run of Sign in: denied"]);
    expect(shell.sent("start")).toEqual([]);
  });

  it("tells a conversation it could not attach", async () => {
    const { shell } = await boot();
    shell.handlers.attachConversation = () => { throw new Error("denied"); };
    await act(shell, shell.byText("ui-button", "Run"));
    expect(shell.told("danger")).toEqual(["Could not keep the run of Sign in: denied"]);
    expect(shell.toasts().some((t) => t.text === "Started 1 QA run.")).toBe(false);
  });

  it("ignores a second press while the first has not ended", async () => {
    const { shell } = await boot();
    const run = shell.byText("ui-button", "Run");
    shell.event(run, "press", null);
    shell.event(run, "press", null);
    await shell.settle();
    expect(shell.sent("start")).toHaveLength(1);
  });
});

describe("Run all", () => {
  it("runs the scenarios the list shows, in one start, and attaches each conversation in order", async () => {
    const { shell } = await boot();
    await act(shell, header(shell).runAll);
    expect(calls(shell, "createRun").map((a) => a.scenario)).toEqual(["sign-in", "sign-out", "reset-password"]);
    expect(shell.sent("start")).toHaveLength(1);
    expect(shell.starts().map((c) => [c.agent, c.title])).toEqual([["qa.tester", "QA: Sign in"], ["qa.tester", "QA: Sign out"], ["qa.tester", "QA: Reset password"]]);
    expect(calls(shell, "attachConversation").map((a) => a.runId)).toEqual(["r_new1", "r_new2", "r_new3"]);
    expect(shell.toasts().at(-1)?.text).toBe("Started 3 QA runs.");
  });

  it("runs only what the filter shows", async () => {
    const { shell } = await boot();
    await act(shell, shell.one("ui-chip", { label: "smoke" }));
    await act(shell, header(shell).runAll);
    expect(calls(shell, "createRun")).toEqual([{ scenario: "sign-in" }]);
  });

  it("runs the first ten and says the rest remain", async () => {
    const { shell } = await boot({ scenarios: many(13), runs: [], findings: [] });
    expect(shell.textOf(header(shell).runAll)).toBe("Run all (13)");
    await act(shell, header(shell).runAll);
    expect(shell.starts()).toHaveLength(RUN_ALL_MAX);
    expect(calls(shell, "attachConversation")).toHaveLength(RUN_ALL_MAX);
    expect(shell.toasts().at(-1)?.text).toBe("Started 10 QA runs. 3 more scenarios remain: press Run all again.");
  });

  it("attaches the conversations that did start after a partial failure, and drops the other runs", async () => {
    const { shell, backend } = await boot();
    shell.startError = () => ({ code: -32001, message: "the second was refused", data: { started: [{ id: "c_first", title: "QA: Sign in" }] } });
    await act(shell, header(shell).runAll);
    expect(calls(shell, "attachConversation")).toEqual([{ runId: "r_new1", conversation: { id: "c_first", title: "QA: Sign in" } }]);
    expect(calls(shell, "dropRun")).toEqual([{ runId: "r_new2" }, { runId: "r_new3" }]);
    expect(backend.runs.filter((r) => r.id.startsWith("r_new")).map((r) => r.id)).toEqual(["r_new1"]);
    expect(shell.told("danger")).toEqual(["Could not start the QA run: the second was refused"]);
  });

  it("is disabled at zero scenarios and does nothing", async () => {
    const { shell } = await boot();
    await act(shell, shell.one("ui-text-field", { label: "Filter" }), "input", { value: "zzz" });
    expect(header(shell).runAll.props.disabled).toBe(true);
    await act(shell, header(shell).runAll);
    expect(shell.sent("start")).toEqual([]);
  });
});
