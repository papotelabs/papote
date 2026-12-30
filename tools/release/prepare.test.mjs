// Run with `node --test tools/release/prepare.test.mjs`. The release's preparation on a throwaway
// git repository shaped like Papote's (two plugins, a test plugin's lockfile), with cargo played by
// a function: the text edits, the lockfiles' folders, the changed plugins, the two commits.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { ReleaseError } from "../release-common/common.mjs";
import { bumpPatch, pluginsBullet, releaseSection, setCargoVersion, setJsonVersion, setRebuiltNotes } from "./changelog.mjs";
import { branchWarning, changedSince, checkLock, commit, dirtyRefusal, lastBuildCommit, lastStableVersion, nextSteps, plan, prepare, sinceVersion } from "./prepare.mjs";

/** A fresh temporary folder, removed after `use`. @param {(dir: string) => unknown} use */
async function inTemp(use) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-prepare-"));
  try {
    return await use(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** Runs git in `dir`, as a person with no global identity. @param {string} dir @param {string[]} args */
function git(dir, args) {
  const r = spawnSync("git", ["-C", dir, "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false", ...args], { encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr);
  return r.stdout.trim();
}

const hasGit = spawnSync("git", ["--version"]).status === 0;
/** No plugin version used elsewhere (versions.test.mjs covers the others). */
const NONE = new Map();

/** @param {string} root @param {Record<string, string>} files */
function write(root, files) {
  for (const [rel, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(root, rel)), { recursive: true });
    fs.writeFileSync(path.join(root, rel), text);
  }
}

/** @param {string} root @param {string} rel */
const read = (root, rel) => fs.readFileSync(path.join(root, rel), "utf8");

/** A Cargo.lock naming `pkgs` (name → version), as cargo writes path packages. @param {Record<string, string>} pkgs */
const lock = (pkgs) => `version = 4\n${Object.entries(pkgs).map(([n, v]) => `\n[[package]]\nname = "${n}"\nversion = "${v}"\n`).join("")}`;

const CHANGELOG = [
  "# Changelog",
  "",
  "## [Unreleased]",
  "",
  "### Added",
  "",
  "- A feature.",
  "",
  "### Fixed",
  "",
  "- A fix.",
  "",
  "## [0.1.12] - 2026-12-13",
  "",
  "- Old.",
  "",
].join("\r\n");

/** Papote's shape at 0.1.12, committed. @param {string} root */
function fixture(root) {
  git(root, ["init", "-q", "-b", "main"]);
  // prepare.mjs's own git calls take the repository's config: an identity, no line-end conversion.
  for (const [k, v] of [["user.name", "t"], ["user.email", "t@example.invalid"], ["commit.gpgsign", "false"], ["core.autocrlf", "false"]]) git(root, ["config", k, v]);
  write(root, {
    "Cargo.toml": '[workspace]\nmembers = ["crates/*"]\n\n[workspace.package]\nversion = "0.1.12"\nedition = "2024"\n',
    "Cargo.lock": lock({ "papote-plugin-sdk": "0.1.12" }),
    "CHANGELOG.md": CHANGELOG,
    "plugins/alpha/plugin.json": JSON.stringify({ id: "alpha", name: "Alpha", version: "0.2.9", api: 1, releaseNotes: "Rebuilt for Papote 0.1.12.", requires: [{ id: "x", version: "0.2.9" }] }, null, 2) + "\n",
    "plugins/alpha/package.json": JSON.stringify({ name: "papote-plugin-alpha", version: "0.2.9", dependencies: { y: "0.2.9" } }, null, 2) + "\n",
    "plugins/alpha/backend/Cargo.toml": '# a comment [with brackets]\n[package]\nname = "papote-plugin-alpha-x"\nversion = "0.2.9"\n\n[dependencies]\nfoo = { version = "0.2.9" }\n',
    "plugins/alpha/backend/Cargo.lock": lock({ "papote-plugin-alpha-x": "0.2.9", "papote-plugin-sdk": "0.1.12" }),
    "plugins/alpha/CHANGELOG.md": "# Changelog\n\n## [Unreleased]\n\n## [0.2.9] - 2026-12-13\n\n### Changed\n\n- Rebuilt for Papote 0.1.12.\n",
    "plugins/beta/plugin.json": JSON.stringify({ id: "beta", name: "Beta", version: "1.0.0", releaseNotes: "Its own notes." }, null, 2) + "\n",
    "plugins/beta/package.json": JSON.stringify({ name: "papote-plugin-beta", version: "1.0.0" }, null, 2) + "\n",
    "plugins/beta/CHANGELOG.md": "# Changelog\n\n## [Unreleased]\n\n### Fixed\n\n- Beta's fix.\n\n## [1.0.0] - 2026-12-13\n",
    "plugins/demo/backend/Cargo.lock": lock({ "papote-plugin-sdk": "0.1.12" }),
  });
  git(root, ["add", "-A"]);
  git(root, ["commit", "-q", "-m", "Bump plugins for Papote 0.1.12"]);
  return git(root, ["rev-parse", "HEAD"]);
}

/** Plays `cargo update -w --offline`: each Cargo.lock takes the versions now in the Cargo.tomls. @param {string} root @param {string[]} calls */
function fakeCargo(root, calls) {
  return (/** @type {string} */ dir) => {
    calls.push(path.relative(root, dir).replace(/\\/g, "/") || ".");
    const sdk = /\[workspace\.package\][\s\S]*?version = "([^"]+)"/.exec(read(root, "Cargo.toml"))?.[1] ?? "";
    const file = path.join(dir, "Cargo.lock");
    let text = fs.readFileSync(file, "utf8").replace(/(name = "papote-plugin-sdk"\nversion = ")[^"]+/, `$1${sdk}`);
    const toml = path.join(dir, "Cargo.toml");
    if (fs.existsSync(toml)) {
      const m = /\[package\]\nname = "([^"]+)"\nversion = "([^"]+)"/.exec(fs.readFileSync(toml, "utf8"));
      if (m) text = text.replace(new RegExp(`(name = "${m[1]}"\\nversion = ")[^"]+`), `$1${m[2]}`);
    }
    fs.writeFileSync(file, text);
  };
}

