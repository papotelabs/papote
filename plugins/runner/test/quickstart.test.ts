// The Dashboard panel Quick start (views/panel/quickstart.ts) in a stand-in shell, backend and
// dashboard: picking scripts into its config, each picked script's state and buttons, Start, Stop
// and Restart through the tab's own handlers and refusals, the way to the Runner tab for a script
// that needs the person's OK, a missing script's Remove, and reading again on the Runner's events.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeBackend, type FakeScript } from "./backend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadQuickstart.ts";
import type { ConfigHost } from "@papote/plugin-common/testing";

class PanelShell extends FakeShell {
  panel(config: Record<string, unknown>, size: string, columns: number): void {
    this.initView("dashboard.panel", { instance: "p_1", dashboard: "d_1", columns, rows: "fit", config }, size);
  }

  /** The dashboard sends the panel's context again, with `config`. */
  config(config: Record<string, unknown>): void {
    this.sendContext({ instance: "p_1", dashboard: "d_1", columns: 2, rows: "fit", config });
  }
}

let shell: PanelShell;
/** Whether the panel of `shell` is still running. */
let running = false;

/**
 * Disposes the panel open, as the dashboard does when it goes: its poller stops. Left running, a
 * panel's timer (2 s while a run is live) reads `scripts` through whichever shell is installed then,
 * so a later test saw a read it never made.
 */
async function close(): Promise<void> {
  if (!running) return;
  running = false;
  shell.post({ t: "dispose" });
  await shell.settle();
}

afterEach(close);

