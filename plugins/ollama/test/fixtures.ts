// What the stand-in backend answers in the views' tests: Ollama up with two models, one loaded,
// started outside Papote; the same down; and how a test starts a view against them.

import { expect, vi } from "vitest";
import { FakeShell, type Handler } from "./fakeShell.ts";

export const NOW = Date.now();
const iso = (ms: number) => new Date(NOW + ms).toISOString();

export const MODELS = [
  { name: "llama3.2:latest", size: 2019393189, modifiedAt: iso(-3 * 86_400_000), parameterSize: "3.2B", quantization: "Q4_K_M", family: "llama", format: "gguf" },
  { name: "nomic-embed-text:latest", size: 274302450, modifiedAt: iso(-40 * 86_400_000), parameterSize: "137M", quantization: "F16", family: "nomic-bert", format: "gguf" },
];
export const RUNNING = [
  { name: "llama3.2:latest", size: 3825205248, sizeVram: 3825205248, expiresAt: iso(4 * 60_000 + 30_000), contextLength: 4096, parameterSize: "3.2B", quantization: "Q4_K_M" },
];
export const UP = {
  url: "http://127.0.0.1:11434", readAt: NOW, server: "up", reason: null, version: "0.5.7",
  models: MODELS, modelsError: null, running: RUNNING, runningError: null,
  origin: "outside", startedAt: null, starting: false, programMissing: false, download: null, loading: [], removing: null,
};
export const DOWN = { ...UP, server: "down", reason: "the connection was refused", version: null, models: null, running: null, origin: null };

export const backend = (state: unknown, more: Record<string, Handler> = {}): Record<string, Handler> => ({ "state.read": () => state, ...more });
export const failing = (message: string): Handler => () => { throw new Error(message); };
/** Plain spaces for `Intl`'s no-break ones, and one space where the fake shell joins inline pieces (`ui-code`). */
export const nbsp = (t: string) => t.replace(/[\u00a0\u202f]/g, " ").replace(/ {2,}/g, " ").replace(/ ([.,])/g, "$1");

export async function start(name: "ollama" | "panel", handlers: Record<string, Handler>, context: Record<string, unknown> = {}): Promise<FakeShell> {
  const shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import(`../views/${name}.ts`);
  shell.init(name === "panel" ? "dashboard.panel" : "shell.tab", context);
  await shell.settle();
  expect(shell.refused).toEqual([]);
  return shell;
}

/** The danger toasts, one a line. */
export const errors = (shell: FakeShell): string => shell.sent("toast").filter((m) => m.tone === "danger").map((m) => String(m.text)).join("\n");

/** Each row of the table named `label`, its cells' texts. */
export function rows(shell: FakeShell, label: string): string[][] {
  const table = shell.one("ui-table", { label });
  return table.children.map((id) => shell.nodes.get(id)!).map((row) => row.children.map((c) => nbsp(shell.textOf(shell.nodes.get(c)!))));
}

/** The handlers the view called, in order, `state.read` left out. */
export const acts = (shell: FakeShell) => shell.calls.filter((c) => c.handler !== "state.read");