test("bumpPatch raises the patch only", () => {
  assert.equal(bumpPatch("0.1.9"), "0.1.10");
  assert.equal(bumpPatch("1.0.10"), "1.0.11");
  assert.throws(() => bumpPatch("1.0"), ReleaseError);
});

test("setJsonVersion changes the top-level version only, and refuses another one", () => {
  const text = '{\n  "deps": {\n    "version": "1.0.0"\n  },\n  "version": "1.0.0"\n}\n';
  assert.throws(() => setJsonVersion(text, "1.0.0", "1.0.1", "p.json"), /not the top-level/);
  const ok = '{\n  "version": "1.0.0",\n  "deps": { "version": "1.0.0" }\n}\n';
  assert.equal(setJsonVersion(ok, "1.0.0", "1.0.1", "p.json"), '{\n  "version": "1.0.1",\n  "deps": { "version": "1.0.0" }\n}\n');
  assert.throws(() => setJsonVersion(ok, "0.9.0", "1.0.1", "p.json"), /version is 1\.0\.0, not 0\.9\.0/);
});

test("setCargoVersion changes [package] only", () => {
  const text = '[package]\nname = "a"\nversion = "0.1.0"\n\n[dependencies]\nb = { version = "0.1.0" }\n';
  assert.equal(setCargoVersion(text, "0.1.0", "0.1.1", "C"), text.replace('version = "0.1.0"\n\n', 'version = "0.1.1"\n\n'));
  assert.throws(() => setCargoVersion(text, "0.2.0", "0.2.1", "C"), /is not "0.2.0"/);
  assert.throws(() => setCargoVersion("[workspace]\n", "0.1.0", "0.1.1", "C"), /no \[package\]/);
});

