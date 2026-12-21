// Run QA (views/automation.ts, views/runQa.ts): the header button's states and what a press does,
// the line under the header when it cannot run, and Stop with the run-in-progress panel.

import { afterEach, describe, expect, it, vi } from "vitest";
import { applyEvent, asState, readAutomation, runQaLook, UNKNOWN } from "../views/automation.ts";
import { clock } from "../views/runPanel.ts";
import { strings } from "../views/strings.ts";
import { act, boot, changed, header } from "./harness.ts";
import { lastRun, runningRun } from "./fixtures.ts";

afterEach(() => vi.useRealTimers());

const NOW_PLUS_MINUTE = Date.UTC(2026, 11, 21, 7, 2, 5);
const state = (more: Record<string, unknown> = {}) => ({ key: "run-qa", approved: true, hash: "h1", ...more });
const answer = (more: Record<string, unknown> = {}) => ({ state: state(more) });

describe("Run QA", () => {
  it("is disabled until the automation's state is read", async () => {
    let release: () => void = () => undefined;
    const held = new Promise<void>((resolve) => { release = resolve; });
    const { shell } = await boot({ settle: false, handlers: { automation: async () => { await held; return answer(); } } });
    await vi.waitFor(() => expect(shell.all("ui-button")).toHaveLength(2));
    expect(header(shell).runQa.props.disabled).toBe(true);
    release();
    await shell.settle();
    expect(header(shell).runQa.props.disabled).toBe(false);
  });

  it("runs the automation with the hash shown, and tells it started", async () => {
    const { shell } = await boot();
    expect(shell.textOf(header(shell).runQa)).toBe("Run QA");
    await act(shell, header(shell).runQa);
    expect(shell.sent("automation")).toMatchObject([{ act: "run", key: "run-qa", hash: "h1" }]);
    expect(shell.toasts().at(-1)).toMatchObject({ id: "qa-run", text: "QA run started.", tone: "neutral" });
    expect(shell.reds()).toEqual([]);
  });

  it("says a run was going already", async () => {
    const { shell } = await boot();
    shell.automationValue = () => ({ state: state(), started: false });
    await act(shell, header(shell).runQa);
    expect(shell.toasts().at(-1)?.text).toBe("A QA run is already going.");
  });

  it("asks for the approval first, then reads Run QA", async () => {
    const { shell } = await boot({ prepare: (b) => { b.automation = answer({ approved: false }); } });
    expect(shell.textOf(header(shell).runQa)).toBe("Approve Run QA");
    expect(header(shell).runQa.props.disabled).toBe(false);
    await act(shell, header(shell).runQa);
    expect(shell.sent("automation")).toMatchObject([{ act: "approve", key: "run-qa", hash: "h1" }]);
    expect(shell.toasts().at(-1)?.text).toBe("Run QA approved: press Run QA to start a run.");
    expect(shell.textOf(header(shell).runQa)).toBe("Run QA");
  });

  it("reads the state again when the automation changed since it was shown, then presses on the new hash", async () => {
    const { shell, backend } = await boot();
    shell.automationError = { code: "changed-since-shown", message: "changed" };
    backend.automation = answer({ hash: "h2" });
    await act(shell, header(shell).runQa);
    expect(shell.calls.filter((c) => c.handler === "automation")).toHaveLength(2);
    expect(shell.toasts().at(-1)?.text).toBe("Run QA changed since it was shown. Check it, then press again.");
    expect(shell.told("danger")).toEqual([]);
    shell.automationError = null;
    await act(shell, header(shell).runQa);
    expect(shell.sent("automation").at(-1)).toMatchObject({ act: "run", hash: "h2" });
  });

  it("tells why a press failed", async () => {
    const { shell, backend } = await boot();
    shell.automationError = { code: -32001, message: "no such automation" };
    await act(shell, header(shell).runQa);
    expect(shell.told("danger")).toEqual(["Could not run QA: no such automation"]);
    backend.automation = answer({ approved: false });
    await changed(shell);
    shell.viewEvent("automation", { states: [state({ approved: false })] });
    await shell.settle();
    await act(shell, header(shell).runQa);
    expect(shell.told("danger").at(-1)).toBe("Could not approve Run QA: no such automation");
    expect(shell.reds()).toEqual([]);
  });

  it("does nothing when pressed while it cannot run", async () => {
    const { shell } = await boot({ prepare: (b) => { b.automation = { state: null, unavailable: "no grant" }; } });
    await act(shell, header(shell).runQa);
    expect(shell.sent("automation")).toEqual([]);
  });

  it("says why the core gives no automation, with a link to the plugin's settings", async () => {
    const { shell } = await boot({ prepare: (b) => { b.automation = { state: null, unavailable: "the plugin has no capability:automation" }; } });
    expect(header(shell).runQa.props.disabled).toBe(true);
    expect(shell.text()).toContain("Run QA is not available: the plugin has no capability:automation.");
    expect(shell.one("ui-link", { href: "papote:settings/plugins/qa" }).props.href).toBe("papote:settings/plugins/qa");
  });

  it("says why the core refused the entry", async () => {
    const { shell } = await boot({ prepare: (b) => { b.automation = { state: null, refused: { reason: "unknown-agent", message: "no qa.tester" } }; } });
    expect(header(shell).runQa.props.disabled).toBe(true);
    expect(shell.text()).toContain("Papote did not take the QA automation: no qa.tester.");
  });

  it("is disabled when blocked, with the reason, and a link only for a missing grant", async () => {
    const { shell } = await boot({ prepare: (b) => { b.automation = answer({ blocked: { reason: "noCapability" } }); } });
    expect(header(shell).runQa.props.disabled).toBe(true);
    expect(shell.text()).toContain("Run QA cannot run: the QA plugin is not allowed to run automations.");
    expect(shell.all("ui-link", { href: "papote:settings/plugins/qa" })).toHaveLength(1);
    shell.viewEvent("automation", { states: [state({ blocked: { reason: "unknownAgent", name: "qa.tester" } })] });
    await shell.settle();
    expect(shell.text()).toContain("the agent qa.tester is not in this workspace.");
    expect(shell.all("ui-link", { href: "papote:settings/plugins/qa" })).toEqual([]);
    shell.viewEvent("automation", { states: [state({ blocked: { reason: "newer" } })] });
    await shell.settle();
    expect(shell.text()).toContain("Run QA cannot run: newer.");
  });

  it("is disabled while a QA run is running, and while the automation runs", async () => {
    const { shell, backend } = await boot({ prepare: (b) => { b.running = runningRun; } });
    expect(header(shell).runQa.props.disabled).toBe(true);
    backend.running = null;
    await changed(shell);
    expect(header(shell).runQa.props.disabled).toBe(false);
    shell.viewEvent("automation", { states: [state({ running: { startedAt: 5, conversation: "c_5" } })] });
    await shell.settle();
    expect(header(shell).runQa.props.disabled).toBe(true);
    shell.viewEvent("automation", { states: [state()] });
    await shell.settle();
    expect(header(shell).runQa.props.disabled).toBe(false);
  });

  it("tells when Run QA could not be read, and stays disabled", async () => {
    const { shell } = await boot({ handlers: { automation: () => { throw new Error("denied"); } } });
    expect(shell.told("danger")).toEqual(["Could not read Run QA: denied"]);
    expect(header(shell).runQa.props.disabled).toBe(true);
    expect(shell.reds()).toEqual([]);
  });

  it("tells an automation answer that is not one", async () => {
    const { shell } = await boot({ prepare: (b) => { b.automation = { nope: true }; } });
    expect(shell.told("danger")).toEqual(["Could not read Run QA: the backend answered something else"]);
  });
});

