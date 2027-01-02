// Run and Run all (views/runScenarios.ts, views/tab.ts): `createRun` for one scenario, `createBatch`
// for several, one `startConversations` (agent qa.tester) either way, `attachConversation` of the
// conversation to every run and `dropRun` of every run when it did not start, a Cancel that changes
// nothing, and the guard against a second press.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { Scenario } from "../shared/types.ts";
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
  it("runs the scenarios the list shows in ONE conversation, and attaches it to every run in order", async () => {
    const { shell } = await boot();
    await act(shell, header(shell).runAll);
    expect(calls(shell, "createBatch")).toEqual([{ scenarios: ["sign-in", "sign-out", "reset-password"] }]);
    expect(calls(shell, "createRun")).toEqual([]);
    expect(shell.sent("start")).toHaveLength(1);
    expect(shell.starts()).toHaveLength(1);
    expect(shell.starts()[0]).toMatchObject({ agent: "qa.tester", title: "QA: 3 scenarios", task: expect.stringContaining("Play sign-out as run r_new2") });
    const conversation = { id: expect.stringMatching(/^c_fakestart/), title: "QA: 3 scenarios" };
    expect(calls(shell, "attachConversation")).toEqual(["r_new1", "r_new2", "r_new3"].map((runId) => ({ runId, conversation })));
    expect(shell.toasts().at(-1)?.text).toBe("Started 3 QA runs.");
  });

  it("runs only what the filter shows", async () => {
    const { shell } = await boot();
    await act(shell, shell.one("ui-chip", { label: "smoke" }));
    await act(shell, header(shell).runAll);
    expect(calls(shell, "createRun")).toEqual([{ scenario: "sign-in" }]);
  });

  it("runs every scenario the list shows, past ten, in one press", async () => {
    const { shell } = await boot({ scenarios: many(13), runs: [], findings: [] });
    expect(shell.textOf(header(shell).runAll)).toBe("Run all (13)");
    await act(shell, header(shell).runAll);
    expect(calls(shell, "createBatch")[0]?.scenarios).toHaveLength(13);
    expect(shell.starts()).toHaveLength(1);
    expect(calls(shell, "attachConversation")).toHaveLength(13);
    expect(shell.toasts().at(-1)?.text).toBe("Started 13 QA runs.");
  });

  it("sends every run's attachConversation, and on a Cancel every dropRun, before the first answer", async () => {
    const { shell } = await boot({ scenarios: many(13), runs: [], findings: [] });
    // How many calls of each the view had sent when the backend answered the first one.
    const sentAtFirstAnswer: Record<string, number> = {};
    for (const name of ["attachConversation", "dropRun"]) {
      const answer = shell.handlers[name]!;
      shell.handlers[name] = async (a) => {
        await new Promise((r) => setTimeout(r, 0));
        sentAtFirstAnswer[name] ??= calls(shell, name).length;
        return answer(a);
      };
    }
    await act(shell, header(shell).runAll);
    shell.startError = () => ({ code: "declined", message: "The person pressed Cancel." });
    await act(shell, header(shell).runAll);
    expect(sentAtFirstAnswer).toEqual({ attachConversation: 13, dropRun: 13 });
  });

  it("drops every run and says nothing when the person cancels the card", async () => {
    const { shell, backend } = await boot();
    shell.startError = () => ({ code: "declined", message: "The person pressed Cancel." });
    const before = shell.toasts().length;
    await act(shell, header(shell).runAll);
    expect(calls(shell, "dropRun")).toEqual([{ runId: "r_new1" }, { runId: "r_new2" }, { runId: "r_new3" }]);
    expect(calls(shell, "attachConversation")).toEqual([]);
    expect(backend.runs.some((r) => r.id.startsWith("r_new"))).toBe(false);
    expect(shell.toasts()).toHaveLength(before);
  });

  it("drops every run and tells why when the start fails", async () => {
    const { shell } = await boot();
    shell.startError = () => ({ code: -32001, message: "too many conversations" });
    await act(shell, header(shell).runAll);
    expect(calls(shell, "dropRun").map((a) => a.runId)).toEqual(["r_new1", "r_new2", "r_new3"]);
    expect(shell.told("danger")).toEqual(["Could not start the QA run: too many conversations"]);
  });

  it("tells a batch it could not prepare, and starts nothing", async () => {
    const { shell, backend } = await boot();
    backend.refuse = "denied";
    await act(shell, header(shell).runAll);
    expect(shell.told("danger")).toEqual(["Could not prepare a run of Sign in, Sign out, Reset password: denied"]);
    expect(shell.sent("start")).toEqual([]);
    expect(backend.runs.some((r) => r.id.startsWith("r_new"))).toBe(false);
  });

  it("tells a batch answer that is not one", async () => {
    const { shell } = await boot({ handlers: { createBatch: () => ({ runIds: ["r_x"], title: "t", task: "k" }) } });
    await act(shell, header(shell).runAll);
    expect(shell.told("danger")).toEqual(["Could not prepare a run of Sign in, Sign out, Reset password: the backend answered something else"]);
    expect(shell.sent("start")).toEqual([]);
  });

  it("tells each run it could not attach, and keeps the others", async () => {
    const { shell } = await boot();
    shell.handlers.attachConversation = (a) => {
      if (a.runId === "r_new2") throw new Error("denied");
      return {};
    };
    await act(shell, header(shell).runAll);
    expect(calls(shell, "attachConversation")).toHaveLength(3);
    expect(shell.told("danger")).toEqual(["Could not keep the run of Sign out: denied"]);
    expect(shell.toasts().some((t) => t.text === "Started 3 QA runs.")).toBe(false);
  });

  it("is disabled at zero scenarios and does nothing", async () => {
    const { shell } = await boot();
    await act(shell, shell.one("ui-text-field", { label: "Filter" }), "input", { value: "zzz" });
    expect(header(shell).runAll.props.disabled).toBe(true);
    await act(shell, header(shell).runAll);
    expect(shell.sent("start")).toEqual([]);
  });
});
