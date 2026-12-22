// A local pre-push check: what CI fails on, for what the branch touched only.
// Usage: node scripts/prepush.mjs [--base origin/dev] [--full] [--no-coverage] [--plan] [--fail-fast]
// See CONTRIBUTING.md ("Before you push").
import { existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { changedFiles, diffText, fetchBase, gitMissing, mergeBase } from "./prepush/git.mjs";
import { buildPlan, describeStep, parseArgs } from "./prepush/plan.mjs";
import { bindingsState, runStep, scriptsOf } from "./prepush/steps.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");

/** @param {{ id: string, status: string, seconds: number }[]} rows */
function table(rows) {
  const width = Math.max(4, ...rows.map((r) => r.id.length));
  console.log(`\n${"step".padEnd(width)}  result   seconds`);
  for (const r of rows) console.log(`${r.id.padEnd(width)}  ${r.status.padEnd(7)}  ${r.seconds.toFixed(1).padStart(7)}`);
}

function main() {
  let opts;
  try {
    opts = parseArgs(process.argv.slice(2));
  } catch (e) {
    console.error(e instanceof Error ? e.message : String(e));
    return 2;
  }
  const noGit = gitMissing(root);
  if (noGit !== null) {
    console.error(noGit.join("\n  "));
    return 2;
  }
  fetchBase(root, opts.base);
  const base = mergeBase(root, opts.base);
  if (base === null) {
    console.error(`no merge base between HEAD and ${opts.base}: fetch it, or pass --base <ref>`);
    return 2;
  }
  /** @type {import("./prepush/git.mjs").Change[]} */
  let changes;
  /** @type {string} */
  let diff;
  try {
    changes = changedFiles(root, base);
    diff = diffText(root, base);
  } catch (e) {
    console.error(`prepush: ${e instanceof Error ? e.message : String(e)}`);
    return 2;
  }
  const env = { scriptsOf: (/** @type {string} */ d) => scriptsOf(root, d), exists: (/** @type {string} */ p) => existsSync(join(root, p)) };
  const steps = buildPlan(changes, opts, env, base);
  console.log(`prepush: ${changes.length} changed file${changes.length === 1 ? "" : "s"} since ${base.slice(0, 10)} (${opts.base})`);
  if (opts.plan) {
    for (const s of steps) console.log(`  ${describeStep(s)}`);
    return 0;
  }
  /** @type {import("./prepush/steps.mjs").Context} */
  const ctx = {
    root, base: opts.base, mergeBase: base, changes, diff,
    bindingsBefore: steps.some((s) => s.kind === "bindings") ? bindingsState(root) : "", minCoverage: 80, maxDuplication: 3,
  };
  const rows = [];
  for (const step of steps) {
    console.log(`\n> ${describeStep(step)}`);
    const t0 = Date.now();
    const r = runStep(step, ctx);
    for (const n of r.notes) console.log(`  ${n}`);
    rows.push({ id: step.id, status: r.status, seconds: (Date.now() - t0) / 1000 });
    if (r.status === "fail" && opts.failFast) break;
  }
  table(rows);
  return rows.some((r) => r.status === "fail") ? 1 : 0;
}

process.exit(main());
