// The automated Note against a stand-in shell, backend and core (wiki: Automated notes › The panel,
// › Panel states, › What a teammate sees): the form and its checks, the switch both ways, every
// panel state as drawn, Run now and the approvals with the shell's one act per press, the outputs
// read together and the events merged by key.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { DashboardData, PanelData } from "../shared/types.ts";
import { words } from "../views/strings.ts";
import { FakeBackend, hashOf, type FakeState } from "./fakeBackend.ts";
import { FakeShell, type Message, type Node } from "./fakeShell.ts";
import "./loadDashboard.ts";

const w = words("en");
/** A local time of December 2026: the tests hold in any time zone. */
const at = (day: number, hour: number, minute: number) => new Date(2026, 11, day, hour, minute).getTime();
const NOW = at(14, 12, 0);
const AUTO = { prompt: "Recap the news.", agent: "assistant", trigger: { kind: "daily", at: "07:30" } };
const PENCIL = "Actions for Markets";
const AUTOMATE = "Have an agent write it…";
const TIME = "Time (HH:MM, 24-hour)";

let shell: FakeShell;
let backend: FakeBackend;

function note(id = "p_n", config: Record<string, unknown> = { automation: AUTO }, place: [number, number] = [1, 1]): PanelData {
  return { id, plugin: "dashboard", panel: "note", title: "Markets", width: 2, height: "fit", column: place[0], row: place[1], config };
}

const dash = (panels: PanelData[]): DashboardData[] => [{ id: "d_1", name: "Today", icon: "kanban", panels }];

/** A backend with one automated note, approved here unless `state` says otherwise, and its last output. */
function automated(state: Partial<FakeState> = {}, output?: string): FakeBackend {
  const b = new FakeBackend(dash([note()]));
  b.states.p_n = { key: "p_n", approved: true, hash: hashOf(AUTO), ...state };
  if (output !== undefined) b.outputs.p_n = { text: output, writtenAt: "2026-12-14T06:31:04Z" };
  return b;
}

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
/** What the person types in a field: no press of its own. */
const type = (n: Node, value: string, seq = 1) => shell.post({ t: "event", node: n.id, name: "input", payload: { value }, seq });
const button = (text: string) => shell.buttons(text)[0] as Node;
const has = (text: string) => shell.buttons(text).length > 0;
const cell = (id = "p_n") => shell.textOf(shell.one("ui-grid-cell", { key: id }));
const calls = (handler: string) => shell.calls.filter((c) => c.handler === handler);
const acts = () => shell.sent("automation").map((m) => ({ act: m.act, key: m.key, hash: m.hash }));
const links = () => shell.all("ui-link").map((l) => [shell.textOf(l), l.props.href]);
const mark = () => [shell.one("ui-status").props.state, shell.textOf(shell.one("ui-status"))];
const savedPanel = () => (calls("dashboard.save").at(-1)?.args.dashboard as DashboardData).panels[0] as PanelData;
const lastRun = (ok: boolean, error?: string) => ({ startedAt: at(14, 7, 30), endedAt: at(14, 7, 31), ok, conversation: "c_last1", ...(error === undefined ? {} : { error }) });