async function open(handlers: Record<string, Handler>, config: Record<string, unknown> = {}, opts: { host?: ConfigHost; size?: string; columns?: number; kept?: Map<string, unknown> } = {}): Promise<void> {
  await close();
  shell = new PanelShell(handlers, opts.host);
  for (const [k, v] of opts.kept ?? []) shell.kept.set(k, v);
  shell.install();
  vi.resetModules();
  await import("../views/panel/quickstart.ts");
  running = true;
  shell.panel(config, opts.size ?? "regular", opts.columns ?? 2);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function press(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
}

/** The button whose accessible name is `label`, words or icon alone. */
function button(label: string): Node {
  const found = [...shell.all("ui-button", { label }), ...shell.all("ui-icon-button", { label })];
  if (found.length !== 1) throw new Error(`${found.length} buttons ${label}`);
  return found[0] as Node;
}

const has = (label: string): boolean => [...shell.all("ui-button", { label }), ...shell.all("ui-icon-button", { label })].length > 0;

/** The failures told in toasts, in order. */
const toasts = () => shell.sent("toast").filter((m) => m.tone === "danger");

const dev: FakeScript = { name: "dev", command: "pnpm dev" };
const build: FakeScript = { name: "build", command: "pnpm build" };
const lint: FakeScript = { name: "lint", command: "pnpm lint" };

/** dev and build allowed, lint not; dev running, build failed. */
function backend(): FakeBackend {
  const b = new FakeBackend([dev, build, lint], ["dev", "build"]);
  const now = Date.now();
  b.runs.push(
    { id: "x_1", script: "build", owner: { kind: "person" }, state: "failed", pid: 2, startedAt: now - 9000, endedAt: now - 1000, exitCode: 2 },
    { id: "x_2", script: "dev", owner: { kind: "person" }, state: "running", pid: 3, startedAt: now - 5000 },
  );
  return b;
}

describe("the Quick start panel", () => {
  it("says no script is picked, and picks some into its config", async () => {
    await open(backend().handlers());
    expect(shell.one("ui-empty").props.title).toBe("No script picked");
    await press(shell.byText("ui-button", "Pick scripts"));
    expect(shell.all("ui-checkbox").map((c) => [c.props.label, c.props.checked])).toEqual([["dev", false], ["build", false], ["lint", false]]);
    expect(shell.byText("ui-button", "Save").props.disabled).toBe(true);
    await press(shell.one("ui-checkbox", { label: "build" }), "change", { checked: true });
    await press(shell.one("ui-checkbox", { label: "dev" }), "change", { checked: true });
    await press(shell.byText("ui-button", "Save"));
    expect(shell.configs).toEqual([{ scripts: ["build", "dev"] }]);
    expect(shell.all("ui-checkbox")).toEqual([]);
    expect(shell.all("ui-link").map((l) => l.props.href)).toEqual(["papote:runner?script=build", "papote:runner?script=dev"]);
  });

  it("brings the picker left open back with its ticks, saving nothing, until its Cancel or Save", async () => {
    await open(backend().handlers(), { scripts: ["dev"] });
    await press(button("Pick the scripts of this panel"));
    await press(shell.one("ui-checkbox", { label: "lint" }), "change", { checked: true });
    // The panel goes (its worker is stopped) and comes back on what it kept.
    await close();
    await open(backend().handlers(), { scripts: ["dev"] }, { kept: new Map(shell.kept) });
    expect(shell.all("ui-checkbox").map((c) => [c.props.label, c.props.checked])).toEqual([["dev", true], ["build", false], ["lint", true]]);
    expect(shell.configs).toEqual([]);
    await press(shell.byText("ui-button", "Cancel"));
    expect(shell.kept.has("quick.picking")).toBe(false);
    await press(button("Pick the scripts of this panel"));
    await press(shell.one("ui-checkbox", { label: "build" }), "change", { checked: true });
    await press(shell.byText("ui-button", "Save"));
    expect(shell.configs).toEqual([{ scripts: ["dev", "build"] }]);
    expect(shell.kept.has("quick.picking")).toBe(false);
  });

  it("closes the picker on Cancel, and keeps it open with why when the dashboard refuses the save", async () => {
    await open(backend().handlers(), { scripts: ["dev"] }, { host: () => ({ code: "refused", message: "the dashboard file is read-only" }) });
    await press(button("Pick the scripts of this panel"));
    expect(shell.one("ui-checkbox", { label: "dev" }).props.checked).toBe(true);
    await press(shell.byText("ui-button", "Cancel"));
    expect(shell.all("ui-checkbox")).toEqual([]);
    await press(button("Pick the scripts of this panel"));
    await press(shell.one("ui-checkbox", { label: "lint" }), "change", { checked: true });
    // The picker's buttons, at the end: Cancel, then Save.
    const row = shell.find("ui-row", (r) => r.children.includes(shell.byText("ui-button", "Save").id));
    expect([row.props.justify, row.children.map((c) => shell.textOf(shell.nodes.get(c) as Node))]).toEqual(["end", ["Cancel", "Save"]]);
    await press(shell.byText("ui-button", "Save"));
    expect(toasts().at(-1)?.text).toBe("The panel's scripts were not saved: the dashboard file is read-only");
    expect(shell.all("ui-callout")).toEqual([]);
    expect(shell.all("ui-checkbox")).toHaveLength(3);
  });

  it("shows each script's state, with Stop and Restart while it runs and Start otherwise", async () => {
    await open(backend().handlers(), { scripts: ["dev", "build"] });
    expect(shell.all("ui-status").map((s) => s.props.state)).toEqual(["running", "failed"]);
    expect(has("Stop dev") && has("Restart dev")).toBe(true);
    expect(has("Start dev")).toBe(false);
    expect(has("Start build")).toBe(true);
    expect(has("Stop build") || has("Restart build")).toBe(false);
    expect(shell.byText("ui-link", "dev").props.href).toBe("papote:runner?script=dev");
  });

  it("starts, stops and restarts through the tab's own handlers, reading the scripts again after each", async () => {
    const b = backend();
    await open(b.handlers(), { scripts: ["dev", "build"] });
    await press(button("Start build"));
    expect(shell.calls.filter((c) => c.handler !== "scripts")).toEqual([{ handler: "start", args: { name: "build" } }]);
    expect(has("Stop build")).toBe(true);
    await press(button("Stop dev"));
    expect(shell.calls.at(-2)).toEqual({ handler: "stop", args: { run: "x_2" } });
    expect(has("Start dev")).toBe(true);
    await press(button("Restart build"));
    expect(shell.calls.at(-2)).toEqual({ handler: "restart", args: { name: "build" } });
    expect(shell.calls.at(-1)?.handler).toBe("scripts");
  });

  it("says why a start was refused in a toast, as the tab words it", async () => {
    const b = backend();
    await open(b.handlers(), { scripts: ["build"] });
    // Changed in the file since the panel read it: the backend refuses, the panel never allows.
    const at = b.scripts.findIndex((s) => s.name === "build");
    b.scripts[at] = { name: "build", command: "pnpm build --watch" };
    await press(button("Start build"));
    expect(toasts()).toEqual([expect.objectContaining({ text: "build did not start: it needs your OK first: choose Allow." })]);
    expect(shell.all("ui-callout")).toEqual([]);
    expect(has("Start build")).toBe(false);
    expect(shell.byText("ui-link", "Allow in Runner").props.href).toBe("papote:runner?script=build");
  });

  it("says a failed start without the core's request name in front of the reason", async () => {
    const b = backend().handlers();
    await open({ ...b, start: () => {
      throw new Error("run.start: no-such-program-f1 was not found on your PATH");
    } }, { scripts: ["build"] });
    await press(button("Start build"));
    expect(toasts().map((t) => t.text)).toEqual(["build did not start: no-such-program-f1 was not found on your PATH"]);
  });

  it("links a script that needs the person's OK to the Runner tab, with no Start", async () => {
    // No run live: the panel's own timer waits 30 s, not 2, so the one read below is the start's.
    await open(new FakeBackend([dev, build, lint], ["dev", "build"]).handlers(), { scripts: ["lint"] });
    expect(shell.one("ui-status").props.state).toBe("warning");
    expect(shell.text()).toContain("Needs your OK");
    expect(has("Start lint")).toBe(false);
    expect(shell.all("ui-button")).toEqual([]);
    expect(shell.byText("ui-link", "Allow in Runner").props.href).toBe("papote:runner?script=lint");
    expect(shell.calls.map((c) => c.handler)).toEqual(["scripts"]);
  });

  it("shows a script the file no longer holds as missing, and removes it from the config", async () => {
    await open(backend().handlers(), { scripts: ["gone", "dev"] });
    expect(shell.text()).toContain("not in the scripts file");
    expect(shell.all("ui-link").map((l) => l.props.href)).toEqual(["papote:runner?script=dev"]);
    await press(button("Remove gone from this panel"));
    expect(shell.configs).toEqual([{ scripts: ["dev"] }]);
    expect(shell.text()).not.toContain("gone");
  });

  it("says a failed Remove", async () => {
    await open(backend().handlers(), { scripts: ["gone"] }, { host: () => ({ code: "timeout", message: "the dashboard did not answer" }) });
    await press(button("Remove gone from this panel"));
    expect(toasts().at(-1)?.text).toBe("The panel's scripts were not saved: the dashboard did not answer");
    expect(has("Remove gone from this panel")).toBe(true);
  });

  it("follows the config the dashboard sends back", async () => {
    await open(backend().handlers(), { scripts: ["dev"] });
    shell.config({ scripts: ["build"] });
    await shell.settle();
    expect(shell.all("ui-link").map((l) => l.props.href)).toEqual(["papote:runner?script=build"]);
  });

  it("reads the scripts again when a run ends", async () => {
    const b = backend();
    await open(b.handlers(), { scripts: ["dev"] });
    const run = b.runs.find((r) => r.id === "x_2");
    if (!run) throw new Error("no run");
    run.state = "succeeded";
    run.endedAt = Date.now();
    shell.viewEvent("run.ended", { run });
    await shell.settle();
    expect(shell.one("ui-status").props.state).toBe("succeeded");
    expect(has("Start dev")).toBe(true);
  });

  it("draws icon buttons, each named for its script, in one compact column", async () => {
    await open(backend().handlers(), { scripts: ["dev", "build"] }, { size: "compact", columns: 1 });
    expect(shell.all("ui-button")).toEqual([]);
    expect(shell.all("ui-icon-button").map((b) => b.props.label)).toEqual(["Pick the scripts of this panel", "Stop dev", "Restart dev", "Start build"]);
    // Pick scripts draws an icon the shell has (its gear), never the placeholder square.
    expect(shell.one("ui-icon-button", { label: "Pick the scripts of this panel" }).props.icon).toBe("settings");
  });

  /** The row that holds `n`. */
  const rowOf = (n: Node): Node => shell.find("ui-row", (r) => r.children.includes(n.id));

  it("keeps the buttons at the end of the name's line, in a row that never wraps", async () => {
    await open(backend().handlers(), { scripts: ["lint", "dev", "build", "gone"] });
    for (const label of ["Stop dev", "Restart dev", "Start build", "Remove gone from this panel"]) {
      // The buttons' own row, then the line: the name and state (which may wrap), then the buttons.
      const line = rowOf(rowOf(button(label)));
      expect([line.props.justify, line.props.wrap, line.children.length]).toEqual(["between", undefined, 2]);
      expect(shell.nodes.get(line.children[0] ?? "")?.props.wrap).toBe(true);
    }
  });

  it("never breaks the words of Allow in Runner: the link goes under the name when it does not fit beside it", async () => {
    await open(backend().handlers(), { scripts: ["lint", "dev"] });
    const link = shell.byText("ui-link", "Allow in Runner");
    // One line, whatever the width.
    expect(link.props.truncate).toBe(true);
    // After the name and its state, in a row that wraps: a link that does not fit takes the next line.
    const row = rowOf(link);
    expect([row.props.justify, row.props.wrap]).toEqual(["between", true]);
    expect(row.children.map((c) => shell.textOf(shell.nodes.get(c) as Node))).toEqual(["lint Needs your OK", "Allow in Runner"]);
    // A name may still break: only the link to the Runner tab is kept whole.
    expect(shell.byText("ui-link", "lint").props.truncate).toBeUndefined();
    expect(shell.byText("ui-link", "dev").props.truncate).toBeUndefined();
  });

  it("puts the link of a running script that changed on a line of its own, under the line of its Stop", async () => {
    const b = backend();
    // Changed in the file while it runs: Stop stays, Restart goes, and the way to Allow shows.
    b.scripts[b.scripts.findIndex((s) => s.name === "dev")] = { name: "dev", command: "pnpm dev --host" };
    await open(b.handlers(), { scripts: ["dev"] });
    expect([has("Stop dev"), has("Restart dev")]).toEqual([true, false]);
    const link = shell.byText("ui-link", "Allow in Runner");
    expect(link.props.truncate).toBe(true);
    const own = rowOf(link);
    expect(own.children).toEqual([link.id]);
    const line = rowOf(rowOf(button("Stop dev")));
    expect(line.props.wrap).toBeUndefined();
    expect(shell.find("ui-stack", (s) => s.children.includes(own.id)).children).toEqual([line.id, own.id]);
  });

  it("tells a failed read in a toast with Retry, once, and says the scripts are not loaded", async () => {
    let fail: string | null = "this workspace has no folder";
    const b = backend().handlers();
    await open({ ...b, scripts: (args) => {
      if (fail) throw new Error(fail);
      return (b.scripts as Handler)(args);
    } }, { scripts: ["dev"] });
    expect(shell.text()).toContain("Scripts not loaded");
    expect(toasts()).toEqual([expect.objectContaining({ text: "The scripts could not be read: this workspace has no folder", action: { label: "Retry" } })]);
    // A read of the panel's own that fails the same way raises no second toast.
    shell.viewEvent("scripts.changed", {});
    await shell.settle();
    expect(toasts()).toHaveLength(1);
    fail = null;
    await press(shell.byText("ui-button", "Retry"));
    expect(has("Stop dev")).toBe(true);
    // A later failure keeps the scripts read before, under a toast.
    fail = "the plugin is busy";
    shell.viewEvent("scripts.changed", {});
    await shell.settle();
    expect(toasts().at(-1)).toMatchObject({ text: "The scripts could not be read: the plugin is busy" });
    expect(has("Stop dev")).toBe(true);
    expect(shell.text()).not.toContain("Scripts not loaded");
  });

  it("says an unreadable scripts file, a runs problem and an answer of another shape", async () => {
    const answer = { file: { state: "unreadable", version: null, path: ".papote/runner/runner.json", problem: "line 3: expected a value" }, scripts: [], runs: [], runsProblem: "the core is gone" };
    await open({ scripts: () => answer }, { scripts: ["dev"] });
    expect(shell.text()).toContain(".papote/runner/runner.json cannot be read: line 3: expected a value");
    expect(shell.text()).toContain("The runs could not be read, so the states may be old: the core is gone");
    await open({ scripts: () => ({ nope: true }) }, { scripts: ["dev"] });
    expect(toasts().at(-1)?.text).toBe("The scripts could not be read: the Runner's answer was not a list of scripts.");
    expect(shell.text()).toContain("Scripts not loaded");
  });

  it("opens the Runner tab, its one action, when the workspace has no script to pick", async () => {
    await open(new FakeBackend([]).handlers());
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No scripts yet", text: "Write a script in the Runner tab, then pick it here." });
    expect(shell.all("ui-button").map((b) => [shell.textOf(b), b.props.tone])).toEqual([["Open Runner", "primary"]]);
    await press(shell.byText("ui-button", "Open Runner"));
    expect(shell.sent("navigate")).toEqual([{ t: "navigate", route: "papote:runner" }]);
    // An unreadable file may hold scripts: the panel still offers to pick.
    const unreadable = { file: { state: "unreadable", version: null, path: ".papote/runner/runner.json", problem: "line 3" }, scripts: [], runs: [] };
    await open({ scripts: () => unreadable });
    expect(shell.one("ui-empty").props.title).toBe("No script picked");
  });
});
