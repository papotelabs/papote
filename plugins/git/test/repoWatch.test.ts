// The Git views following the repository when it changes outside Papote (views/repoWatch.ts):
// the Changes pane, the Git tab and the Review pane each watch the folder they look at, read again
// once the changes settle and only when the changes' fingerprint moved (the tab keeps its page,
// the pane its message), and the Review pane also reads what it lists on another view's notice (a
// Refresh of the page). The timing of RepoWatch alone is in repoWatchTiming.test.ts.

import { describe, expect, it, vi } from "vitest";
import { REPO_FILES, repoFiles } from "../views/repoWatch.ts";
import { FakeBackend, ok } from "./fakeBackend.ts";
import { FakeShell, preload, type Handler, type Node } from "./fakeShell.ts";
import { backend } from "./reviewPaneFixtures.ts";
import { initView } from "./worktreeFixtures.ts";

await preload(() => import("../views/pane.ts"));
await preload(() => import("../views/tab.ts"));
await preload(() => import("../views/review.ts"));

const PANE = { pane: "changes", tab: "git", route: { tab: "git", path: [], query: {} } };
const NOT_REPO = { state: "not-repository" as const, message: "C:/notes is not a Git repository" };

let shell: FakeShell;
/** The paths of each `papote:watch` the view asked for, in order. */
let watches: string[][] = [];

function watching(extra: Record<string, Handler> = {}): Record<string, Handler> {
  watches = [];
  return {
    "papote:watch": (args) => {
      const { id, paths } = args as { id: string; paths: string[] };
      watches.push(paths);
      return { id: `v1:${id}` };
    },
    ...extra,
  };
}

