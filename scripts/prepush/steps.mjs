// Runs one step of the plan and answers `{ status, notes }`. The notes are printed under the
// step's line; for a command the output went to the terminal as it ran.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { changedLineCoverage, newScriptsCounted, parseLcov, sourcesWithoutTests } from "./coverage.mjs";
import { cpdExclusions, isDuplicationSource, measureDuplication } from "./duplication.mjs";
import { missingNotes, run } from "./exec.mjs";
import { git, mainStatus } from "./git.mjs";
import { checkLineLimits, knownLong } from "./guard.mjs";
import { orphanRust } from "./orphans.mjs";
import { addedLines, cfgLines, scanAdded, wholeFileAsAdded } from "./scan.mjs";

/**
 * @typedef {"pass" | "fail" | "warn" | "skipped"} Status
 * @typedef {{ status: Status, notes: string[] }} Result
 * @typedef {{
 *   root: string, base: string, mergeBase: string,
 *   changes: { path: string, status: string }[], diff: string, bindingsBefore: string,
 *   minCoverage: number, maxDuplication: number, added?: import("./scan.mjs").Added[],
 * }} Context
 */

/** The added lines of the diff, plus whole untracked files, computed once. @param {Context} ctx */
function addedOf(ctx) {
  if (ctx.added) return ctx.added;
  const added = addedLines(ctx.diff);
  const inDiff = new Set(added.map((a) => a.file));
  for (const c of ctx.changes) {
    if (c.status !== "A" || inDiff.has(c.path)) continue;
    const text = readText(join(ctx.root, c.path));
    if (text !== null) added.push(...wholeFileAsAdded(c.path, text));
  }
  ctx.added = added;
  return added;
}

/** The text of a file, or null when it is missing, unreadable or binary. @param {string} file */
function readText(file) {
  try {
    const text = readFileSync(file, "utf8");
    return text.includes("\0") ? null : text;
  } catch {
    return null;
  }
}

/** `bindings/`'s state: what git status and git diff say of it. @param {string} root */
export function bindingsState(root) {
  const status = git(root, ["status", "--porcelain", "--", "bindings"]).stdout;
  return status === "" ? "" : `${status}\n${git(root, ["diff", "--", "bindings"]).stdout}`;
}

/** @param {import("./plan.mjs").Step} step @param {Context} ctx @returns {Result} */
function runCommand(step, ctx) {
  if (step.cmd === undefined) return { status: "fail", notes: ["no command"] };
  try {
    const r = run(step.cmd, step.args ?? [], { cwd: join(ctx.root, step.cwd ?? "") });
    // A step that could not run is a fail, never a pass: the notes name the folders searched.
    if (r.missing) return { status: "fail", notes: missingNotes(r) };
    return { status: r.code === 0 ? "pass" : "fail", notes: r.code === 0 ? [] : [`exit code ${r.code}`] };
  } catch (e) {
    return { status: "fail", notes: [e instanceof Error ? e.message : String(e)] };
  }
}

/** @param {Context} ctx @returns {Result} */
function mainCheck(ctx) {
  const s = mainStatus(ctx.root, ctx.base);
  if (s.unknown) return { status: "warn", notes: [`git merge-tree could not compare with ${ctx.base}`] };
  const behind = `${s.behind} commit${s.behind === 1 ? "" : "s"} behind ${ctx.base}`;
  if (s.conflict) {
    return { status: "fail", notes: [`${behind}; merging it conflicts in: ${s.files.join(", ")}`, `merge ${ctx.base} into the branch first`] };
  }
  return { status: s.behind > 0 ? "warn" : "pass", notes: [s.behind > 0 ? `${behind}, merges cleanly: merge it before pushing` : `up to date with ${ctx.base}`] };
}

/** @param {Context} ctx @returns {Result} */
function guard(ctx) {
  const known = knownLong(readText(join(ctx.root, "crates/papote-guards/tests/guards.rs")) ?? "");
  const files = ctx.changes
    .filter((c) => c.status !== "D")
    .map((c) => ({ path: c.path, text: readText(join(ctx.root, c.path)) }))
    .flatMap((f) => (f.text === null ? [] : [{ path: f.path, text: f.text }]));
  const { failures, warnings } = checkLineLimits(files, known);
  return { status: failures.length > 0 ? "fail" : warnings.length > 0 ? "warn" : "pass", notes: [...failures, ...warnings] };
}

/**
 * Reads every Rust file, not only the changed ones: the change may be the `mod` line taken out.
 * @param {Context} ctx
 * @returns {Result}
 */
function orphans(ctx) {
  const listed = git(ctx.root, ["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", "*.rs", "*Cargo.toml"]);
  if (listed.code !== 0) return { status: "fail", notes: [`git ls-files failed (exit ${listed.code})`] };
  /** @type {Map<string, string>} */
  const files = new Map();
  for (const path of new Set(listed.stdout.split("\0"))) {
    const text = path === "" ? null : readText(join(ctx.root, path));
    if (text !== null) files.set(path, text);
  }
  const lost = orphanRust(files);
  return {
    status: lost.length > 0 ? "fail" : "pass",
    notes: lost.map((f) => `${f} is in no crate, so cargo never compiles it nor runs its tests: add its mod line (or its Cargo.toml target), or delete it`),
  };
}

