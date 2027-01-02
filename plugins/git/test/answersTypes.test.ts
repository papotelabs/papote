// The checks of shared/types.ts (and guards.ts): an answer that is not what the views expect is null, never half a state.

import { describe, expect, it } from "vitest";
import { asBlame, asChanges, asCommitted, asConflict, asEditRefusal, asFileDiff, asHistory, asPushed, asResolved, asStaged, REFUSED_STATES } from "../shared/types.ts";
import { asRefusalBase, isNum, isRec, isStr, strings } from "../shared/guards.ts";

const row = { path: "a.ts", letter: "M" };
const changes = (over: Record<string, unknown> = {}): Record<string, unknown> => ({
  state: "ok", top: "/r", branch: "main", head: "abc", detached: false, unborn: false, upstream: null, ahead: 1, behind: 0, operation: null,
  conflicts: [], staged: [row], unstaged: [], untracked: [], files: 1, matched: 1, listed: 1, max: 100, truncated: false, fingerprint: "f", ...over,
});

describe("guards", () => {
  it("tells records, finite numbers, strings and string lists apart", () => {
    expect([isRec({}), isRec([]), isRec(null), isRec("x")]).toEqual([true, false, false, false]);
    expect([isNum(1), isNum(Number.NaN), isNum(Infinity), isNum("1")]).toEqual([true, false, false, false]);
    expect([isStr(""), isStr(1)]).toEqual([true, false]);
    expect(strings(["a", "b"])).toEqual(["a", "b"]);
    expect(strings(["a", 1])).toBeNull();
    expect(strings("a")).toBeNull();
  });

  it("reads a refusal's reason, message and remote, and nothing else as one", () => {
    expect(asRefusalBase({ ok: false, reason: "r", message: "m", remote: "origin" })).toEqual({ ok: false, reason: "r", message: "m", remote: "origin" });
    expect(asRefusalBase({ ok: false, reason: "r", message: "m", remote: 3 })).toEqual({ ok: false, reason: "r", message: "m" });
    expect(asRefusalBase({ ok: true, reason: "r", message: "m" })).toBeNull();
    expect(asRefusalBase({ ok: false, reason: "r" })).toBeNull();
    expect(asRefusalBase(null)).toBeNull();
  });
});

describe("asChanges", () => {
  it("reads a complete answer, defaulting absent ahead, behind and operation to null", () => {
    const { ahead, behind, operation, ...rest } = changes();
    expect([ahead, behind, operation]).toEqual([1, 0, null]);
    expect(asChanges(rest)).toMatchObject({ state: "ok", ahead: null, behind: null, operation: null, staged: [row] });
  });

  it("keeps `more` and `hasRemote` only when they are given as such", () => {
    expect(asChanges(changes({ more: true, hasRemote: false }))).toMatchObject({ more: true, hasRemote: false });
    const plain = asChanges(changes({ more: false, hasRemote: "yes" }));
    expect(plain).not.toHaveProperty("more");
    expect(plain).not.toHaveProperty("hasRemote");
  });

  it("reads each refused state with its message", () => {
    for (const state of REFUSED_STATES) expect(asChanges({ state, message: "why" })).toEqual({ state, message: "why" });
  });

  it("rejects a refusal with no message, an unknown state and non-records", () => {
    expect(asChanges({ state: "bare" })).toBeNull();
    expect(asChanges({ state: "weird", message: "m" })).toBeNull();
    for (const v of [null, undefined, "ok", 3, []]) expect(asChanges(v)).toBeNull();
  });

  it.each([
    ["top", { top: 1 }],
    ["fingerprint", { fingerprint: undefined }],
    ["branch", { branch: 1 }],
    ["operation", { operation: 1 }],
    ["ahead", { ahead: "1" }],
    ["behind", { behind: Number.NaN }],
    ["detached", { detached: "no" }],
    ["unborn", { unborn: 0 }],
    ["truncated", { truncated: null }],
    ["files", { files: "1" }],
    ["max", { max: undefined }],
    ["a group that is not a list", { staged: {} }],
    ["a row with no letter", { unstaged: [{ path: "x" }] }],
  ])("rejects a bad %s", (_, over) => {
    expect(asChanges(changes(over))).toBeNull();
  });

  it("keeps a row's optional parts only when well typed", () => {
    const full = { path: "b", letter: "R", from: "a", added: 2, removed: 1, binary: true, submodule: true };
    const got = asChanges(changes({ staged: [full, { ...row, from: 1, added: "x", binary: false }] }));
    expect(got).toMatchObject({ staged: [full, row] });
  });
});

