// The Dashboard panels' logic (views/panels/model.ts) and the `pulls.summary` answer's check
// (shared/pulls.ts): the Branch panel's lines, the pull requests' rows and empty states, and the
// worktrees' rows. Pure: no shell.

import { describe, expect, it } from "vitest";
import { asPullsSummary, type PullSummary, type PullsSummaryOk } from "../shared/pulls.ts";
import type { WorktreesOk } from "../shared/worktrees.ts";
import {
  branchLines, columnsOf, commitLines, conversationLink, gitLink, orFailure, pullLines, pullsEmpty, sentence, tokenLink, worktreeLines,
} from "../views/panels/model.ts";
import { panelWords } from "../views/panels/strings.ts";
import { changes, commit, pull, rows, wtRow } from "./panelFixtures.ts";

const w = panelWords("en");

describe("links and columns", () => {
  it("reads the columns as untrusted and builds the workspace links", () => {
    expect([columnsOf({ columns: 2 }), columnsOf({ columns: 9 }), columnsOf({ columns: "2" }), columnsOf({})]).toEqual([2, 1, 1, 1]);
    expect(gitLink()).toBe("papote:git");
    expect(gitLink("fix-a")).toBe("papote:git?wt=fix-a");
    expect(tokenLink()).toBe("papote:settings/plugins/plugin/git#setting-token");
    expect(conversationLink("c_1")).toBe("papote:?c=c_1");
  });

  it("writes a message shown alone as a sentence: capitalised, with one mark at its end", () => {
    expect([sentence("git failed"), sentence("Already."), sentence(""), sentence("écrit "), sentence("/ws"), sentence("why?"), sentence("wait…")]).toEqual(["Git failed.", "Already.", "", "Écrit.", "/ws.", "Why?", "Wait…"]);
  });
});

describe("the Branch panel's lines", () => {
  it("says a branch up to date and clean", () => {
    expect(branchLines(changes(), w)).toEqual({
      name: "main", detached: false, sync: "Up to date with origin/main", diverged: false, changes: "No changes", dirty: false, conflicts: false, operation: null,
    });
  });

  it("counts ahead and behind, and each group of changed files", () => {
    const lines = branchLines(changes({ ahead: 2, behind: 1, conflicts: rows(1, "UU"), staged: rows(1), unstaged: rows(3), untracked: rows(2, "?") }), w);
    expect(lines.sync).toBe("↑2 ↓1 origin/main");
    expect(lines.diverged).toBe(true);
    expect(lines.changes).toBe("1 conflict · 1 staged · 3 unstaged · 2 untracked");
    expect([lines.dirty, lines.conflicts]).toEqual([true, true]);
    expect(branchLines(changes({ behind: 4 }), w).sync).toBe("↓4 origin/main");
  });

  it("says no upstream, a detached HEAD, a branch with no commits and an operation", () => {
    expect(branchLines(changes({ upstream: null, ahead: null, behind: null }), w)).toMatchObject({ sync: "Not published", diverged: false });
    expect(branchLines(changes({ branch: null, detached: true }), w)).toMatchObject({ name: "Detached at 4e1c2a9", detached: true });
    expect(branchLines(changes({ branch: null, head: null }), w).name).toBe("Detached at ?");
    expect(branchLines(changes({ unborn: true, head: null }), w)).toMatchObject({ name: "main · no commits yet", detached: false });
    expect(branchLines(changes({ unborn: true, branch: null }), w).name).toBe("No branch · no commits yet");
    expect(branchLines(changes({ operation: "rebase" }), w).operation).toBe("A rebase is in progress");
  });

  it("says when the counts are floors", () => {
    expect(branchLines(changes({ unstaged: rows(2), truncated: true }), w).changes).toBe("2 unstaged · more files than Git could count");
    expect(branchLines(changes({ more: true }), w)).toMatchObject({ dirty: true, changes: "More files than Git could count" });
  });

  it("keeps the last 5 commits, with their date as a moment", () => {
    const lines = commitLines([0, 1, 2, 3, 4, 5].map((i) => commit(i)));
    expect(lines.map((c) => c.short)).toEqual(["s0", "s1", "s2", "s3", "s4"]);
    expect(lines[0]).toEqual({ hash: "h0", short: "s0", subject: "S0", at: Date.parse("2026-12-18T09:00:00Z") });
    expect(commitLines([commit(9, "not a date")])[0]?.at).toBeNull();
  });
});

