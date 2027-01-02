// A stand-in for Git's backend (backend/src/handlers.rs): answers `changes` and `file` from what the
// test sets, and the writes `stage`, `unstage`, `commit` and `push` with the success the real handlers
// give or the answers a test queues (a refusal), as the real handlers shape them, and counts the calls.

import type { ChangeRow, Changes, ChangesOk, FileDiff, HistoryCommit } from "../shared/types.ts";
import type { Handler } from "./fakeShell.ts";

export function ok(rows: Partial<Pick<ChangesOk, "conflicts" | "staged" | "unstaged" | "untracked">> = {}, more: Partial<ChangesOk> = {}): ChangesOk {
  const groups = { conflicts: [], staged: [], unstaged: [], untracked: [], ...rows };
  const files = new Set([...groups.conflicts, ...groups.staged, ...groups.unstaged, ...groups.untracked].map((r: ChangeRow) => r.path)).size;
  return {
    state: "ok",
    top: "C:/projects/papote",
    branch: "main",
    head: "4e1c2a9",
    detached: false,
    unborn: false,
    upstream: "origin/main",
    ahead: 2,
    behind: null,
    operation: null,
    ...groups,
    files,
    matched: files,
    listed: files,
    max: 5000,
    truncated: false,
    fingerprint: "f1",
    ...more,
  };
}

export function fileDiff(path: string, more: Partial<FileDiff> = {}): FileDiff {
  return {
    path,
    side: "unstaged",
    a: { ref: "index", path, size: 10 },
    b: { ref: "worktree", path, size: 12 },
    added: 3,
    removed: 1,
    binary: false,
    submodule: false,
    tooLarge: false,
    maxDiffKB: 512,
    whitespace: "all",
    noChange: false,
    ...more,
  };
}

/** What each write answers when the test queued nothing: the success the real handler gives. */
function done(name: string, args: Record<string, unknown>): unknown {
  switch (name) {
    case "commit":
      return { ok: true, commit: "4e1c2a9", branch: "main", summary: String(args.message).split("\n")[0], amended: args.amend === true, list: null };
    case "push":
      return { ok: true, remote: "origin", branch: "main", ref: "refs/heads/main", upToDate: false, newBranch: false, upstream: "origin/main", upstreamSet: args.setUpstream === true, list: null };
    case "resolve":
      return { ok: true, path: args.path, size: String(args.text).length, markers: 0 };
    default:
      return Array.isArray(args.paths) ? { ok: true, all: false, count: args.paths.length } : { ok: true, all: true };
  }
}

export class FakeBackend {
  changes: Changes = ok();
  files = new Map<string, FileDiff>();
  filters: string[] = [];
  /** The log, newest first, given `pageSize` at a time. */
  commits: HistoryCommit[] = [];
  pageSize = 50;
  /** What `blame` and `conflict` answer, by path. */
  blames = new Map<string, unknown>();
  conflicts = new Map<string, unknown>();
  /** The `skip` of each `history` call. */
  skips: number[] = [];
  /** What `compare` answers, by `base...head`, and `compare.file`, by path; the arguments of each call. */
  compares = new Map<string, unknown>();
  compareFiles = new Map<string, unknown>();
  compareCalls: Record<string, unknown>[] = [];
  /**
   * The Review panel: what `review.pulls` answers (a refusal until a test sets a list), `review.open`
   * by the source as JSON, `review.file` by path, `branches` and `worktrees`; each review call with its arguments.
   * `review.mark` changes the row it names in the stored review, as the backend keeps a mark.
   */
  pulls: unknown = { state: "refused", reason: "not-github", message: "The remote is not on GitHub" };
  reviews = new Map<string, unknown>();
  reviewFiles = new Map<string, unknown>();
  reviewCalls: Record<string, unknown>[] = [];
  /** What `review.started` answers: the reviews begun (none by default). */
  started: unknown = { state: "ok", reviews: [], more: false };
  /** What `review.ahead` answers: each branch's commits the base lacks (none counted by default). */
  ahead: unknown = null;
  branchList: unknown = {
    state: "ok",
    branch: "feature/x",
    head: "bbbbbbb",
    local: [
      { name: "main", head: "aaaaaaa", date: "2026-01-02T00:00:00Z" },
      { name: "feature/x", current: true, head: "bbbbbbb", date: "2026-01-03T00:00:00Z" },
    ],
    remote: [{ ref: "origin/dev", remote: "origin", name: "dev", date: "2026-01-01T00:00:00Z" }],
    remotes: [{ name: "origin", url: "https://github.com/o/r.git" }],
  };
  worktreeList: unknown = {
    state: "ok",
    main: { branch: "feature/x", head: "bbbbbbb" },
    worktrees: [{ slug: "fix-runner", path: "C:/w/fix-runner", conversation: "c1", title: "Fix the runner", branch: "papote/fix-runner", base: { branch: "main", commit: "c".repeat(40) }, ahead: 1, changed: 2 }],
  };
  /**
   * Where the backend's notices to the views go (`out.event`, backend/src/plugin.rs): what a view
   * shares (`review.share`, told as `review.shared`) and each mark kept (`review.marked`). A test
   * sends them to its shell's view; nowhere by default.
   */
  relay: (name: string, data: unknown) => void = () => undefined;
  /** The answers to give the next calls of a write (`stage`, `unstage`, `commit`, `push`), in order. */
  queued: Record<string, unknown[]> = {};

