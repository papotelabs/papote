// Runs the built component (dist/backend/git.wasm) in Papote's real runner, as the host starts
// it: compile into a cache (`--compile`), then the start configuration on the first stdin line,
// then JSON-RPC messages, one per line. A lab folder in the temp folder is the workspace, a small
// repository made with the git on PATH (found in PATH's absolute folders, PATHEXT on Windows), which
// is granted with its path recorded, as the add does. The lab, the checks and the runner session
// are those of @papote/plugin-common/runner-smoke. Run `pnpm build` first, and build the runner
// (`cargo build -p papote-plugin-runner` at the repository's root).
//
//   node scripts/runner-smoke.mjs [path to papote-plugin-runner]

import { spawnSync } from "node:child_process";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { compile, createChecker, createLab, defaultRunnerPath, findProgram, startConfig, startSession } from "@papote/plugin-common/runner-smoke";

const here = fileURLToPath(new URL("..", import.meta.url));
const runner = process.argv[2] ?? defaultRunnerPath();
const component = join(here, "dist", "backend", "git.wasm");
const gitPath = findProgram("git");
if (!gitPath) {
  console.error("git: no git on PATH to grant");
  process.exit(1);
}

const lab = createLab("papote-git-smoke-");
const p = lab.p;
const git = (...args) => {
  const r = spawnSync(gitPath, ["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "-c", "init.defaultBranch=main", ...args], { cwd: p("ws"), encoding: "utf8" });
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
spawnSync(gitPath, ["clone", "-q", "ws", "up"], { cwd: lab.dir });
git("remote", "add", "origin", "../up");
git("fetch", "-q", "origin");
git("branch", "-q", "--set-upstream-to=origin/main", "main");
spawnSync(gitPath, ["branch", "-q", "fresh"], { cwd: p("up") });
writeFileSync(p("ws/a.txt"), "one\ntwo by agent\nthree\nfour\n");
writeFileSync(p("ws/new.txt"), "fresh\n");

const checker = createChecker();
const { check } = checker;
if (!compile({ runner, component, lab, plugin: "git", check })) process.exit(1);

const settings = { branchesListed: 200, commitsListed: 50, whitespace: "all", maxDiffKB: 512, maxAgentDiffKB: 64, maxStatusFiles: 5000, maxBlameKB: 1024, diffContext: 3, timeoutReadS: 15 };
const config = startConfig(lab, "git", component, { programs: [{ name: "git", path: gitPath }] });
const session = startSession({ runner, config, settings, timeoutMs: 60000 });
const { request } = session;
const call = async (name, args) => {
  const { text, isError } = await session.callTool(name, args);
  return isError ? { error: text } : { value: JSON.parse(text) };
};

try {
  const init = await session.initialize();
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

await session.stop();
lab.remove();
if (checker.failed) {
  console.error(`\n${checker.failed} failed; runner stderr:\n${session.stderr}`);
  process.exit(1);
}
console.log("all ok");