describe("asEditRefusal and the write answers", () => {
  it("reads files, missing and branch of a refusal, and drops what is not a string list", () => {
    expect(asEditRefusal({ ok: false, reason: "r", message: "m", files: ["a"], missing: ["userName"], branch: "b" })).toEqual({ ok: false, reason: "r", message: "m", files: ["a"], missing: ["userName"], branch: "b" });
    expect(asEditRefusal({ ok: false, reason: "r", message: "m", files: [1], missing: "x", branch: 2 })).toEqual({ ok: false, reason: "r", message: "m" });
    expect(asEditRefusal({ ok: true })).toBeNull();
  });

  it("asStaged: with or without a count, a refusal, or null", () => {
    expect(asStaged({ ok: true, all: true })).toEqual({ ok: true, all: true });
    expect(asStaged({ ok: true, all: false, count: 3 })).toEqual({ ok: true, all: false, count: 3 });
    expect(asStaged({ ok: false, reason: "r", message: "m" })).toMatchObject({ ok: false, reason: "r" });
    expect(asStaged({ ok: true })).toBeNull();
    expect(asStaged([])).toBeNull();
  });

  it("asCommitted: a null branch when detached or absent, rejects a wrong type", () => {
    const base = { ok: true, commit: "abc", summary: "s", amended: false };
    expect(asCommitted({ ...base, branch: "main" })).toEqual({ ...base, branch: "main" });
    expect(asCommitted(base)).toEqual({ ...base, branch: null });
    expect(asCommitted({ ...base, branch: 3 })).toBeNull();
    expect(asCommitted({ ...base, amended: "no" })).toBeNull();
    expect(asCommitted({ ok: false, reason: "r", message: "m" })).toMatchObject({ ok: false });
    expect(asCommitted(null)).toBeNull();
  });

  it("asPushed: reads a push, defaults a missing upstream to null, rejects a wrong type", () => {
    const base = { ok: true, remote: "origin", branch: "b", ref: "refs/heads/b", upToDate: false, newBranch: true, upstreamSet: true };
    expect(asPushed({ ...base, upstream: "origin/b" })).toEqual({ ...base, upstream: "origin/b" });
    expect(asPushed(base)).toEqual({ ...base, upstream: null });
    expect(asPushed({ ...base, upstream: 1 })).toBeNull();
    expect(asPushed({ ...base, upToDate: 1 })).toBeNull();
    expect(asPushed({ ...base, ref: 1 })).toBeNull();
    expect(asPushed({ ok: false, reason: "no-upstream", message: "m", branch: "b" })).toMatchObject({ branch: "b" });
    expect(asPushed("x")).toBeNull();
  });

  it("asResolved: the written text, a refusal, or null", () => {
    expect(asResolved({ ok: true, path: "p", size: 4, markers: 0 })).toEqual({ ok: true, path: "p", size: 4, markers: 0 });
    expect(asResolved({ ok: true, path: "p", size: 4 })).toBeNull();
    expect(asResolved({ ok: false, reason: "markers", message: "m", files: ["p"] })).toMatchObject({ files: ["p"] });
    expect(asResolved(undefined)).toBeNull();
  });
});

describe("asHistory", () => {
  const commit = { hash: "h", short: "s", parents: ["p"], author: "a", date: "d", subject: "x", refs: [{ name: "main", kind: "branch" }] };

  it("reads commits with their refs and a shallow mark", () => {
    expect(asHistory({ commits: [commit, { ...commit, refs: undefined, shallow: true }], more: true, skip: 0 })).toEqual({
      commits: [commit, { ...commit, refs: [], shallow: true }], more: true, skip: 0,
    });
  });

  it("rejects an unknown ref kind, a bad parents list, a bad page and a bad commit", () => {
    expect(asHistory({ commits: [{ ...commit, refs: [{ name: "x", kind: "stash" }] }], more: false, skip: 0 })).toBeNull();
    expect(asHistory({ commits: [{ ...commit, refs: [{ kind: "tag" }] }], more: false, skip: 0 })).toBeNull();
    expect(asHistory({ commits: [{ ...commit, parents: [1] }], more: false, skip: 0 })).toBeNull();
    expect(asHistory({ commits: [{ ...commit, subject: 1 }], more: false, skip: 0 })).toBeNull();
    expect(asHistory({ commits: [], more: "no", skip: 0 })).toBeNull();
    expect(asHistory({ commits: [], more: false, skip: Number.NaN })).toBeNull();
    expect(asHistory({ commits: {}, more: false, skip: 0 })).toBeNull();
    expect(asHistory({ commits: [], more: false, skip: 0 })).toEqual({ commits: [], more: false, skip: 0 });
  });
});

