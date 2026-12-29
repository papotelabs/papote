// Fix and Fix all (views/fixRun.ts, views/tab.ts): one `startConversations` per press, `markFixing`
// for each conversation that started, a Cancel that changes nothing, a partial failure, an agent
// the workspace lacks, and what a finding being fixed or fixed shows.

import { afterEach, describe, expect, it, vi } from "vitest";
import { START_MAX } from "@papote/plugin/view";
import { act, boot as bootTab, header, newFindings, openFindings, type Options } from "./harness.ts";
import { bug, hidden, lastRun, spec, ui } from "./fixtures.ts";
import type { FakeShell } from "./fakeShell.ts";

afterEach(() => vi.useRealTimers());

/** The tab with the findings of every run in the centre: their table, rows and detail. */
async function boot(options: Options = {}) {
  const rig = await bootTab(options);
  await openFindings(rig.shell);
  return rig;
}

const marks = (shell: FakeShell) => shell.calls.filter((c) => c.handler === "markFixing").map((c) => c.args);
const chip = (shell: FakeShell, label: string) => shell.one("ui-chip", { label });
const select = (shell: FakeShell, key: string) => act(shell, shell.one("ui-table", { label: "Findings" }), "select", { key });

describe("Fix", () => {
  it("starts one conversation for a finding from its row, then marks it being fixed in it", async () => {
    const { shell, backend } = await boot();
    await act(shell, shell.one("ui-icon-button", { label: "Fix Save does nothing" }));
    expect(shell.sent("start")).toHaveLength(1);
    const [one, ...more] = shell.starts();
    expect(more).toEqual([]);
    expect(one).toMatchObject({ agent: "assistant", title: "Fix: Save does nothing" });
    expect(one?.task).toContain("Finding id: f_1");
    expect(marks(shell)).toEqual([{ id: "f_1", conversation: { id: expect.stringMatching(/^c_fakestart/), title: "Fix: Save does nothing" } }]);
    expect(backend.findings[0]?.state).toBe("fixing");
    expect(shell.toasts().at(-1)).toMatchObject({ id: "qa-fix", text: "Started 1 fix conversation." });
    // The backend's `changed` redrew: the finding links its conversation, and has no Fix.
    expect(shell.all("ui-icon-button", { label: "Fix Save does nothing" })).toEqual([]);
    expect(shell.all("ui-link").some((l) => String(l.props.href).startsWith("papote:?c=c_fakestart"))).toBe(true);
    expect(shell.reds()).toEqual([]);
  });

  it("starts it from the detail too, with the agent its files name", async () => {
    const { shell } = await boot({ findings: [{ ...bug, files: ["crates/x/src/lib.rs"] }, spec, ui, hidden] });
    await select(shell, "f_1");
    await act(shell, shell.byText("ui-button", "Fix"));
    expect(shell.starts()[0]).toMatchObject({ agent: "rust.debugger", title: "Fix: Save does nothing" });
    expect(marks(shell)).toHaveLength(1);
  });

  it("changes nothing and says nothing when the person cancels", async () => {
    const { shell, backend } = await boot();
    shell.startError = () => ({ code: "declined", message: "The person pressed Cancel." });
    const before = shell.toasts().length;
    await act(shell, shell.one("ui-icon-button", { label: "Fix Save does nothing" }));
    expect(shell.sent("start")).toHaveLength(1);
    expect(marks(shell)).toEqual([]);
    expect(backend.findings[0]?.state).toBe("new");
    expect(shell.toasts()).toHaveLength(before);
    // Pressing again is possible: nothing is stuck.
    shell.startError = null;
    await act(shell, shell.one("ui-icon-button", { label: "Fix Save does nothing" }));
    expect(marks(shell)).toHaveLength(1);
  });

  it("tells why a start was refused, and marks nothing", async () => {
    const { shell } = await boot();
    shell.startError = () => ({ code: -32001, message: "too many conversations" });
    await act(shell, shell.one("ui-icon-button", { label: "Fix Save does nothing" }));
    expect(shell.told("danger")).toEqual(["Could not start the fix: too many conversations"]);
    expect(marks(shell)).toEqual([]);
  });

  it("starts again with the assistant when an agent is not in the workspace", async () => {
    const { shell, backend } = await boot({ findings: [{ ...bug, files: ["a.rs"] }, spec, ui, hidden] });
    shell.startError = (nth) => (nth === 0 ? { code: -32602, message: "Unknown agent rust.debugger" } : null);
    await act(shell, shell.one("ui-icon-button", { label: "Fix Save does nothing" }));
    expect(shell.starts(0)[0]?.agent).toBe("rust.debugger");
    expect(shell.starts(1)[0]?.agent).toBe("assistant");
    expect(shell.sent("start")).toHaveLength(2);
    expect(marks(shell)).toHaveLength(1);
    expect(backend.findings[0]?.state).toBe("fixing");
    expect(shell.told("danger")).toEqual([]);
  });

  it("tries the assistant once only, and tells when it fails too", async () => {
    const { shell } = await boot({ findings: [{ ...bug, files: ["a.rs"] }, spec, ui, hidden] });
    shell.startError = () => ({ code: -32602, message: "unknown agent rust.debugger" });
    await act(shell, shell.one("ui-icon-button", { label: "Fix Save does nothing" }));
    expect(shell.sent("start")).toHaveLength(2);
    expect(marks(shell)).toEqual([]);
    expect(shell.told("danger")).toEqual(["Could not start the fix: unknown agent rust.debugger"]);
  });

  it("does not retry an unknown agent when every entry already goes to the assistant", async () => {
    const { shell } = await boot();
    shell.startError = () => ({ code: -32602, message: "unknown agent assistant" });
    await act(shell, shell.one("ui-icon-button", { label: "Fix Save does nothing" }));
    expect(shell.sent("start")).toHaveLength(1);
    expect(shell.told("danger")).toHaveLength(1);
  });

  it("tells a finding that could not be marked, after the conversation started", async () => {
    const { shell, backend } = await boot();
    shell.handlers.markFixing = () => { throw new Error("denied"); };
    await act(shell, shell.one("ui-icon-button", { label: "Fix Save does nothing" }));
    expect(shell.told("danger")).toEqual(["Could not mark Save does nothing as being fixed: denied"]);
    expect(backend.findings[0]?.state).toBe("new");
  });
});

