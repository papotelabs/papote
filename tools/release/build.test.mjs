// Run with `node --test tools/release/build.test.mjs`. The production build's guards that need no
// key and no compile: the clean checkout it builds from (on a throwaway git repository), which
// step's environment holds which secret, and programs found on PATH only.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { ReleaseError } from "../release-common/common.mjs";
import { which } from "../release-common/which.mjs";
import { buildSteps, checkExportRoot, cleanEnv, requireCleanTree, writeBuildRecord } from "./build.mjs";

/** Writes `<dir>/metadata/<n>.root.json` giving every role the key ids `keys`. @param {string} dir @param {number} n @param {string[]} keys */
function writeRoot(dir, n, keys) {
  fs.mkdirSync(path.join(dir, "metadata"), { recursive: true });
  const roles = Object.fromEntries(["root", "targets", "snapshot", "timestamp"].map((r) => [r, { keyids: keys, threshold: 1 }]));
  fs.writeFileSync(path.join(dir, "metadata", `${n}.root.json`), JSON.stringify({ signatures: [], signed: { version: n, roles } }));
}

test("checkExportRoot follows the newest root of a rotated repository", async () => {
  await inTemp((dir) => {
    const repo = path.join(dir, "repo");
    const exported = path.join(dir, "export");
    writeRoot(repo, 1, ["old"]);
    writeRoot(repo, 2, ["new"]);
    writeRoot(exported, 1, ["new"]);
    checkExportRoot(exported, repo); // the export names the rotated keys: accepted
    writeRoot(exported, 1, ["old"]);
    assert.throws(() => checkExportRoot(exported, repo), ReleaseError); // only the old keys: refused
    writeRoot(exported, 2, ["new"]);
    checkExportRoot(exported, repo); // the export's newest root counts
  });
});

