// The Search side in the tab view (views/tab.ts), against the stand-in shell (fakeShell.ts): what
// the tests of searchSide.test.ts and searchStates.test.ts share. `search.run` answers through
// `answer`, which a test sets; `hold` keeps an answer back until the test lets it go.

import { vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadTab.ts";

export const s = strings("en");

export let shell: FakeShell;

/** What `search.run` answers for its arguments. */
export let answer: Handler = () => ({ files: [{ path: "src/main.rs", count: 2 }, { path: "README.md", count: 1 }], matches: 3 });

export function answerWith(fn: Handler): void {
  answer = fn;
}

/** An answer the test lets go later (`resolve`, `reject`). */
export function hold(): { promise: Promise<unknown>; resolve: (v: unknown) => void; reject: (e: unknown) => void } {
  let resolve: (v: unknown) => void = () => undefined;
  let reject: (e: unknown) => void = () => undefined;
  const promise = new Promise<unknown>((ok, fail) => {
    resolve = ok;
    reject = fail;
  });
  return { promise, resolve, reject };
}

/** Lines of `search.file`: one per file, or the failure `lines` throws. */
export let lines: Handler = ({ path }) => ({ path, total: 1, matches: [{ line: 3, text: "  let main = 1;" }] });

export function linesWith(fn: Handler): void {
  lines = fn;
}

const init = (worktree: string | null) => ({
  t: "init", api: 1, slot: "shell.tab", context: { tab: "files", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular", worktree,
});

/** A fresh tab view on a fresh shell, its Search side shown. */
export async function start(): Promise<void> {
  answer = () => ({ files: [{ path: "src/main.rs", count: 2 }, { path: "README.md", count: 1 }], matches: 3 });
  lines = ({ path }) => ({ path, total: 1, matches: [{ line: 3, text: "  let main = 1;" }] });
  shell = new FakeShell({
    "tree.list": () => ({ path: "", entries: [] }),
    "search.run": (args) => answer(args),
    "search.file": (args) => lines(args),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.post(init(null));
  await shell.settle();
  shell.event(shell.find("ui-tabs"), "select", { key: "search" });
  await shell.settle();
}

export async function stop(): Promise<void> {
  shell.post({ t: "dispose" });
  await shell.settle();
}

/** The shell says the address now shows the worktree `worktree` (null: the main checkout). */
export function postRoot(worktree: string | null): void {
  shell.post(init(worktree));
}

/** The address now shows the worktree `worktree`, and the tab has switched. */
export async function showRoot(worktree: string | null): Promise<void> {
  postRoot(worktree);
  for (let i = 0; i < 4; i++) await shell.settle();
}

/**
 * Runs `steps` with the view's timers on a fake clock, which `advance` moves, then settles on the
 * real one: the pause before a search passes without the test waiting.
 */
export async function timed(steps: (advance: (ms: number) => Promise<void>) => Promise<void>): Promise<void> {
  vi.useFakeTimers();
  try {
    await steps(async (ms) => {
      await vi.advanceTimersByTimeAsync(ms);
    });
    // What the shell and the view still post runs on the fake clock, not dropped with it: a 0 ms
    // timer set during a tick waits 1 ms there, so the clock moves by 1 ms until nothing is pending.
    const pending = () => (shell as unknown as { pending: number }).pending;
    for (let i = 0; i < 50 && pending() > 0; i++) await vi.advanceTimersByTimeAsync(1);
  } finally {
    vi.useRealTimers();
  }
  await shell.settle();
}

export const field = () => shell.find("ui-text-field", (n) => n.props.label === s.t("searchLabel"));
export const list = () => shell.find("ui-tree", (n) => n.props.label === s.t("searchResults"));
export const rows = () => shell.rows(list());
export const button = (label: string) => shell.find("ui-icon-button", (n) => n.props.label === label);
export const options = () => shell.find("ui-toolbar", (n) => n.props.label === s.t("searchOptions"));
export const texts = () => shell.all("ui-text").map((n) => shell.text(n));
/** The `search.run` calls so far. */
export const runs = () => shell.calls.filter((c) => c.handler === "search.run").map((c) => c.args);
export const queries = () => runs().map((a) => a.query);

/** The person types: the field's text is now `value` (the shell sends `input`). */
export function type(value: string): void {
  shell.event(field(), "input", { value });
}

/** Enter in the field. */
export async function enter(value: string): Promise<void> {
  shell.event(field(), "submit", { value });
  await shell.settle();
}

export async function press(node: ReturnType<typeof field>, name = "press", payload: unknown = {}): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
}

/** A row of the results by key, as the shell holds it. */
export const row = (key: string) => shell.find("ui-list-item", (n) => n.props.key === key);
