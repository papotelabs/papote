// The automated Note's acts bound to what the panel shows, and its late answers (wiki: Automated
// notes › On which computer it runs): an approval names the hash of the automation shown or just
// saved, never a newer one the core holds; a save that ends after its form was closed changes
// nothing of the editor opened since; a dashboard no longer shown stops following its notes.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { DashboardData, PanelData } from "../shared/types.ts";
import { FakeBackend, hashOf } from "./fakeBackend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadDashboard.ts";

const AUTO = { prompt: "Recap the news.", agent: "assistant", trigger: { kind: "daily", at: "07:30" } };
const CHANGED = { ...AUTO, prompt: "Recap the sports news." };

let shell: FakeShell;
let backend: FakeBackend;

function note(id = "p_n", config: Record<string, unknown> = { automation: AUTO }): PanelData {
  return { id, plugin: "dashboard", panel: "note", title: "Markets", width: 2, height: "fit", column: 1, row: 1, config };
}

const dash = (panels: PanelData[], id = "d_1"): DashboardData => ({ id, name: `Dashboard ${id}`, icon: "kanban", panels });

async function start(b: FakeBackend): Promise<void> {
  backend = b;
  shell = new FakeShell(b.handlers());
  shell.acts = (act, key, hash) => b.act(act, key, hash);
  b.emit = (name, data) => shell.viewEvent(name, data);
  shell.install();
  vi.resetModules();
  await import("../views/dashboard.ts");
  shell.init();
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const press = async (n: Node, name = "press", payload: unknown = null) => {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
};
const type = (n: Node, value: string, seq = 1) => shell.post({ t: "event", node: n.id, name: "input", payload: { value }, seq });
const button = (text: string) => shell.buttons(text)[0] as Node;
const cell = (id = "p_n") => shell.textOf(shell.one("ui-grid-cell", { key: id }));
const acts = () => shell.sent("automation").map((m) => ({ act: m.act, key: m.key, hash: m.hash }));

beforeEach(() => {
  vi.useRealTimers();
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("an act names the automation the panel shows", () => {
  it("Run now sends the hash of the prompt shown, not a newer one the core sent: it approves nothing then", async () => {
    const b = new FakeBackend([dash([note()])]);
    b.states.p_n = { key: "p_n", approved: false, hash: hashOf(AUTO) };
    await start(b);
    // A pull changed the prompt; the core heard of it and says so before the file is read again.
    backend.dashboards = [dash([note("p_n", { automation: CHANGED })])];
    backend.version += 1;
    backend.states.p_n = { key: "p_n", approved: false, hash: hashOf(CHANGED) };
    shell.viewEvent("automation", { states: [backend.states.p_n] });
    await shell.settle();
    expect(cell()).toContain("Prompt Recap the news.");

    await press(button("Run now"));
    expect(acts()).toEqual([{ act: "run", key: "p_n", hash: hashOf(AUTO) }]);
    expect(backend.states.p_n).toEqual({ key: "p_n", approved: false, hash: hashOf(CHANGED) });
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-automation-p_n", tone: "danger", text: expect.stringContaining("The automation changed since it was shown: nothing was approved.") })]);
    // Drawn again from the file: the press now approves what it shows.
    expect(cell()).toContain("Prompt Recap the sports news.");
    await press(button("Run here"));
    expect(acts().at(-1)).toEqual({ act: "approve", key: "p_n", hash: hashOf(CHANGED) });
    expect(backend.states.p_n?.approved).toBe(true);
  });

  it("the form's Save approves the hash its save answered, not one the core holds since", async () => {
    await start(new FakeBackend([dash([note("p_n", { text: "# Hi" })])]));
    // A change from elsewhere reaches the core between the save and the approval.
    backend.afterSave = () => {
      backend.states.p_n = { key: "p_n", approved: false, hash: hashOf(CHANGED) };
    };
    await shell.choose("Markets", "Have an agent write it…");
    type(shell.one("ui-text-area", { label: "Prompt" }), "Recap the news.");
    await press(button("Save"));
    const saved = { prompt: "Recap the news.", agent: "assistant", trigger: { kind: "manual" } };
    expect(acts()).toEqual([{ act: "approve", key: "p_n", hash: hashOf(saved) }]);
    expect(backend.states.p_n).toMatchObject({ approved: false, hash: hashOf(CHANGED) });
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-automation-p_n", tone: "warning", text: expect.stringContaining("Saved, but not approved in the same press.") })]);
    expect(cell()).not.toContain("Saved, but not approved");
  });
});

describe("late answers", () => {
  it("a save that ends after its form was closed leaves the editor opened since open, and approves nothing", async () => {
    await start(new FakeBackend([dash([note("p_n", { text: "# Hi" })])]));
    let release = () => {};
    const held = new Promise<void>((r) => {
      release = r;
    });
    const save = shell.handlers["dashboard.save"];
    if (!save) throw new Error("no dashboard.save");
    shell.handlers["dashboard.save"] = async (a) => {
      await held;
      return save(a);
    };
    await shell.choose("Markets", "Have an agent write it…");
    type(shell.one("ui-text-area", { label: "Prompt" }), "Recap the news.");
    shell.holdCalls(true);
    await press(button("Save"));
    // The person cancels while it saves, then opens the text editor.
    await press(button("Cancel"));
    await press(button("Edit text"));
    type(shell.one("ui-text-area", { label: "Text, in Markdown" }), "Typed meanwhile");
    release();
    await shell.settle();
    shell.holdCalls(false);
    expect(shell.refused).toEqual([]);
    expect(acts()).toEqual([]);
    // Still the text editor, with what was typed in it.
    expect(shell.all("ui-text-area", { label: "Text, in Markdown" })).toHaveLength(1);
    expect(shell.all("ui-text-area", { label: "Prompt" })).toHaveLength(0);
    // The note is automated now: its Save keeps the draft and writes no text it would not show.
    const saves = shell.calls.filter((c) => c.handler === "dashboard.save").length;
    await press(button("Save"));
    expect(shell.told("danger")).toEqual([expect.stringContaining("Not saved: this note was automated since you opened it")]);
    expect(shell.calls.filter((c) => c.handler === "dashboard.save").length).toBe(saves);
    expect(backend.dashboards[0]?.panels[0]?.config).not.toHaveProperty("text");
    expect(shell.all("ui-text-area", { label: "Text, in Markdown" })).toHaveLength(1);
  });

  it("an answer older than an automation event does not undo it", async () => {
    const b = new FakeBackend([dash([note()])]);
    const running = { startedAt: Date.now(), conversation: "c_run1" };
    b.states.p_n = { key: "p_n", approved: true, hash: hashOf(AUTO), running };
    // The page's read of the states is answered as the core held them when asked, but late.
    const handlers = b.handlers();
    const read = handlers["automation.state"];
    if (!read) throw new Error("no automation.state");
    let release = () => {};
    const held = new Promise<void>((r) => {
      release = r;
    });
    handlers["automation.state"] = async (a) => {
      const answer = read(a);
      await held;
      return answer;
    };
    backend = b;
    shell = new FakeShell(handlers);
    b.emit = (name, data) => shell.viewEvent(name, data);
    shell.install();
    vi.resetModules();
    await import("../views/dashboard.ts");
    shell.holdCalls(true);
    shell.init();
    await shell.settle();
    // The run ended meanwhile, and the event saying so came first.
    const last = { startedAt: running.startedAt, endedAt: running.startedAt + 60_000, ok: true, conversation: "c_run1" };
    shell.viewEvent("automation", { states: [{ key: "p_n", approved: true, hash: hashOf(AUTO), last }] });
    await shell.settle();
    release();
    await shell.settle();
    shell.holdCalls(false);
    expect(shell.refused).toEqual([]);
    expect(cell()).not.toContain("Running since");
    expect(cell()).toContain("Open the last run");
    expect(button("Run now").props.disabled).toBe(false);
  });

  it("reads an output again when the tab is shown again after its request failed, not after an unreadable file", async () => {
    const b = new FakeBackend([dash([note()])]);
    b.states.p_n = { key: "p_n", approved: true, hash: hashOf(AUTO) };
    b.outputs.p_n = { text: "Kept", writtenAt: "2026-12-14T06:31:04Z" };
    const handlers = b.handlers();
    const read = handlers["outputs.read"];
    if (!read) throw new Error("no outputs.read");
    let fails = 1;
    handlers["outputs.read"] = (a) => {
      if (fails-- > 0) throw new Error("the backend is restarting");
      return read(a);
    };
    backend = b;
    shell = new FakeShell(handlers);
    b.emit = (name, data) => shell.viewEvent(name, data);
    shell.install();
    vi.resetModules();
    await import("../views/dashboard.ts");
    shell.init();
    await shell.settle();
    // Why is a toast; in its place, what is missing, never the file said unreadable.
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-outputs", tone: "danger", text: "Could not read the automated notes' outputs: the backend is restarting", action: { label: "Retry" } })]);
    expect(cell()).toContain("Output not loaded");
    expect(cell()).not.toContain("cannot be read");
    shell.context([]);
    await shell.settle();
    expect(shell.one("ui-markdown").props.text).toBe("Kept");
    // A file that cannot be read is not asked again for showing the tab.
    b.outputs.p_n = { unreadable: true };
    shell.viewEvent("output", { panel: "p_n" });
    await shell.settle();
    const reads = shell.calls.filter((c) => c.handler === "outputs.read").length;
    shell.context([]);
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "outputs.read")).toHaveLength(reads);
  });

  it("asks the states again when the tab is shown again after the first ask failed, events since notwithstanding", async () => {
    const b = new FakeBackend([dash([note("p_a"), { ...note("p_b"), row: 5 }])]);
    b.states.p_a = { key: "p_a", approved: true, hash: hashOf(AUTO) };
    b.states.p_b = { key: "p_b", approved: true, hash: hashOf(AUTO) };
    const handlers = b.handlers();
    const read = handlers["automation.state"];
    if (!read) throw new Error("no automation.state");
    let fails = 1;
    handlers["automation.state"] = (a) => {
      if (fails-- > 0) throw new Error("the backend is restarting");
      return read(a);
    };
    backend = b;
    shell = new FakeShell(handlers);
    b.emit = (name, data) => shell.viewEvent(name, data);
    shell.install();
    vi.resetModules();
    await import("../views/dashboard.ts");
    shell.init();
    await shell.settle();
    // Why is a toast; each note says its state is not loaded, with Retry.
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-automation-states", tone: "danger", text: "Could not read the automated notes' states: the backend is restarting", action: { label: "Retry" } })]);
    expect(cell("p_a")).toContain("Not loaded Its state on this computer is not loaded. Retry");
    expect(shell.text()).not.toContain("restarting");
    // An event for `p_b` alone says nothing of `p_a`.
    shell.viewEvent("automation", { states: [b.states.p_b] });
    await shell.settle();
    const asks = shell.calls.filter((c) => c.handler === "automation.state").length;
    shell.context([]);
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "automation.state")).toHaveLength(asks + 1);
    expect(cell("p_a")).toContain("Not run yet.");
  });

  it("a dashboard no longer shown stops following its notes' states and outputs", async () => {
    const b = new FakeBackend([dash([note()]), dash([note("p_o", { text: "Other" })], "d_2")]);
    b.states.p_n = { key: "p_n", approved: true, hash: hashOf(AUTO) };
    b.outputs.p_n = { text: "Old", writtenAt: "2026-12-14T06:31:04Z" };
    await start(b);
    expect(shell.one("ui-markdown").props.text).toBe("Old");
    shell.context(["d_2"]);
    await shell.settle();
    expect(shell.all("ui-grid-cell", { key: "p_n" })).toHaveLength(0);
    const read = shell.calls.filter((c) => c.handler === "outputs.read").length;
    // The note's run ends while another dashboard is shown: nothing is drawn into the old grid (a
    // frame still watching would touch a removed node, an error that fails the run).
    backend.outputs.p_n = { text: "Fresh", writtenAt: "2026-12-14T12:00:00Z" };
    shell.viewEvent("output", { panel: "p_n" });
    shell.viewEvent("automation", { states: [{ key: "p_n", approved: true, hash: hashOf(AUTO), running: { startedAt: Date.now(), conversation: "c_run1" } }] });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.calls.filter((c) => c.handler === "outputs.read").length - read).toBeLessThanOrEqual(1);
    expect(shell.all("ui-markdown").map((m) => m.props.text)).toEqual(["Other"]);
  });
});
