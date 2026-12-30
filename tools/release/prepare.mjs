// The mechanical part of preparing a release (RELEASING.md, step 0): the version, the 16 bundled
// plugins' patch bumps, their lockfiles and the changelog headings. Run by the person or an agent:
// it uses no key. It fetches origin's dev and main and reads the published catalogue (Pages), to
// pick plugin versions no other build uses (versions.mjs), --dry-run included; it stops when it
// cannot. It never pushes, and commits only with --commit.
//
//   node tools/release/prepare.mjs <version> [--dry-run] [--commit] [--date YYYY-MM-DD] [--since <commit>]
//   node tools/release/prepare.mjs commit      the prepared tree as the two release commits
//
// <version> is x.y.z or x.y.z-beta.N, must be above the one in Cargo.toml, and the checkout clean.
// A beta (0.2.0-beta.1) and a stable release (0.2.0) are prepared on `dev` (a warning when the
// checkout is on another branch; an urgent stable patch may be on `main`). A beta writes no
// changelog (step 4 is skipped: [Unreleased] stays, in CHANGELOG.md and the plugins'). It:
// 1. sets [workspace.package] version in Cargo.toml, then `cargo update -w --offline` (Cargo.lock);
// 2. raises each bundled plugin of tools/catalogue/catalogue.json by a patch version, in plugin.json,
//    package.json and backend/Cargo.toml, and a store note "Rebuilt for Papote <old>." to <version>:
//    the patch above its own and above every version of the same x.y line that origin/dev,
//    origin/main, the published catalogue or the local release repository uses (versions.mjs);
// 3. runs `cargo update -w --offline` in every folder under plugins/ with a tracked Cargo.lock
//    (backends, plugins/shared, the e2e tests), which follow papote-plugin-sdk;
// 4. moves each [Unreleased] (CHANGELOG.md and the plugins') under a dated version heading, adding
//    "Rebuilt for Papote <version>." (plugins) or the rebuilt plugins' list (CHANGELOG.md) to Changed;
// 5. lists the plugins whose files changed since the last release's build commit, whose entries
//    are to be written by hand (a stable release only): for a stable release, the last STABLE
//    one's (installers/build-<x.y.z>.json, the newest `## [x.y.z]` of CHANGELOG.md), not a beta's;
//    for a beta, the last build's (installers/build-<current>.json). --since overrides both.
//
// `commit` makes "Release <v>" (Cargo.toml, Cargo.lock, and CHANGELOG.md unless a beta) then "Bump
// plugins for Papote <v>" (plugins/): the plugins' lockfiles name papote-plugin-sdk at the
// workspace version. It ends with what to push: a beta, `git push origin dev`; a stable release,
// push dev, a pull request dev into main, then release.sh from main.

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { checkout, fail, isBeta, isVersion, option, refuseUnknown, runMain, VERSION_FORMS, workspaceVersion } from "../release-common/common.mjs";
import { findCargo, programPath, withFirstOnPath } from "../release-common/which.mjs";
import { loadList } from "../release-plugins/list.mjs";
import { pluginsBullet, rebuiltLine, releaseSection, setCargoVersion, setJsonVersion, setRebuiltNotes } from "./changelog.mjs";
import { settings } from "./paths.mjs";
import { compareVersions } from "./status.mjs";
import { pickVersion, usedVersions } from "./versions.mjs";

const USAGE = "usage: prepare.mjs <version> [--dry-run] [--commit] [--date YYYY-MM-DD] [--since <commit>] | prepare.mjs commit";

/** What the plugins share, whose change touches every plugin's build. */
export const SHARED = ["crates/papote-plugin-sdk", "crates/papote-plugin-common", "plugins/shared", "packages"];

/** The commit subjects, in the order they are made. @param {string} v */
export const subjects = (v) => [`Release ${v}`, `Bump plugins for Papote ${v}`];

/** Runs git in `root`; its stdout, or a refusal. @param {string} root @param {string[]} args */
export function git(root, args) {
  const r = spawnSync(programPath("git"), ["-C", root, ...args], { encoding: "utf8" });
  if (r.error || r.status !== 0) fail(`git ${args.join(" ")} failed: ${(r.stderr || String(r.error)).trim()}`);
  return r.stdout;
}

/** The changed and untracked files of `root` (git status --porcelain paths). @param {string} root */
export function dirtyFiles(root) {
  return git(root, ["status", "--porcelain", "--untracked-files=all"])
    .split("\n")
    .filter((l) => l.trim() !== "")
    .map((l) => l.slice(3).replace(/^"|"$/g, "").split(" -> ").at(-1) ?? "");
}