beforeEach(() => {
  vi.useRealTimers();
  vi.spyOn(Date, "now").mockReturnValue(NOW);
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("a manual note", () => {
  it("draws its text with wiki and http links on, a pencil for it and the agent's form in its menu, and asks nothing of the core", async () => {
    await start(new FakeBackend(dash([note("p_n", { text: "See [[wiki:Plan]] and http://example.test" })])));
    expect(shell.one("ui-markdown").props).toEqual({ text: "See [[wiki:Plan]] and http://example.test", wikiLinks: true, httpLinks: true, keep: "note:p_n" });
    expect(button("Edit text").props).toMatchObject({ icon: "pencil", label: "Edit text of Markets" });
    await press(button(PENCIL));
    expect(shell.all("ui-menu-item", { label: AUTOMATE, icon: "bot" })).toHaveLength(1);
    expect(calls("automation.state")).toHaveLength(0);
    expect(calls("outputs.read")).toHaveLength(0);
  });

  it("follows the file: automated by a pull, it is not running here and no output came with it", async () => {
    await start(new FakeBackend(dash([note("p_n", { text: "Mine" })])));
    backend.dashboards = dash([note()]);
    backend.states.p_n = { key: "p_n", approved: false, hash: hashOf(AUTO) };
    backend.version += 1;
    shell.viewEvent("changed", { version: backend.v });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(mark()).toEqual(["idle", "Not running here"]);
    expect(cell()).toContain("Not running on this computer.");
    expect(cell()).toContain("Prompt Recap the news. Agent assistant");
    expect(cell()).toContain("No output on this computer yet.");
    expect(has("Run here") && has("Run now") && has("Edit automation")).toBe(true);
    expect(has("Edit text")).toBe(false);
  });
});

describe("the automation form", () => {
  it("checks the prompt, the hours, the time and the config's size before anything is saved", async () => {
    const b = new FakeBackend(dash([note("p_n", { text: "# Hi" })]));
    b.limits.maxConfigKB = 1;
    await start(b);
    await shell.choose("Markets", AUTOMATE);
    expect(cell()).toContain("An agent writes this note: each run replaces its text with the agent's answer.");
    expect(shell.one("ui-text-field", { label: "Title" }).props).toMatchObject({ value: "Markets", autoFocus: true });
    expect(shell.one("ui-agent-chip").props).toEqual({ value: { agent: "assistant" }, label: "Agent" });
    const select = shell.one("ui-select", { label: "When it runs" });
    expect((select.props.options as { label: string }[]).map((o) => o.label)).toEqual(["Only when Run now is pressed", "Every few hours", "Every day at a set time", "When Papote starts"]);
    expect(cell()).toContain("Runs only on this computer until each teammate approves it.");
    expect(has("Make it a manual note")).toBe(false);
    expect(button("Edit text").props.disabled).toBe(true);

    // What is wrong is said under its field, several at once, never in a toast; it goes as soon as
    // that field is edited.
    const area = shell.one("ui-text-area", { label: "Prompt" });
    const error = (n: Node) => n.props.error ?? null;
    await press(select, "change", { value: "daily" });
    type(shell.one("ui-text-field", { label: TIME }), "7:30");
    await press(button("Save"));
    expect(error(area)).toBe("Write what each run asks the agent.");
    expect(error(shell.one("ui-text-field", { label: TIME }))).toBe("Write it HH:MM, from 00:00 to 23:59.");
    type(area, "x".repeat(4001));
    await shell.settle();
    expect(error(area)).toBeNull();
    expect(error(shell.one("ui-text-field", { label: TIME }))).toBe("Write it HH:MM, from 00:00 to 23:59.");
    type(shell.one("ui-text-field", { label: TIME }), "07:3", 2);
    await shell.settle();
    expect(error(shell.one("ui-text-field", { label: TIME }))).toBeNull();
    await press(button("Save"));
    expect(error(area)).toBe("4,001 characters: 4,000 at most.");
    expect(area.props.hint).toBe("4,001 of 4,000 characters");
    type(area, "x".repeat(2000), 2);

    // Another trigger drops the time's field and its words; the hours' are said under theirs.
    await press(select, "change", { value: "every" });
    const hours = shell.one("ui-number-field", { label: "Hours between runs" });
    expect(hours.props).toMatchObject({ value: 24, min: 1, max: 168 });
    await press(hours, "change", { value: null });
    await press(button("Save"));
    expect(error(hours)).toBe("A whole number from 1 to 168.");
    await press(hours, "change", { value: 6 });
    expect(error(hours)).toBeNull();

    // The size is the caller's check: its refusal is the one toast.
    await press(select, "change", { value: "daily" });
    expect(shell.all("ui-number-field")).toHaveLength(0);
    type(shell.one("ui-text-field", { label: TIME }), "07:30", 3);
    await press(button("Save"));
    expect(shell.toasts().at(-1)?.text).toMatch(/Not saved: the settings are .*, and a panel keeps 1\sKB at most\./);
    expect(shell.toasts().map((t) => `${t.id}:${t.tone}`)).toEqual(["dashboard-save:danger"]);
    expect(cell()).not.toContain("Not saved");
    expect(shell.reds()).toEqual([]);
    expect(calls("dashboard.save")).toHaveLength(0);
    expect(acts()).toEqual([]);

    await press(select, "change", { value: "start" });
    expect(shell.all("ui-text-field", { label: TIME })).toHaveLength(0);
    await press(button("Cancel"));
    expect(shell.one("ui-markdown").props.text).toBe("# Hi");
    expect(button("Edit text").props.disabled).toBe(false);
  });

  it("saves the automation without the text, then approves it in the same press: the save is a call, the approval the one act", async () => {
    await start(new FakeBackend(dash([note("p_n", { text: "# Hi" })])));
    await shell.choose("Markets", AUTOMATE);
    type(shell.one("ui-text-area", { label: "Prompt" }), "Recap the news.");
    type(shell.one("ui-text-field", { label: "Title" }), "News");
    await press(shell.one("ui-agent-chip"), "change", { value: { agent: "wiki.writer", provider: "anthropic", model: "balanced", effort: "low" } });
    await press(shell.one("ui-select", { label: "When it runs" }), "change", { value: "daily" });
    await press(button("Save"));

    const automation = { prompt: "Recap the news.", agent: "wiki.writer", provider: "anthropic", model: "balanced", effort: "low", trigger: { kind: "daily", at: "07:30" } };
    expect(savedPanel()).toMatchObject({ title: "News", config: { automation } });
    expect(savedPanel().config).not.toHaveProperty("text");
    const sent = (shell.messages as Message[]).filter((m) => m.t === "call" || m.t === "automation").map((m) => (m.t === "call" ? m.handler : `act:${String(m.act)}`));
    expect(sent.slice(sent.indexOf("dashboard.save"), sent.indexOf("dashboard.save") + 4)).toEqual(["dashboard.save", "dashboards.read", "automation.state", "act:approve"]);
    expect(acts()).toEqual([{ act: "approve", key: "p_n", hash: hashOf(automation) }]);
    expect(backend.states.p_n).toMatchObject({ approved: true, hash: hashOf(automation) });
    expect(backend.dashboards[0]?.panels[0]?.config).toEqual({ automation });

    // The hand-written text is this computer's output now, drawn as a note's text is.
    expect(shell.one("ui-markdown").props).toEqual({ text: "# Hi", wikiLinks: true, httpLinks: true });
    expect(mark()).toEqual(["idle", "Never run"]);
    expect(cell()).toContain("Not run yet.");
    expect(cell()).not.toContain("Saved, but not approved");
    expect(button("Run now").props).toMatchObject({ disabled: false, label: "Run now: News" });
    expect(has("Edit automation of News") && !has("Edit text")).toBe(true);
  });

  it("leaves a save that outlasted the press saved and not approved, with Run here", async () => {
    await start(new FakeBackend(dash([note("p_n", {})])));
    await shell.choose("Markets", AUTOMATE);
    type(shell.one("ui-text-area", { label: "Prompt" }), "Recap the news.");
    shell.pressPassed = true;
    await press(button("Save"));
    expect(backend.states.p_n).toMatchObject({ approved: false });
    expect(cell()).toContain("Not running on this computer.");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-automation-p_n", tone: "warning", text: "Saved, but not approved in the same press. Press Run here to run it on this computer." })]);
    shell.pressPassed = false;
    await press(button("Run here"));
    expect(acts().map((a) => a.act)).toEqual(["approve", "approve"]);
    expect(backend.states.p_n).toMatchObject({ approved: true });
    expect(cell()).toContain("Not run yet. Runs when you press Run now.");
    expect(cell()).not.toContain("Saved, but not approved");
    expect(has("Run here")).toBe(false);
  });

  it("approves an edit made in this computer's form, which is not a change from outside", async () => {
    await start(automated({ last: lastRun(true), nextDue: at(15, 7, 30) }, "Old answer"));
    await press(button("Edit automation"));
    expect(shell.one("ui-text-area", { label: "Prompt" }).props.value).toBe("Recap the news.");
    expect(shell.one("ui-select", { label: "When it runs" }).props.value).toBe("daily");
    expect(shell.one("ui-text-field", { label: TIME }).props.value).toBe("07:30");
    expect(has("Run now")).toBe(false);
    expect(button("Edit automation").props.disabled).toBe(true);
    type(shell.one("ui-text-area", { label: "Prompt" }), "Recap the sports news.");
    await press(button("Save"));
    const automation = { ...AUTO, prompt: "Recap the sports news." };
    expect(acts()).toEqual([{ act: "approve", key: "p_n", hash: hashOf(automation) }]);
    expect(backend.states.p_n).toMatchObject({ approved: true });
    expect(cell()).not.toContain("Changed outside Papote");
    expect(cell()).toContain(`Updated today ${w.time(at(14, 7, 31))}.`);
    expect(shell.one("ui-markdown").props.text).toBe("Old answer");
  });

  it("makes it a manual note again, with this computer's last output as its text", async () => {
    await start(automated({}, "## Markets\nUp."));
    await press(button("Edit automation"));
    await press(button("Make it a manual note"));
    expect(savedPanel().config).toEqual({});
    expect(backend.dashboards[0]?.panels[0]?.config).toEqual({ text: "## Markets\nUp." });
    expect(shell.one("ui-markdown").props.text).toBe("## Markets\nUp.");
    expect(shell.all("ui-status")).toHaveLength(0);
    expect(button("Edit text").props.disabled).toBe(false);
    expect(acts()).toEqual([]);
  });
});

describe("the panel states, each in words and a mark", () => {
  it("Never run: the next run in local time, no output here yet, Run now", async () => {
    await start(automated({ nextDue: at(14, 19, 30) }));
    expect(mark()).toEqual(["idle", "Never run"]);
    expect(cell()).toContain(`Not run yet. Next: today ${w.time(at(14, 19, 30))}.`);
    expect(cell()).toContain("No output on this computer yet.");
    expect(button("Run now").props).toMatchObject({ disabled: false, label: "Run now: Markets" });
    expect(links()).toEqual([]);
    expect(has("Run here")).toBe(false);
  });

  it("Running: Open the run, Stop, and Run now held reading since when; stopped, it failed and keeps its text", async () => {
    const since = w.time(at(14, 11, 58));
    await start(automated({ running: { startedAt: at(14, 11, 58), conversation: "c_run7" } }, "Old text"));
    expect(mark()).toEqual(["running", "Running"]);
    expect(cell()).toContain(`Running since ${since} with assistant…`);
    expect(links()).toEqual([["Open the run", "papote:?c=c_run7"]]);
    expect(button("Run now").props).toMatchObject({ icon: "play", disabled: true });
    const text = shell.one("ui-markdown");
    await press(button("Stop"));
    expect(calls("automation.stop").map((c) => c.args)).toEqual([{ key: "p_n" }]);
    expect(mark()).toEqual(["failed", "Failed"]);
    expect(cell()).toContain(`Failed today ${w.time(at(14, 11, 59))}: Stopped.`);
    expect(links()).toEqual([["Open the last run", "papote:?c=c_run7"]]);
    expect(button("Run now").props).toMatchObject({ disabled: false, label: "Run now: Markets" });
    // The output was not drawn again for a new status.
    expect(shell.one("ui-markdown").id).toBe(text.id);
    expect(acts()).toEqual([]);
  });

  it("Done, Failed and Skipped: when, why, the next run, the last run to open", async () => {
    const next = at(15, 7, 30);
    await start(automated({ last: lastRun(true), nextDue: next }, "Answer"));
    expect(mark()).toEqual(["succeeded", "Done"]);
    expect(cell()).toContain(`Updated today ${w.time(at(14, 7, 31))}. Next: tomorrow ${w.time(next)}.`);
    expect(links()).toEqual([["Open the last run", "papote:?c=c_last1"]]);
    expect(shell.one("ui-markdown").props).toEqual({ text: "Answer", wikiLinks: true, httpLinks: true });

    await start(automated({ last: lastRun(false, "Turn cap reached: 100 of 100 steps"), nextDue: next }, "Answer"));
    expect(mark()).toEqual(["failed", "Failed"]);
    expect(cell()).toContain(`Failed today ${w.time(at(14, 7, 31))}: Turn cap reached: 100 of 100 steps. Next: tomorrow ${w.time(next)}.`);
    expect(shell.one("ui-markdown").props.text).toBe("Answer");
    expect(button("Run now").props.disabled).toBe(false);

    await start(automated({ last: lastRun(true), skipped: at(14, 7, 30), nextDue: next }, "Answer"));
    expect(mark()).toEqual(["warning", "Skipped"]);
    expect(cell()).toContain(`Skipped at ${w.time(at(14, 7, 30))}: the previous run was still going.`);
    expect(links()).toEqual([["Open the last run", "papote:?c=c_last1"]]);
  });

  it("Changed: approved by Run here, as shown", async () => {
    await start(automated({ approved: false, last: lastRun(true) }, "Answer"));
    expect(mark()).toEqual(["pending", "Changed"]);
    expect(cell()).toContain("Changed outside Papote: approve to run it here.");
    expect(cell()).toContain("Prompt Recap the news. Agent assistant");
    await press(button("Run here"));
    expect(acts()).toEqual([{ act: "approve", key: "p_n", hash: hashOf(AUTO) }]);
    expect(mark()).toEqual(["succeeded", "Done"]);
    expect(cell()).not.toContain("Prompt");
  });

  it("Cannot run: the reason with its link, and Run now held; the output unreadable is said", async () => {
    const b = automated({ blocked: { reason: "unknownAgent", name: "wiki.writer" } });
    b.outputs.p_n = { unreadable: true };
    await start(b);
    expect(mark()).toEqual(["error", "Cannot run"]);
    expect(cell()).toContain("The agent wiki.writer is not in this workspace.");
    expect(links()).toEqual([["Settings › Agents", "papote:settings/agents"]]);
    expect(button("Run now").props.disabled).toBe(true);
    expect(cell()).toContain("The last output on this computer cannot be read");
  });

  it("Cannot run without the grant, then runs once it came and the tab is shown again", async () => {
    const b = automated({ nextDue: at(14, 19, 30) });
    b.unavailable = "the plugin is not granted capability:automation";
    await start(b);
    expect(mark()).toEqual(["error", "Cannot run"]);
    expect(cell()).toContain("Automated notes cannot run here: the plugin is not granted capability:automation.");
    expect(links()).toEqual([["Open the Dashboard's permissions", "papote:settings/plugins/dashboard"]]);
    b.unavailable = null;
    shell.context([]);
    await shell.settle();
    expect(mark()).toEqual(["idle", "Never run"]);
    expect(calls("automation.state")).toHaveLength(2);
  });
});

describe("the person's presses", () => {
  it("Run now approves what is shown and runs it once; an act outside a press, or a second in one, is refused", async () => {
    await start(automated({ approved: false }));
    const raw = (n: Node) => shell.post({ t: "event", node: n.id, name: "press", payload: null });
    // No press of the person's reached the view: the shell refuses, nothing runs.
    raw(button("Run now"));
    await shell.settle();
    expect(backend.states.p_n).toMatchObject({ approved: false });
    const refusal = expect.objectContaining({ id: "dashboard-automation-p_n", tone: "danger", text: "Papote took no press for this: press again." });
    expect(shell.toasts()).toEqual([refusal]);
    await press(button("Run here"));
    expect(backend.states.p_n).toMatchObject({ approved: true });
    // The same press has done its one act.
    raw(button("Run now"));
    await shell.settle();
    expect(backend.states.p_n?.running).toBeUndefined();
    expect(shell.toasts()).toEqual([refusal, refusal]);

    await press(button("Run now"));
    expect(acts().at(-1)).toEqual({ act: "run", key: "p_n", hash: hashOf(AUTO) });
    expect(backend.states.p_n?.running).toEqual({ startedAt: NOW, conversation: "c_run1" });
    expect(mark()).toEqual(["running", "Running"]);
    expect(button("Run now").props.disabled).toBe(true);
    // The run's start takes the place of the refusal's toast (the note's own id).
    expect(shell.toasts().at(-1)).toMatchObject({ id: "dashboard-automation-p_n", tone: "neutral", text: "Markets: run started" });
    expect(cell()).not.toContain("press again");
    expect(shell.refused).toEqual([]);
  });

  it("approves nothing when the automation changed since it was shown: the state and the file are read again", async () => {
    await start(automated({ approved: false }));
    // A pull changed the prompt: the core holds the new hash, the panel still shows the old one.
    const changed = { ...AUTO, prompt: "Recap the sports news." };
    backend.dashboards = dash([note("p_n", { automation: changed })]);
    backend.version += 1;
    backend.states.p_n = { key: "p_n", approved: false, hash: hashOf(changed) };
    await press(button("Run now"));
    expect(backend.states.p_n).toEqual({ key: "p_n", approved: false, hash: hashOf(changed) });
    expect(shell.told("danger")).toEqual(["The automation changed since it was shown: nothing was approved. Check it, then press again."]);
    expect(calls("automation.state").at(-1)?.args).toEqual({ keys: ["p_n"] });
    expect(cell()).toContain("Prompt Recap the sports news.");
    await press(button("Run now"));
    expect(acts().at(-1)).toEqual({ act: "run", key: "p_n", hash: hashOf(changed) });
    expect(backend.states.p_n?.running).toBeDefined();
  });

  it("turns it off on this computer from the pencil menu, in that press; the file keeps the automation", async () => {
    await start(automated({ last: lastRun(true), nextDue: at(15, 7, 30) }, "Answer"));
    await press(shell.one("ui-icon-button", { label: PENCIL }));
    await press(shell.one("ui-menu-item", { label: "Turn off on this computer" }), "select");
    expect(shell.sent("automation")).toEqual([expect.objectContaining({ act: "revoke", key: "p_n" })]);
    expect(shell.sent("automation")[0]).not.toHaveProperty("hash");
    expect(shell.all("ui-menu", { open: true })).toHaveLength(0);
    expect(mark()).toEqual(["idle", "Not running here"]);
    expect(shell.one("ui-markdown").props.text).toBe("Answer");
    expect(backend.dashboards[0]?.panels[0]?.config).toEqual({ automation: AUTO });
    // Not approved here: nothing to turn off.
    await press(shell.one("ui-icon-button", { label: PENCIL }));
    expect(shell.all("ui-menu-item", { label: "Turn off on this computer" })).toHaveLength(0);
    await press(shell.one("ui-menu-item", { label: "Remove" }), "select");
    expect(shell.one("ui-confirm", { open: true }).props.text).toBe("Its prompt and its last output on this computer are deleted too.");
  });
});

describe("what this computer knows", () => {
  const three = () => {
    const b = new FakeBackend(dash([note("p_a", undefined, [1, 1]), note("p_b", undefined, [3, 1]), note("p_c", undefined, [1, 5])]));
    for (const id of ["p_a", "p_b", "p_c"]) {
      b.states[id] = { key: id, approved: true, hash: hashOf(AUTO), nextDue: at(15, 7, 30) };
      b.outputs[id] = { text: `Output of ${id}`, writtenAt: "2026-12-14T06:31:04Z" };
    }
    return b;
  };

  it("asks the states once for the page, and the outputs together, again for what the backend puts off", async () => {
    const b = three();
    b.outputsAtOnce = 1;
    await start(b);
    expect(calls("automation.state").map((c) => c.args)).toEqual([{}]);
    expect(calls("outputs.read").map((c) => c.args.panels)).toEqual([["p_a", "p_b", "p_c"], ["p_b", "p_c"], ["p_c"]]);
    expect(["p_a", "p_b", "p_c"].map((id) => cell(id).includes(`Not run yet. Next: tomorrow ${w.time(at(15, 7, 30))}.`))).toEqual([true, true, true]);
    expect(shell.all("ui-markdown").map((m) => m.props.text).sort((x, y) => String(x).localeCompare(String(y)))).toEqual(["Output of p_a", "Output of p_b", "Output of p_c"]);
  });

  it("merges an automation event's states by key, and reads again only the output an output event names", async () => {
    await start(three());
    const read = calls("outputs.read").length;
    const hash = hashOf(AUTO);
    shell.viewEvent("automation", { states: [{ key: "p_a", approved: true, hash, running: { startedAt: at(14, 11, 58), conversation: "c_run2" } }, "junk", { key: 4 }] });
    await shell.settle();
    expect(cell("p_a")).toContain(`Running since ${w.time(at(14, 11, 58))} with assistant…`);
    expect(cell("p_b")).toContain("Not run yet. Next: tomorrow");
    expect(cell("p_c")).toContain("Not run yet. Next: tomorrow");

    // The run ended: the backend wrote its output, then the core sent its state.
    backend.outputs.p_a = { text: "Fresh", writtenAt: "2026-12-14T12:00:00Z" };
    shell.viewEvent("output", { panel: "p_a" });
    shell.viewEvent("output", { panel: "p_elsewhere" });
    shell.viewEvent("output", "junk");
    shell.viewEvent("automation", { states: [{ key: "p_a", approved: true, hash, last: { startedAt: at(14, 11, 58), endedAt: NOW, ok: true, conversation: "c_run2" }, nextDue: at(15, 7, 30) }] });
    await shell.settle();
    expect(calls("outputs.read").slice(read).map((c) => c.args.panels)).toEqual([["p_a"]]);
    expect(cell("p_a")).toContain(`Updated today ${w.time(NOW)}. Next: tomorrow`);
    expect(cell("p_a")).toContain("Open the last run");
    expect(shell.all("ui-markdown").map((m) => m.props.text)).toContain("Fresh");
    expect(shell.all("ui-markdown").map((m) => m.props.text)).not.toContain("Output of p_a");

    // An entry the core refused alone: that note cannot run, the others are as they were.
    shell.viewEvent("automation", { states: [], refused: [{ index: 1, key: "p_b", code: -32602, reason: "unknown-agent", message: "no agent ghost in this workspace" }] });
    await shell.settle();
    expect(cell("p_b")).toContain("Papote did not take this automation: no agent ghost in this workspace.");
    expect(cell("p_c")).toContain("Not run yet. Next: tomorrow");
    expect(calls("automation.state")).toHaveLength(1);
    expect(shell.refused).toEqual([]);
  });
});
