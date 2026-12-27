// node --test tools/dev/worktree-preview.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join, posix, resolve } from "node:path";
import { test } from "node:test";
import {
  RUST_INPUTS, contentHash, fingerprintOf, formatDuration, installNeeded, lockHeld, mainCheckoutOf, outputStale, pluginAction, pluginFingerprints,
  pluginOf, previewName, readDevLine, readyLine, sameFolder, tailLines,
} from "./worktree-preview-lib.mjs";

test("the main checkout is the folder holding the common .git", () => {
  const main = resolve("projects", "papote");
  assert.equal(mainCheckoutOf(`${join(main, ".git")}\n`), main);
  assert.equal(mainCheckoutOf(join(main, ".GIT")), main);
  assert.equal(mainCheckoutOf(resolve("srv", "repo.git")), null);
});

test("folders compare as the system does", () => {
  assert.ok(sameFolder("C:\\Projects\\Papote\\", "c:/projects/papote", "win32"));
  assert.ok(!sameFolder("/a/Papote", "/a/papote", "linux"));
  assert.ok(sameFolder("/a/papote/", "/a/papote", "linux"));
});

test("a preview's name is its folder's, safe, with a hash of the whole path", () => {
  const a = previewName("/work/fix it!", "linux");
  assert.match(a, /^fix-it-[0-9a-f]{8}$/);
  assert.notEqual(a, previewName("/other/fix it!", "linux"));
  assert.equal(previewName("C:\\W\\Fix", "win32"), previewName("c:/w/fix/", "win32"));
  assert.match(previewName("/w/..", "linux"), /^[A-Za-z0-9][A-Za-z0-9._-]*-[0-9a-f]{8}$|^checkout-[0-9a-f]{8}$/);
});

test("the ready line is exactly what agents wait for", () => {
  assert.equal(readyLine(5123), "papote preview: ready on http://127.0.0.1:5123/");
});

test("papote-dev's lines: ready, failed, port in use, the rest ignored", () => {
  assert.deepEqual(readDevLine("papote dev: papote-server on 127.0.0.1:61234; open http://127.0.0.1:5100/\r"),
    { kind: "ready", serverPort: 61234, url: "http://127.0.0.1:5100/" });
  assert.deepEqual(readDevLine("papote dev: Papote couldn't start: its server stopped (exit code: 1). Retry from the page, or Ctrl+C."),
    { kind: "failed", reason: "its server stopped (exit code: 1)." });
  assert.deepEqual(readDevLine("papote dev: Port 5100 is already in use"), { kind: "port-in-use" });
  assert.equal(readDevLine("papote dev: the page is on http://127.0.0.1:5100/ (boot status at /__papote/boot)"), null);
  assert.equal(readDevLine("papote-server: plugin git 0.4.2 found (3 ms)"), null);
  // A server line quoting papote dev's words is not papote dev's.
  assert.equal(readDevLine("papote-server: papote dev: Papote couldn't start: x"), null);
});

test("install runs when missing or when a manifest is newer than the install", () => {
  assert.ok(installNeeded({ modulesMtime: null, inputMtimes: [1], shellInstalled: true }));
  assert.ok(installNeeded({ modulesMtime: 10, inputMtimes: [1], shellInstalled: false }));
  assert.ok(installNeeded({ modulesMtime: 10, inputMtimes: [1, 11], shellInstalled: true }));
  assert.ok(!installNeeded({ modulesMtime: 10, inputMtimes: [1, 10], shellInstalled: true }));
});

test("an output is stale when missing or older than an input", () => {
  assert.ok(outputStale(5, null));
  assert.ok(outputStale(5, 4));
  assert.ok(!outputStale(5, 5));
});

test("a path belongs to the plugin folder it lies in, if that is a plugin", () => {
  const ids = new Set(["git", "wiki"]);
  assert.equal(pluginOf("plugins/git/views/tab.ts", ids), "git");
  assert.equal(pluginOf("plugins/shared/x.rs", ids), null);
  assert.equal(pluginOf("plugins/git", ids), null);
  assert.equal(pluginOf("crates/x/plugins/git/a", ids), null);
});

