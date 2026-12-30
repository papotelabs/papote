// The order of the Review panel's calls (views/review.ts), against the backend as Papote runs it:
// the runner answers one message at a time (crates/papote-plugin-runner/src/serve.rs) and a view
// call's 15 s deadline starts when the call is sent (crates/papote-plugin-host/src/client.rs), so
// a call waits out every call sent before it. `queued` stands in for that line, with the costs
// measured on this repository's 69 worktrees: a full `worktrees` 11.7 s (4 s now that its counts
// share 3 s, backend/src/viewed.rs), `branches` 1.8 s, GitHub's answer to `review.pulls` 0.5 s.
// Sent behind the two lists, the pull requests timed out; the pane now sends them first when the pair
// is a pull request and shown, and last of all otherwise (for the Pull requests group). The list for
// choosing reads the started reviews first (the cheapest), the main checkout's changes after the
// lists, then the counts of the started reviews; the kept pair is read only once it is shown.

import { describe, expect, it, vi } from "vitest";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, preload, type Handler, type Node } from "./fakeShell.ts";
import { reviewQuery } from "../views/reviewModel.ts";
import { compare } from "./reviewPaneFixtures.ts";

await preload(() => import("../views/review.ts"));

const DEADLINE_MS = 15_000;
/** What each call costs the backend, in ms. */
const COST: Record<string, number> = { changes: 1_500, branches: 1_800, worktrees: 4_000, "review.pulls": 500, "review.open": 1_000, "review.started": 300 };
/** The same when the worktree list counted every row. */
const COST_BEFORE: Record<string, number> = { ...COST, worktrees: 11_700 };
const FOLDER = { kind: "folder", base: "main" };
const PR = { kind: "pr", number: 12 };
/** What the pane reads at start while no review is open, a pull request not being the kept pair. */
const START = ["review.started", "branches", "worktrees", "changes", "review.pulls"];
interface Line {
  /** When the backend is done with the calls it has. */
  free: number;
  /** When the next call is sent. */
  now: number;
}

const timeout = (handler: string): Error => Object.assign(new Error(`${handler} got no answer within 15 s`), { code: "timeout" });

/**
 * The backend's line over `b`'s answers: every call is sent at `line.now`, starts when the calls
 * before it are done, and fails with `timeout` once its answer comes later than the deadline after
 * it was sent. The runner still serves a call the core gave up on, so it keeps the line busy.
 */
function queued(b: FakeBackend, line: Line, costs = COST): Record<string, Handler> {
  const answers = b.handlers();
  const handlers: Record<string, Handler> = { ...answers };
  for (const [name, cost] of Object.entries(costs)) {
    handlers[name] = (args) => {
      line.free = Math.max(line.free, line.now) + cost;
      if (line.free - line.now > DEADLINE_MS) throw timeout(name);
      return answers[name]!(args);
    };
  }
  return handlers;
}

/** The person acts next once every answer has come. */
function later(line: Line): void {
  line.now = line.free;
}

function backend(): FakeBackend {
  const b = new FakeBackend();
  b.pulls = { state: "ok", more: false, pulls: [{ number: 12, title: "Fix the cache", author: "ana", head: "fix", base: "main", draft: false, url: "https://github.com/o/r/pull/12" }] };
  b.reviews.set(JSON.stringify(FOLDER), { state: "ok", key: "k", source: FOLDER, base: { ref: "main" }, head: { ref: "worktree" }, files: [], counts: { unreviewed: 0, reviewed: 0, modified: 0 }, total: 0, truncated: false });
  b.reviews.set(JSON.stringify(PR), { state: "ok", key: "k", source: PR, base: { ref: "main" }, head: { ref: "fix" }, files: [], counts: { unreviewed: 0, reviewed: 0, modified: 0 }, total: 0, truncated: false });
  return b;
}

let shell: FakeShell;