async function start(view: "pane" | "tab" | "review", b: FakeBackend, extra: Record<string, Handler> = {}, query: Record<string, string> = {}): Promise<void> {
  shell = new FakeShell({ ...b.handlers(), ...watching(extra) });
  shell.install();
  vi.resetModules();
  if (view === "pane") {
    await import("../views/pane.ts");
    shell.initPane([], "compact");
  } else if (view === "tab") {
    await import("../views/tab.ts");
    shell.init([], "wide", query);
  } else {
    await import("../views/review.ts");
    shell.initReview([], query);
  }
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** A git command in a terminal moved the repository's files: Papote tells the watch. */
async function moved(path = ".git/HEAD"): Promise<void> {
  shell.viewEvent("fs.changed", { id: "v1:repository", paths: [path] });
  await shell.settle();
}

const reads = (): number => shell.calls.filter((c) => c.handler === "changes").length;

describe("the Git views follow the repository", () => {
  it("watch HEAD, the index, the branches, the config and an operation's files, and a worktree's own", () => {
    expect(repoFiles(null)).toEqual(REPO_FILES);
    expect(REPO_FILES).toEqual(expect.arrayContaining([".git/HEAD", ".git/index", ".git/refs/heads/", ".git/config", ".git/MERGE_HEAD", ".git/rebase-merge"]));
    expect(repoFiles("fix-runner").at(-1)).toBe(".git/worktrees/fix-runner");
    // The server's limit for one watch.
    expect(repoFiles("fix-runner").length).toBeLessThanOrEqual(16);
  });

  it("the Changes pane shows a repository made by git init, with no Refresh", async () => {
    const b = new FakeBackend();
    b.changes = NOT_REPO;
    await start("pane", b);
    expect(watches).toEqual([REPO_FILES]);
    expect(shell.text()).toContain("This folder is not a Git repository");
    b.changes = ok({}, { unborn: true, head: null, fingerprint: "f2" });
    await moved();
    await vi.waitFor(() => expect(shell.text()).toContain("main · no commits yet"));
  });

  it("the Changes pane follows a detached HEAD and back, keeping the message typed", async () => {
    const b = new FakeBackend();
    b.changes = ok({ staged: [{ path: "a.txt", letter: "M", added: 1, removed: 0 }] }, { upstream: "origin/main", ahead: 2 });
    await start("pane", b);
    expect(shell.text()).toContain("↑2");
    const area = shell.one("ui-text-area");
    shell.event(area, "input", { value: "Half a message" });
    await shell.settle();
    b.changes = ok({ staged: [{ path: "a.txt", letter: "M", added: 1, removed: 0 }] }, { branch: null, detached: true, head: "d7cc5b2", fingerprint: "f2" });
    await moved();
    await vi.waitFor(() => expect(shell.text()).toContain("detached at d7cc5b2"));
    expect(shell.all("ui-button").some((n) => shell.textOf(n).startsWith("Push"))).toBe(false);
    // The box is the same node, its message still the pane's: Commit reads it.
    expect(shell.one("ui-text-area").id).toBe(area.id);
    expect(shell.byText("ui-button", "Commit").props.disabled).toBe(false);
    b.changes = ok({ staged: [{ path: "a.txt", letter: "M", added: 1, removed: 0 }] }, { upstream: "origin/main", ahead: 2, fingerprint: "f3" });
    await moved();
    await vi.waitFor(() => expect(shell.text()).not.toContain("detached at"));
    expect(shell.text()).toContain("↑2");
  });

  it("reads once per settled change, and not again when the fingerprint did not move", async () => {
    const b = new FakeBackend();
    await start("pane", b);
    const before = reads();
    await moved(".git/index");
    await moved(".git/index");
    // One look at the fingerprint, the same: nothing drawn again.
    await vi.waitFor(() => expect(reads()).toBe(before + 1));
    b.changes = ok({}, { fingerprint: "f2" });
    await moved(".git/index");
    // The look, then the read.
    await vi.waitFor(() => expect(reads()).toBe(before + 3));
  });

  it("watches the worktree looked at once the folder changes", async () => {
    await start("pane", new FakeBackend());
    initView(shell, "shell.pane", PANE, "fix-runner", "compact");
    await shell.settle();
    await vi.waitFor(() => expect(watches.at(-1)).toEqual(repoFiles("fix-runner")));
  });

  it("the Git tab reads again only when the changes moved, so its page stays", async () => {
    const b = new FakeBackend();
    b.changes = ok({}, { hasRemote: false });
    await start("tab", b);
    const root = (): Node => shell.nodes.get(shell.nodes.get("~")!.children[0]!)!;
    const page = root().id;
    const before = reads();
    // The config written again, the same remotes: one look, the page as it was.
    await moved(".git/config");
    await vi.waitFor(() => expect(reads()).toBe(before + 1));
    expect(root().id).toBe(page);
    // git remote add origin: the fingerprint moved with it.
    b.changes = ok({}, { hasRemote: true, fingerprint: "f2" });
    await moved(".git/config");
    await vi.waitFor(() => expect(reads()).toBe(before + 3));
  });

  it("the Git tab folds a change of folder into its watch too", async () => {
    await start("tab", new FakeBackend());
    initView(shell, "shell.tab", { tab: "git", path: [], query: {} }, "fix-runner", "wide");
    await shell.settle();
    await vi.waitFor(() => expect(watches.at(-1)).toEqual(repoFiles("fix-runner")));
  });

  it("the Review pane lists the branches once git init made a repository, on the page's Refresh or by itself", async () => {
    const b = backend();
    const listed = b.branchList;
    b.branchList = NOT_REPO;
    await start("review", b);
    expect(shell.text()).toContain("This folder is not a Git repository");
    // The page's Refresh read the changes: their notice reaches the pane.
    b.branchList = listed;
    shell.viewEvent("changes", { fingerprint: "f2", folder: null });
    await shell.settle();
    await vi.waitFor(() => expect(shell.text()).not.toContain("This folder is not a Git repository"));
    // A branch made in a terminal: its own watch reads the lists again.
    const branchReads = (): number => shell.calls.filter((c) => c.handler === "branches").length;
    const before = branchReads();
    await moved(".git/refs/heads/");
    await vi.waitFor(() => expect(branchReads()).toBe(before + 1));
  });

  it("never reads a pull request's review again when the files move: its read fetches, which the watch would hear", async () => {
    const PR = { view: "review", kind: "pr", number: "12" };
    const pullOpens = (b: FakeBackend): number => b.reviewCalls.filter((c) => c.handler === "review.open" && (c.source as { kind?: string }).kind === "pr").length;
    // The Review pane: it reads its lists again, not the pull request.
    const b = backend();
    await start("review", b, {}, PR);
    const opened = pullOpens(b);
    expect(opened).toBeGreaterThan(0);
    const branchReads = (): number => shell.calls.filter((c) => c.handler === "branches").length;
    const lists = branchReads();
    await moved(".git/FETCH_HEAD");
    await vi.waitFor(() => expect(branchReads()).toBe(lists + 1));
    expect(pullOpens(b)).toBe(opened);
    // The tab on that review: it looks at the fingerprint, moved, and still reads nothing of GitHub.
    const t = backend();
    await start("tab", t, {}, PR);
    const shown = pullOpens(t);
    const before = reads();
    t.changes = ok({}, { fingerprint: "f2" });
    await moved(".git/FETCH_HEAD");
    await vi.waitFor(() => expect(reads()).toBe(before + 1));
    await shell.settle();
    expect(pullOpens(t)).toBe(shown);
  });

  it("the Git tab's History follows a branch notice that came while a read was out", async () => {
    const b = new FakeBackend();
    let release = (): void => undefined;
    let gate: Promise<void> | null = null;
    const changes = b.handlers().changes!;
    await start("tab", b, { changes: async (args) => { const answer = changes(args); if (gate !== null) await gate; return answer; } });
    const histories = (): number => shell.calls.filter((c) => c.handler === "history").length;
    gate = new Promise<void>((resolve) => { release = resolve; });
    shell.holdCalls();
    shell.viewEvent("branch", { method: "fetch" });
    await shell.settle();
    // An End and merge while that read is out: its notice is followed once the read ends.
    shell.viewEvent("branch", { method: "worktree.end" });
    await shell.settle();
    const during = histories();
    gate = null;
    release();
    await vi.waitFor(() => expect(histories()).toBeGreaterThan(during + 1));
  });

  it("the Review pane watches the worktree looked at once the folder changes", async () => {
    await start("review", backend());
    initView(shell, "shell.pane", { pane: "review", tab: "git", route: { tab: "git", path: [], query: {} } }, "fix-runner", "compact");
    await shell.settle();
    await vi.waitFor(() => expect(watches.at(-1)).toEqual(repoFiles("fix-runner")));
  });
});
