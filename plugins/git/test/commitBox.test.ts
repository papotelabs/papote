// The Changes pane's commit box (views/pane.ts, views/commitRules.ts) against a stand-in shell and
// backend: Commit on only when it can work and why not beside it, the button kept where it stands,
// Amend and the subject it keeps (read again when HEAD moves, unticked on another branch or folder),
// a refusal that says what to do under the box, and a real failure as a danger toast.

import { describe, expect, it, vi } from "vitest";
import type { HistoryCommit } from "../shared/types.ts";
import { draftsValue, readDrafts } from "../views/commitDraft.ts";
import { FakeBackend, ok } from "./fakeBackend.ts";
import { FakeShell, preload, type Handler, type Node } from "./fakeShell.ts";
import { initView } from "./worktreeFixtures.ts";

await preload(() => import("../views/pane.ts"));

let shell: FakeShell;

const PANE = { pane: "changes", tab: "git", route: { tab: "git", path: [], query: {} } };

async function startPane(b: FakeBackend, extra: Record<string, Handler> = {}, kept: ReadonlyMap<string, unknown> = new Map()): Promise<void> {
  shell = new FakeShell({ ...b.handlers(), ...extra });
  for (const [key, value] of kept) shell.state.set(key, value);
  shell.install();
  vi.resetModules();
  await import("../views/pane.ts");
  shell.initPane([], "compact");
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

function busy(): FakeBackend {
  const b = new FakeBackend();
  b.changes = ok({
    staged: [{ path: "runner.toml", letter: "M", added: 1, removed: 1 }],
    unstaged: [{ path: "runner.toml", letter: "M", added: 3, removed: 1 }, { path: "old.txt", letter: "D", added: 0, removed: 4 }],
  });
  return b;
}

function commit(subject: string): HistoryCommit {
  return { hash: "a".repeat(40), short: "aaaaaaa", parents: [], author: "Ada", date: "2026-11-20T10:00:00+01:00", subject, refs: [] };
}

const commitButton = (): Node => shell.byText("ui-button", "Commit");
const amendBox = (): Node => shell.one("ui-checkbox", { label: "Amend the last commit" });
const refresh = (): Promise<void> => act(shell.one("ui-icon-button", { label: "Read the repository again" }), "press");
const dangers = (): string[] => shell.told("danger");
const warnings = (): string[] => shell.all("ui-text", { tone: "warning" }).map((n) => shell.textOf(n));

describe("the commit box", () => {
  it("is off until there is a message and something staged", async () => {
    const b = busy();
    await startPane(b);
    expect(commitButton().props.disabled).toBe(true);
    await act(shell.one("ui-text-area"), "input", { value: "Fix it" });
    expect(commitButton().props.disabled).toBe(false);
    await act(shell.one("ui-text-area"), "input", { value: "  " });
    expect(commitButton().props.disabled).toBe(true);
    b.changes = ok({ unstaged: [{ path: "a.txt", letter: "M" }] });
    await refresh();
    await act(shell.one("ui-text-area"), "input", { value: "Fix it" });
    expect(commitButton().props.disabled).toBe(true);
    // Amending with a new message needs no staged file.
    await act(amendBox(), "change", { checked: true });
    expect(commitButton().props.disabled).toBe(false);
  });

  it("commits, says so, and empties the box", async () => {
    const b = busy();
    await startPane(b);
    await act(shell.one("ui-text-area"), "input", { value: "Fix it\n\nbecause" });
    await act(commitButton(), "press");
    expect(b.writes("commit")).toEqual([{ message: "Fix it\n\nbecause" }]);
    expect(shell.all("ui-text", { tone: "success" }).map((n) => shell.textOf(n))).toEqual(["Committed 4e1c2a9"]);
    expect(shell.one("ui-text-area").props.value).toBe("");
    expect(commitButton().props.disabled).toBe(true);
  });

  it("keeps the Commit button pressed, so the focus stays on it through the write and the read after", async () => {
    const b = busy();
    await startPane(b);
    const button = commitButton();
    await act(shell.one("ui-text-area"), "input", { value: "Fix it" });
    await act(button, "press");
    expect(b.writes("commit")).toHaveLength(1);
    // The same node, never removed and drawn again: a node removed would drop the focus to the page.
    expect(commitButton().id).toBe(button.id);
    expect(shell.nodes.get(button.id)).toBe(commitButton());
    await refresh();
    expect(commitButton().id).toBe(button.id);
  });

  it("commits on Ctrl+Enter, and amends", async () => {
    const b = busy();
    await startPane(b);
    await act(amendBox(), "change", { checked: true });
    await act(shell.one("ui-text-area"), "input", { value: "Better" });
    await act(shell.one("ui-text-area"), "submit", { value: "Better" });
    expect(b.writes("commit")).toEqual([{ message: "Better", amend: true }]);
    expect(shell.text()).toContain("Amended: now 4e1c2a9");
    expect(shell.one("ui-checkbox").props.checked).toBe(false);
  });

  it("says a refusal under the box until the next write, with the author's setting one click away, and keeps the message", async () => {
    const b = busy();
    b.queued.commit = [{ ok: false, reason: "no-identity", message: "Git does not know who is committing", missing: ["userName"] }];
    await startPane(b);
    await act(shell.one("ui-text-area"), "input", { value: "Fix it" });
    await act(commitButton(), "press");
    expect(warnings()).toEqual(["Git does not know who is committing: set Commit author name and Commit author email in the Git plugin's settings (Settings › Plugins › Git)."]);
    expect(shell.byText("ui-link", "Set the commit author").props.href).toBe("papote:settings/plugins/plugin/git#setting-userName");
    // Not a toast that goes away: the pane keeps it.
    expect(shell.toasts()).toEqual([]);
    // The field is not emptied (the shell owns its text) and Commit is still on.
    expect(commitButton().props.disabled).toBe(false);
    b.queued.commit = [{ ok: false, reason: "nothing-staged", message: "nothing is staged: stage the files to commit first" }];
    await act(commitButton(), "press");
    expect(warnings()).toEqual(["nothing is staged: stage the files to commit first"]);
    expect(shell.all("ui-link").map((n) => shell.textOf(n))).not.toContain("Set the commit author");
  });

  it.each([
    ["failed", "error: cannot lock ref 'HEAD': unable to resolve reference"],
    ["timeout", "git commit did not answer in 60 s"],
    ["locked", "another git is writing in this repository"],
  ])("tells a commit git itself failed (%s) in a danger toast that Investigate can take, not a note", async (reason, message) => {
    const b = busy();
    b.queued.commit = [{ ok: false, reason, message }];
    await startPane(b);
    await act(shell.one("ui-text-area"), "input", { value: "Fix it" });
    await act(commitButton(), "press");
    expect(dangers()).toHaveLength(1);
    expect(shell.toasts().at(-1)).toMatchObject({ id: "git-commit", tone: "danger", cause: message });
    expect(warnings()).toEqual([]);
    // The message stays, to commit again once fixed.
    expect(commitButton().props.disabled).toBe(false);
  });

  it("says beside a greyed Commit why it is off: no message, or nothing staged", async () => {
    const b = busy();
    await startPane(b);
    // Staged, no message: Commit is off and says why; Ctrl+Enter does nothing.
    expect(commitButton().props.disabled).toBe(true);
    expect(shell.text()).toContain("Write a commit message to commit.");
    await act(shell.one("ui-text-area"), "input", { value: "   " });
    await act(shell.one("ui-text-area"), "submit", { value: "   " });
    expect(b.writes("commit")).toEqual([]);
    expect(shell.text()).toContain("Write a commit message to commit.");
    await act(shell.one("ui-text-area"), "input", { value: "Fix it" });
    expect(shell.text()).not.toContain("Write a commit message");
    // A message, nothing staged.
    b.changes = ok({ unstaged: [{ path: "a.txt", letter: "M" }] });
    await refresh();
    expect(commitButton().props.disabled).toBe(true);
    expect(shell.text()).toContain("Nothing is staged: stage files to commit them.");
  });

  it("offers no Amend that would be refused: nothing staged and no message", async () => {
    const b = busy();
    b.changes = ok({ unstaged: [{ path: "a.txt", letter: "M" }] });
    b.commits = [commit("First commit")];
    await startPane(b);
    await act(amendBox(), "change", { checked: true });
    expect(commitButton().props.disabled).toBe(true);
    expect(shell.text()).toContain("Nothing is staged: stage a change to amend, or type a new message.");
    await act(shell.one("ui-text-area"), "submit", { value: "" });
    expect(b.writes("commit")).toEqual([]);
    // A new message is a change to amend.
    await act(shell.one("ui-text-area"), "input", { value: "Better" });
    expect(commitButton().props.disabled).toBe(false);
    expect(shell.text()).not.toContain("Nothing is staged: stage a change to amend");
  });

  it("amends with an empty message by keeping the last commit's, and says which", async () => {
    const b = busy();
    b.commits = [commit("First commit")];
    await startPane(b);
    await act(amendBox(), "change", { checked: true });
    expect(commitButton().props.disabled).toBe(false);
    expect(shell.text()).toContain("Amend keeps the message “First commit”: type one to replace it.");
    expect(shell.calls.filter((c) => c.handler === "history").at(-1)?.args).toMatchObject({ skip: 0, limit: 1 });
    await act(commitButton(), "press");
    expect(b.writes("commit")).toEqual([{ message: "", amend: true }]);
    expect(shell.text()).toContain("Amended: now 4e1c2a9");
    // Before the subject is read, or when it is not: the line still says the message is kept.
    b.commits = [];
    await act(amendBox(), "change", { checked: true });
    expect(shell.text()).toContain("Amend keeps the last commit's message: type one to replace it.");
  });
});

describe("the draft of the commit message", () => {
  const area = (): Node => shell.one("ui-text-area");

  it("comes back when the tab is opened again, as after following Set the commit author to Settings", async () => {
    const b = busy();
    b.queued.commit = [{ ok: false, reason: "no-identity", message: "Git does not know who is committing", missing: ["userName"] }];
    await startPane(b);
    await act(area(), "input", { value: "First commit" });
    await act(commitButton(), "press");
    await vi.waitFor(() => expect(shell.state.get("changes.drafts")).toEqual({ "": "First commit" }));
    // The tab left and opened again: a new pane on the same store.
    await startPane(busy(), {}, shell.state);
    expect(area().props.value).toBe("First commit");
    expect(commitButton().props.disabled).toBe(false);
  });

  it("is each folder's own, and is dropped once committed", async () => {
    const b = busy();
    await startPane(b);
    await act(area(), "input", { value: "Main's message" });
    initView(shell, "shell.pane", PANE, "fix-runner", "compact");
    await shell.settle();
    expect(area().props.value).toBe("");
    await act(area(), "input", { value: "The worktree's" });
    initView(shell, "shell.pane", PANE, null, "compact");
    await shell.settle();
    expect(area().props.value).toBe("Main's message");
    await vi.waitFor(() => expect(shell.state.get("changes.drafts")).toEqual({ "": "Main's message", "fix-runner": "The worktree's" }));
    await act(commitButton(), "press");
    expect(b.writes("commit")).toEqual([{ message: "Main's message" }]);
    await vi.waitFor(() => expect(shell.state.get("changes.drafts")).toEqual({ "fix-runner": "The worktree's" }));
  });

  it("keeps in the box a message typed while the commit ran, and unticks Amend", async () => {
    const b = busy();
    b.commits = [commit("First commit")];
    let release = (): void => undefined;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    const commitOf = b.handlers().commit!;
    await startPane(b, { commit: async (args) => { await gate; return commitOf(args); } });
    await act(amendBox(), "change", { checked: true });
    await act(area(), "input", { value: "Better subject" });
    shell.holdCalls();
    await act(commitButton(), "press");
    // The commit still running: the next message is typed.
    await act(area(), "input", { value: "Next commit" });
    release();
    await vi.waitFor(() => expect(shell.text()).toContain("Amended: now"));
    expect(b.writes("commit")).toEqual([{ message: "Better subject", amend: true }]);
    expect(amendBox().props.checked).toBe(false);
    // The box not emptied: the pane still holds the message, so Commit stays on (typing sets no prop in the fake shell).
    expect(commitButton().props.disabled).toBe(false);
    await vi.waitFor(() => expect(shell.state.get("changes.drafts")).toEqual({ "": "Next commit" }));
  });

  it("reads a kept draft, skipping what is not one, and keeps the drafts under the store's limit", async () => {
    const b = busy();
    await startPane(b, {}, new Map([["changes.drafts", { "": "Old draft", junk: 3 }]]));
    expect(area().props.value).toBe("Old draft");
    const kept = readDrafts({ "": "a", w: "", x: 1, y: "b" });
    expect([...kept]).toEqual([["", "a"], ["y", "b"]]);
    expect(readDrafts(["x"]).size).toBe(0);
    // Too large for the store: the older folders' drafts go first.
    const big = new Map([["new", "n"], ["old", "o".repeat(16_000)]]);
    expect(draftsValue(big)).toEqual({ new: "n" });
  });
});

describe("Commit during a merge, a rebase, a cherry-pick or a revert", () => {
  it.each(["merge", "rebase", "cherry-pick", "revert"])("is off during a %s, saying what to do below it", async (operation) => {
    const b = new FakeBackend();
    b.changes = ok({ staged: [{ path: "a.txt", letter: "M", added: 1, removed: 0 }] }, { operation });
    await startPane(b);
    await act(shell.one("ui-text-area"), "input", { value: "Merge side" });
    expect(commitButton().props.disabled).toBe(true);
    expect(shell.text()).toContain(`Commit is off while the ${operation} is in progress: resolve its conflicts, then run git ${operation} --continue (or --abort) in a terminal.`);
    await act(shell.one("ui-text-area"), "submit", { value: "Merge side" });
    expect(b.writes("commit")).toEqual([]);
  });

  it("says a bisect is ended with git bisect reset", async () => {
    const b = new FakeBackend();
    b.changes = ok({ staged: [{ path: "a.txt", letter: "M" }] }, { operation: "bisect" });
    await startPane(b);
    expect(shell.text()).toContain("Commit is off while a bisect is in progress: end it with git bisect reset in a terminal.");
  });

  it("says under the box, not in an error toast, an operation that started after the pane read", async () => {
    const b = busy();
    b.queued.commit = [{ ok: false, reason: "operation", message: "a merge is in progress: finish it or abort it first (in a terminal, git merge --continue or --abort)" }];
    await startPane(b);
    await act(shell.one("ui-text-area"), "input", { value: "Fix it" });
    await act(commitButton(), "press");
    expect(dangers()).toEqual([]);
    expect(warnings()).toContain("A merge, rebase, cherry-pick or revert is in progress: finish it or abort it in a terminal first.");
  });
});

describe("Amend when HEAD moves", () => {
  it("reads the subject again for a new commit, and never shows the one before meanwhile", async () => {
    const b = busy();
    b.commits = [commit("First commit")];
    let release: () => void = () => undefined;
    let gate: Promise<void> | null = null;
    const history = b.handlers().history!;
    await startPane(b, { history: async (args) => { if (gate !== null) await gate; return history(args); } });
    await act(amendBox(), "change", { checked: true });
    expect(shell.text()).toContain("“First commit”");
    // A commit made in a terminal: the same branch, another HEAD; its subject is still being read.
    gate = new Promise<void>((resolve) => { release = resolve; });
    b.commits = [commit("Second commit")];
    b.changes = ok({ staged: [{ path: "runner.toml", letter: "M", added: 1, removed: 1 }] }, { head: "bbbbbbb" });
    shell.holdCalls();
    await refresh();
    expect(amendBox().props.checked).toBe(true);
    expect(shell.text()).not.toContain("First commit");
    expect(shell.text()).toContain("Amend keeps the last commit's message");
    release();
    await vi.waitFor(() => expect(shell.text()).toContain("“Second commit”"));
  });

  it("unticks Amend on another branch: the commit it would rewrite is not the one it was ticked for", async () => {
    const b = busy();
    b.commits = [commit("First commit")];
    await startPane(b);
    await act(amendBox(), "change", { checked: true });
    b.changes = ok({ staged: [{ path: "runner.toml", letter: "M", added: 1, removed: 1 }] }, { branch: "dev", head: "ccccccc" });
    await refresh();
    expect(amendBox().props.checked).toBe(false);
    expect(shell.text()).not.toContain("Amend keeps");
    expect(shell.text()).not.toContain("First commit");
  });

  it("unticks Amend when another folder is looked at", async () => {
    const b = busy();
    b.commits = [commit("First commit")];
    await startPane(b);
    await act(amendBox(), "change", { checked: true });
    await act(shell.one("ui-text-area"), "input", { value: "Better" });
    initView(shell, "shell.pane", PANE, "fix-runner", "compact");
    await shell.settle();
    expect(amendBox().props.checked).toBe(false);
    expect(shell.text()).not.toContain("First commit");
  });
});