test("setRebuiltNotes updates a rebuild note only", () => {
  const rebuilt = JSON.stringify({ releaseNotes: "Rebuilt for Papote 0.1.12." });
  assert.deepEqual(setRebuiltNotes(rebuilt, "0.1.13"), { text: JSON.stringify({ releaseNotes: "Rebuilt for Papote 0.1.13." }), changed: true });
  const own = JSON.stringify({ releaseNotes: "Rebuilt for Papote 0.1.12. And a fix." });
  assert.deepEqual(setRebuiltNotes(own, "0.1.13"), { text: own, changed: false });
  assert.equal(setRebuiltNotes("{}", "0.1.13").changed, false);
});

test("releaseSection moves [Unreleased] under the version, Changed in Keep a Changelog's order, keeping CRLF", () => {
  const { text, hadEntries } = releaseSection(CHANGELOG, "0.1.13", "2026-12-20", "Plugins rebuilt.", "CHANGELOG.md");
  assert.equal(hadEntries, true);
  assert.equal(
    text,
    [
      "# Changelog",
      "",
      "## [Unreleased]",
      "",
      "## [0.1.13] - 2026-12-20",
      "",
      "### Added",
      "",
      "- A feature.",
      "",
      "### Changed",
      "",
      "- Plugins rebuilt.",
      "",
      "### Fixed",
      "",
      "- A fix.",
      "",
      "## [0.1.12] - 2026-12-13",
      "",
      "- Old.",
      "",
    ].join("\r\n"),
  );
  assert.throws(() => releaseSection(text, "0.1.13", "2026-12-20", "x", "C"), /already has a 0\.1\.13 section/);
  assert.throws(() => releaseSection("# Changelog\n", "0.1.13", "2026-12-20", "x", "C"), /no "## \[Unreleased\]"/);
});

test("releaseSection appends to an existing Changed, and makes one when [Unreleased] is empty", () => {
  const withChanged = "## [Unreleased]\n\n### Changed\n\n- Mine.\n\n";
  assert.equal(releaseSection(withChanged, "1.0.1", "2026-01-02", "Rebuilt.", "C").text, "## [Unreleased]\n\n## [1.0.1] - 2026-01-02\n\n### Changed\n\n- Mine.\n- Rebuilt.\n");
  const empty = releaseSection("## [Unreleased]\n\n## [1.0.0] - 2026-01-01\n", "1.0.1", "2026-01-02", "Rebuilt.", "C");
  assert.equal(empty.hadEntries, false);
  assert.equal(empty.text, "## [Unreleased]\n\n## [1.0.1] - 2026-01-02\n\n### Changed\n\n- Rebuilt.\n\n## [1.0.0] - 2026-01-01\n");
});

test("pluginsBullet lists the plugins by name", () => {
  assert.equal(
    pluginsBullet("0.1.13", [{ name: "Wiki", version: "0.3.11" }, { name: "Browser", version: "0.1.11" }, { name: "TypeScript", version: "0.0.12" }]),
    "The 3 bundled plugins are rebuilt for Papote 0.1.13: Browser 0.1.11, TypeScript 0.0.12 and Wiki 0.3.11.",
  );
});

test("checkLock finds a path package at its version", () => {
  const text = lock({ "papote-plugin-sdk": "0.1.13" }).replace(/\n/g, "\r\n");
  checkLock(text, "papote-plugin-sdk", "0.1.13", "L");
  assert.throws(() => checkLock(text, "papote-plugin-sdk", "0.1.1", "L"), /does not name papote-plugin-sdk 0\.1\.1/);
});

