// What the QA tab's tests share: the tab started against a stand-in shell and backend.

import { expect, vi } from "vitest";
import type { Finding, Run, Scenario } from "../shared/types.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadTab.ts";
import { bug, hidden, lastRun, oldRun, reset, signIn, signOut, signOutRun, spec, ui } from "./fixtures.ts";

export interface Rig {
  shell: FakeShell;
  backend: FakeBackend;
}

/** The clock of a test: 65 s after the fixtures' running run started. */
export const NOW = Date.UTC(2026, 11, 21, 7, 1, 5);

export interface Options {
  scenarios?: Scenario[];
  runs?: Run[];
  findings?: Finding[];
  prepare?: (backend: FakeBackend, shell: FakeShell) => void;
  /** Replaces what the backend's handlers answer, by name. */
  handlers?: Record<string, Handler>;
  /** Waits for `settle` after init (false: the test holds a call on purpose). */
  settle?: boolean;
  size?: "regular" | "compact";
  /** The tab's address query at start (the shell restores the last one). */
  query?: Record<string, string>;
}

/** Asks the scenario list for its rows, as the shell does once the list is drawn. */
export async function showRows(shell: FakeShell): Promise<void> {
  const list = shell.all("ui-tree")[0];
  if (list) shell.event(list, "range", { from: 0, to: 50, seq: 1 });
  await shell.settle();
}

/** The shell of the tab started last: it is stopped before the next starts. */
let last: FakeShell | null = null;

/** Starts the tab on a fresh module, a fresh shell and backend; the clock faked. The tab started before is stopped first, so what it still had to keep (a draft's last keystrokes) goes to its own shell, not this one. */
export async function boot(options: Options = {}): Promise<Rig> {
  if (last) {
    last.post({ t: "dispose" });
    await last.settle();
  }
  vi.useFakeTimers({ toFake: ["Date"], now: NOW });
  const backend = new FakeBackend(
    options.scenarios ?? [signIn, signOut, reset],
    options.runs ?? [lastRun, oldRun, signOutRun],
    options.findings ?? [bug, spec, ui, hidden],
  );
  const shell = new FakeShell({ ...backend.handlers(), ...options.handlers });
  backend.shell = shell;
  options.prepare?.(backend, shell);
  shell.install();
  last = shell;
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init("shell.tab", { tab: "qa", path: [], query: options.query ?? {} }, options.size ?? "regular");
  if (options.settle !== false) {
    await shell.settle();
    await showRows(shell);
    expect(shell.refused).toEqual([]);
  }
  return { shell, backend };
}

/** The person sends `name` from `node`, and the tab settles. */
export async function act(shell: FakeShell, node: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The backend says something changed, and the tab reads again. */
export async function changed(shell: FakeShell): Promise<void> {
  shell.viewEvent("changed", {});
  await shell.settle();
}

/** The header's buttons: New scenario, Run all, then Fix all. */
export function header(shell: FakeShell): { newScenario: Node; runAll: Node; fixAll: Node } {
  const [newScenario, runAll, fixAll] = shell.all("ui-button");
  if (!newScenario || !runAll || !fixAll) throw new Error("the header has no buttons");
  return { newScenario, runAll, fixAll };
}

/** The keys of the scenario list's rows, in order. */
export const rowKeys = (shell: FakeShell): string[] => shell.all("ui-list-item").map((r) => String(r.props.key));

/** Shows the findings of every run in the centre. */
export async function openFindings(shell: FakeShell): Promise<void> {
  await act(shell, shell.one("ui-button", { icon: "bug" }));
}

/** `n` new findings, `f_n1` and on, of kind `bug`, each with a title of its own. */
export function newFindings(n: number): Finding[] {
  return Array.from({ length: n }, (_, i) => ({ ...bug, id: `f_n${i + 1}`, title: `Problem ${i + 1}`, state: "new" as const }));
}