/** @param {Context} ctx @returns {Result} */
function scan(ctx) {
  const findings = scanAdded(addedOf(ctx));
  const notes = findings.map((f) => `${f.level}: ${f.file}:${f.line} ${f.rule}`);
  const status = findings.some((f) => f.level === "fail") ? "fail" : findings.length > 0 ? "warn" : "pass";
  return { status, notes };
}

/** @param {Context} ctx @returns {Result} */
function gitleaks(ctx) {
  const r = run("gitleaks", ["git", "--config", ".gitleaks.toml", `--log-opts=${ctx.mergeBase}..HEAD`, "--redact", "--no-banner"], { cwd: ctx.root });
  if (r.missing) return { status: "skipped", notes: ["gitleaks is not on PATH"] };
  return { status: r.code === 0 ? "pass" : "fail", notes: r.code === 0 ? [] : [`gitleaks exit code ${r.code}`] };
}

/** @param {Context} ctx @returns {Result} */
function coverage(ctx) {
  const report = readText(join(ctx.root, "coverage/ts.lcov"));
  if (report === null) return { status: "fail", notes: ["coverage/ts.lcov was not written"] };
  const c = changedLineCoverage(addedOf(ctx), parseLcov(report));
  const notes = [`${c.covered}/${c.total} changed lines covered (${c.percent.toFixed(1)}%, needs ${ctx.minCoverage}%)`];
  for (const [file, lines] of c.uncovered) notes.push(`uncovered ${file}: ${lines.join(", ")}`);
  for (const file of c.missing) notes.push(`${file} is not in the coverage report: counted at 0%`);
  return { status: c.percent < ctx.minCoverage ? "fail" : "pass", notes };
}

/** @param {Context} ctx @returns {Result} */
function duplication(ctx) {
  const exclusions = cpdExclusions(readText(join(ctx.root, "sonar-project.properties")) ?? "");
  const listed = git(ctx.root, ["ls-files", "-z", "--cached", "--others", "--exclude-standard"]).stdout.split("\0");
  /** @type {Map<string, string>} */
  const files = new Map();
  for (const path of new Set(listed)) {
    const text = path !== "" && isDuplicationSource(path, exclusions) ? readText(join(ctx.root, path)) : null;
    if (text !== null) files.set(path, text);
  }
  const changed = ctx.changes.filter((c) => c.status !== "D" && files.has(c.path)).map((c) => c.path);
  const d = measureDuplication(files, changed, addedOf(ctx));
  const notes = [`${d.duplicated}/${d.total} new lines duplicated (${d.percent.toFixed(1)}%, needs at most ${ctx.maxDuplication}%)`];
  for (const b of d.blocks) notes.push(`${b.file}:${b.from}-${b.to} duplicates ${b.twin.file}:${b.twin.from}-${b.twin.to}`);
  return { status: d.percent > ctx.maxDuplication ? "fail" : d.blocks.length > 0 ? "warn" : "pass", notes };
}

/** @param {Context} ctx @returns {Result} */
function testsNearby(ctx) {
  const lone = sourcesWithoutTests(ctx.changes);
  return lone.length === 0
    ? { status: "pass", notes: [] }
    : { status: "warn", notes: [...lone.map((p) => `no test changed beside ${p}`), "Sonar wants 80% of the new lines covered (run without --no-coverage to measure it)"] };
}

/** @param {Context} ctx @returns {Result} */
function sonarScripts(ctx) {
  const files = newScriptsCounted(ctx.changes);
  return {
    status: files.length > 0 ? "warn" : "pass",
    notes: files.map((f) => `${f} is a new script Sonar counts at 0% unless a test covers it (or add it to sonar.coverage.exclusions)`),
  };
}

/**
 * Runs `step`.
 * @param {import("./plan.mjs").Step} step
 * @param {Context} ctx
 * @returns {Result}
 */
export function runStep(step, ctx) {
  switch (step.kind) {
    case "cmd": return runCommand(step, ctx);
    case "main": return mainCheck(ctx);
    case "guard": return guard(ctx);
    case "orphans": return orphans(ctx);
    case "scan": return scan(ctx);
    case "cfg": {
      const hits = cfgLines(addedOf(ctx));
      return hits.length === 0
        ? { status: "pass", notes: [] }
        : { status: "warn", notes: [`${hits.join(", ")}: CI's other OS runs clippy on different code here (dead code, unused imports behind a cfg)`] };
    }
    case "bindings": {
      const now = bindingsState(ctx.root);
      if (now === ctx.bindingsBefore) {
        return now === "" ? { status: "pass", notes: [] } : { status: "warn", notes: ["bindings/ has uncommitted changes: commit them with the Rust change"] };
      }
      return { status: "fail", notes: ["cargo test changed bindings/: commit the regenerated files", ...now.split("\n").slice(0, 10)] };
    }
    case "gitleaks": return gitleaks(ctx);
    case "coverage": return coverage(ctx);
    case "duplication": return duplication(ctx);
    case "tests-nearby": return testsNearby(ctx);
    case "sonar-scripts": return sonarScripts(ctx);
    default: return { status: "fail", notes: [`unknown step kind ${step.kind}`] };
  }
}

/** The names of a package.json's scripts, [] when it has none. @param {string} root @param {string} dir */
export function scriptsOf(root, dir) {
  try {
    const pkg = JSON.parse(readFileSync(join(root, dir, "package.json"), "utf8"));
    return typeof pkg === "object" && pkg !== null && typeof pkg.scripts === "object" && pkg.scripts !== null ? Object.keys(pkg.scripts) : [];
  } catch {
    return [];
  }
}