/**
 * The refusal for a dirty checkout: up to five files by name, more as counts by folder. The usual
 * cause is another conversation's work in progress, to be committed there, never stashed here.
 * @param {string[]} dirty
 */
export function dirtyRefusal(dirty) {
  let what = dirty.join(", ");
  if (dirty.length > 5) {
    /** @type {Map<string, number>} */
    const areas = new Map();
    for (const f of dirty) {
      const area = f.split("/").slice(0, -1).slice(0, 2).join("/") || ".";
      areas.set(area, (areas.get(area) ?? 0) + 1);
    }
    const byCount = [...areas].sort((a, b) => b[1] - a[1]).map(([a, n]) => `${a} ${n}`);
    what = `${dirty.length} files: ${byCount.join(", ")}`;
  }
  return `the checkout has uncommitted changes or untracked files (${what}): commit or remove them first. ` +
    "If they are another conversation's work, have it committed there (it then ships in this release) or wait for it; never stash or discard work that is not yours";
}

/** Today in local time, YYYY-MM-DD. */
export function today() {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/** @param {string} root @param {string} rel */
const read = (root, rel) => fs.readFileSync(path.join(root, rel), "utf8");

/** Refuses a `version` that is not x.y.z or x.y.z-beta.N, or not above `current`. @param {string} version @param {string} current */
export function checkVersion(version, current) {
  if (!isVersion(version)) fail(`${version} is not ${VERSION_FORMS}`);
  if (compareVersions(version, current) <= 0) fail(`${version} is not above the current version ${current}`);
}

/**
 * The edits of a release, computed without writing: file → new text, the folders whose
 * Cargo.lock cargo updates, the plugins' old and new versions. Each plugin's new version is
 * pickVersion's: above every version `used` elsewhere (usedVersions), which is required.
 * @param {string} root @param {string} version @param {string} date @param {string[]} ids
 * @param {import("./versions.mjs").Used} used
 */
export function plan(root, version, date, ids, used) {
  if (!(used instanceof Map)) fail("plan needs the plugin versions used elsewhere (usedVersions in versions.mjs)");
  const current = workspaceVersion(path.join(root, "Cargo.toml"));
  checkVersion(version, current);
  const beta = isBeta(version);
  /** @type {Map<string, string>} */
  const files = new Map();
  files.set("Cargo.toml", setWorkspaceVersion(read(root, "Cargo.toml"), current, version));

  /** @type {{ id: string, name: string, from: string, version: string, notes: boolean, crate?: string, skipped: { version: string, where: string[] }[] }[]} */
  const plugins = [];
  for (const id of ids) {
    const dir = `plugins/${id}`;
    const manifest = read(root, `${dir}/plugin.json`);
    /** @type {{ version?: unknown, name?: unknown }} */
    const doc = JSON.parse(manifest);
    const from = typeof doc.version === "string" ? doc.version : fail(`${dir}/plugin.json has no version`);
    const { version: to, skipped } = pickVersion(from, used.get(id));
    const notes = setRebuiltNotes(setJsonVersion(manifest, from, to, `${dir}/plugin.json`), version);
    files.set(`${dir}/plugin.json`, notes.text);
    files.set(`${dir}/package.json`, setJsonVersion(read(root, `${dir}/package.json`), from, to, `${dir}/package.json`));
    const cargo = `${dir}/backend/Cargo.toml`;
    const crate = fs.existsSync(path.join(root, cargo)) ? read(root, cargo) : undefined;
    if (crate !== undefined) files.set(cargo, setCargoVersion(crate, from, to, cargo));
    const log = `${dir}/CHANGELOG.md`;
    // A beta leaves every [Unreleased] as it is: the stable release moves it.
    if (!beta && fs.existsSync(path.join(root, log))) files.set(log, releaseSection(read(root, log), to, date, rebuiltLine(version), log).text);
    plugins.push({ id, name: typeof doc.name === "string" ? doc.name : id, from, version: to, notes: notes.changed, crate: crate && crateName(crate), skipped });
  }
  const changelog = beta ? undefined : releaseSection(read(root, "CHANGELOG.md"), version, date, pluginsBullet(version, plugins), "CHANGELOG.md");
  if (changelog) files.set("CHANGELOG.md", changelog.text);
  const lockDirs = git(root, ["ls-files", "--", ":(glob)plugins/**/Cargo.lock"])
    .split("\n")
    .filter((f) => f.trim() !== "")
    .map((f) => path.posix.dirname(f))
    .sort();
  return { current, version, date, files, plugins, lockDirs, changelogHadEntries: changelog?.hadEntries };
}

/** A Cargo.toml's [package] name. @param {string} text */
function crateName(text) {
  const section = text.split(/^\[package\]\s*$/m)[1]?.split(/^\[/m)[0] ?? "";
  return section.match(/^name\s*=\s*"([^"]+)"/m)?.[1];
}

/** Cargo.toml's [workspace.package] version set. @param {string} text @param {string} from @param {string} to */
function setWorkspaceVersion(text, from, to) {
  const out = text.replace(/(^\[workspace\.package\]\s*$[\s\S]*?^version\s*=\s*")([^"]+)(")/m, (all, a, v, b) => (v === from ? `${a}${to}${b}` : all));
  if (out === text) fail(`Cargo.toml: no [workspace.package] version "${from}"`);
  return out;
}

/**
 * The plugins whose files changed since `since` (the last release's build commit), and the shared
 * code that changed (which every plugin's build takes in).
 * @param {string} root @param {string} since @param {string[]} ids
 */
export function changedSince(root, since, ids) {
  const names = git(root, ["diff", "--name-only", `${since}..HEAD`]).split("\n").filter((f) => f.trim() !== "");
  const under = (/** @type {string} */ dir) => names.filter((f) => f.startsWith(`${dir}/`));
  return {
    plugins: ids.map((id) => ({ id, files: under(`plugins/${id}`) })).filter((p) => p.files.length > 0),
    shared: SHARED.flatMap(under),
  };
}

/** The newest `## [x.y.z]` heading of a changelog (a stable release; betas write none), or undefined. @param {string} text */
export function lastStableVersion(text) {
  return text.match(/^## \[(\d+\.\d+\.\d+)\]/m)?.[1];
}

/**
 * The version whose build commit the plugins' changes are counted from: for a beta, the last
 * build (the workspace's current version, beta or stable); for a stable release, the last STABLE
 * one (the newest heading of CHANGELOG.md), not a beta built since.
 * @param {string} version The release being prepared. @param {string} current Cargo.toml's version. @param {string} changelog CHANGELOG.md's text.
 */
export function sinceVersion(version, current, changelog) {
  return isBeta(version) ? current : lastStableVersion(changelog);
}

/** The last release's build commit, from its build record, or undefined. @param {string} installersDir @param {string | undefined} current */
export function lastBuildCommit(installersDir, current) {
  if (current === undefined) return undefined;
  const file = path.join(installersDir, `build-${current}.json`);
  if (!fs.existsSync(file)) return undefined;
  /** @type {{ commit?: unknown }} */
  const record = JSON.parse(fs.readFileSync(file, "utf8"));
  return typeof record.commit === "string" && /^[0-9a-f]{40}$/.test(record.commit) ? record.commit : undefined;
}

/** The refusal when cargo is nowhere [`findCargo`] looks. */
export const NO_CARGO = "cargo is not on PATH, nor in $CARGO_HOME/bin or ~/.cargo/bin: install Rust with rustup, or add cargo's folder to PATH";

/** cargo's absolute path, on PATH or in rustup's folder ([`findCargo`]); fails when neither has it. */
export function cargoPath() {
  return findCargo() ?? fail(NO_CARGO);
}

/**
 * `cargo update -w --offline` in `dir`, with the toolchain rust-toolchain.toml pins. A cargo found
 * off PATH has its folder put first on the child's PATH, so rustup's proxies find their own.
 * @param {string} dir
 */
export function cargoUpdate(dir) {
  const cargo = cargoPath();
  const env = withFirstOnPath(process.env, path.dirname(cargo));
  delete env.RUSTUP_TOOLCHAIN;
  const r = spawnSync(cargo, ["update", "-w", "--offline"], { cwd: dir, env, stdio: "inherit" });
  if (r.error || r.status !== 0) fail(`cargo update -w --offline failed in ${dir}`);
}

/**
 * Checks that `lock` names `pkg` at `version` (a path package: no source line).
 * @param {string} lock The file's text. @param {string} pkg @param {string} version @param {string} file
 */
export function checkLock(lock, pkg, version, file) {
  const lines = lock.split(/\r?\n/);
  const found = lines.some((line, i) => line === `name = "${pkg}"` && lines[i + 1] === `version = "${version}"`);
  if (!found) fail(`${file} does not name ${pkg} ${version} after cargo update`);
}

/**
 * Prepares the release in `root`: refuses a dirty tree, writes the plan (unless dryRun), runs
 * cargo, and returns what is left to do by hand. `used` (usedVersions) is required.
 * @param {{ root: string, version: string, date: string, ids: string[], used: import("./versions.mjs").Used, since?: string, dryRun?: boolean, cargo?: (dir: string) => void, log?: (line: string) => void, branch?: string }} o
 */
export function prepare({ root, version, date, ids, used, since, dryRun = false, cargo = cargoUpdate, log = console.log, branch = currentBranch(root) }) {
  const dirty = dirtyFiles(root);
  if (dirty.length > 0) fail(dirtyRefusal(dirty));
  const p = plan(root, version, date, ids, used);
  log(`Papote ${p.current} -> ${version} (${date})${dryRun ? ", dry run: nothing is written" : ""}`);
  for (const pl of p.plugins) {
    const skips = pl.skipped.length > 0 ? `  (skips ${pl.skipped.map((s) => `${s.version}: ${s.where.join(", ")}`).join("; ")})` : "";
    log(`  ${pl.id.padEnd(11)} ${pl.from} -> ${pl.version}${skips}${pl.notes ? `  (releaseNotes: ${rebuiltLine(version)})` : ""}`);
  }
  log(`Files: ${[...p.files.keys()].join(", ")}`);
  log(`cargo update -w --offline in: ., ${p.lockDirs.join(", ")}`);
  // The real cargo is looked for before anything is written: a tree half prepared is worse.
  if (cargo === cargoUpdate) {
    if (!dryRun) cargoPath();
    else log(`cargo: ${findCargo() ?? `none found (${NO_CARGO})`}`);
  }
  if (dryRun) {
    if (isBeta(version)) log("\nNo changelog is written on a beta: [Unreleased] stays as it is.");
    else log(`\nCHANGELOG.md's new section:\n\n${sectionOf(p.files.get("CHANGELOG.md") ?? "", version)}`);
  } else {
    for (const [rel, text] of p.files) fs.writeFileSync(path.join(root, rel), text);
    cargo(root);
    checkLock(read(root, "Cargo.lock"), "papote-plugin-sdk", version, "Cargo.lock");
    for (const dir of p.lockDirs) cargo(path.join(root, dir));
    for (const pl of p.plugins) {
      // A backend in the plugins workspace is locked by plugins/Cargo.lock; Monitor's (native) keeps its own.
      const own = `plugins/${pl.id}/backend/Cargo.lock`;
      const lock = fs.existsSync(path.join(root, own)) ? own : "plugins/Cargo.lock";
      if (pl.crate && fs.existsSync(path.join(root, lock))) checkLock(read(root, lock), pl.crate, pl.version, lock);
    }
  }
  const changed = since ? changedSince(root, since, ids) : undefined;
  const short = (since ?? "").slice(0, 8);
  log("");
  log("Left to write by hand:");
  if (isBeta(version)) {
    log("  - no changelog is written on a beta: [Unreleased] stays as it is, in CHANGELOG.md and in each plugin's CHANGELOG.md (the stable release moves it)");
  } else {
    log(`  - CHANGELOG.md, ## [${version}]: ${p.changelogHadEntries ? "check the entries moved from [Unreleased]" : "[Unreleased] was empty: write the user-facing entries (Added / Changed / Fixed)"}`);
    if (!changed) log("  - no build record of the last stable release (and no --since): check each plugin's changes by hand");
    else {
      if (changed.shared.length > 0) log(`  - shared plugin code changed since ${short} (${changed.shared.length} files under ${SHARED.join(", ")}): say so in the plugins it affects`);
      if (changed.plugins.length === 0) log(`  - no plugin's own files changed since ${short}: "Rebuilt for Papote ${version}." is enough`);
      for (const c of changed.plugins) {
        const v = p.plugins.find((x) => x.id === c.id)?.version;
        log(`  - plugins/${c.id}/CHANGELOG.md, ## [${v}]: real entries (${c.files.length} files changed, \`git diff ${short} -- plugins/${c.id}\`), and its plugin.json releaseNotes`);
      }
    }
  }
  log(`  - the release notes: ${path.join(settings([], process.env).root, `notes-${version}.md`)} (a short, user-facing ${isBeta(version) ? "text: what this beta changes, from [Unreleased]" : "CHANGELOG section"})`);
  const warning = branchWarning(version, branch);
  if (warning) log(`warning: ${warning}`);
  if (!dryRun) log("Then: node tools/release/prepare.mjs commit (its last line says what to push).");
  return { ...p, changed };
}

/**
 * Why the checkout's branch is not where this version is prepared, or undefined: a beta is
 * prepared on `dev`, a stable release on `dev` too (an urgent patch may be on `main`).
 * @param {string} version @param {string} branch
 */
export function branchWarning(version, branch) {
  const want = isBeta(version) ? ["dev"] : ["dev", "main"];
  if (want.includes(branch)) return undefined;
  const where = isBeta(version) ? "a beta is prepared on dev" : "a stable release is prepared on dev (an urgent patch on main)";
  return `the checkout is on ${branch === "HEAD" ? "no branch (detached HEAD)" : branch}, but ${where}`;
}

/** The checkout's current branch (`HEAD` when detached). @param {string} root */
export function currentBranch(root) {
  return git(root, ["rev-parse", "--abbrev-ref", "HEAD"]).trim();
}

/**
 * What to do after the two commits: push (a beta, or a stable patch prepared on main) or, for a
 * stable release prepared on dev, push dev, merge it into main by a pull request and release from main.
 * @param {string} version @param {string} branch
 */
export function nextSteps(version, branch) {
  if (isBeta(version)) return "git push origin dev, then run tools/release/release.sh from dev";
  if (branch === "main") return "git push origin main, then run tools/release/release.sh from main";
  return "git push origin dev, open a pull request from dev into main and merge it, then run tools/release/release.sh from main";
}

/** The `## [<version>]` section of a changelog's text. @param {string} text @param {string} version */
function sectionOf(text, version) {
  const lf = text.replace(/\r\n/g, "\n");
  const start = lf.indexOf(`## [${version}]`);
  const next = lf.indexOf("\n## [", start + 1);
  return lf.slice(start, next === -1 ? undefined : next).trim();
}

/**
 * The prepared tree as two commits: "Release <v>" (Cargo.toml, Cargo.lock, and CHANGELOG.md
 * unless a beta), then "Bump plugins for Papote <v>" (plugins/). Refuses a change anywhere else.
 * @param {string} root
 */
export function commit(root) {
  const version = workspaceVersion(path.join(root, "Cargo.toml"));
  const top = isBeta(version) ? ["Cargo.toml", "Cargo.lock"] : ["Cargo.toml", "Cargo.lock", "CHANGELOG.md"];
  const dirty = dirtyFiles(root);
  const other = dirty.filter((f) => !top.includes(f) && !f.startsWith("plugins/"));
  if (other.length > 0) fail(`changes outside the release's files: ${other.join(", ")}. Commit them apart first`);
  if (!dirty.includes("Cargo.toml") || !dirty.some((f) => f.startsWith("plugins/"))) fail("nothing prepared: run prepare.mjs <version> first");
  if (git(root, ["diff", "--cached", "--name-only"]).trim() !== "") fail("something is staged already: unstage it first (git restore --staged .)");
  const [release, bump] = subjects(version);
  git(root, ["add", "--", ...top.filter((f) => dirty.includes(f))]);
  git(root, ["commit", "-q", "-m", release]);
  git(root, ["add", "-A", "--", "plugins"]);
  git(root, ["commit", "-q", "-m", bump]);
  const branch = currentBranch(root);
  const warning = branchWarning(version, branch);
  if (warning) console.log(`warning: ${warning}`);
  console.log(`Committed "${release}" and "${bump}". Next: ${nextSteps(version, branch)}`);
}

async function main() {
  const args = process.argv.slice(2);
  if (args[0] === "commit") {
    refuseUnknown(args.slice(1), {});
    return commit(checkout);
  }
  const [version, ...rest] = args;
  if (!version || version.startsWith("--")) fail(USAGE);
  refuseUnknown(rest, { options: ["date", "since"], flags: ["dry-run", "commit"] });
  const date = option(rest, "date") ?? today();
  if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) fail(`--date ${date} is not YYYY-MM-DD`);
  const dryRun = rest.includes("--dry-run");
  if (dryRun && rest.includes("--commit")) fail("--dry-run and --commit do not go together");
  const current = workspaceVersion();
  // The cheap refusals before the network.
  checkVersion(version, current);
  const dirty = dirtyFiles(checkout);
  if (dirty.length > 0) fail(dirtyRefusal(dirty));
  const sinceFrom = sinceVersion(version, current, read(checkout, "CHANGELOG.md"));
  const release = settings([], process.env);
  const since = option(rest, "since") ?? lastBuildCommit(release.installersDir, sinceFrom);
  const ids = loadList();
  console.log("Reading the plugin versions used on origin/dev, origin/main, the published catalogue and the local release repository …");
  const used = await usedVersions({ root: checkout, ids, release });
  prepare({ root: checkout, version, date, ids, used, since, dryRun });
  if (rest.includes("--commit")) commit(checkout);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await runMain("prepare.mjs", main);