test("checkLock matches names and versions literally, on LF and CRLF locks", () => {
  const entry = (name, version) => `[[package]]\nname = "${name}"\nversion = "${version}"\n`;
  const ok = entry("papote-plugin-sdk", "1.2.3");
  checkLock(ok, "papote-plugin-sdk", "1.2.3", "L");
  assert.throws(() => checkLock(ok, "papote-plugin-sdk", "1.2.4", "L"), /does not name papote-plugin-sdk 1\.2\.4/);
  assert.throws(() => checkLock(ok, "papote-plugin-sdk", "1x2x3", "L"), /does not name/);
  assert.throws(() => checkLock(entry("papote-plugin-sdk", "1x2x3"), "papote-plugin-sdk", "1.2.3", "L"), /does not name/);
  checkLock(entry("a+b(c)", "1.0.0"), "a+b(c)", "1.0.0", "L");
  assert.throws(() => checkLock(entry("aab", "1.0.0"), "a+b", "1.0.0", "L"), /does not name/);
  assert.throws(() => checkLock(entry("abc", "1.0.0"), ".*", "1.0.0", "L"), /does not name/);
  checkLock(ok.replace(/\n/g, "\r\n"), "papote-plugin-sdk", "1.2.3", "L");
});

test("lastBuildCommit reads the build record, or gives undefined", () =>
  inTemp((dir) => {
    assert.equal(lastBuildCommit(dir, "0.1.12"), undefined);
    fs.writeFileSync(path.join(dir, "build-0.1.12.json"), JSON.stringify({ commit: "a".repeat(40) }));
    assert.equal(lastBuildCommit(dir, "0.1.12"), "a".repeat(40));
  }));

