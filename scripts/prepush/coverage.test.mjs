import assert from "node:assert/strict";
import { test } from "node:test";
import { changedLineCoverage, isCoverageSource, isTestFile, newScriptsCounted, parseLcov, sourcesWithoutTests, unitOf } from "./coverage.mjs";

const lcov = [
  "TN:", "SF:plugins\\files\\src\\a b.ts", "DA:1,3", "DA:2,0", "DA:3,1", "end_of_record",
  "SF:./shell/src/x.ts", "DA:10,0", "end_of_record", "",
].join("\r\n");
const add = (file, ...ls) => ls.map((l) => ({ file, line: l, text: "code();" }));

test("parseLcov: windows paths, spaces, CRLF, empty", () => {
  const m = parseLcov(lcov);
  assert.deepEqual([...m.keys()], ["plugins/files/src/a b.ts", "shell/src/x.ts"]);
  assert.equal(m.get("plugins/files/src/a b.ts").get(1), 3);
  assert.equal(parseLcov("").size, 0);
});

test("which files Sonar measures", () => {
  assert.ok(isCoverageSource("shell/src/a.tsx"));
  assert.ok(isCoverageSource("plugins/files/src/a b.ts"));
  assert.ok(isCoverageSource("plugins/files/scripts/build.mjs"));
  assert.ok(!isCoverageSource("plugins/files/scripts/x-smoke.mjs"));
  assert.ok(!isCoverageSource("plugins/files/scripts/build-backend.mjs"));
  assert.ok(!isCoverageSource("packages/plugin-common/src/testing/h.ts"));
  assert.ok(!isCoverageSource("packages/plugin-common/src/build-backend.d.mts"));
  assert.ok(!isCoverageSource("shell/src/env.d.ts"));
  assert.ok(!isCoverageSource("plugins/git/vitest.config.ts"));
  assert.ok(!isCoverageSource("plugins/files/test/a.ts"));
  assert.ok(!isCoverageSource("packages/plugin/src/a.test.ts"));
  assert.ok(!isCoverageSource("plugins/files/dist/a.js"));
  assert.ok(!isCoverageSource("scripts/prepush.mjs"));
  assert.ok(!isCoverageSource("crates/papote-app/gen/a.js"));
  assert.ok(isCoverageSource("shell/src/test/a.ts"));
  assert.ok(isTestFile("shell/test/a.ts"));
});

test("changed-line coverage: hits, misses, lines the report does not instrument", () => {
  const c = changedLineCoverage([...add("plugins/files/src/a b.ts", 1, 2, 3, 4), ...add("shell/src/x.ts", 10), ...add("README.md", 1)], parseLcov(lcov));
  assert.deepEqual([c.covered, c.total], [2, 4]);
  assert.equal(c.percent, 50);
  assert.deepEqual([...c.uncovered], [["plugins/files/src/a b.ts", [2]], ["shell/src/x.ts", [10]]]);
});

test("a source file absent from the report counts at 0%, comments and brackets aside", () => {
  const added = [
    { file: "plugins/z/src/n.ts", line: 1, text: "// c" },
    { file: "plugins/z/src/n.ts", line: 2, text: "run();" },
    { file: "plugins/z/src/n.ts", line: 3, text: "}" },
    { file: "plugins/z/src/n.ts", line: 4, text: "" },
  ];
  const c = changedLineCoverage(added, new Map());
  assert.deepEqual([c.covered, c.total, c.percent, c.missing], [0, 1, 0, ["plugins/z/src/n.ts"]]);
});

test("an empty diff is fully covered", () => {
  assert.equal(changedLineCoverage([], new Map()).percent, 100);
});

test("new scripts Sonar counts", () => {
  const changes = [
    { path: "plugins/a/scripts/b.mjs", status: "A" },
    { path: "plugins/a/scripts/b-smoke.mjs", status: "A" },
    { path: "plugins/a/scripts/old.mjs", status: "M" },
    { path: "packages/p/x y.js", status: "A" },
    { path: "scripts/new.mjs", status: "A" },
  ];
  assert.deepEqual(newScriptsCounted(changes), ["plugins/a/scripts/b.mjs", "packages/p/x y.js"]);
  assert.deepEqual(newScriptsCounted([]), []);
});

test("sources with no test changed in their unit", () => {
  const changes = [
    { path: "plugins/a/src/x.ts", status: "M" },
    { path: "plugins/a/test/x.test.ts", status: "M" },
    { path: "plugins/b/src/y.ts", status: "M" },
    { path: "plugins/b/src/gone.ts", status: "D" },
    { path: "shell/src/s.ts", status: "A" },
  ];
  assert.deepEqual(sourcesWithoutTests(changes), ["plugins/b/src/y.ts", "shell/src/s.ts"]);
  assert.equal(unitOf("plugins/a/src/x.ts"), "plugins/a");
  assert.equal(unitOf("shell/src/s.ts"), "shell");
});
