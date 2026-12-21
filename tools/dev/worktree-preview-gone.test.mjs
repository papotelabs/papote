// node --test tools/dev/worktree-preview-gone.test.mjs
import assert from "node:assert/strict";
import { resolve } from "node:path";
import { test } from "node:test";
import { confirmedGone } from "./worktree-preview-lib.mjs";

const fail = (code) => () => {
  throw Object.assign(new Error(code), { code });
};
const root = resolve("/some/where/checkout");
const parent = resolve("/some/where");

test("a folder is gone when it answers ENOENT and an ancestor is reachable", () => {
  assert.equal(confirmedGone(root, (p) => (p === root ? fail("ENOENT")() : undefined)), true);
  assert.equal(confirmedGone(root, (p) => (p === root || p === parent ? fail("ENOENT")() : undefined)), true);
});

test("an existing folder is not gone", () => {
  assert.equal(confirmedGone(root, () => undefined), false);
});

test("an error other than ENOENT never counts as gone", () => {
  for (const code of ["EACCES", "EIO", "EPERM", "ENOTCONN"]) assert.equal(confirmedGone(root, fail(code)), false, code);
  assert.equal(confirmedGone(root, (p) => (p === root ? fail("ENOENT")() : fail("EIO")())), false);
});

test("an unreachable drive (ENOENT all the way up) is not confirmed gone", () => {
  assert.equal(confirmedGone(root, fail("ENOENT")), false);
});
