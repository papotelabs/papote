// What the Review screen's tests share (reviewScreen*.test.ts): a review of the files a test names,
// the sides of each file's diff, and the Git tab started on it against the stand-in shell and backend.

import { expect, vi } from "vitest";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";

export const BRANCHES = { kind: "branches", base: "main", head: "feature/x" };
export const PR_12 = { kind: "pr", number: 12 };
export const QUERY = { view: "review", kind: "branches", base: "main", head: "feature/x" };
export const NO_MODS = { ctrl: false, alt: false, meta: false };

/** A changed file of a review. */
export function rowOf(path: string, review = "unreviewed", more: Record<string, unknown> = {}): Record<string, unknown> {
  return { path, letter: "M", added: 1, removed: 0, review, id: `id-${path}`, ...more };
}

/** A review of `files`, its counts as the backend gives them. */
export function reviewOf(source: unknown, files: Record<string, unknown>[], more: Record<string, unknown> = {}): Record<string, unknown> {
  const counts = { unreviewed: 0, reviewed: 0, modified: 0 };
  for (const f of files) counts[f.review as keyof typeof counts] += 1;
  return { state: "ok", key: "k", source, base: { ref: "main" }, head: { ref: "feature/x" }, files, counts, total: files.length, truncated: false, ...more };
}

/** What `review.file` answers for `path`. */
export function sidesOf(path: string, more: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    path,
    a: { ref: "commit", commit: "a".repeat(40), path, size: 10 },
    b: { ref: "commit", commit: "b".repeat(40), path, size: 12 },
    added: 1,
    removed: 0,
    binary: false,
    submodule: false,
    tooLarge: false,
    maxDiffKB: 512,
    noChange: false,
    review: "unreviewed",
    id: `id-${path}`,
    ...more,
  };
}

export interface Started {
  shell: FakeShell;
  backend: FakeBackend;
}

export interface StartOptions {
  query?: Record<string, string>;
  source?: unknown;
  route?: string[];
  /** The `viewState` the person kept: the options. */
  kept?: unknown;
  /** Handlers that replace the stand-in backend's. */
  handlers?: Record<string, Handler>;
  size?: string;
  more?: Record<string, unknown>;
}

/** The Git tab on the review of `files`; every file has its sides, so its diff reads. */
export async function startScreen(files: Record<string, unknown>[], o: StartOptions = {}): Promise<Started> {
  const backend = new FakeBackend();
  const source = o.source ?? BRANCHES;
  backend.reviews.set(JSON.stringify(source), reviewOf(source, files, o.more));
  for (const f of files) backend.reviewFiles.set(String(f.path), sidesOf(String(f.path), { review: f.review, ...(f.from === undefined ? {} : { from: f.from }) }));
  const shell = new FakeShell({ ...backend.handlers(), ...o.handlers });
  if (o.kept !== undefined) shell.state.set("review.options", o.kept);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(o.route ?? [], o.size ?? "wide", o.query ?? QUERY);
  await shell.settle();
  expect(shell.refused).toEqual([]);
  await range(shell);
  return { shell, backend };
}

/** The shell asks the virtual tree for its rows, as it does for the ones in view. */
export async function range(shell: FakeShell): Promise<void> {
  const trees = shell.all("ui-tree");
  if (trees.length === 1) shell.event(trees[0] as Node, "range", { from: 0, to: 200 });
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** Sends an event and waits for the answers it brings; the virtual tree is asked for its rows again. */
export async function act(shell: FakeShell, n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
  await range(shell);
}

/** An answer a test holds until it calls `release`; `answered` once it went. */
export function held(): { wait: () => Promise<void>; release: () => void; answered: () => boolean } {
  let release: () => void = () => undefined;
  let done = false;
  const gate = new Promise<void>((resolve) => { release = resolve; });
  return { wait: async () => { await gate; done = true; }, release: () => release(), answered: () => done };
}

/** The list's rows as drawn, in order. */
export function listed(shell: FakeShell): Record<string, unknown>[] {
  return shell.all("ui-list-item").map((n) => n.props).sort((a, b) => Number(a.index) - Number(b.index));
}

export const labels = (shell: FakeShell): string[] => listed(shell).map((p) => String(p.label));
export const texts = (shell: FakeShell): string[] => shell.all("ui-text").map((n) => shell.textOf(n));
export const marks = (b: FakeBackend): Record<string, unknown>[] => b.reviewCalls.filter((c) => c.handler === "review.mark");
export const fileCalls = (b: FakeBackend): Record<string, unknown>[] => b.reviewCalls.filter((c) => c.handler === "review.file");

/** The path the header shows for the file open. */
export const shown = (shell: FakeShell): string | undefined => shell.all("ui-text", { emphasis: "high", truncate: true })[0] && shell.textOf(shell.all("ui-text", { emphasis: "high", truncate: true })[0] as Node);
