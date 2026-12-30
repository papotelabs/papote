import assert from "node:assert/strict";
import { test } from "node:test";
import { COMPILED_IN, buildPlan, describeStep, parseArgs } from "./plan.mjs";
import { resolveCommand } from "./exec.mjs";
import { mergeChanges, parseNameStatus, parseUntracked } from "./git.mjs";

const opts = { full: false, coverage: true, base: "origin/dev", failFast: false, plan: false };
const known = new Set(["plugins/files/package.json", "plugins/files/backend/Cargo.toml", "crates/papote-core/Cargo.toml", "crates/papote-server/Cargo.toml"]);
const env = {
  exists: (p) => known.has(p),
  scriptsOf: (d) => (d === "plugins/files" ? ["build", "typecheck", "test"] : []),
};
const mod = (...paths) => paths.map((path) => ({ path, status: "M" }));
const ids = (steps) => steps.map((s) => s.id);

test("an empty diff only checks main", () => {
  assert.deepEqual(ids(buildPlan([], opts, env, "abc")), ["main"]);
});

test("Rust: fmt, clippy, guards, each touched crate once, bindings and cfg", () => {
  const plan = buildPlan(mod("crates/papote-core/src/a.rs", "crates/papote-core/src/b.rs", "crates/papote-server/src/c.rs"), opts, env, "abc");
  assert.deepEqual(ids(plan), [
    "main", "guard", "rust-fmt", "rust-clippy", "rust-test-guards", "rust-test-papote-core", "rust-test-papote-server",
    "rust-bindings", "rust-cfg", "scan", "gitleaks",
  ]);
  assert.deepEqual(plan.find((s) => s.id === "rust-clippy").args, ["clippy", "--locked", "--all-targets", "--", "-D", "warnings"]);
});

test("Rust: --full and a lockfile run the whole workspace", () => {
  for (const [o, p] of [[{ ...opts, full: true }, "crates/papote-core/src/a.rs"], [opts, "Cargo.lock"]]) {
    const plan = buildPlan(mod(p), o, env, "abc");
    assert.deepEqual(plan.find((s) => s.id === "rust-test").args, ["test", "--locked", "--no-fail-fast"]);
    assert.ok(!ids(plan).includes("rust-test-guards"));
  }
});

test("Rust: a use-case page is compiled into papote-core, so it runs that crate's steps", () => {
  const page = ids(buildPlan(mod("docs/use-cases/trip-planning.md"), opts, env, "abc"));
  assert.deepEqual(page, ["main", "guard", "rust-fmt", "rust-clippy", "rust-test-guards", "rust-test-papote-core", "rust-bindings", "rust-cfg", "scan", "gitleaks"]);
  assert.deepEqual(ids(buildPlan(mod("docs/use-cases/a.md", "crates/papote-core/src/a.rs"), opts, env, "abc")), page);
  assert.equal(COMPILED_IN["docs/use-cases/"], "papote-core");
  assert.ok(!ids(buildPlan(mod("docs/a.md", "docs/use-cases.md"), opts, env, "abc")).includes("rust-fmt"));
});

test("a plugin's Rust runs the guards, once, and none of the workspace's other cargo steps", () => {
  const cargo = (...paths) => ids(buildPlan(mod(...paths), opts, env, "abc")).filter((i) => i.startsWith("rust-"));
  assert.deepEqual(cargo("plugins/files/backend/src/a.rs"), ["rust-test-guards"]);
  assert.deepEqual(cargo("plugins/files/backend/Cargo.toml"), ["rust-test-guards"]);
  assert.deepEqual(cargo("plugins/files/views/a.ts"), []);
  assert.equal(cargo("plugins/files/backend/src/a.rs", "crates/papote-core/src/a.rs").filter((i) => i === "rust-test-guards").length, 1);
});

test("a removed crate is not tested", () => {
  const plan = buildPlan([{ path: "crates/gone/src/a.rs", status: "D" }], opts, env, "abc");
  assert.ok(!ids(plan).some((i) => i.startsWith("rust-test-gone")));
});

test("a plugin: its scripts that exist and its backend's fmt, in its folder", () => {
  const plan = buildPlan(mod("plugins/files/src/my file.ts"), opts, env, "abc");
  const unit = plan.filter((s) => s.cwd?.startsWith("plugins/files"));
  assert.deepEqual(unit.map((s) => `${s.cmd} ${s.args.join(" ")} @${s.cwd}`), [
    "pnpm run typecheck @plugins/files",
    "pnpm run test @plugins/files",
    "cargo fmt --check @plugins/files/backend",
  ]);
});

test("packages/plugin rebuilds first", () => {
  const plan = buildPlan(mod("packages/plugin/src/x.ts"), opts, env, "abc");
  assert.equal(plan.find((s) => s.id === "build-plugin-pkg").cmd, "pnpm");
});

test("shell: vitest --changed the merge base, or everything with --full", () => {
  const changed = buildPlan(mod("shell/src/a.ts"), opts, env, "abc123").find((s) => s.id === "shell-test");
  assert.deepEqual(changed.args, ["exec", "vitest", "run", "--changed", "abc123"]);
  const all = buildPlan(mod("shell/src/a.ts"), { ...opts, full: true }, env, "abc123").find((s) => s.id === "shell-test");
  assert.deepEqual(all.args, ["test"]);
});

