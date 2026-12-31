// The checks of shared/review.ts: the Review panel's answers, and the sources addresses spell.

import { describe, expect, it } from "vitest";
import { asMarked, asPulls, asReview, asReviewFile, asSource, asStarted } from "../shared/review.ts";

const commit = { hash: "h", short: "s", parents: ["p"], author: "a", date: "d", subject: "sub", body: "b" };
const pull = { number: 7, title: "T", author: "me", head: "h", base: "b", draft: true, url: "u" };
const row = { path: "a.ts", letter: "M", review: "unreviewed", id: "i1" };
const review = (over: Record<string, unknown> = {}): Record<string, unknown> => ({
  state: "ok", key: "k", base: { ref: "main" }, head: { ref: "feat" }, files: [row], counts: { unreviewed: 1, reviewed: 0, modified: 0 }, total: 1, ...over,
});

describe("asPulls", () => {
  it("reads open pull requests, defaulting draft, url and more", () => {
    expect(asPulls({ state: "ok", pulls: [pull, { number: 8, title: "U", author: "x", head: "h", base: "b" }], more: true })).toEqual({
      state: "ok", pulls: [pull, { number: 8, title: "U", author: "x", head: "h", base: "b", draft: false, url: "" }], more: true,
    });
    expect(asPulls({ state: "ok", pulls: [] })).toEqual({ state: "ok", pulls: [], more: false });
  });

  it("rejects one bad pull as a whole, and a non-list", () => {
    expect(asPulls({ state: "ok", pulls: [pull, { ...pull, number: "7" }] })).toBeNull();
    expect(asPulls({ state: "ok", pulls: [{ ...pull, title: 1 }] })).toBeNull();
    expect(asPulls({ state: "ok", pulls: "x" })).toBeNull();
    expect(asPulls(null)).toBeNull();
  });

  it("reads a refusal with its reason and which side, or null without a message", () => {
    expect(asPulls({ state: "refused", reason: "not-github", message: "m" })).toEqual({ state: "refused", reason: "not-github", message: "m" });
    expect(asPulls({ state: "bad-ref", message: "m", which: "head" })).toEqual({ state: "bad-ref", message: "m", which: "head" });
    expect(asPulls({ state: "bad-ref", message: "m", which: "tail" })).toEqual({ state: "bad-ref", message: "m" });
    expect(asPulls({ state: "timeout", message: "m" })).toEqual({ state: "timeout", message: "m" });
    expect(asPulls({ state: "refused" })).toBeNull();
    expect(asPulls({ state: "unknown", message: "m" })).toBeNull();
  });
});

describe("asReview", () => {
  it("reads a review, with empty refs when they are missing", () => {
    expect(asReview(review({ base: undefined, head: { ref: 1 } }))).toEqual({
      state: "ok", key: "k", base: { ref: "" }, head: { ref: "" }, files: [row], counts: { unreviewed: 1, reviewed: 0, modified: 0 }, total: 1, truncated: false, more: false,
    });
  });

  it("keeps the pull request and the commit when they read, and drops them when they do not", () => {
    expect(asReview(review({ pull, commit, truncated: true, more: true }))).toMatchObject({ pull, commit, truncated: true, more: true });
    const bad = asReview(review({ pull: { number: 1 }, commit: { ...commit, parents: [1] } }));
    expect(bad).not.toHaveProperty("pull");
    expect(bad).not.toHaveProperty("commit");
  });

  it("reads a row's optional parts: from, counts, flags, folded, reviewedAt", () => {
    const full = { ...row, from: "old", added: 3, removed: 1, binary: true, untracked: true, folded: { reason: "pattern", pattern: "*.lock" }, reviewedAt: 12, review: "modified" };
    expect(asReview(review({ files: [full] }))).toMatchObject({ files: [full] });
    const loose = asReview(review({ files: [{ path: "p", letter: "A", review: "reviewed", from: 1, added: "x", binary: false, folded: { reason: "other" }, reviewedAt: "2026-01-01" }] }));
    expect(loose).toMatchObject({ files: [{ path: "p", letter: "A", review: "reviewed", id: "", reviewedAt: "2026-01-01" }] });
    const f = (loose as { files: object[] }).files[0];
    for (const k of ["from", "added", "binary", "folded"]) expect(f).not.toHaveProperty(k);
  });

  it("reads each fold reason", () => {
    for (const reason of ["pattern", "rename", "large"]) expect(asReview(review({ files: [{ ...row, folded: { reason } }] }))).toMatchObject({ files: [{ folded: { reason } }] });
  });

  it.each([
    ["key", { key: 1 }],
    ["files", { files: {} }],
    ["counts", { counts: [] }],
    ["a count", { counts: { unreviewed: 1, reviewed: "0", modified: 0 } }],
    ["total", { total: Number.NaN }],
    ["a row's mark", { files: [{ ...row, review: "seen" }] }],
    ["a row's path", { files: [{ ...row, path: 1 }] }],
  ])("rejects a bad %s", (_, over) => {
    expect(asReview(review(over))).toBeNull();
  });

  it("reads a shallow state with the commit it names, and rejects non-records", () => {
    expect(asReview({ state: "shallow", message: "m", commit })).toEqual({ state: "shallow", message: "m", commit });
    expect(asReview({ state: "shallow", message: "m", commit: { hash: "h" } })).toEqual({ state: "shallow", message: "m" });
    expect(asReview([])).toBeNull();
  });
});

