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
  /** The `viewState` the person kept: the list's options (`review.options`), and the screen's own diff choices (`review.diff`). */
  kept?: unknown;
  diff?: unknown;
  /** Handlers that replace the stand-in backend's. */
  handlers?: Record<string, Handler>;
  size?: string;
  more?: Record<string, unknown>;
}

/** A stand-in backend holding the review of `files`, and a shell its notices reach (the relay, the marks). */
function setUp(given: Record<string, unknown>[], o: StartOptions): Started {
  // The backend's marks change the rows it holds: a test's rows stay as the test wrote them.
  const files = structuredClone(given);
  const backend = new FakeBackend();
  const source = o.source ?? BRANCHES;
  backend.reviews.set(JSON.stringify(source), reviewOf(source, files, o.more));
  for (const f of files) backend.reviewFiles.set(String(f.path), sidesOf(String(f.path), { review: f.review, ...(f.from === undefined ? {} : { from: f.from }) }));
  const shell = new FakeShell({ ...backend.handlers(), ...o.handlers });
  backend.relay = (name, data) => shell.viewEvent(name, data);
  if (o.kept !== undefined) shell.state.set("review.options", o.kept);
  if (o.diff !== undefined) shell.state.set("review.diff", o.diff);
  shell.install();
  vi.resetModules();
  return { shell, backend };
}

/** The Review pane a screen's test plays: the review its screen last asked about, the list it last told, and whether it is open. */
interface PlayedPane {
  review: Record<string, unknown>;
  list: Record<string, unknown> | null;
  open: boolean;
  /** The query of the screen's address, which a file opened in the pane keeps. */
  query: Record<string, string>;
  /** How many of the screen's writes of its address were told back. */
  echoed: number;
}

const panes = new WeakMap<FakeShell, PlayedPane>();

/** The pane beside the screen of `shell`; one is played while its test does not close it. */
function paneOf(shell: FakeShell): PlayedPane {
  let pane = panes.get(shell);
  if (pane === undefined) {
    pane = { review: { ...QUERY }, list: null, open: true, query: QUERY, echoed: 0 };
    panes.set(shell, pane);
  }
  return pane;
}

/**
 * The relay of a screen's test, which plays the pane of its window: a screen that asks for the list
 * hears the last one the test told, tagged with the review asked about, as an open pane answers.
 */
function playPane(shell: FakeShell, backend: FakeBackend): void {
  backend.relay = (name, data) => {
    shell.viewEvent(name, data);
    const told = data as Record<string, unknown>;
    if (name !== "review.shared" || told.kind !== "ask") return;
    const pane = paneOf(shell);
    pane.review = told.review as Record<string, unknown>;
    if (pane.open && pane.list !== null) shell.viewEvent(name, { ...pane.list, review: pane.review });
  };
}

/** The pane closes: the screen's asks are no longer answered. */
export function closePane(shell: FakeShell): void {
  paneOf(shell).open = false;
}

/** The Git tab on the review of `files`; every file has its sides, so its diff reads. */
export async function startScreen(files: Record<string, unknown>[], o: StartOptions = {}): Promise<Started> {
  const started = setUp(files, o);
  playPane(started.shell, started.backend);
  paneOf(started.shell).query = o.query ?? QUERY;
  await import("../views/tab.ts");
  started.shell.init(o.route ?? [], o.size ?? "wide", o.query ?? QUERY);
  await started.shell.settle();
  expect(started.shell.refused).toEqual([]);
  return started;
}

/** The Review pane on the review of `files`, as the tab's address names it: the list in the rail. */
export async function startRail(files: Record<string, unknown>[], o: StartOptions = {}): Promise<Started> {
  const started = setUp(files, o);
  await import("../views/review.ts");
  started.shell.initReview(o.route ?? [], o.query ?? QUERY, o.size);
  await started.shell.settle();
  expect(started.shell.refused).toEqual([]);
  await range(started.shell);
  return started;
}