describe("asBlame and asConflict", () => {
  it("reads runs, turning a missing or mistyped part into null", () => {
    const got = asBlame({ state: "ok", path: "p", text: "t", rows: [{ start: 1, end: 2, hash: "h", author: "a", date: "d", summary: "s" }, { start: 3, end: 3, hash: 5 }] });
    expect(got).toEqual({ state: "ok", path: "p", text: "t", rows: [
      { start: 1, end: 2, hash: "h", author: "a", date: "d", summary: "s" },
      { start: 3, end: 3, hash: null, author: null, date: null, summary: null },
    ] });
  });

  it("rejects a bad run or a bad body", () => {
    expect(asBlame({ state: "ok", path: "p", text: "t", rows: [{ start: 1 }] })).toBeNull();
    expect(asBlame({ state: "ok", path: "p", text: "t", rows: "x" })).toBeNull();
    expect(asBlame({ state: "ok", path: 1, text: "t", rows: [] })).toBeNull();
    expect(asBlame(null)).toBeNull();
  });

  it("answers a file with no text by its state, for blame and conflict alike", () => {
    for (const state of ["no-commits", "missing", "binary", "too-large", "untracked", "not-conflicted"]) {
      expect(asBlame({ state, message: "m" })).toEqual({ state, message: "m" });
      expect(asConflict({ state, message: "m" })).toEqual({ state, message: "m" });
    }
    expect(asBlame({ state: "other", message: "m" })).toBeNull();
    expect(asConflict({ state: "binary" })).toBeNull();
  });

  it("asConflict reads the text with its markers", () => {
    expect(asConflict({ state: "ok", path: "p", text: "<<<<<<<" })).toEqual({ state: "ok", path: "p", text: "<<<<<<<" });
    expect(asConflict({ state: "ok", path: "p" })).toBeNull();
    expect(asConflict(3)).toBeNull();
  });

  it("asConflict reads a file a side has none for: which side, how, and whether a file is there", () => {
    const deleted = { state: "deleted", path: "p", deletedBy: "ours", how: "deleted-by-both", exists: true, message: "m" };
    expect(asConflict(deleted)).toEqual(deleted);
    expect(asConflict({ ...deleted, deletedBy: "theirs", how: "added-by-us" })).toMatchObject({ deletedBy: "theirs", how: "added-by-us" });
    // An older backend said no `how`, and one this view does not know is not trusted: the side says it.
    expect(asConflict({ ...deleted, how: undefined })).toMatchObject({ how: "deleted-by-us" });
    expect(asConflict({ ...deleted, deletedBy: "theirs", how: "renamed-twice" })).toMatchObject({ how: "deleted-by-them" });
    expect(asConflict({ ...deleted, deletedBy: "both" })).toBeNull();
    expect(asConflict({ ...deleted, exists: "yes" })).toBeNull();
    expect(asConflict({ ...deleted, message: undefined })).toBeNull();
  });
});

describe("asFileDiff", () => {
  const side = { ref: "head", path: "a", size: 10 };
  const diff = { path: "a", side: "staged", a: side, b: { ref: "worktree", path: "a" }, added: 1, removed: 0, binary: false, submodule: false, tooLarge: false, maxDiffKB: 512, whitespace: "all", noChange: false };

  it("reads a diff, a missing size as null, and `from` when it is a string", () => {
    expect(asFileDiff({ ...diff, from: "old" })).toEqual({ ...diff, b: { ref: "worktree", path: "a", size: null }, from: "old" });
    expect(asFileDiff({ ...diff, from: 1 })).not.toHaveProperty("from");
  });

  it.each([
    ["a side name", { side: "stashed" }],
    ["a ref", { a: { ...side, ref: "tree" } }],
    ["a side size", { b: { ref: "empty", path: "a", size: "1" } }],
    ["a missing side", { a: null }],
    ["added", { added: "1" }],
    ["whitespace", { whitespace: 1 }],
    ["binary", { binary: 0 }],
    ["noChange", { noChange: undefined }],
  ])("rejects a bad %s", (_, over) => {
    expect(asFileDiff({ ...diff, ...over })).toBeNull();
  });

  it("rejects what is not a record", () => {
    expect(asFileDiff(null)).toBeNull();
    expect(asFileDiff([])).toBeNull();
  });
});
