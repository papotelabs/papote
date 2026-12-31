// The steps to run for a list of changed files: a pure function, so it is tested without a repository.
// A step is either a command (`kind: "cmd"`, run in `cwd`, a posix path from the root, "" for it)
// or one of the checks of steps.mjs (`main`, `guard`, `scan`, `cfg`, `bindings`, `gitleaks`,
// `coverage`, `duplication`, `sonar-scripts`, `tests-nearby`).
import { isCoverageSource } from "./coverage.mjs";

/**
 * @typedef {{ id: string, label: string, kind: string, cmd?: string, args?: string[], cwd?: string }} Step
 * @typedef {{ full: boolean, coverage: boolean, base: string, failFast: boolean, plan: boolean }} Options
 * @typedef {{ scriptsOf: (dir: string) => string[], exists: (path: string) => boolean }} Env
 */

/** Folders of `*.test.mjs` run with `node --test` when a file in them changes (CI's Shell job runs the same). */
export const NODE_TEST_FOLDERS = [
  "tools/release", "tools/ci", "tools/notices", "tools/release-common", "tools/release-plugins", "tools/dev", "scripts/prepush",
];

/**
 * Reads the command line.
 * @param {string[]} argv the arguments after the script name
 * @returns {Options}
 * @throws {Error} on an unknown flag or a `--base` with no value.
 */
export function parseArgs(argv) {
  /** @type {Options} */
  // origin/dev: every pull request goes to dev. A fix straight on main takes --base origin/main.
  const o = { full: false, coverage: true, base: "origin/dev", failFast: false, plan: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--full") o.full = true;
    else if (a === "--coverage") o.coverage = true; // the default, kept so old commands work
    else if (a === "--no-coverage") o.coverage = false;
    else if (a === "--plan") o.plan = true;
    else if (a === "--fail-fast") o.failFast = true;
    else if (a === "--base") {
      const v = argv[++i];
      if (v === undefined || v.startsWith("--")) throw new Error("--base needs a ref");
      o.base = v;
    } else if (a.startsWith("--base=") && a.length > 7) o.base = a.slice(7);
    else throw new Error(`unknown argument ${JSON.stringify(a)} (flags: --base <ref> --full --coverage --no-coverage --plan --fail-fast)`);
  }
  return o;
}

/** @param {string} id @param {string} label @param {string} cmd @param {string[]} args @param {string} [cwd] @returns {Step} */
const cmd = (id, label, cmd, args, cwd = "") => ({ id, label, kind: "cmd", cmd, args, cwd });
/** @param {string} id @param {string} label @param {string} kind @returns {Step} */
const inline = (id, label, kind) => ({ id, label, kind });

const GUARDS = cmd("rust-test-guards", "cargo test -p papote-guards", "cargo", ["test", "--locked", "-p", "papote-guards"]);
const ROOT_RUST = /^(?:Cargo\.(?:toml|lock)|rust-toolchain(?:\.toml)?|\.cargo\/.*)$/u;
/**
 * Folders outside crates/ that a crate is compiled from (`include_str!`), with that crate, as in
 * tools/ci/affected-crates.mjs: docs/use-cases/ holds the pages of papote-core's `workspaces` guide.
 */
export const COMPILED_IN = { "docs/use-cases/": "papote-core" };

/**
 * The crate a path is a source of: the one whose folder holds it, or the one compiled from it.
 * @param {string} path
 * @returns {string | undefined}
 */
function crateOf(path) {
  if (path.startsWith("crates/")) return path.split("/")[1];
  const dir = Object.keys(COMPILED_IN).find((d) => path.startsWith(d));
  return dir === undefined ? undefined : COMPILED_IN[dir];
}

/**
 * The cargo steps for the Rust files touched, mirroring ci.yml's rust job.
 * @param {string[]} paths
 * @param {Options} opts
 * @param {Env} env
 * @returns {Step[]}
 */
function rustSteps(paths, opts, env) {
  const touched = paths.filter((p) => crateOf(p) !== undefined || ROOT_RUST.test(p));
  if (touched.length === 0) return [];
  const rootChange = touched.some((p) => ROOT_RUST.test(p));
  const crates = [...new Set(touched.map(crateOf))]
    .filter((c) => c !== undefined && c !== "papote-guards" && env.exists(`crates/${c}/Cargo.toml`))
    .sort();
  /** @type {Step[]} */
  const steps = [
    cmd("rust-fmt", "cargo fmt --check", "cargo", ["fmt", "--check"]),
    cmd("rust-clippy", "cargo clippy", "cargo", ["clippy", "--locked", "--all-targets", "--", "-D", "warnings"]),
  ];
  if (opts.full || rootChange) {
    steps.push(cmd("rust-test", "cargo test (workspace)", "cargo", ["test", "--locked", "--no-fail-fast"]));
  } else {
    steps.push(GUARDS);
    for (const c of crates) steps.push(cmd(`rust-test-${c}`, `cargo test -p ${c}`, "cargo", ["test", "--locked", "-p", c]));
  }
  steps.push(inline("rust-bindings", "bindings/ up to date", "bindings"), inline("rust-cfg", "cfg(os) hunks", "cfg"));
  return steps;
}

/**
 * The unit (`plugins/<x>`, `plugins/shared/<x>` or `packages/<x>`) of a path.
 * @param {string} path
 * @returns {string | null}
 */
