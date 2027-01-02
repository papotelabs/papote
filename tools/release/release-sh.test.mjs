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

const skip = bash ? false : "no Git Bash (Windows) or /bin/bash found";

/**
 * A made-up checkout of Papote `version`, pushed to `branch` of a bare origin, with the stub node on
 * PATH. The stub writes one line per call: its arguments, then which secret its environment holds.
 * At `build` it also reads all that is left of the input, so a question asked later gets no answer.
 * @param {string} version @param {string} branch
 * @param {(o: { tmp: string, run: (args: string[], input: string, extra?: NodeJS.ProcessEnv) => { status: number | null, out: string, calls: string[] } }) => void} use
 */
function inCheckout(version, branch, use) {
  const tmp = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "papote-release-sh-")));
  try {
    const repo = path.join(tmp, "repo");
    const origin = path.join(tmp, "origin.git");
    const bin = path.join(tmp, "bin");
    const log = path.join(tmp, "node-args.log");
    fs.mkdirSync(path.join(repo, "tools", "release"), { recursive: true });
    fs.copyFileSync(path.join(HERE, "release.sh"), path.join(repo, "tools", "release", "release.sh"));
    fs.writeFileSync(path.join(repo, "Cargo.toml"), `[workspace]\nmembers = []\n\n[workspace.package]\nversion = "${version}"\n`);
    git(tmp, ["init", "-q", "--bare", "-b", branch, origin]);
    git(tmp, ["init", "-q", "-b", branch, repo]);
    git(repo, ["add", "-A"]);
    git(repo, ["commit", "-q", "-m", `Release ${version}`]);
    git(repo, ["remote", "add", "origin", fwd(origin)]);
    git(repo, ["push", "-q", "origin", branch]);

    fs.mkdirSync(bin);
    fs.writeFileSync(path.join(bin, "node"), `#!/bin/sh
line="$*"
[ -z "$PAPOTE_GITHUB_TOKEN" ] || line="$line +token"
[ -z "$TAURI_SIGNING_PRIVATE_KEY_PASSWORD" ] || line="$line +password"
[ -z "$CARGO_REGISTRY_TOKEN" ] || line="$line +crates"
printf '%s\\n' "$line" >> "$NODE_ARGS_LOG"
case "$2" in
  build) cat > /dev/null ;;
  github-token) exit $TOKEN_CHECK_EXIT ;;
esac
`, { mode: 0o755 });
    fs.writeFileSync(path.join(bin, "cargo"), "#!/bin/sh\nexit 1\n", { mode: 0o755 });
    // Off Windows, the script's winpath calls cygpath on /paths: a stub that leaves them as they are.
    if (!WIN) fs.writeFileSync(path.join(bin, "cygpath"), '#!/bin/sh\nfor a; do last=$a; done\nprintf \'%s\' "$last"\n', { mode: 0o755 });

    /** @type {NodeJS.ProcessEnv} */
    const env = {};
    for (const [k, v] of Object.entries(process.env)) {
      if (!/^(path|papote_.*|github_token|tauri_.*|cargo_registry_token|rustup_toolchain)$/i.test(k)) env[k] = v;
    }
    env.PATH = [bin, ...withoutNode(process.env.PATH ?? process.env.Path ?? "")].join(path.delimiter);
    Object.assign(env, {
      NODE_ARGS_LOG: fwd(log),
      PAPOTE_RELEASE_DIR: fwd(path.join(tmp, "release")),
      PAPOTE_RELEASE_KEYS: fwd(path.join(tmp, "keys")),
      PAPOTE_RELEASE_PAGES: fwd(path.join(tmp, "pages")),
      LOCALAPPDATA: fwd(path.join(tmp, "local")),
    });
    use({
      tmp,
      run(args, input, extra = {}) {
        const r = spawnSync(/** @type {string} */ (bash), [fwd(path.join(repo, "tools", "release", "release.sh")), ...args], {
          cwd: repo, env: { ...env, ...extra }, input, encoding: "utf8", timeout: 60_000,
        });
        const calls = fs.existsSync(log) ? fs.readFileSync(log, "utf8").split("\n").filter((l) => l !== "") : [];
        return { status: r.status, out: `${r.stdout}\n${r.stderr}`, calls: calls.map((c) => c.replace("tools/release/release.mjs ", "")) };
      },
    });
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

/** What a whole release needs beside the checkout: the notes, the keys' files and the Pages clone. @param {string} tmp @param {string} version */
function releaseFolders(tmp, version) {
  fs.mkdirSync(path.join(tmp, "release"));
  fs.writeFileSync(path.join(tmp, "release", `notes-${version}.md`), "What this version changes.\n");
  fs.mkdirSync(path.join(tmp, "keys"));
  for (const f of ["papote-update.key", "papote-update.key.pub", "tuf-root.der", "tuf-targets.der", "tuf-snapshot.der", "tuf-timestamp.der"]) {
    fs.writeFileSync(path.join(tmp, "keys", f), "");
  }
  const origin = path.join(tmp, "pages.git");
  const pages = path.join(tmp, "pages");
  git(tmp, ["init", "-q", "--bare", "-b", "main", origin]);
  git(tmp, ["init", "-q", "-b", "main", pages]);
  git(pages, ["commit", "-q", "--allow-empty", "-m", "First"]);
  git(pages, ["remote", "add", "origin", fwd(origin)]);
  git(pages, ["push", "-q", "-u", "origin", "main"]);
  return { origin };
}

test("release.sh --only github passes Cargo.toml's version to github (a stable patch below a published beta)", { skip }, () =>
  inCheckout("0.1.19", "main", ({ tmp, run }) => {
    // Stable's own y, Go on y, a dummy token.
    const r = run(["--only", "github"], "y\ny\nnot-a-token\n");
    assert.equal(r.status, 0, r.out);
    assert.deepEqual(r.calls, ["github-token +token", "github --version 0.1.19 --channel stable +token"]);
    for (const d of ["release", "keys", "pages", "local"]) assert.ok(!fs.existsSync(path.join(tmp, d)), `${d} is never made`);
  }));

test("release.sh asks everything before the build, and gives each secret to its own step only", { skip }, () =>
  inCheckout("0.2.0-beta.1", "dev", ({ tmp, run }) => {
    const { origin } = releaseFolders(tmp, "0.2.0-beta.1");
    // Go on y, a dummy GitHub token, a dummy crates.io token, a dummy password; the build swallows anything left.
    const r = run([], "y\nnot-a-token\nnot-a-crates-token\nnot-a-password\n");
    assert.equal(r.status, 0, r.out);
    assert.deepEqual(r.calls.map((c) => c.replace(/--notes-file \S+/, "--notes-file N")), [
      "github-token +token",
      "build +password",
      "publish --channel beta --notes-file N +crates",
      "github --version 0.2.0-beta.1 --channel beta +token",
      "pages",
      "status --remote",
      "verify --channel beta",
    ]);
    assert.match(r.out, /What this version changes\./, "the notes are shown before the go-ahead");
    assert.ok(!["not-a-token", "not-a-crates-token", "not-a-password"].some((s) => r.out.includes(s)), "no secret is printed");
    assert.equal(git(origin, ["branch", "--list", "release-login-check"]).trim(), "", "the trial push sends nothing");
  }));

test("release.sh takes the crates.io token from CARGO_REGISTRY_TOKEN, for publish alone", { skip }, () =>
  inCheckout("0.2.0-beta.1", "dev", ({ tmp, run }) => {
    releaseFolders(tmp, "0.2.0-beta.1");
    // Go on y, a dummy GitHub token; no build, so no password, and no crates.io question.
    const r = run(["--from", "publish"], "y\nnot-a-token\n", { CARGO_REGISTRY_TOKEN: "from-the-shell" });
    assert.equal(r.status, 0, r.out);
    assert.deepEqual(r.calls.slice(0, 3).map((c) => c.replace(/--notes-file \S+/, "--notes-file N")), [
      "github-token +token",
      "publish --channel beta --notes-file N +crates",
      "github --version 0.2.0-beta.1 --channel beta +token",
    ]);
    assert.ok(!r.calls.slice(3).some((c) => c.includes("+crates")), "no later step has the token");
    assert.ok(!r.out.includes("from-the-shell"), "the token is not printed");
  }));

test("release.sh asks no crates.io token with PAPOTE_SKIP_CRATES", { skip }, () =>
  inCheckout("0.2.0-beta.1", "dev", ({ tmp, run }) => {
    releaseFolders(tmp, "0.2.0-beta.1");
    const r = run(["--only", "publish"], "y\n", { PAPOTE_SKIP_CRATES: "1" });
    assert.equal(r.status, 0, r.out);
    assert.deepEqual(r.calls.map((c) => c.replace(/--notes-file \S+/, "--notes-file N")), ["publish --channel beta --notes-file N"]);
    assert.doesNotMatch(r.out, /crates\.io token/);
  }));

test("release.sh starts nothing when the GitHub token is refused", { skip }, () =>
  inCheckout("0.2.0-beta.1", "dev", ({ tmp, run }) => {
    releaseFolders(tmp, "0.2.0-beta.1");
    const r = run([], "y\nnot-a-token\nnot-a-crates-token\nnot-a-password\n", { TOKEN_CHECK_EXIT: "1" });
    assert.equal(r.status, 1, r.out);
    assert.deepEqual(r.calls, ["github-token +token"]);
    assert.match(r.out, /the GitHub token does not work: nothing was started/);
  }));