describe("Fix all", () => {
  it("starts every new finding in one call, in the table's order, and marks each in order", async () => {
    const { shell } = await boot();
    expect(shell.textOf(header(shell).fixAll)).toBe("Fix all (2)");
    await act(shell, header(shell).fixAll);
    expect(shell.sent("start")).toHaveLength(1);
    expect(shell.starts().map((c) => c.title)).toEqual(["Fix: Save does nothing", "Fix: Button is clipped"]);
    expect(shell.starts()[1]?.agent).toBe("assistant");
    expect(marks(shell).map((m) => m.id)).toEqual(["f_1", "f_3"]);
    expect(marks(shell).map((m) => (m.conversation as { id: string }).id)).toEqual([expect.stringMatching(/_0$/), expect.stringMatching(/_1$/)]);
    expect(shell.toasts().at(-1)?.text).toBe("Started 2 fix conversations.");
    expect(shell.textOf(header(shell).fixAll)).toBe("Fix all (0)");
    expect(header(shell).fixAll.props.disabled).toBe(true);
  });

  it("sends only the new findings the filters show", async () => {
    const { shell } = await boot();
    await act(shell, chip(shell, "UI"));
    expect(shell.textOf(header(shell).fixAll)).toBe("Fix all (1)");
    await act(shell, header(shell).fixAll);
    expect(shell.starts().map((c) => c.title)).toEqual(["Fix: Button is clipped"]);
    expect(marks(shell).map((m) => m.id)).toEqual(["f_3"]);
  });

  it("is disabled at zero, whatever the filters leave", async () => {
    const { shell } = await boot();
    await act(shell, shell.one("ui-select", { label: "State" }), "change", { value: "fixing" });
    expect(shell.textOf(header(shell).fixAll)).toBe("Fix all (0)");
    expect(header(shell).fixAll.props.disabled).toBe(true);
    await act(shell, header(shell).fixAll);
    expect(shell.sent("start")).toEqual([]);
  });

  it("sends the first ten and says the rest remain", async () => {
    const { shell } = await boot({ findings: newFindings(13) });
    expect(shell.textOf(header(shell).fixAll)).toBe("Fix all (13)");
    await act(shell, header(shell).fixAll);
    expect(shell.starts()).toHaveLength(START_MAX);
    expect(shell.starts()[9]?.title).toBe("Fix: Problem 10");
    expect(marks(shell)).toHaveLength(START_MAX);
    expect(shell.toasts().at(-1)?.text).toBe("Started 10 fix conversations. 3 more findings remain: press Fix all again.");
    expect(shell.textOf(header(shell).fixAll)).toBe("Fix all (3)");
  });

  it("marks the conversations that did start after a partial failure, and tells it", async () => {
    const { shell, backend } = await boot();
    shell.startError = () => ({ code: -32001, message: "the second was refused", data: { started: [{ id: "c_first", title: "Fix: Save does nothing" }, { nope: 1 }] } });
    await act(shell, header(shell).fixAll);
    expect(marks(shell)).toEqual([{ id: "f_1", conversation: { id: "c_first", title: "Fix: Save does nothing" } }]);
    expect(backend.findings.map((f) => f.state)).toEqual(["fixing", "fixing", "new", "ignored"]);
    expect(shell.told("danger")).toEqual(["Could not start the fix: the second was refused"]);
  });

  it("changes nothing when the person cancels the card", async () => {
    const { shell, backend } = await boot();
    shell.startError = () => ({ code: "declined", message: "Cancelled" });
    await act(shell, header(shell).fixAll);
    expect(marks(shell)).toEqual([]);
    expect(backend.findings.map((f) => f.state)).toEqual(["new", "fixing", "new", "ignored"]);
    expect(shell.told()).toEqual([]);
    expect(shell.textOf(header(shell).fixAll)).toBe("Fix all (2)");
  });

  it("ignores a second press while the first has not ended", async () => {
    const { shell } = await boot();
    shell.event(header(shell).fixAll, "press", null);
    shell.event(header(shell).fixAll, "press", null);
    await shell.settle();
    expect(shell.sent("start")).toHaveLength(1);
  });
});