function unitDir(path) {
  const s = path.split("/");
  if (s[0] === "plugins" && s[1] === "shared" && s.length > 3) return `plugins/shared/${s[2]}`;
  if ((s[0] === "plugins" || s[0] === "packages") && s.length > 2) return `${s[0]}/${s[1]}`;
  return null;
}

/**
 * The typecheck, lint and test steps of the plugins and packages touched, and their backends' fmt.
 * @param {string[]} paths
 * @param {Env} env
 * @returns {Step[]}
 */
function unitSteps(paths, env) {
  const dirs = [...new Set(paths.map(unitDir).filter((d) => d !== null))].sort();
  /** @type {Step[]} */
  const steps = [];
  if (dirs.includes("packages/plugin")) {
    steps.push(cmd("build-plugin-pkg", "build @papote/plugin", "pnpm", ["--filter", "@papote/plugin", "run", "build"]));
  }
  for (const dir of dirs) {
    if (!env.exists(`${dir}/package.json`) && !env.exists(`${dir}/Cargo.toml`) && !env.exists(`${dir}/backend/Cargo.toml`)) continue;
    const scripts = env.scriptsOf(dir);
    for (const s of ["typecheck", "lint", "test"]) {
      if (scripts.includes(s)) steps.push(cmd(`${dir}:${s}`, `${dir} ${s}`, "pnpm", ["run", s], dir));
    }
    const backend = [`${dir}/backend`, dir].find((b) => dir.startsWith("plugins/") && env.exists(`${b}/Cargo.toml`));
    if (backend !== undefined) steps.push(cmd(`${dir}:fmt`, `${backend} cargo fmt --check`, "cargo", ["fmt", "--check"], backend));
  }
  return steps;
}

/**
 * The steps to run for `changes`, in order.
 * @param {{ path: string, status: string }[]} changes
 * @param {Options} opts
 * @param {Env} env
 * @param {string} mergeBase the merge base commit, for vitest's `--changed`
 * @returns {Step[]}
 */
export function buildPlan(changes, opts, env, mergeBase) {
  const paths = changes.map((c) => c.path);
  /** @type {Step[]} */
  const steps = [inline("main", `merge check against ${opts.base}`, "main")];
  if (paths.length === 0) return steps;
  steps.push(inline("guard", "500-line limit", "guard"));
  const rust = rustSteps(paths, opts, env);
  // The guards read the plugins' Rust too, and CI runs them for a plugin's change.
  if (rust.length === 0 && paths.some((p) => /^plugins\/.*(?:\.rs|\/Cargo\.toml)$/u.test(p))) rust.push(GUARDS);
  steps.push(...rust);
  steps.push(...unitSteps(paths, env));
  if (paths.some((p) => p.startsWith("shell/"))) {
    steps.push(cmd("shell-typecheck", "shell typecheck", "pnpm", ["typecheck"], "shell"));
    steps.push(cmd("shell-lint", "shell lint", "pnpm", ["lint"], "shell"));
    steps.push(
      opts.full
        ? cmd("shell-test", "shell test (all)", "pnpm", ["test"], "shell")
        : cmd("shell-test", "shell vitest (changed)", "pnpm", ["exec", "vitest", "run", "--changed", mergeBase], "shell"),
    );
  }
  for (const dir of NODE_TEST_FOLDERS) {
    if (paths.some((p) => p.startsWith(`${dir}/`))) {
      const id = `${dir.split("/").pop()}-tests`;
      steps.push(cmd(id, `${dir} tests`, "node", ["--test", `${dir}/*.test.mjs`]));
    }
  }
  const lintsRoot = (/** @type {string} */ p) => p.startsWith("scripts/") || p.startsWith("tools/") || /^plugins\/[^/]+\/views\//u.test(p) || p === "eslint.config.js";
  if (paths.some(lintsRoot)) {
    steps.push(cmd("scripts-lint", "eslint scripts/, tools/ and plugin views", "node", ["shell/node_modules/eslint/bin/eslint.js", "scripts", "tools", "plugins/*/views/**/*.ts", "eslint.config.js"]));
  }
  steps.push(inline("scan", "scan of the added lines", "scan"), inline("gitleaks", "gitleaks (history)", "gitleaks"));
  const sources = changes.some((c) => c.status !== "D" && isCoverageSource(c.path));
  if (sources) steps.push(inline("duplication", "duplication of new code (Sonar CPD)", "duplication"));
  if (sources && opts.coverage) {
    steps.push(cmd("coverage-run", "coverage (ts)", "node", ["scripts/coverage.mjs", "ts"]), inline("coverage", "coverage of changed lines", "coverage"));
  } else if (sources) {
    steps.push(inline("tests-nearby", "tests changed with the sources", "tests-nearby"));
  }
  if (changes.some((c) => c.status === "A" && /\.m?js$/u.test(c.path))) {
    steps.push(inline("sonar-scripts", "new scripts Sonar counts", "sonar-scripts"));
  }
  return steps;
}

/**
 * One line of the plan for a step.
 * @param {Step} s
 */
export function describeStep(s) {
  if (s.kind !== "cmd") return `${s.id}: ${s.label}`;
  const where = s.cwd ? ` (in ${s.cwd})` : "";
  return `${s.id}: ${[s.cmd, ...(s.args ?? [])].join(" ")}${where}`;
}
