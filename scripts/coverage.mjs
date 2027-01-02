// Writes the coverage reports SonarQube reads (sonar-project.properties):
//   coverage/ts.lcov       the shell, packages/plugin and every plugin with vitest tests
//   coverage/rust.lcov     the cargo workspace and the plugin backends, through cargo-llvm-cov
//   coverage/clippy.json   cargo clippy's JSON messages for the workspace
// Usage: node scripts/coverage.mjs [ts] [rust] [clippy]   (no argument: all three)
// Needs `cargo install cargo-llvm-cov` and `rustup component add llvm-tools-preview` for rust.
import { spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync, existsSync, readdirSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { launch } from "../tools/release-common/launch.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const out = join(root, "coverage");
const tsDirs = [
  "shell", "packages/plugin", "plugins/anthropic", "plugins/browser", "plugins/claude", "plugins/codex", "plugins/ollama", "plugins/dashboard",
  "plugins/diagrams", "plugins/files", "plugins/gemini", "plugins/git", "plugins/mockups", "plugins/screenshot",
  "plugins/security", "plugins/wiki", "plugins/docker", "plugins/monitor", "plugins/runner", "plugins/terminal",
  "plugins/mistral",
  "plugins/mammouth",
  "plugins/openai",
  "plugins/email",
  "plugins/rust",
  "plugins/typescript",
  "plugins/map",
  "plugins/qa",
  "plugins/calendar",
  "plugins/comfyui",
  "plugins/phone-connect",
];
const wanted = process.argv.slice(2);
const want = (name) => wanted.length === 0 || wanted.includes(name);
const posix = (p) => p.split("\\").join("/");

function run(cmd, args, opts = {}) {
  const l = launch(cmd, args, cmd === "pnpm");
  const r = spawnSync(l.file, l.args, { cwd: root, stdio: "inherit", windowsVerbatimArguments: l.windowsVerbatimArguments, ...opts });
  return r.status ?? 1;
}

// Rewrites each `SF:` path as relative to the repository root, the base the scanner resolves it from.
function rebase(lcov, toRoot) {
  return lcov.replace(/^SF:(.*)$/gm, (_, p) => `SF:${posix(toRoot(p.trim()))}`);
}

mkdirSync(out, { recursive: true });
let failed = 0;

if (want("ts")) {
  const parts = [];
  for (const dir of tsDirs) {
    // A failing test run still writes no report: keep going so one broken package does not hide the rest.
    if (run("pnpm", ["--dir", dir, "run", "coverage"]) !== 0) failed++;
    const file = join(root, dir, "coverage", "lcov.info");
    if (!existsSync(file)) { console.error(`no report for ${dir}`); continue; }
    parts.push(rebase(readFileSync(file, "utf8"), (p) => relative(root, resolve(root, dir, p))));
  }
  writeFileSync(join(out, "ts.lcov"), parts.join("\n"));
}

// On Windows a Rust test binary with a failing test exits through process::exit(101) and writes no
// .profraw, so its whole coverage is lost. Each crate therefore runs on its own (a failure costs only
// that crate), once more when it fails, and the failures are listed at the end.
const lostCoverage = [];

// Tests one unit (a workspace crate, or a plugin backend with its own manifest); true when it passed.
function testUnit(label, args) {
  const cargo = () => run("cargo", ["llvm-cov", "--no-report", "--no-fail-fast", ...args]);
  if (cargo() === 0) return true;
  console.error(`
!!! ${label}: tests failed, retrying once`);
  if (cargo() === 0) return true;
  lostCoverage.push(label);
  return false;
}

function reportUnit(label, args, file) {
  if (run("cargo", ["llvm-cov", "report", "--lcov", "--output-path", file, ...args]) === 0 && existsSync(file)) {
    return readFileSync(file, "utf8");
  }
  if (!lostCoverage.includes(label)) lostCoverage.push(label);
  return "";
}

if (want("rust")) {
  // One profraw set for the whole workspace: clean once, run each crate with --no-clean, report once.
  run("cargo", ["llvm-cov", "clean", "--workspace"]);
  const crates = readdirSync(join(root, "crates"), { withFileTypes: true }).filter((e) => e.isDirectory());
  // Some integration tests spawn a binary of another crate, which a per-crate run does not build.
  const alsoBuilt = { "papote-plugin-host": ["papote-plugin-runner"], "papote-server": ["papote-plugin-runner"] };
  for (const { name } of crates) testUnit(name, ["-p", name, ...(alsoBuilt[name] ?? []).flatMap((p) => ["-p", p])]);
  const crateReport = reportUnit("workspace", [], join(out, "rust-workspace.lcov"));
  const pluginParts = [];
  for (const dir of readdirSync(join(root, "plugins"))) {
    const manifest = join(root, "plugins", dir, "backend", "Cargo.toml");
    if (!existsSync(manifest) || !hasTests(join(root, "plugins", dir, "backend"))) continue;
    const sel = ["--manifest-path", manifest];
    run("cargo", ["llvm-cov", "clean", ...sel]);
    testUnit(`plugin-${dir}`, sel);
    pluginParts.push(reportUnit(`plugin-${dir}`, sel, join(out, `rust-plugin-${dir}.lcov`)));
  }
  const rebased = rebase([crateReport, ...pluginParts].join("\n"), (p) => relative(root, resolve(root, p)));
  writeFileSync(join(out, "rust.lcov"), rebased);
  if (lostCoverage.length > 0) {
    failed++;
    console.error("\n" + "!".repeat(70));
    console.error(`!!! RUST TESTS FAILED, COVERAGE LOST FOR: ${lostCoverage.join(", ")}`);
    console.error("!".repeat(70));
  }
}

// True when a backend has a test: `#[test]` or `#[tokio::test]` anywhere under src/ or tests/.
function hasTests(dir) {
  const walk = (d) => readdirSync(d, { withFileTypes: true }).some((e) => {
    if (e.name === "target") return false;
    const p = join(d, e.name);
    return e.isDirectory() ? walk(p) : e.name.endsWith(".rs") && /#\[(tokio::)?test\b/.test(readFileSync(p, "utf8"));
  });
  return ["src", "tests"].some((s) => existsSync(join(dir, s)) && walk(join(dir, s)));
}

if (want("clippy")) {
  const r = spawnSync("cargo", ["clippy", "--workspace", "--all-targets", "--message-format=json"], {
    cwd: root, encoding: "utf8", maxBuffer: 1 << 30,
  });
  writeFileSync(join(out, "clippy.json"), r.stdout ?? "");
  if (r.status !== 0) console.error("cargo clippy reported errors; the report is still written");
}

process.exit(failed === 0 ? 0 : 1);
