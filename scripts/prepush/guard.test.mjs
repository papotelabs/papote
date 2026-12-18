import assert from "node:assert/strict";
import { test } from "node:test";
import { checkLineLimits, eslintLineCount, isEslintLimited, isGuardedRust, knownLong, rustLineCount } from "./guard.mjs";

const lines = (n, eol = "\n") => Array.from({ length: n }, (_, i) => `l${i}`).join(eol) + eol;

test("knownLong reads guards.rs's list", () => {
  const src = 'const KNOWN_LONG: &[&str] = &[\n    "plugins/a/backend/src/tests.rs",\n    "plugins/b/backend/src/t.rs",\n];\nfn x() {}';
  assert.deepEqual(knownLong(src), ["plugins/a/backend/src/tests.rs", "plugins/b/backend/src/t.rs"]);
  assert.deepEqual(knownLong(""), []);
});

test("which files the rules hold", () => {
  assert.ok(isGuardedRust("crates/papote-core/src/a.rs"));
  assert.ok(isGuardedRust("plugins/files/backend/src/lib.rs"));
  assert.ok(!isGuardedRust("plugins/shared/x/src/lib.rs"));
  assert.ok(!isGuardedRust("crates/a/target/debug/x.rs"));
  assert.ok(!isGuardedRust("crates/a/README.md"));
  assert.ok(isEslintLimited("shell/src/a b/c.tsx"));
  assert.ok(isEslintLimited("plugins/x/scripts/build.mjs"));
  assert.ok(!isEslintLimited("plugins/x/dist/a.js"));
  assert.ok(!isEslintLimited("shell/node_modules/p/i.js"));
  assert.ok(!isEslintLimited("docs/a.ts"));
});

test("line counts: Rust ignores a final newline, eslint counts the empty last line", () => {
  assert.equal(rustLineCount(lines(500)), 500);
  assert.equal(rustLineCount(lines(500, "\r\n")), 500);
  assert.equal(rustLineCount(""), 0);
  assert.equal(eslintLineCount(lines(499)), 500);
  assert.equal(eslintLineCount(lines(500)), 501);
  assert.equal(eslintLineCount(lines(2, "\r\n")), 3);
});

test("a changed file over 500 lines fails; a known long one only warns", () => {
  const known = ["plugins/files/backend/src/tests.rs"];
  const r = checkLineLimits(
    [
      { path: "crates/a/src/ok.rs", text: lines(500) },
      { path: "crates/a/src/long file.rs", text: lines(501) },
      { path: "shell/src/big.ts", text: lines(500) },
      { path: "plugins/files/backend/src/tests.rs", text: lines(900) },
      { path: "README.md", text: lines(900) },
    ],
    known,
  );
  assert.equal(r.failures.length, 2);
  assert.match(r.failures[0], /long file\.rs has 501 lines.*split it, never raise the limit/);
  assert.match(r.failures[1], /shell\/src\/big\.ts has 501 lines/);
  assert.equal(r.warnings.length, 1);
});

test("a known long file that dropped under the cap is reported", () => {
  const r = checkLineLimits([{ path: "plugins/files/backend/src/tests.rs", text: lines(10) }], ["plugins/files/backend/src/tests.rs"]);
  assert.match(r.warnings[0], /take it out of KNOWN_LONG/);
});

test("no files, no findings", () => {
  assert.deepEqual(checkLineLimits([], []), { failures: [], warnings: [] });
});