test("release tools and the scripts themselves", () => {
  assert.ok(ids(buildPlan(mod("tools/release/a.mjs"), opts, env, "x")).includes("release-tests"));
  const plan = ids(buildPlan(mod("scripts/prepush/plan.mjs"), opts, env, "x"));
  assert.ok(plan.includes("prepush-tests") && plan.includes("scripts-lint"));
});

test("each tested tools folder runs its tests when it changes, and tools and plugin views are linted", () => {
  for (const [path, id] of [
    ["tools/notices/a.mjs", "notices-tests"], ["tools/release-common/a.mjs", "release-common-tests"],
    ["tools/release-plugins/a.mjs", "release-plugins-tests"], ["tools/dev/a.mjs", "dev-tests"], ["tools/ci/a.mjs", "ci-tests"],
  ]) {
    const plan = ids(buildPlan(mod(path), opts, env, "x"));
    assert.ok(plan.includes(id) && plan.includes("scripts-lint"), path);
    assert.ok(!plan.includes("release-tests") || id === "release-tests", path);
  }
  const views = ids(buildPlan(mod("plugins/files/views/a.ts"), opts, env, "x"));
  assert.ok(views.includes("scripts-lint"));
  assert.ok(!ids(buildPlan(mod("plugins/files/src/a.ts"), opts, env, "x")).includes("scripts-lint"));
});

test("sources: coverage and duplication by default, a warning with --no-coverage", () => {
  const ts = ids(buildPlan(mod("plugins/files/src/a.ts"), opts, env, "x"));
  assert.ok(ts.includes("coverage") && ts.includes("duplication") && !ts.includes("tests-nearby"));
  const skipped = ids(buildPlan(mod("plugins/files/src/a.ts"), { ...opts, coverage: false }, env, "x"));
  assert.ok(skipped.includes("tests-nearby") && skipped.includes("duplication") && !skipped.includes("coverage"));
  const docs = ids(buildPlan(mod("docs/a.md"), opts, env, "x"));
  assert.ok(!docs.includes("coverage") && !docs.includes("duplication"));
  assert.ok(!ids(buildPlan([{ path: "plugins/files/src/a.ts", status: "D" }], opts, env, "x")).includes("duplication"));
});

test("describeStep shows the command and its folder", () => {
  assert.equal(describeStep({ id: "a", label: "l", kind: "cmd", cmd: "pnpm", args: ["lint"], cwd: "shell" }), "a: pnpm lint (in shell)");
  assert.equal(describeStep({ id: "main", label: "merge", kind: "main" }), "main: merge");
});

test("parseArgs", () => {
  assert.deepEqual(parseArgs([]), opts);
  assert.equal(parseArgs(["--base", "origin/main", "--full"]).base, "origin/main");
  assert.equal(parseArgs(["--base=up/x", "--coverage", "--plan", "--fail-fast"]).base, "up/x");
  assert.equal(parseArgs(["--coverage"]).coverage, true);
  assert.equal(parseArgs(["--no-coverage"]).coverage, false);
  assert.throws(() => parseArgs(["--base"]), /needs a ref/);
  assert.throws(() => parseArgs(["--base", "--full"]), /needs a ref/);
  assert.throws(() => parseArgs(["--nope"]), /unknown argument/);
});

test("git output: names with spaces, renames as delete and add, untracked, empty", () => {
  const out = ["M", "a b/c d.rs", "D", "old name.ts", "A", "new name.ts", ""].join("\0");
  assert.deepEqual(parseNameStatus(out), [
    { path: "a b/c d.rs", status: "M" }, { path: "old name.ts", status: "D" }, { path: "new name.ts", status: "A" },
  ]);
  assert.deepEqual(parseNameStatus(""), []);
  assert.deepEqual(parseUntracked("x y.ts\0z.ts\0"), [{ path: "x y.ts", status: "A" }, { path: "z.ts", status: "A" }]);
  assert.deepEqual(mergeChanges([{ path: "b", status: "M" }], [{ path: "b", status: "A" }, { path: "a", status: "A" }]), [
    { path: "a", status: "A" }, { path: "b", status: "M" },
  ]);
});

test("resolveCommand: cmd.exe for Windows shims, arguments checked", () => {
  assert.deepEqual(resolveCommand("pnpm", ["run", "lint"], "win32", {}), { file: "cmd.exe", args: ["/d", "/s", "/c", "pnpm", "run", "lint"] });
  assert.deepEqual(resolveCommand("pnpm", ["run", "lint"], "linux"), { file: "pnpm", args: ["run", "lint"] });
  assert.deepEqual(resolveCommand("cargo", ["a b & c"], "win32"), { file: "cargo", args: ["a b & c"] });
  for (const bad of ["a b", "x&calc", "a|b", '"q"', "%PATH%", "a^b", "!x", ""]) {
    assert.throws(() => resolveCommand("pnpm", [bad], "win32", {}), /refusing/);
  }
});
