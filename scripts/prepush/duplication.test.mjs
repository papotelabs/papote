import assert from "node:assert/strict";
import { test } from "node:test";
import { cpdExclusions, globToRegExp, isDuplicationSource, measureDuplication, tokenize } from "./duplication.mjs";

/** A function of `n` statements: enough tokens and lines to be a block. */
const body = (name, n, tag = "") => {
  const lines = [`export function ${name}(a) {`];
  for (let i = 0; i < n; i++) lines.push(`  const v${i} = a.items[${i}] + "${tag}${i}" + compute(a, ${i});`);
  lines.push("  return a;", "}");
  return lines.join("\n");
};
const addAll = (file, text) => text.split("\n").map((_, i) => ({ file, line: i + 1 }));
const limits = { minTokens: 30, minLines: 5 };

test("tokenize drops comments and blanks, and keeps lines", () => {
  const t = tokenize("// c\nconst a = 1; /* x\ny */ let b = `t\nu`;\n");
  assert.deepEqual(t.map((x) => x.text), ["const", "a", "=", "1", ";", "let", "b", "=", "`t\nu`", ";"]);
  assert.equal(t[0].line, 2);
  assert.equal(t[5].line, 3);
});

test("a block copied from another file is found with its twin, over the limit", () => {
  const text = body("f", 10);
  const files = new Map([["plugins/a/src/a.ts", text], ["plugins/b/src/b.ts", text.replace("f(", "g(")], ["plugins/c/src/c.ts", "export const z = 1;\n"]]);
  const d = measureDuplication(files, ["plugins/b/src/b.ts"], addAll("plugins/b/src/b.ts", text), limits);
  assert.equal(d.blocks.length, 1);
  assert.equal(d.blocks[0].twin.file, "plugins/a/src/a.ts");
  assert.ok(d.blocks[0].from >= 1 && d.blocks[0].to - d.blocks[0].from >= 5);
  assert.ok(d.percent > 3 && d.duplicated > 0);
});

test("with the real thresholds, a short copy is not a block and new code stays under 3%", () => {
  const small = body("f", 3);
  const files = new Map([["plugins/a/src/a.ts", small], ["plugins/b/src/b.ts", small]]);
  assert.equal(measureDuplication(files, ["plugins/b/src/b.ts"], addAll("plugins/b/src/b.ts", small)).blocks.length, 0);
  const text = body("f", 10);
  const unique = body("u", 800, "unique");
  const mixed = new Map([["plugins/a/src/a.ts", text], ["plugins/b/src/b.ts", `${unique}\n${text}`]]);
  const d = measureDuplication(mixed, ["plugins/b/src/b.ts"], addAll("plugins/b/src/b.ts", `${unique}\n${text}`), limits);
  assert.equal(d.blocks.length, 1);
  assert.ok(d.percent > 0 && d.percent < 3, `percent ${d.percent}`);
});

test("only the added lines count, and a file with unique code has none duplicated", () => {
  const text = body("f", 10);
  const files = new Map([["plugins/a/src/a.ts", text], ["plugins/b/src/b.ts", text]]);
  const one = measureDuplication(files, ["plugins/b/src/b.ts"], [{ file: "plugins/b/src/b.ts", line: 1 }], limits);
  assert.deepEqual([one.duplicated, one.total], [1, 1]);
  const none = measureDuplication(new Map([["plugins/a/src/a.ts", text], ["plugins/b/src/b.ts", body("g", 10, "other")]]), ["plugins/b/src/b.ts"], [], limits);
  assert.deepEqual([none.duplicated, none.total, none.percent, none.blocks.length], [0, 0, 0, 0]);
});

test("a block repeated inside one file is found", () => {
  const text = `${body("f", 10)}\n${body("f", 10)}`;
  const d = measureDuplication(new Map([["plugins/a/src/a.ts", text]]), ["plugins/a/src/a.ts"], addAll("plugins/a/src/a.ts", text), limits);
  assert.ok(d.blocks.length >= 1);
  assert.equal(d.blocks[0].twin.file, "plugins/a/src/a.ts");
});

test("sonar.cpd.exclusions and the sources it reads", () => {
  assert.deepEqual(cpdExclusions("sonar.sources=a\n"), []);
  const ex = cpdExclusions("sonar.cpd.exclusions=plugins/*/src/gen/**, **/*.generated.ts\n");
  assert.ok(ex.length === 2 && ex[0].test("plugins/x/src/gen/a/b.ts") && ex[1].test("a/b/c.generated.ts") && ex[1].test("c.generated.ts"));
  assert.ok(!isDuplicationSource("plugins/x/src/gen/a.ts", ex));
  assert.ok(isDuplicationSource("plugins/x/src/a.ts", ex));
  assert.ok(!isDuplicationSource("plugins/x/src/a.test.ts", ex));
  assert.ok(!isDuplicationSource("README.md", ex));
  assert.ok(globToRegExp("a?.t*").test("ab.ts") && !globToRegExp("a/*.ts").test("a/b/c.ts"));
});