describe("Stop and the run in progress", () => {
  it("shows only the automation's start, with Stop and the run's conversation, before the agent begins a run", async () => {
    const { shell } = await boot({ prepare: (b) => { b.automation = answer({ running: { startedAt: 5, conversation: "c_5" } }); } });
    expect(shell.text()).toContain("Starting the QA agent…");
    expect(shell.one("ui-link", { href: "papote:?c=c_5" }).props.href).toBe("papote:?c=c_5");
    expect(shell.all("ui-time", { mode: "duration" })).toEqual([]);
    await act(shell, shell.byText("ui-button", "Stop run"));
    expect(shell.calls.find((c) => c.handler === "stopRun")?.args).toEqual({});
    expect(shell.toasts().at(-1)).toMatchObject({ id: "qa-stop", text: "QA run stopped." });
  });

  it("stops the QA run by its id, and the panel goes when the backend says it changed", async () => {
    const { shell, backend } = await boot({ prepare: (b) => { b.running = runningRun; b.runs = [runningRun]; } });
    expect(shell.byText("ui-button", "Stop run").props.tone).toBe("danger");
    await act(shell, shell.byText("ui-button", "Stop run"));
    expect(shell.calls.find((c) => c.handler === "stopRun")?.args).toEqual({ runId: "r_3" });
    expect(backend.running).toBeNull();
    expect(shell.all("ui-button", { tone: "danger" })).toEqual([]);
    expect(shell.toasts().at(-1)?.text).toBe("QA run stopped.");
    expect(vi.getTimerCount()).toBe(0);
  });

  it("says when there was nothing to stop, and when stopping failed", async () => {
    const { shell, backend } = await boot({ prepare: (b) => { b.running = runningRun; b.automationRunning = false; } });
    shell.handlers.stopRun = () => ({ run: null, stoppedAutomation: false });
    await act(shell, shell.byText("ui-button", "Stop run"));
    expect(shell.toasts().at(-1)?.text).toBe("No QA run was going.");
    shell.handlers.stopRun = () => { throw new Error("denied"); };
    await act(shell, shell.byText("ui-button", "Stop run"));
    expect(shell.told("danger")).toEqual(["Could not stop the QA run: denied"]);
    expect(backend.running).toBe(runningRun);
  });

  it("shows the elapsed time as mm:ss, each second, the cost and the findings so far", async () => {
    const { shell } = await boot({ runs: [{ ...runningRun, findingIds: ["a", "b"] }], prepare: (b) => { b.running = { ...runningRun, findingIds: ["a", "b"] }; } });
    expect(shell.text()).toContain("01:05");
    expect(shell.text()).toContain("$0.45");
    expect(shell.text()).toContain("Findings so far 2");
    vi.advanceTimersByTime(1000);
    expect(shell.text()).toContain("01:06");
    vi.advanceTimersByTime(3000);
    expect(shell.text()).toContain("01:09");
    expect(shell.refused).toEqual([]);
  });

  it("shows no cost as a dash and counts the findings of the runs answer", async () => {
    const { shell } = await boot({
      runs: [{ ...runningRun, findingIds: [] }],
      prepare: (b) => { b.running = { ...runningRun, findingIds: [] }; delete b.running.costMicros; b.runs = [{ ...b.running }]; b.runs[0]!.findingIds = ["x"]; },
    });
    expect(shell.text()).toContain("Cost —");
    expect(shell.text()).toContain("Findings so far 1");
  });

  it("links the run's own conversation when the automation does not give one", async () => {
    const { shell } = await boot({ prepare: (b) => { b.running = { ...runningRun, conversation: "c_run" }; } });
    expect(shell.all("ui-link", { href: "papote:?c=c_run" })).toHaveLength(1);
    expect(shell.text()).toContain("Open run");
  });

  it("stops the timer while the view is hidden, catches up when shown, and when the run ends", async () => {
    const { shell, backend } = await boot({ prepare: (b) => { b.running = runningRun; } });
    expect(vi.getTimerCount()).toBe(1);
    shell.post({ t: "hidden" });
    await shell.settle();
    expect(vi.getTimerCount()).toBe(0);
    vi.setSystemTime(NOW_PLUS_MINUTE);
    shell.post({ t: "visible" });
    await shell.settle();
    expect(vi.getTimerCount()).toBe(1);
    expect(shell.text()).toContain("02:05");
    backend.running = null;
    await changed(shell);
    expect(vi.getTimerCount()).toBe(0);
  });
});