  /** The writes called so far, with their arguments. */
  writes(name: string): Record<string, unknown>[] {
    return this.calls.filter((c) => c.handler === name).map((c) => c.args);
  }

  private readonly calls: { handler: string; args: Record<string, unknown> }[] = [];

  private write(name: string, args: Record<string, unknown>): unknown {
    this.calls.push({ handler: name, args });
    return this.queued[name]?.shift() ?? done(name, args);
  }

  handlers(): Record<string, Handler> {
    return {
      stage: (args) => this.write("stage", args),
      unstage: (args) => this.write("unstage", args),
      commit: (args) => this.write("commit", args),
      push: (args) => this.write("push", args),
      resolve: (args) => this.write("resolve", args),
      history: (args) => {
        const skip = typeof args.skip === "number" ? args.skip : 0;
        this.skips.push(skip);
        return { commits: this.commits.slice(skip, skip + this.pageSize), more: skip + this.pageSize < this.commits.length, skip };
      },
      blame: (args) => this.blames.get(String(args.path)) ?? { state: "untracked", message: "not in git" },
      conflict: (args) => this.conflicts.get(String(args.path)) ?? { state: "not-conflicted", message: "no conflict" },
      compare: (args) => {
        this.compareCalls.push({ handler: "compare", ...args });
        return this.compares.get(`${String(args.base)}...${String(args.head)}`) ?? { state: "missing-ref", which: "head", message: `${String(args.head)} is not in this repository: fetch it first` };
      },
      "compare.file": (args) => {
        this.compareCalls.push({ handler: "compare.file", ...args });
        const found = this.compareFiles.get(String(args.path));
        if (!found) throw new Error(`no file ${String(args.path)}`);
        return { ...(found as Record<string, unknown>), whitespace: typeof args.whitespace === "string" ? args.whitespace : "all" };
      },
      branches: () => this.branchList,
      worktrees: () => this.worktreeList,
      // Not in `reviewCalls`: the chooser and the tab's pick page ask for it whenever they are shown.
      "review.started": () => this.started,
      "review.ahead": (args) => this.ahead ?? { state: "ok", base: args.base, ahead: {} },
      "review.pulls": (args) => {
        this.reviewCalls.push({ handler: "review.pulls", ...args });
        return this.pulls;
      },
      "review.open": (args) => {
        this.reviewCalls.push({ handler: "review.open", ...args });
        return structuredClone(this.reviews.get(JSON.stringify(args.source))) ?? { state: "missing-ref", message: "a ref is not in this repository" };
      },
      "review.file": (args) => {
        this.reviewCalls.push({ handler: "review.file", ...args });
        const found = this.reviewFiles.get(String(args.path));
        if (!found) throw new Error(`no file ${String(args.path)}`);
        return { ...(found as Record<string, unknown>), whitespace: typeof args.whitespace === "string" ? args.whitespace : "all" };
      },
      "review.mark": (args) => {
        this.reviewCalls.push({ handler: "review.mark", ...args });
        const review = this.reviews.get(JSON.stringify(args.source)) as { files: { path: string; review: string }[]; counts: Record<string, number> } | undefined;
        const row = review?.files.find((f) => f.path === args.path);
        const next = args.reviewed === true ? "reviewed" : "unreviewed";
        if (review && row) {
          review.counts[row.review] = (review.counts[row.review] ?? 1) - 1;
          review.counts[next] = (review.counts[next] ?? 0) + 1;
          row.review = next;
        }
        // The next `review.file` tells the state the mark left.
        const read = this.reviewFiles.get(String(args.path));
        if (read !== undefined) this.reviewFiles.set(String(args.path), { ...(read as Record<string, unknown>), review: next });
        const answer = { state: "ok", key: "k", path: args.path, review: next, id: "blob" };
        this.relay("review.marked", answer);
        return answer;
      },
      "review.share": (args) => {
        this.reviewCalls.push({ handler: "review.share", ...args });
        const told = { ...args };
        delete told.folder;
        this.relay("review.shared", told);
        return { state: "ok" };
      },
      changes: (args) => {
        this.filters.push(typeof args.filter === "string" ? args.filter : "");
        return this.changes;
      },
      file: (args) => {
        const found = this.files.get(`${String(args.side)}:${String(args.path)}`);
        if (!found) throw new Error(`no change of ${String(args.path)}`);
        return { ...found, whitespace: typeof args.whitespace === "string" ? args.whitespace : found.whitespace };
      },
    };
  }
}