describe("asReviewFile", () => {
  const side = { ref: "commit", commit: "c", path: "a", size: 4 };
  const file = { path: "a", a: side, b: { ref: "worktree", path: "a" }, added: 1, removed: 2, binary: false, submodule: false, tooLarge: false, maxDiffKB: 512, whitespace: "all", noChange: false, review: "reviewed", id: "i" };

  it("reads a file with its sides, a missing size as null and `from` when given", () => {
    expect(asReviewFile({ ...file, from: "old" })).toEqual({ ...file, b: { ref: "worktree", path: "a", size: null }, a: side, from: "old" });
    expect(asReviewFile({ ...file, id: undefined })).toMatchObject({ id: "" });
  });

  it("answers a refusal for a state that is not ok, even without a path", () => {
    expect(asReviewFile({ state: "missing-ref", message: "m", which: "base" })).toEqual({ state: "missing-ref", message: "m", which: "base" });
    expect(asReviewFile({ state: "ok", ...file })).toMatchObject({ path: "a" });
  });

  it.each([
    ["a commit side with no commit", { a: { ref: "commit", path: "a" } }],
    ["a side ref", { b: { ref: "index", path: "a" } }],
    ["a side path", { a: { ...side, path: 1 } }],
    ["a missing side", { b: undefined }],
    ["maxDiffKB", { maxDiffKB: "1" }],
    ["a flag", { tooLarge: "no" }],
    ["the mark", { review: "x" }],
    ["whitespace", { whitespace: null }],
  ])("rejects %s", (_, over) => {
    expect(asReviewFile({ ...file, ...over })).toBeNull();
  });

  it("rejects non-records", () => {
    expect(asReviewFile(null)).toBeNull();
    expect(asReviewFile("x")).toBeNull();
  });
});

describe("asMarked", () => {
  it("reads the new state, a refusal, or null", () => {
    expect(asMarked({ state: "ok", path: "p", review: "modified" })).toEqual({ state: "ok", path: "p", review: "modified" });
    expect(asMarked({ state: "failed", message: "m" })).toEqual({ state: "failed", message: "m" });
    expect(asMarked({ state: "ok", path: "p", review: "no" })).toBeNull();
    expect(asMarked({ state: "ok", review: "reviewed" })).toBeNull();
    expect(asMarked(3)).toBeNull();
  });
});

describe("asSource", () => {
  it("reads a pull request, with or without its own base", () => {
    expect(asSource({ kind: "pr", number: 4 })).toEqual({ kind: "pr", number: 4 });
    expect(asSource({ kind: "pr", number: 4, base: "origin/dev" })).toEqual({ kind: "pr", number: 4, base: "origin/dev" });
  });

  it("refuses a pull request with a number below 1 or a base that is no ref", () => {
    expect(asSource({ kind: "pr", number: 0 })).toBeNull();
    expect(asSource({ kind: "pr", number: "4" })).toBeNull();
    for (const base of ["--upload-pack=x", "a b", "", 3, null]) expect(asSource({ kind: "pr", number: 4, base })).toBeNull();
  });

  it("reads branches with the uncommitted flag and a folder, dropping an empty folder", () => {
    expect(asSource({ kind: "branches", base: "a", head: "b" })).toEqual({ kind: "branches", base: "a", head: "b" });
    expect(asSource({ kind: "branches", base: "a", head: "b", uncommitted: true, folder: "slug" })).toEqual({ kind: "branches", base: "a", head: "b", uncommitted: true, folder: "slug" });
    expect(asSource({ kind: "branches", base: "a", head: "b", uncommitted: "yes", folder: "" })).toEqual({ kind: "branches", base: "a", head: "b" });
    expect(asSource({ kind: "branches", base: "", head: "b" })).toBeNull();
    expect(asSource({ kind: "branches", base: "a" })).toBeNull();
  });

  it("reads a folder source and rejects the rest", () => {
    expect(asSource({ kind: "folder", base: "main", folder: "w" })).toEqual({ kind: "folder", base: "main", folder: "w" });
    expect(asSource({ kind: "folder", base: "" })).toBeNull();
    expect(asSource({ kind: "tag", base: "x" })).toBeNull();
    expect(asSource(null)).toBeNull();
  });
});

describe("asStarted", () => {
  const started = { key: "k", source: { kind: "folder", base: "main" }, viewed: 2, last: { path: "a", at: 1700000000 } };

  it("reads the reviews begun, a missing `at` as null, and leaves out a row it cannot read", () => {
    const got = asStarted({ state: "ok", more: true, reviews: [started, { ...started, last: { path: "b" } }, { ...started, source: { kind: "x" } }, { ...started, viewed: "2" }, { ...started, last: null }, null] });
    expect(got).toEqual({ state: "ok", more: true, reviews: [started, { ...started, last: { path: "b", at: null } }] });
  });

  it("rejects an answer that is not ok or has no list", () => {
    expect(asStarted({ state: "failed", reviews: [] })).toBeNull();
    expect(asStarted({ state: "ok", reviews: "x" })).toBeNull();
    expect(asStarted(null)).toBeNull();
    expect(asStarted({ state: "ok", reviews: [] })).toEqual({ state: "ok", reviews: [], more: false });
  });
});
