import assert from "node:assert/strict";
import { test } from "node:test";
import { addedLines, cfgLines, entropy, scanAdded, wholeFileAsAdded } from "./scan.mjs";

// Fixtures are built at run time so this file holds no token-shaped literal.
const j = (...p) => p.join("");
const rand = (n) => "aZ3kQ9xL2mW7vB5nC8dF1gH4jK6pR0sT".repeat(2).slice(0, n);
const line = (text, file = "src/a.ts") => [{ file, line: 1, text }];
const rules = (text, file) => scanAdded(line(text, file)).map((f) => `${f.level}:${f.rule.split(" (")[0]}`);

test("addedLines: paths with spaces, line numbers, deleted files, renames, no diff", () => {
  const diff = [
    "diff --git a/dir one/f.ts b/dir one/f.ts",
    "--- a/dir one/f.ts",
    "+++ b/dir one/f.ts\t",
    "@@ -1,0 +5,2 @@",
    "+first",
    "+second",
    "@@ -9 +20 @@",
    "+third",
    "diff --git a/gone.ts b/gone.ts",
    "--- a/gone.ts",
    "+++ /dev/null",
    "@@ -1,2 +0,0 @@",
    "-x",
    'diff --git "a/q\\"uote.ts" "b/q\\"uote.ts"',
    '+++ "b/q\\"uote.ts"',
    "@@ -0,0 +1 @@",
    "+quoted",
  ].join("\n");
  assert.deepEqual(addedLines(diff), [
    { file: "dir one/f.ts", line: 5, text: "first" },
    { file: "dir one/f.ts", line: 6, text: "second" },
    { file: "dir one/f.ts", line: 20, text: "third" },
    { file: 'q"uote.ts', line: 1, text: "quoted" },
  ]);
  assert.deepEqual(addedLines(""), []);
});

test("addedLines: a line that starts with +++ inside a hunk is content, CRLF is trimmed", () => {
  const diff = "+++ b/a.ts\r\n@@ -0,0 +1,2 @@\r\n+x\r\n+++not a header\r\n";
  assert.deepEqual(addedLines(diff).map((a) => a.text), ["x", "++not a header"]);
});

test("wholeFileAsAdded numbers the lines of an untracked file", () => {
  assert.deepEqual(wholeFileAsAdded("a b.ts", "x\r\ny\n"), [
    { file: "a b.ts", line: 1, text: "x" }, { file: "a b.ts", line: 2, text: "y" },
  ]);
  assert.deepEqual(wholeFileAsAdded("e.ts", ""), []);
});

test("a spawn through a shell fails", () => {
  assert.deepEqual(rules(j("spawn(c, a, { shell", ": true });")), ["fail:a process started through a shell"]);
  assert.deepEqual(rules(j("{ shell", ":true }")), ["fail:a process started through a shell"]);
  assert.deepEqual(rules(j("shell", ": process.platform === 'win32'")), []);
});

test("bidirectional control characters fail", () => {
  for (const cp of [0x202a, 0x202e, 0x2066, 0x2069]) {
    assert.deepEqual(rules(`const a = "x${String.fromCodePoint(cp)}y";`), ["fail:bidirectional control character"]);
  }
  assert.deepEqual(rules(`const a = 'x${String.fromCharCode(0x202f)}y'`), []);
});

test("token shapes fail", () => {
  const tokens = [
    j("ya", "29.", rand(30)),
    j("sk", "-ant-", rand(30)),
    j("gh", "p_", rand(36)),
    j("github", "_pat_", rand(30)),
    j("AK", "IA", "ABCDEFGH23456789"),
    j("ey", "Jhbgcio1234.", "ey", "Jzdwiio5678.", "sig-nature_1"),
  ];
  for (const t of tokens) {
    const r = rules(`const v = "${t}";`);
    assert.equal(r.length, 1, t.slice(0, 6));
    assert.ok(r[0].startsWith("fail:"));
  }
  assert.deepEqual(rules("const v = 'sk-learn is a library';"), []);
});

test("a long high-entropy string beside a secret name warns", () => {
  assert.deepEqual(rules(`const apiKey = "${rand(40)}";`), ["warn:long high-entropy string beside a key, token or secret name"]);
  assert.deepEqual(rules(`const apiKey = "${"a".repeat(40)}";`), []);
  assert.deepEqual(rules(`const name = "${rand(40)}";`), []);
});

test("a secret formatted into a message warns", () => {
  const warn = ["warn:a secret-looking variable formatted into a message"];
  assert.deepEqual(rules('println!("got {token}");', "a.rs"), warn);
  assert.deepEqual(rules('assert_eq!(a, b, "bad {:?}", secret);', "a.rs"), warn);
  assert.deepEqual(rules("console.log(`key ${password}`);"), warn);
  assert.deepEqual(rules('console.log("the token is stored");'), []);
  assert.deepEqual(rules("const token = read();"), []);
});

test("cfgLines flags OS gates in Rust only", () => {
  const added = [
    { file: "a.rs", line: 3, text: "#[cfg(windows)]" },
    { file: "a.rs", line: 4, text: "#[cfg(not(unix))]" },
    { file: "a.rs", line: 5, text: 'if cfg!(target_os = "linux") {}' },
    { file: "a.rs", line: 6, text: "#[cfg(test)]" },
    { file: "a.ts", line: 1, text: "#[cfg(windows)]" },
  ];
  assert.deepEqual(cfgLines(added), ["a.rs:3", "a.rs:4", "a.rs:5"]);
  assert.deepEqual(cfgLines([]), []);
});

test("entropy", () => {
  assert.equal(entropy("aaaa"), 0);
  assert.ok(entropy(rand(40)) > 3.5);
});
