// The checks of shared/branches.ts: the branch switcher's answers.

import { describe, expect, it } from "vitest";
import { asBranches, asFetched, asPulled, asRefusal, asSwitched, asWorktree } from "../shared/branches.ts";

const local = { name: "main", current: true, head: "abc", date: "2026-01-01", upstream: "origin/main", upstreamGone: false, ahead: 1, behind: 2, worktree: null };
const ok = (over: Record<string, unknown> = {}): Record<string, unknown> => ({
  state: "ok", branch: "main", detached: false, unborn: false, head: "abc", upstream: "origin/main", ahead: 0, behind: 0, dirty: false, operation: null,
  local: [local], localTotal: 1, remote: [{ ref: "origin/x", remote: "origin", name: "x", date: "d" }], remoteTotal: 1, remotes: [{ name: "origin", url: "u", lastFetch: null }], ...over,
});

describe("asBranches", () => {
  it("reads a complete answer", () => {
    expect(asBranches(ok())).toEqual({ ...ok(), operation: null });
  });

  it("takes null for branch, head, upstream, ahead and behind (a detached or unborn state)", () => {
    expect(asBranches(ok({ branch: null, head: undefined, upstream: null, ahead: undefined, behind: null, detached: true, unborn: true }))).toMatchObject({
      branch: null, head: null, upstream: null, ahead: null, behind: null, detached: true, unborn: true,
    });
  });

  it("counts the lists when the totals are absent or not numbers", () => {
    expect(asBranches(ok({ localTotal: undefined, remoteTotal: "9" }))).toMatchObject({ localTotal: 1, remoteTotal: 1 });
    expect(asBranches(ok({ localTotal: 40, remoteTotal: 70 }))).toMatchObject({ localTotal: 40, remoteTotal: 70 });
  });

  it("reads a rebase's operation, defaulting what an older backend leaves out", () => {
    expect(asBranches(ok({ operation: { kind: "rebase", step: 2, total: 5, branch: "feat", onto: "main" } }))).toMatchObject({ operation: { kind: "rebase", step: 2, total: 5, branch: "feat", onto: "main" } });
    expect(asBranches(ok({ operation: { kind: "merge" } }))).toMatchObject({ operation: { kind: "merge", step: null, total: null, branch: null, onto: null } });
  });

  it.each([
    ["an operation with no kind", { operation: { step: 1 } }],
    ["an operation step", { operation: { kind: "rebase", step: "1" } }],
    ["an operation branch", { operation: { kind: "rebase", branch: 3 } }],
    ["an operation that is a string", { operation: "merge" }],
    ["branch", { branch: 1 }],
    ["head", { head: 1 }],
    ["upstream", { upstream: false }],
    ["ahead", { ahead: Infinity }],
    ["local", { local: "x" }],
    ["a local branch without a name", { local: [{ ...local, name: undefined }] }],
    ["a local upstream", { local: [{ ...local, upstream: 1 }] }],
    ["a local ahead", { local: [{ ...local, ahead: "1" }] }],
    ["a local worktree", { local: [{ ...local, worktree: { slug: "s" } }] }],
    ["a worktree slug", { local: [{ ...local, worktree: { path: "p", slug: 1 } }] }],
    ["a remote branch", { remote: [{ ref: "r" }] }],
    ["a remote", { remotes: [{ name: "o", lastFetch: 1 }] }],
    ["remotes", { remotes: undefined }],
  ])("rejects %s", (_, over) => {
    expect(asBranches(ok(over))).toBeNull();
  });

  it("reads a local branch's worktree, its gone upstream and a missing date", () => {
    const wt = { path: "/w", inWorkspace: true, papote: true, slug: "s" };
    expect(asBranches(ok({ local: [{ ...local, worktree: wt, upstreamGone: true, date: undefined, upstream: undefined, ahead: undefined, behind: undefined }] }))).toMatchObject({
      local: [{ worktree: wt, upstreamGone: true, date: "", upstream: null, ahead: null, behind: null }],
    });
  });

  it("reads a remote with its last fetch and no url", () => {
    expect(asBranches(ok({ remotes: [{ name: "o", lastFetch: "2026-01-02T00:00:00Z" }], remote: [{ ref: "o/y", remote: "o", name: "y" }] }))).toMatchObject({
      remotes: [{ name: "o", url: "", lastFetch: "2026-01-02T00:00:00Z" }], remote: [{ ref: "o/y", remote: "o", name: "y", date: "" }],
    });
  });

  it("reads a refusal by its state, and rejects one with no message, another state and non-records", () => {
    expect(asBranches({ state: "bare", message: "m" })).toEqual({ state: "bare", message: "m" });
    expect(asBranches({ state: "bare" })).toBeNull();
    expect(asBranches({ state: "refused", message: "m" })).toBeNull();
    expect(asBranches(null)).toBeNull();
    expect(asBranches([])).toBeNull();
  });
});

