// Runs the built component (dist/backend/git.wasm) in Papote's real runner, as the host starts
// it: compile into a cache (`--compile`), then the start configuration on the first stdin line,
// then JSON-RPC messages, one per line. A lab folder in the temp folder is the workspace, a small
// repository made with the git on PATH, which is granted with its path recorded, as the add does.
// Run `pnpm build` first, and build the runner (`cargo build -p papote-plugin-runner` at the
// repository's root).
//
//   node scripts/runner-smoke.mjs [path to papote-plugin-runner]

import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { cargoTargetDir } from "../../../tools/cargo-target-dir.mjs";

const here = fileURLToPath(new URL("..", import.meta.url));
const exe = process.platform === "win32" ? ".exe" : "";
const runner = process.argv[2] ?? join(cargoTargetDir(join(here, "..", "..")), "debug", `papote-plugin-runner${exe}`);
const component = join(here, "dist", "backend", "git.wasm");
const found = spawnSync(process.platform === "win32" ? "where" : "which", ["git"], { encoding: "utf8" });
const gitPath = found.stdout.split(/\r?\n/)[0]?.trim();
if (!gitPath) {
  console.error("git: no git on PATH to grant");
  process.exit(1);
}

const lab = mkdtempSync(join(tmpdir(), "papote-git-smoke-"));
const p = (...s) => join(lab, ...s);
for (const d of ["ws", "app/data", "app/cache", "app/compiled"]) mkdirSync(p(d), { recursive: true });
const git = (...args) => {
  const r = spawnSync("git", ["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "-c", "init.defaultBranch=main", ...args], { cwd: p("ws"), encoding: "utf8" });
  if (r.status !== 0) throw new Error(`git ${args.join(" ")}: ${r.stderr}`);
};
git("init", "-q");
git("config", "core.autocrlf", "false");
writeFileSync(p("ws/a.txt"), "one\ntwo\nthree\n");
git("add", "a.txt");
git("commit", "-q", "-m", "First");
writeFileSync(p("ws/a.txt"), "one\ntwo by agent\nthree\n");
git("commit", "-q", "-am", "Agent change\n\nPapote-Conversation: conv-7");
// A remote, the folder `up` beside the workspace, with a branch the workspace has not fetched.
spawnSync("git", ["clone", "-q", "ws", "up"], { cwd: lab });
git("remote", "add", "origin", "../up");
git("fetch", "-q", "origin");
git("branch", "-q", "--set-upstream-to=origin/main", "main");
spawnSync("git", ["branch", "-q", "fresh"], { cwd: p("up") });
writeFileSync(p("ws/a.txt"), "one\ntwo by agent\nthree\nfour\n");
writeFileSync(p("ws/new.txt"), "fresh\n");

let failed = 0;
const check = (name, ok, detail) => {
  const suffix = ok ? "" : `: ${detail}`;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${suffix}`);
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
  limits: { memoryBytes: 256 * 1024 * 1024, toolCallMs: 120000, handlerCallMs: 15000 },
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
    const next = await Promise.race([lines.next(), new Promise((r) => setTimeout(() => r(null), 60000))]);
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
const call = async (name, args) => {
  const r = (await request("tools/call", { name, arguments: args })).result;
  const text = r?.content?.[0]?.text ?? "";
  return r?.isError ? { error: text } : { value: JSON.parse(text) };
};

try {
  const init = await request("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "smoke", version: "0" }, _meta: { "papote/settings": settings } });
  check("initialize", init.result?.serverInfo?.name === "git", JSON.stringify(init));
  const list = await request("tools/list", {});
  check("tools/list", list.result?.tools?.map((t) => t.name).join(",") === "status,diff,log,show,blame", JSON.stringify(list));

  const status = await call("status", {});
  check("status: branch and changes", status.value?.branch === "main" && status.value?.changes?.length === 2, JSON.stringify(status));
  const diff = await call("diff", { path: "a.txt" });
  check("diff of a file", diff.value?.patch?.includes("+four"), JSON.stringify(diff));
  const fresh = await call("diff", { path: "new.txt" });
  check("diff of an untracked file", fresh.value?.untracked === true && fresh.value?.patch?.includes("+fresh"), JSON.stringify(fresh));
  const log = await call("log", {});
  check("log with the trailer", log.value?.commits?.[0]?.conversation === "conv-7" && log.value?.commits?.length === 2, JSON.stringify(log));
  const show = await call("show", { rev: "HEAD" });
  check("show", show.value?.files?.[0]?.path === "a.txt" && show.value?.conversation === "conv-7", JSON.stringify(show));
  const blame = await call("blame", { path: "a.txt" });
  const rows = blame.value?.rows ?? [];
  check("blame with the conversation and the uncommitted line", rows[1]?.conversation === "conv-7" && rows.at(-1)?.uncommitted === true, JSON.stringify(blame));
  const handler = async (method, params) => (await request(method, params)).result;
  const changes = await handler("changes", {});
  check("changes: the pane's groups", changes?.state === "ok" && changes.unstaged?.[0]?.path === "a.txt" && changes.untracked?.[0]?.path === "new.txt", JSON.stringify(changes));
  const badge = await handler("badge", { pane: "changes" });
  check("badge", badge?.text === "2", JSON.stringify(badge));
  const file = await handler("file", { path: "a.txt", side: "unstaged" });
  check("file: index against the working folder", file?.a?.ref === "index" && file?.b?.ref === "worktree" && file?.added === 1, JSON.stringify(file));
  const head = await handler("side.open", { path: "a.txt", ref: "index" });
  const disk = await handler("side.open", { path: "a.txt", ref: "worktree" });
  check("side.open: the index from git, the working folder from /workspace", head?.text === "one\ntwo by agent\nthree\n" && disk?.text?.endsWith("four\n"), JSON.stringify([head, disk]));
  const gutter = await handler("gutter", { workspace: "smoke", slot: "files.editor.gutter", args: { path: "a.txt", language: "plaintext", version: "v", rev: 0 } });
  const marks = (gutter?.items ?? []).map((i) => `${i.line}:${i.tone}`).join(" ");
  check("gutter: blame markers in Files' editor", marks === "1:neutral 2:primary 3:neutral 4:warning" && gutter.items[1].action?.link === "/w/smoke/files/a.txt?c=conv-7", JSON.stringify(gutter));
  const branches = await handler("branches", {});
  check("branches: HEAD, its upstream and the remote", branches?.branch === "main" && branches.upstream === "origin/main" && branches.remotes?.[0]?.lastFetch?.endsWith("Z"), JSON.stringify(branches));
  const fetched = await handler("fetch", {});
  check("fetch: the new remote branch", fetched?.ok === true && fetched.new?.join() === "fresh" && fetched.list?.remote?.[0]?.ref === "origin/fresh", JSON.stringify(fetched));
  const created = await handler("branch.create", { name: "side" });
  check("branch.create: switched, changes along", created?.ok === true && created.list?.branch === "side" && created.list?.dirty === true, JSON.stringify(created));
  git("commit", "-q", "-am", "Side");
  writeFileSync(p("ws/a.txt"), "unsaved\n");
  const refused = await handler("branch.switch", { branch: "main" });
  check("branch.switch: refused, with the file", refused?.ok === false && refused.reason === "overwrite" && refused.files?.[0]?.path === "a.txt", JSON.stringify(refused));
  git("checkout", "--", "a.txt");
  const switched = await handler("branch.switch", { branch: "main" });
  check("branch.switch", switched?.ok === true && switched.list?.branch === "main", JSON.stringify(switched));
  const tracked = await handler("branch.track", { ref: "origin/fresh" });
  check("branch.track", tracked?.ok === true && tracked.list?.upstream === "origin/fresh", JSON.stringify(tracked));
  const outside = await call("status", {});
  check("a second call reuses the workspace path", outside.value?.top === status.value?.top, JSON.stringify(outside));
} catch (error) {
  check("run", false, error.message);
}

child.stdin.end();
await new Promise((r) => child.on("exit", r));
rmSync(lab, { recursive: true, force: true });
if (failed) {
  console.error(`\n${failed} failed; runner stderr:\n${stderr}`);
  process.exit(1);
}
console.log("all ok");