test("prepare bumps Papote and its plugins, runs cargo everywhere, and lists the changed plugins", { skip: !hasGit && "needs git" }, () =>
  inTemp((root) => {
    const built = fixture(root);
    write(root, { "plugins/beta/view.ts": "export {};\n" });
    git(root, ["add", "-A"]);
    git(root, ["commit", "-q", "-m", "Beta changes"]);
    const ids = ["alpha", "beta"];
    assert.throws(() => plan(root, "0.1.12", "2026-12-20", ids, NONE), /not above the current version 0\.1\.12/);
    assert.throws(() => plan(root, "0.2", "2026-12-20", ids, NONE), /not x\.y\.z/);

    /** @type {string[]} */
    const lines = [];
    /** @type {string[]} */
    const calls = [];
    const dry = prepare({ root, version: "0.1.13", date: "2026-12-20", ids, used: NONE, since: built, dryRun: true, cargo: fakeCargo(root, calls), log: (l) => lines.push(l) });
    assert.equal(git(root, ["status", "--porcelain"]), "", "a dry run writes nothing");
    assert.deepEqual(calls, []);
    assert.deepEqual(dry.lockDirs, ["plugins/alpha/backend", "plugins/demo/backend"]);
    assert.ok(lines.some((l) => l.includes("Alpha 0.2.10 and Beta 1.0.1")), lines.join("\n"));

    fs.writeFileSync(path.join(root, "stray.txt"), "x");
    assert.throws(() => prepare({ root, version: "0.1.13", date: "2026-12-20", ids, used: NONE, cargo: fakeCargo(root, calls), log: () => {} }), /uncommitted changes or untracked files \(stray\.txt\)/);
    fs.rmSync(path.join(root, "stray.txt"));

    lines.length = 0;
    const done = prepare({ root, version: "0.1.13", date: "2026-12-20", ids, used: NONE, since: built, cargo: fakeCargo(root, calls), log: (l) => lines.push(l) });
    assert.deepEqual(calls, [".", "plugins/alpha/backend", "plugins/demo/backend"]);
    assert.match(read(root, "Cargo.toml"), /\[workspace\.package\]\nversion = "0\.1\.13"/);
    assert.match(read(root, "Cargo.lock"), /papote-plugin-sdk"\nversion = "0\.1\.13"/);
    const alpha = JSON.parse(read(root, "plugins/alpha/plugin.json"));
    assert.equal(alpha.version, "0.2.10");
    assert.equal(alpha.releaseNotes, "Rebuilt for Papote 0.1.13.");
    assert.equal(alpha.requires[0].version, "0.2.9", "only the top-level version moves");
    assert.equal(JSON.parse(read(root, "plugins/alpha/package.json")).dependencies.y, "0.2.9");
    assert.match(read(root, "plugins/alpha/backend/Cargo.toml"), /\[package\]\nname = "papote-plugin-alpha-x"\nversion = "0\.2\.10"\n\n\[dependencies\]\nfoo = \{ version = "0\.2\.9" \}/);
    assert.match(read(root, "plugins/alpha/backend/Cargo.lock"), /papote-plugin-alpha-x"\nversion = "0\.2\.10"/);
    assert.match(read(root, "plugins/demo/backend/Cargo.lock"), /papote-plugin-sdk"\nversion = "0\.1\.13"/);
    assert.match(read(root, "plugins/alpha/CHANGELOG.md"), /## \[Unreleased\]\n\n## \[0\.2\.10\] - 2026-12-20\n\n### Changed\n\n- Rebuilt for Papote 0\.1\.13\.\n\n## \[0\.2\.9\]/);
    const beta = JSON.parse(read(root, "plugins/beta/plugin.json"));
    assert.deepEqual([beta.version, beta.releaseNotes], ["1.0.1", "Its own notes."]);
    assert.match(read(root, "plugins/beta/CHANGELOG.md"), /## \[1\.0\.1\] - 2026-12-20\n\n### Changed\n\n- Rebuilt for Papote 0\.1\.13\.\n\n### Fixed\n\n- Beta's fix\.\n\n## \[1\.0\.0\]/);
    assert.match(read(root, "CHANGELOG.md"), /## \[0\.1\.13\] - 2026-12-20\r\n\r\n### Added\r\n\r\n- A feature\.\r\n\r\n### Changed\r\n\r\n- The 2 bundled plugins are rebuilt for Papote 0\.1\.13: Alpha 0\.2\.10 and Beta 1\.0\.1\.\r\n/);
    assert.deepEqual(done.changed?.plugins, [{ id: "beta", files: ["plugins/beta/view.ts"] }]);
    assert.ok(lines.some((l) => l.includes("plugins/beta/CHANGELOG.md, ## [1.0.1]: real entries")), lines.join("\n"));
  }));

test("changedSince also reports the shared plugin code", { skip: !hasGit && "needs git" }, () =>
  inTemp((root) => {
    const built = fixture(root);
    write(root, { "crates/papote-plugin-sdk/src/lib.rs": "\n", "plugins/alpha/x.ts": "\n" });
    git(root, ["add", "-A"]);
    git(root, ["commit", "-q", "-m", "c"]);
    assert.deepEqual(changedSince(root, built, ["alpha", "beta"]), {
      plugins: [{ id: "alpha", files: ["plugins/alpha/x.ts"] }],
      shared: ["crates/papote-plugin-sdk/src/lib.rs"],
    });
  }));

test("commit makes the release commit, then the plugins' one, and refuses stray changes", { skip: !hasGit && "needs git" }, () =>
  inTemp((root) => {
    fixture(root);
    assert.throws(() => commit(root), /nothing prepared/);
    prepare({ root, version: "0.1.13", date: "2026-12-20", ids: ["alpha", "beta"], used: NONE, cargo: fakeCargo(root, []), log: () => {} });
    write(root, { "shell/x.ts": "\n" });
    assert.throws(() => commit(root), /changes outside the release's files: shell\/x\.ts/);
    fs.rmSync(path.join(root, "shell"), { recursive: true });
    commit(root);
    assert.equal(git(root, ["log", "--format=%s", "-3"]), "Bump plugins for Papote 0.1.13\nRelease 0.1.13\nBump plugins for Papote 0.1.12");
    assert.equal(git(root, ["show", "--name-only", "--format=", "HEAD~1"]).split("\n").sort().join(" "), "CHANGELOG.md Cargo.lock Cargo.toml");
    assert.match(git(root, ["show", "--name-only", "--format=", "HEAD"]), /^plugins\//);
    assert.equal(git(root, ["log", "-1", "--format=%B"]).trim(), "Bump plugins for Papote 0.1.13", "no other line in the message");
    assert.equal(git(root, ["status", "--porcelain"]), "");
  }));

test("a beta version is accepted above the current one, and 0.2.0-beta.1 is below 0.2.0", { skip: !hasGit && "needs git" }, () =>
  inTemp((root) => {
    fixture(root);
    const ids = ["alpha", "beta"];
    const p = plan(root, "0.2.0-beta.1", "2026-12-20", ids, NONE);
    assert.equal(p.version, "0.2.0-beta.1");
    assert.match(String(p.files.get("Cargo.toml")), /\[workspace\.package\]\nversion = "0\.2\.0-beta\.1"/);
    assert.equal(p.files.get("plugins/alpha/plugin.json") !== undefined && JSON.parse(String(p.files.get("plugins/alpha/plugin.json"))).releaseNotes, "Rebuilt for Papote 0.2.0-beta.1.");
    assert.throws(() => plan(root, "0.1.11-beta.1", "2026-12-20", ids, NONE), /not above the current version 0\.1\.12/);
    assert.throws(() => plan(root, "0.2.0-rc.1", "2026-12-20", ids, NONE), /not x\.y\.z or x\.y\.z-beta\.N/);
    assert.throws(() => plan(root, "0.2.0-beta.0", "2026-12-20", ids, NONE), /not x\.y\.z or x\.y\.z-beta\.N/);
    assert.throws(() => plan(root, "0.2.0+build", "2026-12-20", ids, NONE), /not x\.y\.z or x\.y\.z-beta\.N/);
  }));

test("a beta bumps plugins and lockfiles, touches no CHANGELOG.md, and says so", { skip: !hasGit && "needs git" }, () =>
  inTemp((root) => {
    const built = fixture(root);
    /** @type {string[]} */
    const lines = [];
    /** @type {string[]} */
    const calls = [];
    const done = prepare({ root, version: "0.2.0-beta.1", date: "2026-12-20", ids: ["alpha", "beta"], used: NONE, since: built, cargo: fakeCargo(root, calls), log: (l) => lines.push(l), branch: "dev" });
    assert.deepEqual(calls, [".", "plugins/alpha/backend", "plugins/demo/backend"]);
    assert.ok(!done.files.has("CHANGELOG.md") && !done.files.has("plugins/alpha/CHANGELOG.md") && !done.files.has("plugins/beta/CHANGELOG.md"));
    assert.equal(read(root, "CHANGELOG.md"), CHANGELOG, "Papote's changelog is left as it is");
    assert.match(read(root, "plugins/beta/CHANGELOG.md"), /## \[Unreleased\]\n\n### Fixed\n\n- Beta's fix\.\n\n## \[1\.0\.0\]/);
    assert.ok(!read(root, "plugins/alpha/CHANGELOG.md").includes("0.2.10"));
    assert.equal(JSON.parse(read(root, "plugins/alpha/plugin.json")).version, "0.2.10", "plugins are still bumped");
    assert.equal(JSON.parse(read(root, "plugins/alpha/plugin.json")).releaseNotes, "Rebuilt for Papote 0.2.0-beta.1.");
    assert.match(read(root, "Cargo.lock"), /papote-plugin-sdk"\nversion = "0\.2\.0-beta\.1"/);
    const said = lines.join("\n");
    assert.match(said, /no changelog is written on a beta/);
    assert.ok(!said.includes("write the user-facing entries") && !said.includes("real entries"));
    assert.ok(!said.includes("warning:"), "on dev there is no warning");

    commit(root);
    assert.equal(git(root, ["log", "--format=%s", "-2"]), "Bump plugins for Papote 0.2.0-beta.1\nRelease 0.2.0-beta.1");
    assert.equal(git(root, ["show", "--name-only", "--format=", "HEAD~1"]).split("\n").sort().join(" "), "Cargo.lock Cargo.toml");
  }));

test("a beta refuses a changed CHANGELOG.md at commit, and warns off dev", { skip: !hasGit && "needs git" }, () =>
  inTemp((root) => {
    fixture(root);
    /** @type {string[]} */
    const lines = [];
    prepare({ root, version: "0.2.0-beta.1", date: "2026-12-20", ids: ["alpha", "beta"], used: NONE, cargo: fakeCargo(root, []), log: (l) => lines.push(l) });
    assert.ok(lines.some((l) => /^warning: the checkout is on main, but a beta is prepared on dev/.test(l)), lines.join("\n"));
    write(root, { "CHANGELOG.md": `${CHANGELOG}\r\n- Edit.\r\n` });
    assert.throws(() => commit(root), /changes outside the release's files: CHANGELOG\.md/);
  }));

test("branchWarning and nextSteps follow the scheme: dev for a beta, dev (or main for a patch) for a stable", () => {
  assert.equal(branchWarning("0.2.0-beta.1", "dev"), undefined);
  assert.match(String(branchWarning("0.2.0-beta.1", "main")), /on main, but a beta is prepared on dev/);
  assert.match(String(branchWarning("0.2.0-beta.1", "HEAD")), /no branch \(detached HEAD\)/);
  assert.equal(branchWarning("0.2.0", "dev"), undefined);
  assert.equal(branchWarning("0.2.1", "main"), undefined);
  assert.match(String(branchWarning("0.2.0", "feature")), /on feature, but a stable release is prepared on dev/);
  assert.equal(nextSteps("0.2.0-beta.2", "dev"), "git push origin dev, then run tools/release/release.sh from dev");
  assert.match(nextSteps("0.2.0", "dev"), /^git push origin dev, open a pull request from dev into main and merge it, then run tools\/release\/release\.sh from main$/);
  assert.match(nextSteps("0.2.1", "main"), /^git push origin main, then run tools\/release\/release\.sh from main$/);
});

test("a stable release counts plugin changes from the last stable build, a beta from the last build", () =>
  inTemp((dir) => {
    const stable = "a".repeat(40);
    const beta = "b".repeat(40);
    fs.writeFileSync(path.join(dir, "build-0.1.18.json"), JSON.stringify({ commit: stable }));
    fs.writeFileSync(path.join(dir, "build-0.2.0-beta.1.json"), JSON.stringify({ commit: beta }));
    const changelog = "# Changelog\n\n## [Unreleased]\n\n## [0.1.18] - 2026-12-13\n\n## [0.1.17] - 2026-12-01\n";
    assert.equal(lastStableVersion(changelog), "0.1.18");
    assert.equal(lastStableVersion("## [Unreleased]\n"), undefined);
    // The current version is a beta: a stable 0.2.0 still starts from 0.1.18.
    assert.equal(sinceVersion("0.2.0", "0.2.0-beta.1", changelog), "0.1.18");
    assert.equal(lastBuildCommit(dir, sinceVersion("0.2.0", "0.2.0-beta.1", changelog)), stable);
    // A beta starts from the last build, beta or stable.
    assert.equal(lastBuildCommit(dir, sinceVersion("0.2.0-beta.2", "0.2.0-beta.1", changelog)), beta);
    assert.equal(lastBuildCommit(dir, sinceVersion("0.2.0-beta.1", "0.1.18", changelog)), stable);
    assert.equal(lastBuildCommit(dir, undefined), undefined);
  }));

test("dirtyRefusal names a few files, and counts many by folder, largest first", () => {
  assert.match(dirtyRefusal(["stray.txt"]), /\(stray\.txt\): commit or remove them first/);
  const many = ["crates/core/a.rs", "crates/core/b.rs", "crates/core/c.rs", "bindings/X.ts", "bindings/Y.ts", "shell/src/z.ts"];
  assert.match(dirtyRefusal(many), /\(6 files: crates\/core 3, bindings 2, shell\/src 1\)/);
  assert.match(dirtyRefusal(many), /another conversation's work, have it committed there/);
});
