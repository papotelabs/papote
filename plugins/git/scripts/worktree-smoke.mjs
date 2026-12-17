// Ends conversations' worktrees in Papote's real runner with the built component, against what
// pnpm leaves on Windows: junctions in an ignored node_modules, some dangling, one pointing out of
// the worktree. Checks that merge and discard remove the folder, that a folder git no longer
// lists is deleted on a retry, that nothing a link points to is touched, and (Windows) that a
// file a program holds is named. The runner's stderr (the plugin's log) is printed at the end.
// Run `pnpm build` first, and build the runner (`cargo build -p papote-plugin-runner`).
//
//   node scripts/worktree-smoke.mjs
//
// The runner is the one in Cargo's target folder and the component the one `pnpm build` writes,
// never paths from the command line, and git is run by the path found on PATH, so what runs is known.

import { spawn, spawnSync } from "node:child_process";
import { closeSync, existsSync, mkdirSync, mkdtempSync, openSync, rmSync, rmdirSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { cargoTargetDir } from "../../../tools/cargo-target-dir.mjs";

if (process.argv.length > 2) {
  console.error(`worktree-smoke takes no arguments (got: ${process.argv.slice(2).join(" ")}): the runner and component are always the built ones, so nothing else would be tested.`);
  process.exit(2);
}

const here = fileURLToPath(new URL("..", import.meta.url));
const windows = process.platform === "win32";
const runner = join(cargoTargetDir(join(here, "..", "..")), "debug", `papote-plugin-runner${windows ? ".exe" : ""}`);
const component = join(here, "dist", "backend", "git.wasm");
// Windows' own programs by their full path: a PATH without System32 still finds them.
const system = (name) => (windows ? join(process.env.SystemRoot ?? "C:\\Windows", "System32", name) : name);
const gitPath = (process.env.PATH ?? "")
  .split(windows ? ";" : ":")
  .filter(Boolean)
  .map((dir) => join(dir, windows ? "git.exe" : "git"))
  .find((file) => existsSync(file));
if (!gitPath) {
  console.error("git: no git on PATH to grant");
  process.exit(1);
}

const lab = mkdtempSync(join(tmpdir(), "papote-git-wt-smoke-"));
const p = (...s) => join(lab, ...s);
for (const d of ["ws", "app/data", "app/cache", "app/compiled"]) mkdirSync(p(d), { recursive: true });
const git = (cwd, ...args) => {
  const r = spawnSync(gitPath, ["-c", "init.defaultBranch=main", ...args], { cwd, encoding: "utf8" });
  if (r.status !== 0) throw new Error(`git ${args.join(" ")}: ${r.stderr}`);
  return r.stdout.trim();
};
git(p("ws"), "init", "-q");
git(p("ws"), "config", "core.autocrlf", "false");
git(p("ws"), "config", "user.name", "Ada");
git(p("ws"), "config", "user.email", "ada@example.com");
writeFileSync(p("ws/a.txt"), "one\n");
git(p("ws"), "add", "a.txt");
git(p("ws"), "commit", "-q", "-m", "First");
mkdirSync(p("ws/.git/info"), { recursive: true });
writeFileSync(p("ws/.git/info/exclude"), "/.papote/work/\nnode_modules/\n");
// What a followed link would delete.
mkdirSync(p("outside/sub"), { recursive: true });
writeFileSync(p("outside/keep.txt"), "keep\n");
writeFileSync(p("outside/sub/deep.txt"), "deep\n");
const outsideWhole = () => existsSync(p("outside/keep.txt")) && existsSync(p("outside/sub/deep.txt"));

/** A junction on Windows, as pnpm makes them; a directory symlink elsewhere. */
function linkDir(link, target) {
  if (windows) {
    const r = spawnSync(system("cmd.exe"), ["/C", "mklink", "/J", link, target], { encoding: "utf8" });
    if (r.status !== 0) throw new Error(`mklink /J ${link}: ${r.stderr}`);
  } else symlinkSync(target, link, "dir");
}

/** pnpm's layout in `folder`: a link into its own store, a dangling one, one out of the worktree. */
function pnpmLike(folder) {
  const store = join(folder, "node_modules", ".pnpm", "pkg@1", "node_modules", "pkg");
  mkdirSync(store, { recursive: true });
  writeFileSync(join(store, "index.js"), "x\n");
  linkDir(join(folder, "node_modules", "pkg"), store);
  const dead = join(folder, "node_modules", ".pnpm", "dead@1");
  mkdirSync(dead, { recursive: true });
  linkDir(join(folder, "node_modules", "dead"), dead);
  rmdirSync(dead);
  linkDir(join(folder, "node_modules", "elsewhere"), p("outside"));
}

let failed = 0;
const check = (name, ok, detail) => {
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok ? "" : `: ${detail}`}`);
  if (!ok) failed++;
};

const compiled = spawnSync(runner, ["--compile", component, p("app/compiled/git")], { encoding: "utf8" });
check("compile", compiled.status === 0, compiled.stderr || compiled.error?.message);
if (compiled.status !== 0) process.exit(1);

const config = {
  plugin: "git",
  workspace: "smoke",
  component,
  compiledRoot: p("app/compiled"),
  compiledCache: p("app/compiled/git"),
  appData: p("app"),
  ownData: p("app/data"),
  ownCache: p("app/cache"),
  preopens: [
    { host: p("ws"), guest: "/workspace", access: "readWrite" },
    { host: p("app/data"), guest: "/data", access: "readWrite" },
  ],
  network: [],
  programs: [{ name: "git", path: gitPath }],
  secrets: [],
  limits: { memoryBytes: 256 * 1024 * 1024, toolCallMs: 120000, handlerCallMs: 120000 },
};

const child = spawn(runner, [], { stdio: ["pipe", "pipe", "pipe"] });
let stderr = "";
child.stderr.on("data", (d) => (stderr += d));
const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
child.stdin.write(`${JSON.stringify(config)}\n`);

const settings = { branchesListed: 200, commitsListed: 50, whitespace: "all", maxDiffKB: 512, maxAgentDiffKB: 64, maxStatusFiles: 5000, maxBlameKB: 1024, diffContext: 3, timeoutReadS: 15 };
let id = 0;
async function request(method, params) {
  const mine = ++id;
  child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: mine, method, params })}\n`);
  for (;;) {
    const next = await Promise.race([lines.next(), new Promise((r) => setTimeout(() => r(null), 120000))]);
    if (!next || next.done) throw new Error(`no answer to ${method}; stderr:\n${stderr}`);
    const msg = JSON.parse(next.value);
    if (msg.method === "settings.get" && msg.id !== undefined) {
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: msg.id, result: settings })}\n`);
      continue;
    }
    if (msg.id === undefined) continue;
    return msg;
  }
}
const handler = async (method, params) => {
  const answer = await request(method, params);
  if (answer.error) throw new Error(`${method}: ${JSON.stringify(answer.error)}`);
  return answer.result;
};

/** Makes conversation `conversation`'s worktree; its path and host folder. */
async function create(conversation, title) {
  const made = await handler("worktree.create", { conversation, title, workspaceFolder: "x" });
  return { path: made.path, folder: p("ws", ...made.path.split("/")) };
}
const end = (conversation, path, action, options) => handler("worktree.end", { conversation, path, action, options });
const listed = (path) => git(p("ws"), "worktree", "list", "--porcelain").includes(path);

try {
  await request("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "smoke", version: "0" }, _meta: { "papote/settings": settings } });

  // Merge (no --force): the bug's case.
  const merged = await create("c_merge", "Merge me");
  writeFileSync(join(merged.folder, "b.txt"), "b\n");
  git(merged.folder, "add", "b.txt");
  git(merged.folder, "commit", "-q", "-m", "Add b");
  pnpmLike(merged.folder);
  const plan = await handler("worktree.endPlan", { conversation: "c_merge", path: merged.path, action: "merge", options: { how: "squash" } });
  const target = plan.options?.find((o) => o.id === "target")?.value;
  const m = await end("c_merge", merged.path, "merge", { how: "squash", message: "Add b", target });
  check("merge removes a folder of pnpm junctions", m.ok === true && !existsSync(merged.folder) && !listed(merged.path), JSON.stringify(m));
  check("merge: nothing outside touched", outsideWhole(), "outside files deleted");

  // Discard (--force).
  const discarded = await create("c_discard", "Discard me");
  pnpmLike(discarded.folder);
  const d = await end("c_discard", discarded.path, "discard", { understand: true });
  check("discard removes a folder of pnpm junctions", d.ok === true && !existsSync(discarded.folder), JSON.stringify(d));
  check("discard: nothing outside touched", outsideWhole(), "outside files deleted");

  // A retry after git unregistered the worktree and left its folder.
  const stray = await create("c_stray", "Stray");
  pnpmLike(stray.folder);
  const slug = stray.path.split("/").at(-1);
  rmSync(p("ws", ".git", "worktrees", slug), { recursive: true, force: true });
  const strayPlan = await handler("worktree.endPlan", { conversation: "c_stray", path: stray.path, action: "discard", options: {} });
  check("the plan says the stray folder is deleted", JSON.stringify(strayPlan.warnings).includes("ending deletes it"), JSON.stringify(strayPlan));
  const s = await end("c_stray", stray.path, "discard", { understand: true });
  check("a retry deletes a folder git no longer lists", s.ok === true && !existsSync(stray.folder), JSON.stringify(s));
  check("retry: nothing outside touched", outsideWhole(), "outside files deleted");

  // A file a program holds open (Windows): named, and a retry once it is closed finishes.
  if (windows) {
    const held = await create("c_held", "Held");
    pnpmLike(held.folder);
    const log = join(held.folder, "node_modules", "server.log");
    writeFileSync(log, "running\n");
    rmSync(p("ws", ".git", "worktrees", held.path.split("/").at(-1)), { recursive: true, force: true });
    const holder = spawn(system(join("WindowsPowerShell", "v1.0", "powershell.exe")), ["-NoProfile", "-Command", `$f=[System.IO.File]::Open('${log}','Open','Read','None'); Start-Sleep 60`], { stdio: "ignore" });
    for (let i = 0; i < 100; i++) {
      try {
        closeSync(openSync(log, "r"));
        await new Promise((r) => setTimeout(r, 100));
      } catch {
        break;
      }
    }
    const h = await end("c_held", held.path, "discard", { understand: true });
    check("a held file is named", h.ok === false && h.reason === "remove-failed" && h.message?.includes("node_modules/server.log") && h.message?.includes("may hold it open"), JSON.stringify(h));
    holder.kill();
    await new Promise((r) => holder.on("exit", r));
    await new Promise((r) => setTimeout(r, 300));
    const again = await end("c_held", held.path, "discard", { understand: true });
    check("the retry once it is closed removes the folder", again.ok === true && !existsSync(held.folder), JSON.stringify(again));
    check("held: nothing outside touched", outsideWhole(), "outside files deleted");
  }
} catch (error) {
  check("run", false, error.message);
}

child.stdin.end();
await new Promise((r) => child.on("exit", r));
console.log(`\nrunner stderr (the plugin's log):\n${stderr.split(/\r?\n/).filter((l) => l.startsWith("git:")).join("\n")}`);
rmSync(lab, { recursive: true, force: true });
if (failed) {
  console.error(`\n${failed} failed; runner stderr:\n${stderr}`);
  process.exit(1);
}
console.log("all ok");