/** A fresh temporary folder, removed after `use`. @param {(dir: string) => unknown} use */
async function inTemp(use) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-build-"));
  try {
    return await use(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** Runs git in `dir`, as a person with no global identity. @param {string} dir @param {string[]} args */
function git(dir, args) {
  const r = spawnSync("git", ["-C", dir, "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", ...args], { encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr);
  return r.stdout.trim();
}

const hasGit = spawnSync("git", ["--version"]).status === 0;

test("the build refuses a checkout with a change or an untracked file, and names HEAD when clean", { skip: !hasGit && "needs git" }, () =>
  inTemp((dir) => {
    git(dir, ["init", "-q"]);
    fs.writeFileSync(path.join(dir, ".gitignore"), "dist/\n");
    fs.writeFileSync(path.join(dir, "Cargo.toml"), "[workspace]\n");
    git(dir, ["add", "."]);
    git(dir, ["commit", "-q", "-m", "one"]);
    const head = git(dir, ["rev-parse", "HEAD"]);
    assert.equal(requireCleanTree(dir), head);

    fs.mkdirSync(path.join(dir, "dist"));
    fs.writeFileSync(path.join(dir, "dist", "built.js"), "");
    assert.equal(requireCleanTree(dir), head, "an ignored build output is no change");

    fs.mkdirSync(path.join(dir, "plugins", "x"), { recursive: true });
    fs.writeFileSync(path.join(dir, "plugins", "x", "logo.png"), "");
    assert.throws(() => requireCleanTree(dir), (e) => e instanceof ReleaseError && /untracked/.test(e.message) && /plugins\/x\/logo\.png/.test(e.message));
    fs.rmSync(path.join(dir, "plugins"), { recursive: true });

    fs.appendFileSync(path.join(dir, "Cargo.toml"), "# edited\n");
    assert.throws(() => requireCleanTree(dir), /uncommitted changes.*\n.*Cargo\.toml/);
    git(dir, ["commit", "-q", "-am", "two"]);
    assert.notEqual(requireCleanTree(dir), head, "a new commit is a new HEAD");
  }));

test("no compile step sees a key; the export sees the TUF keys' paths only, the bundling the update key only", () => {
  const env = {
    PATH: "C:\\bin",
    TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "pw",
    TAURI_SIGNING_PRIVATE_KEY: "C:\\k\\u.key",
    PAPOTE_TUF_KEY: "C:\\k\\all.der",
    PAPOTE_TUF_ROOT_KEY: "C:\\k\\root.der",
    papote_tuf_snapshot_key: "C:\\k\\s.der",
    PAPOTE_RELEASE_KEYS: "C:\\k",
    PAPOTE_RELEASE_URL: "https://localhost:8443",
  };
  const tuf = { root: "R", targets: "T", snapshot: "S", timestamp: "TS" };
  const { compile, app, bundle } = buildSteps({ env, root: "C:\\repo\\metadata\\1.root.json", tuf, key: "C:\\k\\u.key", password: "pw" });
  const secret = /^(TAURI_SIGNING_|PAPOTE_TUF_|PAPOTE_RELEASE_KEYS$|PAPOTE_RELEASE_URL$)/i;
  const named = (/** @type {NodeJS.ProcessEnv} */ e) => Object.keys(e).filter((k) => secret.test(k)).sort();

  const exportStep = compile.find((s) => s.args.includes("--require-keys"));
  assert.ok(exportStep, "the export is signed in a step of its own");
  for (const s of [...compile.filter((x) => x !== exportStep), app]) {
    assert.deepEqual(named(s.env), [], `${s.what} has no key in its environment`);
    assert.equal(s.env.PAPOTE_CARGO_LOCKED, "1", `${s.what} is held to the lockfiles`);
    assert.equal(s.env.PATH, "C:\\bin");
  }
  assert.deepEqual(named(exportStep.env), ["PAPOTE_TUF_ROOT_KEY", "PAPOTE_TUF_SNAPSHOT_KEY", "PAPOTE_TUF_TARGETS_KEY", "PAPOTE_TUF_TIMESTAMP_KEY"]);
  assert.deepEqual(named(bundle.env), ["TAURI_SIGNING_PRIVATE_KEY", "TAURI_SIGNING_PRIVATE_KEY_PASSWORD"]);
  assert.equal(bundle.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD, "pw");
  assert.ok(exportStep.args.includes("--skip-build") && exportStep.args.includes("--publish"), "the export builds nothing and runs the papote-publish built before");

  assert.deepEqual([compile[0].command, ...compile[0].args], ["pnpm", "install", "--frozen-lockfile"], "the lockfile first");
  for (const s of compile.filter((x) => x.command === "cargo")) assert.ok(s.args.includes("--locked"), s.what);
  assert.ok(compile.some((s) => s.args.includes("--build-only")), "the plugins are built without keys");
  // The app is compiled without a key, then bundled; neither runs tauri.conf.json's beforeBuildCommand.
  assert.deepEqual(app.args.slice(1, 3), ["build", "--no-bundle"]);
  assert.deepEqual(app.args.slice(-2), ["--", "--locked"]);
  assert.equal(bundle.args[1], "bundle");
  for (const s of [app, bundle]) {
    const config = s.args[s.args.indexOf("--config") + 1];
    assert.deepEqual(JSON.parse(config), { build: { beforeBuildCommand: null } });
  }
});

test("cleanEnv drops every key variable, whatever its case, and keeps the rest", () => {
  const out = cleanEnv({ Path: "x", TAURI_SIGNING_PRIVATE_KEY_PATH: "k", Papote_Tuf_Key: "k", PAPOTE_UPDATE_PUBKEY: "p", PAPOTE_BUNDLE_REQUIRE_KEYS: "1", RUSTUP_TOOLCHAIN: "1.88.0", HOME: "h" });
  assert.deepEqual(out, { Path: "x", HOME: "h" });
});

test("a program is found in PATH's absolute folders only, never in the working folder", () =>
  inTemp((dir) => {
    const bin = path.join(dir, "bin");
    const here = path.join(dir, "checkout");
    for (const d of [bin, here]) fs.mkdirSync(d);
    const win = process.platform === "win32";
    const name = win ? "tool.CMD" : "tool";
    for (const d of [bin, here]) fs.writeFileSync(path.join(d, name), "", { mode: 0o755 });
    const sep = win ? ";" : ":";
    const env = { PATH: [".", "checkout", "", bin].join(sep), PATHEXT: ".EXE;.CMD" };
    const cwd = process.cwd();
    process.chdir(dir);
    try {
      assert.equal(which("tool", env), path.join(bin, name), "the relative entries are skipped");
      assert.equal(which("absent", env), undefined);
      assert.equal(which("tool", { PATH: "checkout" }), undefined);
    } finally {
      process.chdir(cwd);
    }
  }));

test("the build record names the commit and the hash of each file shipped", () =>
  inTemp((dir) => {
    const installer = path.join(dir, "Papote_0.1.0_x64-setup.exe");
    fs.writeFileSync(installer, "exe");
    fs.writeFileSync(`${installer}.sig`, "sig");
    const packages = path.join(dir, "plugins");
    fs.mkdirSync(packages);
    fs.writeFileSync(path.join(packages, "files-0.1.0.zip"), "zip");
    const file = writeBuildRecord(dir, { version: "0.1.0", commit: "a".repeat(40), installer, packages });
    const record = JSON.parse(fs.readFileSync(file, "utf8"));
    assert.equal(path.basename(file), "build-0.1.0.json");
    assert.equal(record.commit, "a".repeat(40));
    assert.deepEqual(Object.keys(record.installer), ["Papote_0.1.0_x64-setup.exe", "Papote_0.1.0_x64-setup.exe.sig"]);
    assert.match(record.plugins["files-0.1.0.zip"], /^[0-9a-f]{64}$/);
  }));
