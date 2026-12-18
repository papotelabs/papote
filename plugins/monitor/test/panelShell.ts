// A stand-in Dashboard for Monitor's panels (views/panels/<id>.ts): it starts one panel's entry in
// this test's "worker" with a `dashboard.panel` context, against a fake backend, and stops it.

import { expect, vi } from "vitest";
import { FakeShell } from "@papote/plugin-common/testing";
import type { Handler } from "./fakeShell.ts";
import { AT } from "./fixtures.ts";

/** The panels' entry files, imported fresh for each start. */
const ENTRIES = {
  health: () => import("../views/panels/health.ts"),
  cpu: () => import("../views/panels/cpu.ts"),
  memory: () => import("../views/panels/memory.ts"),
  disk: () => import("../views/panels/disk.ts"),
  alerts: () => import("../views/panels/alerts.ts"),
};

export type PanelId = keyof typeof ENTRIES;

const BASE = { instance: "p_1", dashboard: "d_1", rows: "2" };

export class PanelShell extends FakeShell {
  /** The shell's `init`, again later for a new size or locale. */
  initPanel(context: Record<string, unknown>, size = "regular", locale = "en"): void {
    this.initView("dashboard.panel", { ...BASE, ...context }, size, locale);
  }

  /** The dashboard gives the panel a new context (resized, configured). */
  context(context: Record<string, unknown>): void {
    this.sendContext({ ...BASE, ...context });
  }
}

let running: PanelShell | null = null;

/** Stops the running panel, if any. */
export async function stopPanel(): Promise<void> {
  if (!running) return;
  running.post({ t: "dispose" });
  await running.settle();
  running = null;
}

/** Starts panel `id` with `context` against `handlers`, the clock at a minute past the fixtures' time. */
export async function startPanel(id: PanelId, handlers: Record<string, Handler>, context: Record<string, unknown> = { columns: 1, config: {} }): Promise<PanelShell> {
  await stopPanel();
  vi.spyOn(Date, "now").mockReturnValue((AT + 60) * 1000);
  const shell = new PanelShell(handlers);
  running = shell;
  shell.install();
  vi.resetModules();
  await ENTRIES[id]();
  shell.initPanel(context);
  await shell.settle();
  expect(shell.refused).toEqual([]);
  return shell;
}

/** The handlers the panel called, each once, sorted. */
export const called = (shell: PanelShell): string[] => [...new Set(shell.calls.map((c) => c.handler))].sort();
