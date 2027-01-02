// The Changes pane and the branch selector come back as the person left them (views/kept.ts): Amend
// ticked, the filter and the groups closed, each per folder, and the branch selector's sections
// unfolded (the commit message is commitDraft.ts's, tested in commitBox.test.ts). Each test sets
// something as the person would, stops the view, starts a new one on what was kept and looks at
// what it draws.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeBackend, ok } from "./fakeBackend.ts";
import { FakeShell, preload, type Node } from "./fakeShell.ts";
import { actOn, branchChip, list, startSwitcher } from "./branchFixtures.ts";
import { initView } from "./worktreeFixtures.ts";

await preload(() => Promise.all([import("../views/pane.ts"), import("../views/branch.ts")]));

let shell: FakeShell;

/** The Changes pane started on what `kept` holds, looking at `worktree` (null: the main checkout). */
async function start(b: FakeBackend, kept = new Map<string, unknown>(), worktree: string | null = null): Promise<void> {
  shell = new FakeShell(b.handlers());
  for (const [k, v] of kept) shell.state.set(k, v);
  shell.install();
  vi.resetModules();
  await import("../views/pane.ts");
  initView(shell, "shell.pane", { pane: "changes", tab: "git", route: { tab: "git", path: [], query: {} } }, worktree, "compact");
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The view stopped (its pane left): what the shell kept of it. */
async function leave(): Promise<Map<string, unknown>> {
  shell.post({ t: "dispose" });
  await shell.settle();
  return new Map(shell.state);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

afterEach(() => {
  shell.post({ t: "dispose" });
});

function backend(more: Parameters<typeof ok>[1] = {}): FakeBackend {
  const b = new FakeBackend();
  b.changes = ok({ staged: [{ path: "a/x.ts", letter: "M" }], unstaged: [{ path: "a/y.ts", letter: "M" }] }, { head: "aaaaaaa", ...more });
  return b;
}

const area = (): Node => shell.one("ui-text-area");
const amend = (): Node => shell.one("ui-checkbox");

describe("the commit box", () => {
  it("comes back with Amend ticked, in that folder only, and unticked once committed", async () => {
    const b = backend();
    await start(b);
    // The field's dragged height is the shell's to keep.
    expect(area().props.keep).toBe("commit-message");
    await act(area(), "input", { value: "Fix the runner" });
    await act(amend(), "change", { checked: true });
    expect(shell.state.get("changes.amend")).toEqual([[".", expect.stringContaining("aaaaaaa")]]);
    const kept = await leave();
    await start(b, kept);
    expect(amend().props.checked).toBe(true);
    // Brought back, Amend acts on nothing: no commit runs before the press.
    expect(b.writes("commit")).toEqual([]);
    await leave();
    // A conversation's worktree has its own box: Amend is not ticked there.
    await start(b, kept, "fix-runner");
    expect(amend().props.checked).toBe(false);
    await leave();
    await start(b, kept);
    await act(shell.one("ui-button", { tone: "primary" }), "press");
    expect(b.writes("commit").at(-1)).toMatchObject({ message: "Fix the runner", amend: true });
    expect(shell.state.has("changes.amend")).toBe(false);
    expect(amend().props.checked).toBe(false);
  });

  it("forgets Amend once HEAD is another commit, and when the person unticks it", async () => {
    const b = backend();
    await start(b);
    await act(amend(), "change", { checked: true });
    const kept = await leave();
    // A commit made elsewhere: Amend would now rewrite another commit.
    b.changes = ok({ staged: [{ path: "a/x.ts", letter: "M" }] }, { head: "bbbbbbb" });
    await start(b, kept);
    expect(amend().props.checked).toBe(false);
    expect(shell.state.has("changes.amend")).toBe(false);
    await act(amend(), "change", { checked: true });
    expect(shell.state.has("changes.amend")).toBe(true);
    await act(amend(), "change", { checked: false });
    expect(shell.state.has("changes.amend")).toBe(false);
  });

  it("ignores a kept Amend it cannot read", async () => {
    await start(backend(), new Map<string, unknown>([["changes.amend", [[".", 3]]]]));
    expect(amend().props.checked).toBe(false);
  });
});

describe("the filter and the tree", () => {
  it("comes back with the filter typed, and reads the repository under it", async () => {
    const b = backend({ truncated: true });
    await start(b);
    await act(shell.one("ui-text-field", { label: "Filter the files" }), "input", { value: "runner" });
    const kept = await leave();
    expect(kept.get("changes.filter")).toEqual([[".", "runner"]]);
    await start(b, kept);
    expect(shell.one("ui-text-field", { label: "Filter the files" }).props.value).toBe("runner");
    expect(shell.calls.filter((c) => c.handler === "changes").at(-1)?.args).toMatchObject({ filter: "runner" });
  });

  it("comes back with the groups closed, per folder, and names the tree for the shell to keep its scroll", async () => {
    const b = backend();
    await start(b);
    const tree = (): Node => shell.one("ui-tree");
    expect(tree().props.keep).toBe("changes-tree:.");
    const before = tree().props.count as number;
    await act(tree(), "toggle", { key: "group:staged", expanded: false });
    expect(shell.state.get("changes.collapsed")).toEqual([[".", ["group:staged"]]]);
    const kept = await leave();
    await start(b, kept);
    expect(tree().props.count).toBeLessThan(before);
    await act(tree(), "toggle", { key: "group:staged", expanded: true });
    expect(tree().props.count).toBe(before);
    expect(shell.state.has("changes.collapsed")).toBe(false);
    await leave();
    await start(b, kept, "fix-runner");
    expect(tree().props.count).toBe(before);
  });
});

describe("the branch selector", () => {
  it("comes back with the sections the person unfolded", async () => {
    shell = await startSwitcher({ branches: () => list() }, "regular", new Map());
    await actOn(shell, branchChip(shell), "press");
    const local = (): Node => shell.one("ui-disclosure", { label: "Local branches" });
    await actOn(shell, local(), "toggle", { open: true });
    expect(shell.state.get("branch.unfolded")).toEqual(["local"]);
    const kept = await leave();
    shell = await startSwitcher({ branches: () => list() }, "regular", kept);
    await actOn(shell, branchChip(shell), "press");
    expect(local().props.open).toBe(true);
    expect(shell.one("ui-disclosure", { label: "Remote branches" }).props.open).toBe(false);
    await actOn(shell, local(), "toggle", { open: false });
    expect(shell.state.has("branch.unfolded")).toBe(false);
  });
});