test("fingerprints follow a plugin's files and the common inputs, nothing else", () => {
  const ids = ["git", "wiki"];
  /** @type {[string, string][]} */
  const base = [["plugins/git/a.ts", "1"], ["plugins/wiki/b.ts", "2"], ["packages/plugin/src/x.ts", "3"]];
  const a = pluginFingerprints(base, ids);
  const order = pluginFingerprints([...base].reverse(), ids);
  assert.equal(a.get("git"), order.get("git"));
  const gitChanged = pluginFingerprints([["plugins/git/a.ts", "9"], ...base.slice(1)], ids);
  assert.notEqual(gitChanged.get("git"), a.get("git"));
  assert.equal(gitChanged.get("wiki"), a.get("wiki"));
  const commonChanged = pluginFingerprints([...base.slice(0, 2), ["packages/plugin/src/x.ts", "4"]], ids);
  assert.notEqual(commonChanged.get("git"), a.get("git"));
  assert.notEqual(commonChanged.get("wiki"), a.get("wiki"));
  const shell = pluginFingerprints([...base, ["shell/src/app.ts", "5"], ["crates/papote-core/src/lib.rs", "6"]], ids);
  assert.deepEqual([...shell], [...a]);
  // A prefix of a common input's name is not that input.
  assert.deepEqual([...pluginFingerprints([...base, ["packagesX/y", "7"]], ids)], [...a]);
});

test("a set of files has one fingerprint whatever their order, another when one changes", () => {
  /** @type {[string, string][]} */
  const files = [["crates/a/src/lib.rs", "1"], ["Cargo.lock", "2"]];
  assert.equal(fingerprintOf(files), fingerprintOf([...files].reverse()));
  assert.notEqual(fingerprintOf(files), fingerprintOf([["crates/a/src/lib.rs", "1"], ["Cargo.lock", "3"]]));
  assert.notEqual(fingerprintOf(files), fingerprintOf(files.slice(1)));
});

test("the Rust inputs hold every file the workspaces guide is compiled from, the use-case pages included", () => {
  const source = "crates/papote-core/src/housekeeping.rs";
  const text = readFileSync(new URL(`../../${source}`, import.meta.url), "utf8");
  const compiledIn = [...text.matchAll(/include_str!\("([^"]+)"\)/g)].map((m) => posix.join(posix.dirname(source), m[1]));
  assert.ok(compiledIn.includes("docs/use-cases/trip-planning.md"), compiledIn.join(" "));
  for (const file of compiledIn) assert.ok(RUST_INPUTS.some((input) => file.startsWith(`${input}/`)), file);
});

test("a file's hash ignores CRLF against LF, nothing else", () => {
  assert.equal(contentHash(Buffer.from("a\r\nb\r\n")), contentHash(Buffer.from("a\nb\n")));
  assert.notEqual(contentHash(Buffer.from("a\rb")), contentHash(Buffer.from("a\nb")));
  assert.notEqual(contentHash(Buffer.from([0xff, 0x0d, 0x0a])), contentHash(Buffer.from([0xfe, 0x0a])));
});

test("each plugin's dist is kept, copied from the main checkout or built", () => {
  const p = { id: "git", fingerprint: "f", hasDist: false, stamp: undefined, mainFingerprint: "f", mainHasDist: true };
  assert.equal(pluginAction(p).action, "copy");
  assert.equal(pluginAction({ ...p, hasDist: true, stamp: "f" }).action, "keep");
  assert.equal(pluginAction({ ...p, hasDist: true, stamp: "old" }).action, "copy");
  assert.equal(pluginAction({ ...p, mainFingerprint: "g" }).action, "build");
  assert.equal(pluginAction({ ...p, mainHasDist: false }).action, "build");
  assert.equal(pluginAction({ ...p, mainFingerprint: "g", hasDist: true, stamp: "g" }).action, "build");
  // In the main checkout itself: keep what is there, build what is missing.
  assert.equal(pluginAction({ ...p, mainFingerprint: null, hasDist: true }).action, "keep");
  assert.equal(pluginAction({ ...p, mainFingerprint: null, hasDist: false }).action, "build");
});

test("a build lock holds while its process lives, for six hours at most", () => {
  const now = 10 * 60 * 60 * 1000;
  assert.ok(lockHeld({ pid: 1, at: now - 1000 }, { alive: true, now, fileMtime: now }));
  assert.ok(!lockHeld({ pid: 1, at: now - 1000 }, { alive: false, now, fileMtime: now }));
  assert.ok(!lockHeld({ pid: 1, at: now - 7 * 60 * 60 * 1000 }, { alive: true, now, fileMtime: now }));
  // Unreadable: being written for a moment, garbage after a minute.
  assert.ok(lockHeld(null, { alive: false, now, fileMtime: now - 1000 }));
  assert.ok(!lockHeld(null, { alive: false, now, fileMtime: now - 120_000 }));
});

test("durations and log tails read well", () => {
  assert.equal(formatDuration(42_400), "42s");
  assert.equal(formatDuration(65_000), "1m05s");
  assert.deepEqual(tailLines("a\r\n\nb\nc\n  \n", 2), ["b", "c"]);
});