describe("asWorktree", () => {
  it("defaults the flags to false and the slug to null", () => {
    expect(asWorktree({ path: "/w" })).toEqual({ path: "/w", inWorkspace: false, papote: false, slug: null });
    expect(asWorktree({ path: 1 })).toBeNull();
    expect(asWorktree(null)).toBeNull();
  });
});

describe("asRefusal", () => {
  it("reads the files, the total, the worktree and tracks that go with the reason", () => {
    const worktree = { path: "/w", inWorkspace: false, papote: false, slug: null };
    expect(asRefusal({ ok: false, reason: "dirty", message: "m", remote: "o", files: [{ path: "a", untracked: true }, { path: "b" }], filesTotal: 9, worktree, tracks: false })).toEqual({
      ok: false, reason: "dirty", message: "m", remote: "o", files: [{ path: "a", untracked: true }, { path: "b", untracked: false }], filesTotal: 9, worktree, tracks: false,
    });
  });

  it("drops what is mistyped, and is null for a non-refusal", () => {
    expect(asRefusal({ ok: false, reason: "r", message: "m", files: [{ path: 1 }], filesTotal: "9", worktree: {}, tracks: "yes" })).toEqual({ ok: false, reason: "r", message: "m" });
    expect(asRefusal({ ok: true })).toBeNull();
    expect(asRefusal(3)).toBeNull();
  });
});

describe("asSwitched", () => {
  it("reads a switch with its warning, upstream and `already`, and the list after it", () => {
    expect(asSwitched({ ok: true, branch: "b", already: true, warning: "w", upstream: "origin/b", list: ok() })).toMatchObject({ ok: true, branch: "b", already: true, warning: "w", upstream: "origin/b", list: { state: "ok" } });
  });

  it("leaves a list it cannot read as null and ignores mistyped extras", () => {
    const got = asSwitched({ ok: true, branch: "b", already: "yes", warning: 1, upstream: 2, list: { state: "ok" } });
    expect(got).toEqual({ ok: true, branch: "b", list: null });
  });

  it("answers a refusal, or null", () => {
    expect(asSwitched({ ok: false, reason: "dirty", message: "m" })).toMatchObject({ ok: false, reason: "dirty" });
    expect(asSwitched({ ok: true })).toBeNull();
    expect(asSwitched({ ok: "true", branch: "b" })).toBeNull();
    expect(asSwitched(undefined)).toBeNull();
  });
});

describe("asPulled", () => {
  const pulled = { ok: true, branch: "b", upstream: "origin/b", pulled: 3, list: null };

  it("reads how the commits were joined, and null for any other word", () => {
    for (const made of ["fast-forward", "merge", "rebase"]) expect(asPulled({ ...pulled, made })).toMatchObject({ made, pulled: 3 });
    expect(asPulled({ ...pulled, made: "squash" })).toMatchObject({ made: null });
    expect(asPulled(pulled)).toMatchObject({ made: null, list: null });
  });

  it("rejects a bad count, a missing upstream, answers a refusal, or null", () => {
    expect(asPulled({ ...pulled, pulled: "3" })).toBeNull();
    expect(asPulled({ ...pulled, upstream: undefined })).toBeNull();
    expect(asPulled({ ok: false, reason: "diverged", message: "m" })).toMatchObject({ reason: "diverged" });
    expect(asPulled(null)).toBeNull();
  });
});

describe("asFetched", () => {
  it("reads the new, updated and gone branches and the behind counts", () => {
    expect(asFetched({ ok: true, remote: "origin", new: ["a"], updated: ["b"], gone: ["c"], behind: [{ branch: "main", behind: 2, was: 1 }, { branch: "x", behind: 1 }], list: ok() })).toMatchObject({
      ok: true, remote: "origin", new: ["a"], updated: ["b"], gone: ["c"], behind: [{ branch: "main", behind: 2, was: 1 }, { branch: "x", behind: 1, was: null }], list: { state: "ok" },
    });
  });

  it("falls back to empty lists when they are absent or one row is bad", () => {
    expect(asFetched({ ok: true, remote: "o", new: [1], behind: [{ branch: "x" }] })).toEqual({ ok: true, remote: "o", new: [], updated: [], gone: [], behind: [], list: null });
  });

  it("answers a refusal, or null", () => {
    expect(asFetched({ ok: false, reason: "offline", message: "m" })).toMatchObject({ reason: "offline" });
    expect(asFetched({ ok: true })).toBeNull();
    expect(asFetched([])).toBeNull();
  });
});
