// What the Changes pane and the Git tab do when a read fails (views/failures.ts; plugin authoring
// guide › Failures and starts go through toasts): the failure is a danger toast with the backend's
// words and Retry, its place says what is missing in the muted colour with Retry, and nothing of
// it is drawn in red. What a folder is (not a repository) stays a state on the page.

import { describe, expect, it, vi } from "vitest";
import { failedState, failureOf } from "../views/failures.ts";
import { words } from "../views/strings.ts";
import { FakeBackend, fileDiff, ok } from "./fakeBackend.ts";
import { FakeShell, preload, type Handler, type Node } from "./fakeShell.ts";

await preload(() => Promise.all([import("../views/pane.ts"), import("../views/tab.ts")]));

const w = words("en");
let shell: FakeShell;

async function startPane(handlers: Record<string, Handler>): Promise<void> {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/pane.ts");
  shell.initPane();
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function startTab(handlers: Record<string, Handler>, path: string[] = [], query: Record<string, string> = {}): Promise<void> {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(path, "wide", query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** A backend with one changed file, whose `changes` throws while `broken.on`. */
function breakable(): { b: FakeBackend; broken: { on: boolean }; handlers: Record<string, Handler> } {
  const b = new FakeBackend();
  b.changes = ok({ unstaged: [{ path: "a.txt", letter: "M", added: 1, removed: 0 }] });
  const broken = { on: true };
  const handlers = b.handlers();
  const changes = handlers.changes!;
  handlers.changes = (args) => {
    if (broken.on) throw new Error("plugin timed out: changes got no answer within 15 s");
    return changes(args);
  };
  return { b, broken, handlers };
}

const WHY = "Could not read the repository: plugin timed out: changes got no answer within 15 s";
const reds = (): Node[] => shell.all("ui-text", { tone: "danger" });

describe("what a read's failure is", () => {
  it("is the call's own reason, or git's timeout and failure with its sentence; never what the folder is", () => {
    expect(failureOf(w, { ok: false, reason: "boom" })).toBe("boom");
    expect(failureOf(w, { ok: true, value: { state: "timeout", message: "git status ran over 10 s" } })).toBe("git took too long: git status ran over 10 s");
    expect(failureOf(w, { ok: true, value: { state: "failed", message: "fatal: bad object" } })).toBe("fatal: bad object");
    expect(failureOf(w, { ok: true, value: { state: "failed" } })).toBe("Git could not read the repository: ");
    expect(failureOf(w, { ok: true, value: { state: "not-repository", message: "no" } })).toBeNull();
    expect(failureOf(w, { ok: true, value: { state: "ok" } })).toBeNull();
    expect(failureOf(w, { ok: true, value: null })).toBeNull();
    expect(["timeout", "failed", "git-missing", "ok"].map(failedState)).toEqual([true, true, false, false]);
  });
});

describe("the Changes pane when a read fails", () => {
  it("tells it in a toast with Retry, and says Repository not loaded in its place", async () => {
    const { broken, handlers } = breakable();
    await startPane(handlers);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-pane-changes", tone: "danger", text: WHY, action: { label: "Retry" } })]);
    expect(shell.one("ui-empty").props.title).toBe("Repository not loaded");
    expect(shell.all("ui-error-state")).toEqual([]);
    expect(shell.text()).not.toContain("timed out");
    expect(reds()).toEqual([]);
    broken.on = false;
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(shell.all("ui-empty")).toEqual([]);
    expect(shell.one("ui-tree").props.count).toBe(2);
  });

  it("keeps the changes it read when a later read fails, and reads again from the toast", async () => {
    const { b, broken, handlers } = breakable();
    broken.on = false;
    await startPane(handlers);
    broken.on = true;
    await act(shell.one("ui-icon-button", { label: "Read the repository again" }), "press");
    expect(shell.told("danger")).toEqual([WHY]);
    expect(shell.one("ui-tree").props.count).toBe(2);
    expect(shell.text()).not.toContain("timed out");
    expect(reds()).toEqual([]);
    // Failing again, it replaces its toast.
    await act(shell.one("ui-icon-button", { label: "Read the repository again" }), "press");
    expect(shell.toasts().map((t) => t.id)).toEqual(["git-pane-changes", "git-pane-changes"]);
    broken.on = false;
    const reads = b.filters.length;
    shell.pressToast("git-pane-changes");
    await shell.settle();
    expect(b.filters).toHaveLength(reads + 1);
  });

  it("takes git timing out as a failure, with what may help under what is missing", async () => {
    const b = new FakeBackend();
    b.changes = { state: "timeout", message: "git status ran over 10 s" };
    await startPane(b.handlers());
    expect(shell.told("danger")).toEqual(["Could not read the repository: git took too long: git status ran over 10 s"]);
    expect(shell.one("ui-empty").props).toMatchObject({ title: "Repository not loaded", text: "Try again; a repository this large may need the setting Time a read may take raised." });
    expect(shell.text()).not.toContain("ran over");
    expect(reds()).toEqual([]);
    b.changes = ok();
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(shell.text()).toContain("Nothing to commit");
  });

  it("tells a stage whose call failed in a toast, and draws none of it", async () => {
    const { broken, handlers } = breakable();
    broken.on = false;
    handlers.stage = () => { throw new Error("plugin timed out: stage got no answer within 15 s"); };
    await startPane(handlers);
    await act(shell.one("ui-tree"), "range", { from: 0, to: 100, seq: 1 });
    await act(shell.one("ui-icon-button", { label: "Stage a.txt" }), "press");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-stage", tone: "danger", text: "Not done: plugin timed out: stage got no answer within 15 s" })]);
    expect(shell.text()).not.toContain("Not done");
    expect(reds()).toEqual([]);
  });

  it("draws what the folder is as a state, with no toast", async () => {
    const b = new FakeBackend();
    b.changes = { state: "not-repository", message: "C:/notes is not a Git repository" };
    await startPane(b.handlers());
    expect(shell.toasts()).toEqual([]);
    expect(shell.text()).toContain("This folder is not a Git repository");
    expect(reds()).toEqual([]);
  });
});

describe("the Git tab when a read fails", () => {
  it("tells it in a toast with Retry, and says Repository not loaded in its place", async () => {
    const { broken, handlers } = breakable();
    await startTab(handlers);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-tab-changes", tone: "danger", text: WHY, action: { label: "Retry" } })]);
    expect(shell.one("ui-empty").props.title).toBe("Repository not loaded");
    expect(shell.all("ui-error-state")).toEqual([]);
    expect(shell.text()).not.toContain("timed out");
    broken.on = false;
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(shell.text()).toContain("1 changed file. Choose a file in Changes");
  });

  it("keeps the page when a later read fails, with no line about it", async () => {
    const { broken, handlers } = breakable();
    broken.on = false;
    await startTab(handlers);
    broken.on = true;
    await act(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    expect(shell.told("danger")).toEqual([WHY]);
    expect(shell.text()).toContain("1 changed file. Choose a file in Changes");
    expect(shell.text()).not.toContain("timed out");
    expect(reds()).toEqual([]);
  });

  it("takes git failing as a failure, told with git's own sentence", async () => {
    const b = new FakeBackend();
    b.changes = { state: "failed", message: "fatal: bad object HEAD" };
    await startTab(b.handlers());
    expect(shell.told("danger")).toEqual(["Could not read the repository: fatal: bad object HEAD"]);
    expect(shell.one("ui-empty").props.title).toBe("Repository not loaded");
    expect(shell.text()).not.toContain("bad object");
    expect(reds()).toEqual([]);
  });

  it("says a diff that could not be read in a toast, and Diff not loaded with Retry in its place", async () => {
    const b = new FakeBackend();
    b.changes = ok({ unstaged: [{ path: "a.txt", letter: "M", added: 1, removed: 0 }] });
    // The stand-in backend throws for a file it has no diff of.
    await startTab(b.handlers(), ["a.txt"], { side: "unstaged" });
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-file", tone: "danger", text: "Could not read the diff of a.txt: no change of a.txt", action: { label: "Retry" } })]);
    expect(shell.text()).toContain("Diff not loaded");
    expect(shell.text()).not.toContain("no change of");
    expect(reds()).toEqual([]);
    b.files.set("unstaged:a.txt", fileDiff("a.txt"));
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(shell.one("ui-diff").props.path).toBe("a.txt");
    // And from the toast's own button.
    b.files.clear();
    await act(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    b.files.set("unstaged:a.txt", fileDiff("a.txt"));
    shell.pressToast("git-file");
    await shell.settle();
    expect(shell.all("ui-diff")).toHaveLength(1);
  });
});