describe("the pull requests", () => {
  const ok = (pulls: PullSummary[]): PullsSummaryOk => ({ state: "ok", repository: "ada/x", pulls, total: pulls.length });

  it("reads the answer and refuses a broken one", () => {
    expect(asPullsSummary(ok([pull()]))).toEqual(ok([pull()]));
    expect(asPullsSummary({ ...ok([pull()]), total: undefined })).toMatchObject({ total: 1 });
    expect(asPullsSummary({ ...ok([]), pulls: [{ ...pull(), unresolved: null, draft: "yes" }] })).toMatchObject({ pulls: [{ unresolved: null, draft: false }] });
    expect(asPullsSummary({ state: "no-token", message: "m" })).toEqual({ state: "no-token", message: "m" });
    expect(asPullsSummary({ state: "not-repository", message: "m" })).toEqual({ state: "not-repository", message: "m" });
    for (const broken of [null, [], { state: "no-token" }, { state: "weird", message: "m" }, { state: "ok", pulls: [] }, ok([{ ...pull(), checks: "green" } as unknown as PullSummary]),
      ok([{ ...pull(), unresolved: "2" } as unknown as PullSummary]), ok([{ ...pull(), url: "https://evil.example/7" }]), ok([{ ...pull(), number: "7" } as unknown as PullSummary])]) {
      expect(asPullsSummary(broken)).toBeNull();
    }
  });

  it("words each row's checks and threads", () => {
    const lines = pullLines([
      pull(),
      pull({ number: 8, checks: "failing", unresolved: 1, draft: true }),
      pull({ number: 9, checks: "pending", unresolved: 3 }),
      pull({ number: 10, checks: "none", unresolved: 100, threadsMore: true }),
      pull({ number: 11, checks: "unknown", unresolved: null }),
    ], w);
    expect(lines[0]).toEqual({ key: "7", title: "Fix the runner", url: "https://github.com/ada/x/pull/7", by: "#7 · bob", draft: false, checks: "succeeded", checksText: "Checks passing", threads: "" });
    expect(lines.slice(1).map((l) => [l.checks, l.checksText, l.threads, l.draft])).toEqual([
      ["failed", "Checks failing", "1 unresolved thread", true],
      ["pending", "Checks running", "3 unresolved threads", false],
      ["idle", "No checks", "100+ unresolved threads", false],
      ["warning", "Checks unknown", "", false],
    ]);
  });

  it("has an empty state for each reason the repository gives, with the token's link where it helps", () => {
    expect(pullsEmpty(ok([pull()]), w)).toBeNull();
    expect(pullsEmpty(ok([]), w)).toEqual({ title: "No open pull requests", text: "ada/x has no open pull request.", icon: "git-pull-request", token: false });
    const of = (state: string) => pullsEmpty({ state: state as "failed", message: "why" }, w);
    expect(of("no-github")).toEqual({ title: "No GitHub remote", text: "Why.", icon: "git-pull-request", token: false });
    expect(of("no-token")).toMatchObject({ title: "No Git token", token: true });
    expect(of("credentials")).toMatchObject({ title: "GitHub refused the Git token", token: true });
    expect(of("not-found")).toMatchObject({ title: "Repository not found on GitHub", token: false });
    // A state the panel does not know; GitHub not reached or failing is a read that failed (panels.test.ts).
    expect(of("not-repository")).toEqual({ title: "Pull requests not read", text: "Why.", icon: "circle-alert", token: false });
  });

  it("takes an answer that says the read failed as a read that failed, with its sentence as the reason", () => {
    const failed = (state: string) => orFailure({ ok: true, value: { state, message: "git said" } });
    expect(["timeout", "failed", "unreachable"].map(failed)).toEqual(Array.from({ length: 3 }, () => ({ ok: false, reason: "git said" })));
    expect(failed("no-token")).toEqual({ ok: true, value: { state: "no-token", message: "git said" } });
    expect(orFailure({ ok: true, value: { state: "failed" } })).toEqual({ ok: false, reason: "failed" });
    expect(orFailure({ ok: false, reason: "boom" })).toEqual({ ok: false, reason: "boom" });
  });
});

describe("the worktrees", () => {
  it("lists each conversation's worktree with its state and its link", () => {
    const answer: WorktreesOk = {
      state: "ok", main: { branch: "main", detached: false, head: "4e1c2a9", ahead: 0, behind: 0 }, total: 5,
      worktrees: [
        wtRow(),
        wtRow({ slug: "clean", title: null, conversation: null, changed: 0, branch: null }),
        wtRow({ slug: "old", gone: true, changed: null }),
        wtRow({ slug: "slow", changed: null }),
        wtRow({ slug: null, path: "elsewhere" }),
      ],
    };
    expect(worktreeLines(answer, w)).toEqual([
      { key: "fix", label: "Fix runner", branch: "papote/fix", href: "papote:git?wt=fix", conversation: "c_1", state: "2 uncommitted", tone: "warning" },
      { key: "clean", label: "clean", branch: null, href: "papote:git?wt=clean", conversation: null, state: "clean", tone: "success" },
      { key: "old", label: "Fix runner", branch: "papote/fix", href: null, conversation: "c_1", state: "gone", tone: "neutral" },
      { key: "slow", label: "Fix runner", branch: "papote/fix", href: "papote:git?wt=slow", conversation: "c_1", state: "changes not read", tone: "neutral" },
    ]);
  });
});