describe("a finding being fixed, and one fixed", () => {
  it("links the conversation fixing it in the row and the detail, and the detail marks it fixed", async () => {
    const { shell, backend } = await boot();
    expect(shell.all("ui-link", { href: "papote:?c=c_9" })).toHaveLength(1);
    await select(shell, "f_2");
    expect(shell.all("ui-link", { href: "papote:?c=c_9" })).toHaveLength(2);
    expect(shell.text()).toContain("Fixing in:");
    expect(shell.text()).toContain("Add undo");
    expect(shell.all("ui-button", { icon: "wrench" }).map((b) => shell.textOf(b))).toEqual(["Fix all (2)"]);
    await act(shell, shell.byText("ui-button", "Mark fixed"));
    expect(shell.calls.find((c) => c.handler === "markFixed")?.args).toEqual({ id: "f_2" });
    expect(backend.findings[1]?.state).toBe("fixed");
    expect(shell.toasts().at(-1)?.text).toBe("Marked Spec lacks undo as fixed.");
    expect(shell.all("ui-button").filter((b) => shell.textOf(b) === "Mark fixed")).toEqual([]);
  });

  it("tells a Mark fixed the backend refuses", async () => {
    const { shell, backend } = await boot();
    await select(shell, "f_2");
    backend.refuse = "denied";
    await act(shell, shell.byText("ui-button", "Mark fixed"));
    expect(shell.told("danger")).toEqual(["Could not mark Spec lacks undo as fixed: denied"]);
  });

  it("shows the run that fixed a finding, by its date, or by its id when the run is gone", async () => {
    const fixed = { ...bug, state: "fixed" as const, fixedInRun: "r_2", fixedAt: 5 };
    const { shell } = await boot({ findings: [fixed, { ...ui, state: "fixed", fixedInRun: "r_gone" }, { ...spec, state: "fixed" }] });
    await select(shell, "f_1");
    expect(shell.text()).toContain("Fixed in run");
    expect(shell.all("ui-time", { at: lastRun.startedAt }).length).toBeGreaterThan(0);
    expect(shell.all("ui-button").filter((b) => ["Fix", "Mark fixed"].includes(shell.textOf(b)))).toEqual([]);
    await select(shell, "f_3");
    expect(shell.text()).toContain("Fixed in run r_gone");
    await select(shell, "f_2");
    expect(shell.text()).not.toContain("Fixed in run");
  });
});
