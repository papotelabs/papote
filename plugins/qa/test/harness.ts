// What the QA tab's tests share: the tab started against a stand-in shell and backend, with the
// interval that keeps a run's elapsed time (and the clock) faked so none outlives a test.

import { expect, vi } from "vitest";
import type { Finding, Run } from "../shared/types.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import { bug, hidden, lastRun, oldRun, spec, ui } from "./fixtures.ts";

export interface Rig {
  shell: FakeShell;
  backend: FakeBackend;
}

/** The clock of a test: 65 s after the fixtures' running run started. */
export const NOW = Date.UTC(2026, 11, 21, 7, 1, 5);

export interface Options {
  runs?: Run[];
  findings?: Finding[];
  prepare?: (backend: FakeBackend, shell: FakeShell) => void;
  /** Replaces what the backend's handlers answer, by name. */
  handlers?: Record<string, Handler>;
  /** Waits for `settle` after init (false: the test holds a call on purpose). */
  settle?: boolean;
}

/** Starts the tab on a fresh module, a fresh shell and backend; fake timers for the interval and the clock. */
export async function boot(options: Options = {}): Promise<Rig> {
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"], now: NOW });
  const backend = new FakeBackend(options.runs ?? [lastRun, oldRun], options.findings ?? [bug, spec, ui, hidden]);
  const shell = new FakeShell({ ...backend.handlers(), ...options.handlers });
  backend.shell = shell;
  options.prepare?.(backend, shell);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init("shell.tab", { tab: "qa", path: [], query: {} });
  if (options.settle !== false) {
    await shell.settle();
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

/** The header's buttons: Run QA, then Fix all. */
export function header(shell: FakeShell): { runQa: Node; fixAll: Node } {
  const [runQa, fixAll] = shell.all("ui-button");
  if (!runQa || !fixAll) throw new Error("the header has no buttons");
  return { runQa, fixAll };
}

/** `n` new findings, `f_n1` and on, of kind `bug`, each with a title of its own. */
export function newFindings(n: number): Finding[] {
  return Array.from({ length: n }, (_, i) => ({ ...bug, id: `f_n${i + 1}`, title: `Problem ${i + 1}`, state: "new" as const }));
}
