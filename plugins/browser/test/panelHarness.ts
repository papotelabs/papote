// Shared by the URL check panel's tests (views/panel/urlcheck.ts): a stand-in shell, backend and
// dashboard, and helpers to open the panel and read what it drew.

import { afterEach, expect, vi } from "vitest";
import type { ConfigHost } from "@papote/plugin-common/testing";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadUrlcheck.ts";

export class PanelShell extends FakeShell {
  panel(config: Record<string, unknown>, columns: number, size: string): void {
    this.initView("dashboard.panel", { instance: "p_1", dashboard: "d_1", columns, rows: "fit", config }, size);
  }

  /** The dashboard sends the panel's context again, with `config`. */
  config(config: Record<string, unknown>, columns = 2): void {
    this.sendContext({ instance: "p_1", dashboard: "d_1", columns, rows: "fit", config });
  }

  /** A handler's error reaches the view with its `data`, as the shell sends it. */
  protected override failure(e: unknown): { code: string | number; message: string; data?: unknown } {
    const data = typeof e === "object" && e !== null ? (e as { data?: unknown }).data : undefined;
    return { ...super.failure(e), ...(data === undefined ? {} : { data }) };
  }
}

export let shell: PanelShell;
let started: PanelShell[] = [];

/** Each panel keeps a timer for its next check until disposed: dispose them, and let it arrive. */
export function panelLifecycle(): void {
  afterEach(async () => {
    for (const s of started) s.dispose();
    if (vi.isFakeTimers()) await vi.advanceTimersByTimeAsync(1);
    else await new Promise((r) => setTimeout(r, 0));
    started = [];
    vi.useRealTimers();
  });
}

/** Lets the panel and the stand-in shell finish: the shell's own wait, or turns of a fake clock. */
export async function settled(): Promise<void> {
  if (!vi.isFakeTimers()) return shell.settle();
  for (let i = 0; i < 10; i += 1) await vi.advanceTimersByTimeAsync(1);
}

/**
 * Opens the panel; `held`: a check is held on purpose, so only the first draw is waited for;
 * `state`: the views' store a panel before it kept (the panel mounted again).
 */
export async function open(handlers: Record<string, Handler>, config: Record<string, unknown> = {}, opts: { host?: ConfigHost; columns?: number; size?: string; hidden?: boolean; held?: boolean; state?: Map<string, unknown>; storeFails?: boolean } = {}): Promise<void> {
  shell = new PanelShell(handlers, opts.host, opts.state);
  started.push(shell);
  shell.install();
  if (opts.storeFails) shell.stateReadFails = shell.stateWriteFails = true;
  vi.resetModules();
  await import("../views/panel/urlcheck.ts");
  shell.panel(config, opts.columns ?? 2, opts.size ?? "regular");
  if (opts.hidden) shell.shown(false);
  if (opts.held) await vi.waitFor(() => { expect(shell.nodes.get("~")?.children).toHaveLength(1); });
  else await settled();
  expect(shell.refused).toEqual([]);
}

export async function act(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await settled();
  expect(shell.refused).toEqual([]);
}

export const URL = "http://localhost:5173/";
export const answer = (over: Record<string, unknown> = {}) => ({
  url: URL, status: 200, elapsedMs: 412, title: "Home",
  problems: { consoleErrors: 1, exceptions: 0, failedRequests: 2, blockedRequests: 0 },
  thumbnail: { width: 320, height: 200, rev: 1 },
  ...over,
});
export const refusal = (kind: string, message: string) => Object.assign(new Error(message), { data: { kind, message } });
export const checks = () => shell.calls.filter((c) => c.handler === "url.check").map((c) => c.args.url);
export const kv = () => Object.fromEntries(shell.all("ui-kv-item").map((i) => [i.props.label, shell.textOf(i)]));
export const button = (label: string): Node => {
  const found = [...shell.all("ui-button", { label }), ...shell.all("ui-icon-button", { label })];
  if (found.length !== 1) throw new Error(`${found.length} buttons ${label}`);
  return found[0] as Node;
};
