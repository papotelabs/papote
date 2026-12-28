// The Git tab moving to another page (views/gitTab.ts, `setPlace`): the new page is drawn at once,
// its header over a spinner line, while its read runs; never the page left. A read of the same page
// keeps what it shows until its answer comes.

import { describe, expect, it, vi } from "vitest";
import type { HistoryCommit } from "../shared/types.ts";
import { FakeBackend, fileDiff, ok } from "./fakeBackend.ts";
import { FakeShell, preload, type Handler } from "./fakeShell.ts";
import { held, reviewOf, rowOf, sidesOf } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/tab.ts"));

const PARENT = "a".repeat(40);
const HEAD = "b".repeat(40);
const SOURCE = { kind: "branches", base: PARENT, head: HEAD };
const COMMIT = { view: "review", kind: "branches", base: PARENT, head: HEAD, from: "history" };
const FOLDER = { view: "review", kind: "folder", base: "HEAD" };
const SLOW = ["review.open", "file", "compare", "changes"];

interface Tab {
  shell: FakeShell;
  backend: FakeBackend;
  /** The slow reads wait from now on, until `release`. */
  hold(): void;
  /** They answer; `until` says when the tab drew what they brought. */
  release(until: () => void): Promise<void>;
}

async function start(path: string[] = [], query: Record<string, string> = {}): Promise<Tab> {
  const b = new FakeBackend();
  b.changes = ok({ unstaged: [{ path: "a.ts", letter: "M", added: 1, removed: 0 }, { path: "b.ts", letter: "M", added: 2, removed: 0 }] });
  for (const p of ["a.ts", "b.ts"]) b.files.set(`unstaged:${p}`, fileDiff(p));
  const commit: HistoryCommit = { hash: HEAD, short: "bbbbbbb", parents: [PARENT], author: "Ada", date: "2026-11-20T10:00:00+01:00", subject: "Fix the parser", refs: [] };
  b.commits = [commit];
  b.reviews.set(JSON.stringify(SOURCE), reviewOf(SOURCE, [rowOf("a.ts")]));
  b.reviews.set(JSON.stringify({ kind: "folder", base: "HEAD" }), reviewOf({ kind: "folder", base: "HEAD" }, [rowOf("b.ts")]));
  for (const p of ["a.ts", "b.ts"]) b.reviewFiles.set(p, sidesOf(p));
  let gate: ReturnType<typeof held> | null = null;
  const handlers = b.handlers();
  for (const name of SLOW) {
    const answer = handlers[name] as Handler;
    handlers[name] = async (args) => {
      const waiting = gate;
      if (waiting !== null) await waiting.wait();
      return answer(args);
    };
  }
  const shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(path, "wide", query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
  return {
    shell,
    backend: b,
    hold: () => {
      gate = held();
      shell.holdCalls();
    },
    release: async (until) => {
      gate?.release();
      gate = null;
      await vi.waitFor(until);
      await shell.settle();
    },
  };
}

async function go(t: Tab, path: string[], query: Record<string, string>): Promise<void> {
  t.shell.context(path, query);
  await t.shell.settle();
  expect(t.shell.refused).toEqual([]);
}

const title = (t: Tab): unknown => t.shell.one("ui-page-header").props.title;
const spinners = (t: Tab): unknown[] => t.shell.all("ui-spinner").map((n) => n.props.label);

describe("a move to another page", () => {
  it("draws a commit the History opened at once, its header over a spinner, never the History", async () => {
    const t = await start();
    expect(t.shell.all("ui-commit-list")).toHaveLength(1);
    t.hold();
    await go(t, [], COMMIT);
    expect([title(t), spinners(t), t.shell.all("ui-commit-list")]).toEqual(["Commit bbbbbbb", ["Reading the review…"], []]);
    expect(t.shell.one("ui-page-toolbar").props.items).toEqual([expect.objectContaining({ key: "history" }), expect.objectContaining({ key: "refresh" })]);
    await t.release(() => expect(t.shell.all("ui-tree")).toHaveLength(1));
    expect(spinners(t)).toEqual([]);
  });

  it("draws another review at once when the Review pane picks one, and keeps a review read again", async () => {
    const t = await start([], { view: "review", kind: "branches", base: PARENT, head: HEAD });
    expect(t.shell.all("ui-tree")).toHaveLength(1);
    // Refresh reads the same review: the files stay while it does.
    t.hold();
    t.shell.event(t.shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    await t.shell.settle();
    expect([t.shell.all("ui-tree").length, spinners(t)]).toEqual([1, []]);
    await t.release(() => expect(t.shell.all("ui-diff")).toHaveLength(1));
    // Uncommitted changes picked in the pane: the old review goes at once.
    t.hold();
    await go(t, [], FOLDER);
    expect([title(t), spinners(t), t.shell.all("ui-tree")]).toEqual(["Review", ["Reading the review…"], []]);
    await t.release(() => expect(t.shell.all("ui-list-item").length + t.shell.all("ui-tree").length).toBeGreaterThan(0));
  });

  it("draws another file's header over a spinner, not the diff left", async () => {
    const t = await start(["a.ts"], { side: "unstaged" });
    expect(t.shell.one("ui-diff").props.path).toBe("a.ts");
    t.hold();
    await go(t, ["b.ts"], { side: "unstaged" });
    expect([title(t), spinners(t), t.shell.all("ui-diff")]).toEqual(["b.ts", ["Reading the repository…"], []]);
    await t.release(() => expect(t.shell.one("ui-diff").props.path).toBe("b.ts"));
    // The same file read again with another whitespace option; a value the list lacks is not taken.
    const whitespace = (): unknown => t.shell.one("ui-select", { label: "Whitespace" }).props.value;
    t.shell.event(t.shell.one("ui-select", { label: "Whitespace" }), "change", { value: "sideways" });
    await t.shell.settle();
    expect(whitespace()).toBe("all");
    t.shell.event(t.shell.one("ui-select", { label: "Whitespace" }), "change", { value: "ignore-all" });
    await vi.waitFor(() => expect(t.shell.one("ui-diff").props.whitespace).toBe("ignore-all"));
    expect(whitespace()).toBe("ignore-all");
  });

  it("draws a file the last status did not list as its header over a spinner until the status is read again, never as having no change", async () => {
    const t = await start();
    t.backend.changes = ok({ unstaged: [{ path: "c.ts", letter: "M", added: 1, removed: 0 }] });
    t.backend.files.set("unstaged:c.ts", fileDiff("c.ts"));
    t.hold();
    await go(t, ["c.ts"], { side: "unstaged" });
    expect([title(t), spinners(t), t.shell.all("ui-diff")]).toEqual(["c.ts", ["Reading the repository…"], []]);
    expect(t.shell.text()).not.toContain("has no change");
    await t.release(() => expect(t.shell.one("ui-diff").props.path).toBe("c.ts"));
  });

  it("opens the commit clicked before once back on the History, while the repository is read again", async () => {
    const t = await start();
    const click = async (): Promise<void> => {
      t.shell.event(t.shell.one("ui-commit-list"), "select", { hash: HEAD, via: "click" });
      await t.shell.settle();
    };
    await click();
    expect(t.shell.sent("navigate")).toHaveLength(1);
    await go(t, [], COMMIT);
    expect(t.shell.all("ui-tree")).toHaveLength(1);
    t.hold();
    await go(t, [], {});
    const before = t.shell.sent("navigate").length;
    await click();
    expect(t.shell.sent("navigate")).toHaveLength(before + 1);
    expect(String(t.shell.sent("navigate").at(-1)?.route)).toContain(`head=${HEAD}`);
    // Within one visit, a double-click's activate does not open it again.
    t.shell.event(t.shell.one("ui-commit-list"), "activate", { hash: HEAD });
    await t.shell.settle();
    expect(t.shell.sent("navigate")).toHaveLength(before + 1);
    await t.release(() => expect(title(t)).toBe("Git"));
  });

  it("draws a comparison's header at once, and the overview's history it holds when coming back", async () => {
    const t = await start();
    t.hold();
    await go(t, [], { view: "compare", base: "main", head: "feature/x" });
    expect([title(t), t.shell.all("ui-commit-list")]).toEqual(["Compare", []]);
    expect(spinners(t)).toHaveLength(1);
    await go(t, ["src", "x.ts"], { view: "compare", base: "main", head: "feature/x" });
    expect(title(t)).toBe("src/x.ts");
    await go(t, [], {});
    expect(t.shell.all("ui-commit-list")).toHaveLength(1);
    await t.release(() => expect(title(t)).toBe("Git"));
  });
});
