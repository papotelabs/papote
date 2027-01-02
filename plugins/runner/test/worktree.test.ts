// Scripts marked `worktree` and their runs in agents' own folders, in the Runner tab (form.ts,
// detail.ts, history.ts, historyPane.ts, summary.ts) and on the Dashboard panel (panel/runsModel.ts):
// the form's checkbox, the mark in the head and in Allow, the live worktree runs under the head
// with their log and Stop, their rows in History, and the panel's mark.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FakeBackend, type FakeRun, type FakeScript } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";
import { panelRows } from "../views/panel/runsModel.ts";
import { asHistory } from "../views/historyModel.ts";
import { strings } from "../views/strings.ts";

let shell: FakeShell;

const preview: FakeScript = { name: "preview", command: "node tools/dev/worktree-preview.mjs", worktree: true };
const dev: FakeScript = { name: "dev", command: "pnpm dev", cwd: "web" };

async function start(b: FakeBackend, query: Record<string, string> = {}): Promise<void> {
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(query, "wide");
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function send(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

function calls(handler: string): Record<string, unknown>[] {
  return shell.calls.filter((c) => c.handler === handler).map((c) => c.args);
}

function agentRun(id: string, folder: string, extra: Partial<FakeRun> = {}): FakeRun {
  return { id, script: "preview", owner: { kind: "agent", title: "Fix login" } as never, state: "running", pid: 9, startedAt: Date.now() - 60_000, worktree: folder, ...extra };
}

/** preview with a live run in the agent's worktree fix-login, and none in the workspace. */
function withWorktreeRun(): FakeBackend {
  const b = new FakeBackend([preview, dev]);
  b.runs.push(agentRun("x_5", ".papote/work/fix-login"));
  b.store("x_5", [{ stream: "stdout", ts: 1, text: "papote preview: ready\n" }]);
  return b;
}

// Noon, so a run started an hour ago is of the same day: just after midnight its time reads
// `Mon 11:54 PM`, not `11:54 PM`.
beforeEach(() => {
  vi.useFakeTimers({ now: new Date(2026, 11, 6, 12, 0), toFake: ["Date"] });
});

// Settled, so what the view writes as it is disposed lands in its own shell, not the next test's.
afterEach(async () => {
  vi.useRealTimers();
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("the worktree mark", () => {
  it("is a checkbox of the form, sent only when ticked", async () => {
    await start(new FakeBackend([dev]));
    const bar = shell.all("ui-page-toolbar").find((b) => ((b.props.items ?? []) as { label: string }[]).some((i) => i.label === "New script")) as Node;
    await send(bar, "press", { key: ((bar.props.items ?? []) as { key: string; label: string }[]).find((i) => i.label === "New script")?.key });
    const box = shell.one("ui-checkbox", { label: "Runs in the agent's worktree" });
    expect(box.props.checked).toBe(false);
    await send(shell.find("ui-text-field", (n) => n.props.label === "Name"), "input", { value: "preview" });
    await send(shell.find("ui-text-field", (n) => n.props.label === "Command"), "input", { value: "node tools/dev/worktree-preview.mjs" });
    await send(box, "change", { checked: true });
    await send(shell.byText("ui-button", "Save"));
    expect(calls("save")).toEqual([{ name: "preview", command: "node tools/dev/worktree-preview.mjs", worktree: true, version: "1" }]);
  });

  it("is said in the head, and in Allow with what it covers", async () => {
    await start(new FakeBackend([preview, dev], ["dev"]), { script: "preview" });
    expect(shell.text()).toContain("Runs in the agent's worktree when an agent in one starts it");
    expect(shell.text()).toContain("preview needs your OK before it can run");
    expect(shell.text()).toContain("Allowing it covers every such folder.");
  });

  it("added to an allowed script shows as a changed line", async () => {
    const b = new FakeBackend([{ ...preview, worktree: false }]);
    b.scripts[0] = preview;
    await start(b, { script: "preview" });
    expect(shell.text()).toContain("preview changed: it needs your OK again");
    expect(shell.textOf(shell.one("ui-table"))).toContain("+ Worktree Runs in the agent's worktree");
  });

  it("is a badge beside the script's name when several are selected", async () => {
    await start(new FakeBackend([preview, dev]));
    const list = shell.one("ui-list");
    await send(list, "select", { key: "s:dev", index: 1, via: "click", mods: { ctrl: true, shift: false, alt: false }, selected: ["s:preview", "s:dev"] });
    expect(shell.one("ui-page-header", { title: "2 scripts selected" })).toBeTruthy();
    expect(shell.all("ui-badge", { icon: "git-branch" }).map((n) => shell.textOf(n))).toEqual(["worktree"]);
  });
});

describe("a run in an agent's worktree", () => {
  it("is listed under the head with its folder, apart from the workspace's run, and stops there", async () => {
    const b = withWorktreeRun();
    await start(b, { script: "preview" });
    expect(shell.text()).toContain("In agents' worktrees");
    expect(shell.text()).toContain("worktree fix-login");
    expect(shell.text()).toContain("running · an agent: Fix login");
    // The head acts on the workspace's run, which has never run: Start, not Stop.
    const items = shell.all("ui-page-toolbar").flatMap((t) => (t.props.items ?? []) as { label: string }[]).map((i) => i.label);
    expect(items).toContain("Start");
    expect(items).not.toContain("Stop");
    await send(shell.one("ui-button", { label: "Stop the run in .papote/work/fix-login" }));
    expect(calls("stop")).toEqual([{ run: "x_5" }]);
    expect(shell.text()).not.toContain("In agents' worktrees");
  });

  it("opens its live log in History, which marks it and stops it there", async () => {
    await start(withWorktreeRun(), { script: "preview" });
    await send(shell.one("ui-button", { label: "Log of the run in .papote/work/fix-login" }));
    expect(shell.sent("navigate").at(-1)).toMatchObject({ query: { script: "preview", run: "x_5" } });
    const log = shell.one("ui-log");
    expect(log.props.log).toBe("run:x_5");
    expect(log.props.label).toMatch(/^Log of preview, run started \d+:\d\d/);
    expect(shell.text()).toMatch(/Run of \d+:\d\d\S* \S+ · live/);
    expect(shell.text()).not.toContain("x_5");
    expect(shell.text(shell.one("ui-table"))).toContain("live · open below");
    expect(shell.text(shell.one("ui-table"))).toContain("worktree fix-login");
    // Stop is both under the head and above the log it opened; the latter stops it too.
    const stops = shell.all("ui-button", { label: "Stop the run in .papote/work/fix-login" });
    expect(stops).toHaveLength(2);
    await send(stops[1] as Node);
    expect(calls("stop")).toEqual([{ run: "x_5" }]);
  });

  it("opens from its History row while live, and an ended one reads as any past run", async () => {
    const b = withWorktreeRun();
    b.runs.push(agentRun("x_3", ".papote/work/gone", { state: "stopped", startedAt: Date.now() - 3_600_000, endedAt: Date.now() - 3_000_000 }));
    b.store("x_3", [{ stream: "stdout", ts: 1, text: "bye\n" }, { close: true }, { end: { state: "stopped", endedAt: Date.now() } }]);
    await start(b, { script: "preview" });
    await send(shell.one("ui-tabs"), "select", { key: "history" });
    // The newest ended run opens first: the one whose worktree is gone, ended as any run.
    expect(shell.one("ui-log").props.log).toBe("run:x_3");
    expect(shell.text()).toMatch(/Run of (\S+ )?\d+:\d\d/); // An hour ago is the day before, just after midnight.
    expect(shell.text()).not.toContain("x_3");
    expect(shell.text()).toContain("worktree gone");
    await send(shell.byText("ui-button", "live · open"));
    expect(shell.one("ui-log").props.log).toBe("run:x_5");
  });
});

describe("the Dashboard panel", () => {
  it("marks a worktree's run with its folder's last name", () => {
    const runs = asHistory({ runs: [agentRun("x_5", ".papote/work/fix-login"), { id: "x_1", script: "dev", owner: { kind: "person" }, state: "running", startedAt: 1 }] }) ?? [];
    const rows = panelRows(runs, strings("en"), Date.now());
    expect(rows.map((r) => [r.id, r.script, r.worktree])).toEqual([["x_5", "preview", "fix-login"], ["x_1", "dev", null]]);
    expect(rows[0]?.href).toContain("run=x_5");
  });
});