describe("the automation's data", () => {
  it("formats a duration as mm:ss", () => {
    expect([clock(0), clock(-5), clock(999), clock(65_000), clock(75 * 60_000 + 3000)]).toEqual(["00:00", "00:00", "00:00", "01:05", "75:03"]);
  });

  it("checks a state, keeping only what it knows", () => {
    expect(asState(null)).toBeNull();
    expect(asState({ key: "k", approved: "yes", hash: "h" })).toBeNull();
    expect(asState({ key: "k", approved: true, hash: "h", running: { startedAt: 1, conversation: "c" }, last: { startedAt: 1, endedAt: 2, ok: false, conversation: "c", error: "x" }, blocked: { reason: "noFolder", name: "n" } }))
      .toEqual({ key: "k", approved: true, hash: "h", running: { startedAt: 1, conversation: "c" }, last: { startedAt: 1, endedAt: 2, ok: false, conversation: "c", error: "x" }, blocked: { reason: "noFolder", name: "n" } });
    expect(asState({ key: "k", approved: false, hash: "h", running: { startedAt: "1" }, last: {}, blocked: {} })).toEqual({ key: "k", approved: false, hash: "h" });
  });

  it("reads the automation answer and the event", () => {
    expect(readAutomation("x")).toBeNull();
    expect(readAutomation({ state: { key: 1 } })).toBeNull();
    expect(readAutomation({ state: null, unavailable: "no" })).toEqual({ read: true, state: null, unavailable: "no", refused: null });
    expect(readAutomation({ state: null, refused: { message: "m" } })?.refused).toEqual({ reason: "", message: "m" });
    expect(readAutomation({ state: null, refused: { reason: 1 } })?.refused).toBeNull();
    const known = { ...UNKNOWN, read: true, unavailable: "no" };
    expect(applyEvent(known, "x")).toBe(known);
    expect(applyEvent(known, { states: [state()] })).toEqual({ read: true, state: state(), unavailable: null, refused: null });
    expect(applyEvent(known, { states: [], refused: [{ reason: "r", message: "m" }] }).refused).toEqual({ reason: "r", message: "m" });
    expect(applyEvent(known, { states: [{ key: "other", approved: true, hash: "h" }] })).toEqual({ ...known, read: true, refused: null });
  });

  it("decides what Run QA shows", () => {
    const s = strings("en");
    const known = { read: true, state: asState(state()), unavailable: null, refused: null };
    expect(runQaLook(s, UNKNOWN, null)).toMatchObject({ disabled: true, act: null, notice: null });
    expect(runQaLook(s, known, null)).toMatchObject({ label: "runQa", disabled: false, act: "run" });
    expect(runQaLook(s, { ...known, state: asState(state({ approved: false })) }, null)).toMatchObject({ label: "approveRunQa", act: "approve" });
    expect(runQaLook(s, known, lastRun)).toMatchObject({ disabled: true, act: null });
    expect(runQaLook(s, { ...known, state: null }, null)).toMatchObject({ disabled: true, notice: null, link: false });
  });
});
