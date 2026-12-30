// Run with `node --test tools/release/release-sh.test.mjs`. release.sh itself, run with bash in a
// made-up repository whose `node` is a stub that records its arguments and does nothing: the real
// node is not on the script's PATH, so nothing reaches a release folder, Pages or GitHub.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const WIN = process.platform === "win32";

/**
 * The bash to run the script with: Git's own on Windows (from git's location, never System32's
 * WSL bash), else the system's. undefined when there is none.
 */
function findBash() {
  if (!WIN) return ["/bin/bash", "/usr/bin/bash"].find((b) => fs.existsSync(b));
  const r = spawnSync("git", ["--exec-path"], { encoding: "utf8" });
  if (r.status !== 0) return undefined;
  // <Git>/mingw64/libexec/git-core (or clangarm64, mingw32): Git's root is three folders up.
  const root = path.resolve(r.stdout.trim(), "..", "..", "..");
  return [path.join(root, "bin", "bash.exe"), path.join(root, "usr", "bin", "bash.exe")].find((b) => fs.existsSync(b));
}

/** A path with forward slashes (C:/...), which both Git Bash and Node read. @param {string} p */
const fwd = (p) => p.replace(/\\/g, "/");

/** Runs git in `cwd` with a throwaway identity, failing the test on an error. @param {string} cwd @param {string[]} args */
function git(cwd, args) {
  const r = spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false", ...args], { cwd, encoding: "utf8" });
  assert.equal(r.status, 0, `git ${args.join(" ")}: ${r.stderr}`);
  return r.stdout;
}

/** The PATH folders holding no node: the real one can never be reached. @param {string} p */
function withoutNode(p) {
  const names = WIN ? ["node.exe", "node.cmd", "node.bat", "node"] : ["node"];
  return p.split(path.delimiter).filter((d) => d !== "" && !names.some((n) => fs.existsSync(path.join(d, n))));
}

const bash = findBash();

test("release.sh --only github passes Cargo.toml's version to both github calls (a stable patch below a published beta)", { skip: bash ? false : "no Git Bash (Windows) or /bin/bash found" }, () => {
  const tmp = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "papote-release-sh-")));
  try {
    const repo = path.join(tmp, "repo");
    const origin = path.join(tmp, "origin.git");
    const bin = path.join(tmp, "bin");
    const log = path.join(tmp, "node-args.log");
    fs.mkdirSync(path.join(repo, "tools", "release"), { recursive: true });
    fs.copyFileSync(path.join(HERE, "release.sh"), path.join(repo, "tools", "release", "release.sh"));
    fs.writeFileSync(path.join(repo, "Cargo.toml"), '[workspace]\nmembers = []\n\n[workspace.package]\nversion = "0.1.19"\n');
    git(tmp, ["init", "-q", "--bare", "-b", "main", origin]);
    git(tmp, ["init", "-q", "-b", "main", repo]);
    git(repo, ["add", "-A"]);
    git(repo, ["commit", "-q", "-m", "Release 0.1.19"]);
    git(repo, ["remote", "add", "origin", fwd(origin)]);
    git(repo, ["push", "-q", "origin", "main"]);

    // The stub node: records its arguments, one call per line, and does nothing else.
    fs.mkdirSync(bin);
    fs.writeFileSync(path.join(bin, "node"), '#!/bin/sh\nprintf \'%s\\n\' "$*" >> "$NODE_ARGS_LOG"\n', { mode: 0o755 });
    // Off Windows, the script's winpath calls cygpath on /paths: a stub that leaves them as they are.
    if (!WIN) fs.writeFileSync(path.join(bin, "cygpath"), '#!/bin/sh\nfor a; do last=$a; done\nprintf \'%s\' "$last"\n', { mode: 0o755 });

    /** @type {NodeJS.ProcessEnv} */
    const env = {};
    for (const [k, v] of Object.entries(process.env)) {
      if (!/^(path|papote_.*|github_token|tauri_.*|rustup_toolchain)$/i.test(k)) env[k] = v;
    }
    const pathDirs = withoutNode(process.env.PATH ?? process.env.Path ?? "");
    env.PATH = [bin, ...pathDirs].join(path.delimiter);
    const local = path.join(tmp, "local");
    Object.assign(env, {
      NODE_ARGS_LOG: fwd(log),
      PAPOTE_RELEASE_DIR: fwd(path.join(tmp, "release")),
      PAPOTE_RELEASE_KEYS: fwd(path.join(tmp, "keys")),
      PAPOTE_RELEASE_PAGES: fwd(path.join(tmp, "pages")),
      LOCALAPPDATA: fwd(local),
    });

    // Stable's own y, Go on y, a dummy token, Publish it y.
    const r = spawnSync(/** @type {string} */ (bash), [fwd(path.join(repo, "tools", "release", "release.sh")), "--only", "github"], {
      cwd: repo, env, input: "y\ny\nnot-a-token\ny\n", encoding: "utf8", timeout: 60_000,
    });
    assert.equal(r.status, 0, `release.sh exited ${r.status}\n${r.stdout}\n${r.stderr}`);
    const calls = fs.readFileSync(log, "utf8").split("\n").filter((l) => l !== "");
    assert.deepEqual(calls, [
      "tools/release/release.mjs github --version 0.1.19 --channel stable --draft",
      "tools/release/release.mjs github --version 0.1.19 --channel stable",
    ]);
    for (const d of ["release", "keys", "pages", "local"]) assert.ok(!fs.existsSync(path.join(tmp, d)), `${d} is never made`);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});