/**
 * What the pane told the screen (`review.shared`), as the backend relays it: tagged with the review
 * the screen last asked about unless `told` names one. A list is the one the played pane answers with.
 */
export async function paneTells(shell: FakeShell, told: Record<string, unknown>): Promise<void> {
  const pane = paneOf(shell);
  const message = { review: pane.review, ...told };
  if (told.kind === "list") pane.list = message;
  shell.viewEvent("review.shared", message);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/**
 * A file opened in the pane (a click, Enter): the pane writes this window's address, which the
 * screen follows. The screen's own last write came back before, as the shell tells it at once.
 */
export async function paneOpens(shell: FakeShell, path: string, query?: Record<string, string>): Promise<void> {
  const pane = paneOf(shell);
  const writes = shell.sent("navigate") as { path?: string[]; query?: Record<string, string> }[];
  const last = writes.at(-1);
  const toldAlready = last !== undefined && shell.toldPath?.join("/") === (last.path ?? []).join("/");
  if (writes.length > pane.echoed && last !== undefined && !toldAlready) {
    shell.context(last.path ?? [], last.query ?? {});
    await shell.settle();
  }
  pane.echoed = writes.length;
  shell.context(path.split("/"), query ?? pane.query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
  await range(shell);
}

/** A key of the review: the manifest's command, which the shell sends to every view of the plugin. */
export async function key(shell: FakeShell, name: "viewed" | "skip" | "next" | "previous" | "filter"): Promise<void> {
  shell.viewEvent(`review-${name}`);
  await shell.settle();
  expect(shell.refused).toEqual([]);
  await range(shell);
}

/** A press of the header's toolbar item `item` (one in the ⋯ menu too). */
export async function tool(shell: FakeShell, item: string): Promise<void> {
  await act(shell, shell.one("ui-page-toolbar"), "press", { key: item });
}

/** The diff says where its cursor is, as the shell's `ui-diff` does once drawn and on each move. */
export async function cursor(shell: FakeShell, index: number, count: number): Promise<void> {
  await act(shell, shell.one("ui-diff"), "current", { index, count });
}

/** The commands the screen sent its diff (`next-hunk`, `previous-hunk`). */
export const diffCommands = (shell: FakeShell): string[] => shell.sent("command").map((m) => String(m.name));

/** What the views shared through the backend (`review.share`), oldest first. */
export const shares = (b: FakeBackend): Record<string, unknown>[] => b.reviewCalls.filter((c) => c.handler === "review.share").map(({ handler: _h, ...rest }) => rest);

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

/** The path the header shows for the file open (its title, beside the file's letter); undefined when no file is. */
export function shown(shell: FakeShell): string | undefined {
  const head = shell.all("ui-page-header")[0];
  return head?.props.badge === undefined ? undefined : String(head.props.title);
}

/** The text of the bar at the bottom's main button (`v`), or null when it has none. */
export function mainAction(shell: FakeShell): string | null {
  const found = shell.all("ui-button", { tone: "primary" });
  return found.length === 0 ? null : shell.textOf(found[0] as Node);
}

/** The line under the header: ‹ File 9 of 14 ›, the counts, the sides, Change 2 of 2. */
export const navText = (shell: FakeShell): string => shell.textOf(shell.find("ui-row", (n) => n.props.padInline === 3 && n.props.padBlock === undefined));

/** The bar at the bottom: how many are left, Skip and the main action. */
export const barNode = (shell: FakeShell): Node => shell.find("ui-row", (n) => n.props.padInline === 3 && n.props.padBlock === 2);

/** The tags of the page root's children, in order: the header, then the body's nodes (a flush page's stand straight there). */
export function rootTags(shell: FakeShell): string[] {
  const top = shell.nodes.get(shell.nodes.get("~")?.children[0] ?? "");
  return (top?.children ?? []).map((id) => shell.nodes.get(id)?.tag ?? "");
}