/** Starts the pane behind the Git tab's own read of the changes, which the line already has; `query`: the tab's address. */
async function startPane(b: FakeBackend, kept?: unknown, query: Record<string, string> = {}): Promise<Line> {
  const line = { free: COST.changes!, now: 0 };
  shell = new FakeShell(queued(b, line));
  if (kept !== undefined) shell.state.set("review.source", kept);
  shell.install();
  vi.resetModules();
  await import("../views/review.ts");
  shell.initReview([], query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
  return line;
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The backend's calls so far, in the order they were sent (`papote:watch` is the host's). */
const sent = (): string[] => shell.calls.map((c) => c.handler).filter((h) => h in COST);
const texts = (): string[] => shell.all("ui-text").map((n) => shell.textOf(n));

describe("the Review panel's calls, behind other calls", () => {
  it("timed out on the pull requests when the branches and every worktree were sent first", () => {
    const fate = (line: Record<string, Handler>, handler: string): string => {
      try {
        line[handler]!({});
        return "answered";
      } catch (e) {
        return (e as Error).message;
      }
    };
    // As the pane sent them, behind the Git tab's `changes`: GitHub's answer came 15.5 s after it was asked for.
    const before = queued(backend(), { free: 0, now: 0 }, COST_BEFORE);
    expect(["changes", "branches", "worktrees", "review.pulls"].map((h) => fate(before, h))).toEqual(["answered", "answered", "answered", "review.pulls got no answer within 15 s"]);
    // As it sends them now, the last answer comes within 3.8 s, however long the worktree list takes.
    const now = { free: 0, now: 0 };
    const after = queued(backend(), now, COST_BEFORE);
    expect(["changes", "review.pulls", "branches"].map((h) => fate(after, h))).toEqual(["answered", "answered", "answered"]);
    expect(now.free).toBe(3_800);
  });

  it("sends the started reviews, the branches, the worktrees, the main checkout, then the pull requests, last of all", async () => {
    const line = await startPane(backend());
    expect(sent()).toEqual(START);
    expect(line.free).toBe(9_600);
    await compare(shell);
    // The picker has the pair's base alone: nothing more is read for it.
    expect(sent()).toEqual(START);
    expect(shell.all("ui-chip")).toEqual([]);
    expect(shell.one("ui-picker", { label: "Compare" }).props.options).toContainEqual(expect.objectContaining({ value: "pr:12", label: "#12 Fix the cache", group: "pulls" }));
    expect(texts().some((t) => t.includes("Could not list the pull requests"))).toBe(false);
  });

  it("reads the counts of the started reviews behind the other reads, and the pull requests after them", async () => {
    const b = backend();
    b.started = { state: "ok", more: false, reviews: [{ key: "folder::main", source: FOLDER, viewed: 1, last: { path: "a.ts", at: null } }] };
    await startPane(b);
    expect(sent()).toEqual(["review.started", "branches", "worktrees", "changes", "review.open", "review.pulls"]);
    expect(b.reviewCalls.filter((c) => c.handler === "review.open")).toEqual([{ handler: "review.open", source: FOLDER }]);
  });

  it("reads a kept pull request source, and its pull requests, only once it is shown", async () => {
    const line = await startPane(backend(), { source: PR, folder: null });
    // The chooser alone shows: the kept pair is not read, and the pull requests hold nothing back.
    expect(sent()).toEqual(START);
    later(line);
    await compare(shell);
    expect(sent().at(-1)).toBe("review.open");
    expect(shell.all("ui-picker", { label: "Compare" })).toHaveLength(1);
  });

  it("sends the pull requests of a pull request the address names first, so they keep their deadline", async () => {
    await startPane(backend(), undefined, reviewQuery({ source: { kind: "pr", number: PR.number }, folder: null }));
    expect(sent()).toEqual(["review.pulls", "branches", "worktrees", "review.open"]);
  });

  it("sends the picker's lists in the same order on Refresh", async () => {
    const line = await startPane(backend());
    await compare(shell);
    later(line);
    await act(shell.one("ui-icon-button", { label: "Read the review again" }), "press");
    expect(sent()).toEqual([...START, "branches", "worktrees", "review.pulls"]);
  });

  it("reads a kept Folder source, which names its worktree, once Compare two branches… is pressed", async () => {
    const b = backend();
    const source = { ...FOLDER, folder: "fix-runner" };
    b.reviews.set(JSON.stringify(source), { state: "ok", key: "k", source, base: { ref: "main" }, head: { ref: "worktree" }, files: [], counts: { unreviewed: 0, reviewed: 0, modified: 0 }, total: 0, truncated: false });
    await startPane(b, { source: FOLDER, folder: "fix-runner" });
    await compare(shell);
    expect(sent()).toEqual([...START, "review.open"]);
    expect(shell.one("ui-picker", { label: "Compare" }).props.value).toBe("dirty:fix-runner");
    expect(b.reviewCalls).toEqual([{ handler: "review.pulls" }, { handler: "review.open", source }]);
  });

  it("says the backend's own sentence when GitHub was not asked in time", async () => {
    const b = backend();
    b.pulls = { state: "refused", reason: "timeout", message: "GitHub was not asked: the call's git commands left no time for it. Nothing was sent: try again." };
    await startPane(b);
    // In the list for choosing, under Pull requests, once.
    const said = "GitHub was not asked: the call's git commands left no time for it. Nothing was sent: try again.";
    expect(texts().filter((t) => t === said)).toHaveLength(1);
    await compare(shell);
    // Not a paragraph in the picker's pane: the sentence is the disabled item of its Pull requests group.
    expect(texts()).not.toContain(said);
    const group = (shell.all("ui-picker", { label: "Compare" })[0]?.props.options as { group?: string }[]).filter((o) => o.group === "pulls");
    expect(group).toEqual([expect.objectContaining({ label: said, disabled: true })]);
  });
});
